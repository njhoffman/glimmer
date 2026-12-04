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

use super::glimmer_manager::{ClearMsg, GlimmerManager, WindowDataMsg};
use crate::i3_event_codec::TolerantEventCodec;
use crate::overlay::{self, Needs};

/// Delay before the first reconnect attempt; doubles on each failure.
const RETRY_MIN: Duration = Duration::from_millis(250);
/// Longest delay between reconnect attempts.
const RETRY_MAX: Duration = Duration::from_secs(5);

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

    while let Some(frame) = events.next().await {
        let window_evt = match frame? {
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
                continue;
            }
            Ok(_) => continue,
            Err(e) => {
                log::warn!("skipping an i3 event glimmer could not parse: {}", e);
                continue;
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
                continue;
            }
            Needs::Event => window_evt.container,
            Needs::Tree => match tree_conn.get_tree().await {
                Ok(tree) => tree.find_node(id).unwrap_or(window_evt.container),
                // The tree didn't parse, but the connection is still in step:
                // use the container the event carried.
                Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                    log::debug!(
                        "could not parse the i3 tree ({}); using the event's container",
                        e
                    );
                    window_evt.container
                }
                Err(e) => return Err(e),
            },
        };

        log::debug!("window {:?} on container {}", window_evt.change, id);
        addr.do_send(WindowDataMsg {
            change: window_evt.change,
            container,
        })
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
