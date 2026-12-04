use actix::prelude::*;
use std::io;
use std::time::Duration;
use tokio_i3ipc::{
    event::{Event, Subscribe, WorkspaceChange},
    reply::Node,
    I3,
};
use tokio_stream::StreamExt;
use tokio_util::codec::FramedRead;

use super::glimmer_manager::{ClearMsg, GlimmerManager, PolledMsg, ShownMsg, WindowDataMsg};
use crate::i3_event_codec::TolerantEventCodec;
use crate::overlay::{self, Needs};

/// Delay before the first reconnect attempt; doubles on each failure.
const RETRY_MIN: Duration = Duration::from_millis(250);
/// Longest delay between reconnect attempts.
const RETRY_MAX: Duration = Duration::from_secs(5);
/// How often the containers of windows with an overlay are re-read: i3 sends
/// no event for resizes or layout changes.
const POLL_EVERY: Duration = Duration::from_millis(100);

pub struct I3Ipc {}

trait Find<T> {
    fn find_node(self, id: usize) -> Option<T>;
}

impl Find<Node> for Node {
    fn find_node(self, id: usize) -> Option<Node> {
        if self.id == id {
            return Some(self);
        }

        // Floating windows live in floating_nodes, not nodes.
        for n in self.nodes.into_iter().chain(self.floating_nodes) {
            if let Some(found) = n.find_node(id) {
                return Some(found);
            }
        }

        None
    }
}

/// Keeps glimmer subscribed to i3 for as long as it runs: reconnects whenever
/// the connection drops (i3 restarting, or exiting and starting again), with a
/// backoff that resets once a connection succeeds.
async fn i3_subscribe_forever() {
    let mut delay = RETRY_MIN;

    loop {
        match i3_subscribe(&mut delay).await {
            Ok(()) => log::warn!("i3 closed the IPC connection; reconnecting"),
            Err(e) => log::warn!("i3 IPC error: {}; reconnecting in {:?}", e, delay),
        }

        actix::clock::sleep(delay).await;
        delay = (delay * 2).min(RETRY_MAX);
    }
}

/// One connection's lifetime. Returns when i3 closes the connection, or with
/// the I/O error that broke it.
async fn i3_subscribe(delay: &mut Duration) -> io::Result<()> {
    let addr = GlimmerManager::from_registry();

    // One connection carries the event subscription, the other the get_tree
    // requests: replies can't be read on a connection that is streaming events.
    let mut events_conn = I3::connect().await?;
    let mut tree_conn = I3::connect().await?;

    events_conn
        .subscribe([Subscribe::Window, Subscribe::Workspace])
        .await?;
    log::info!("connected to i3");
    *delay = RETRY_MIN;

    // Nothing has been read past the subscribe reply yet, so re-wrapping the
    // socket in our own decoder loses no events.
    let mut events = FramedRead::new(events_conn.listen().into_inner(), TolerantEventCodec);

    // Events and polls take turns in this one task, so their messages reach
    // the manager in the order they were read.
    let mut poll = actix::clock::interval(POLL_EVERY);
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            frame = events.next() => match frame {
                Some(frame) => forward(frame?, &addr, &mut tree_conn).await?,
                None => return Ok(()),
            },
            _ = poll.tick() => poll_shown(&addr, &mut tree_conn).await?,
        }
    }
}

/// The container for an event that needs the tree: the event's own if the
/// tree didn't parse (the connection is still in step).
async fn tree_or(tree_conn: &mut I3, id: usize, fallback: Node) -> io::Result<Node> {
    match tree_conn.get_tree().await {
        Ok(tree) => Ok(tree.find_node(id).unwrap_or(fallback)),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            log::debug!(
                "could not parse the i3 tree ({}); using the event's container",
                e
            );
            Ok(fallback)
        }
        Err(e) => Err(e),
    }
}

/// Sends what one i3 event means to the manager.
async fn forward(
    frame: Result<Event, io::Error>,
    addr: &Addr<GlimmerManager>,
    tree_conn: &mut I3,
) -> io::Result<()> {
    let window_evt = match frame {
        Ok(Event::Window(window_evt)) => window_evt,
        Ok(Event::Workspace(ws)) => {
            // A workspace with windows sends a window focus event next,
            // which replaces the overlay; an empty one sends nothing.
            if ws.change == WorkspaceChange::Focus
                && !ws.current.as_ref().is_some_and(overlay::has_windows)
            {
                log::debug!("focused an empty workspace; clearing overlays");
                addr.do_send(ClearMsg {});
            }
            return Ok(());
        }
        Ok(_) => return Ok(()),
        Err(e) => {
            log::warn!("skipping an i3 event glimmer could not parse: {}", e);
            return Ok(());
        }
    };

    let id = window_evt.container.id;
    let container = match overlay::needs(&window_evt.change) {
        Needs::Nothing => {
            log::trace!(
                "ignoring window {:?} on container {}",
                window_evt.change,
                id
            );
            return Ok(());
        }
        Needs::Event => window_evt.container,
        Needs::Tree => tree_or(tree_conn, id, window_evt.container).await?,
    };

    log::debug!("window {:?} on container {}", window_evt.change, id);
    addr.do_send(WindowDataMsg {
        change: window_evt.change,
        container,
    });
    Ok(())
}

/// Re-reads the containers of the windows that have an overlay up, if any,
/// so the manager can move an overlay whose window changed without an event.
async fn poll_shown(addr: &Addr<GlimmerManager>, tree_conn: &mut I3) -> io::Result<()> {
    let Ok(ids) = addr.send(ShownMsg {}).await else {
        return Ok(());
    };
    if ids.is_empty() {
        return Ok(());
    }
    let tree = match tree_conn.get_tree().await {
        Ok(tree) => tree,
        Err(e) if e.kind() == io::ErrorKind::InvalidData => return Ok(()),
        Err(e) => return Err(e),
    };
    for id in ids {
        if let Some(container) = tree.clone().find_node(id) {
            addr.do_send(PolledMsg { container });
        }
    }
    Ok(())
}

impl Actor for I3Ipc {
    type Context = Context<Self>;

    fn started(&mut self, _ctx: &mut Context<Self>) {
        actix::spawn(i3_subscribe_forever());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i3_event_codec::fixtures;

    /// root(1) -> output(2) -> [workspace(3) -> window(4), workspace(5)];
    /// window 6 floats on workspace 5.
    fn tree() -> Node {
        let mut root = fixtures::container(1);
        let mut output = fixtures::container(2);
        let mut ws3 = fixtures::container(3);
        let mut ws5 = fixtures::container(5);
        ws3.nodes.push(fixtures::container(4));
        ws5.floating_nodes.push(fixtures::container(6));
        output.nodes.push(ws3);
        output.nodes.push(ws5);
        root.nodes.push(output);
        root
    }

    #[test]
    fn finds_the_root() {
        assert_eq!(tree().find_node(1).map(|n| n.id), Some(1));
    }

    #[test]
    fn finds_a_deep_node_with_its_children() {
        let ws = tree().find_node(3).expect("workspace 3");
        assert_eq!(ws.nodes.first().map(|n| n.id), Some(4));
        assert_eq!(tree().find_node(4).map(|n| n.id), Some(4));
    }

    #[test]
    fn finds_a_floating_window() {
        assert_eq!(tree().find_node(6).map(|n| n.id), Some(6));
    }

    #[test]
    fn misses_an_unknown_id() {
        assert!(tree().find_node(99).is_none());
    }
}
