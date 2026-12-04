use actix::prelude::*;
use std::io;
use std::time::Duration;
use tokio_i3ipc::{
    event::{Event, Subscribe},
    reply::Node,
    I3,
};
use tokio_stream::StreamExt;
use tokio_util::codec::FramedRead;

use super::glimmer_manager::{GlimmerManager, WindowDataMsg};
use crate::i3_event_codec::TolerantEventCodec;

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

        for n in self.nodes {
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

    events_conn.subscribe([Subscribe::Window]).await?;
    log::info!("connected to i3");
    *delay = RETRY_MIN;

    // Nothing has been read past the subscribe reply yet, so re-wrapping the
    // socket in our own decoder loses no events.
    let mut events = FramedRead::new(events_conn.listen().into_inner(), TolerantEventCodec);

    while let Some(frame) = events.next().await {
        let window_evt = match frame? {
            Ok(Event::Window(window_evt)) => window_evt,
            Ok(_) => continue,
            Err(e) => {
                log::warn!("skipping an i3 event glimmer could not parse: {}", e);
                continue;
            }
        };

        let id = window_evt.container.id;
        let container = match tree_conn.get_tree().await {
            Ok(tree) => tree.find_node(id).unwrap_or(window_evt.container),
            // The tree didn't parse, but the connection is still in step: use
            // the container the event carried.
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                log::debug!(
                    "could not parse the i3 tree ({}); using the event's container",
                    e
                );
                window_evt.container
            }
            Err(e) => return Err(e),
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
