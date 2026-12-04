use crate::gtk_utils::{Messages, Sender};
use crate::overlay;
use crate::rules::SharedRules;
use actix::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio_i3ipc::event::WindowChange;
use tokio_i3ipc::reply::Node;

/// How long an overlay stays after its window's last event.
const DISMOUNT_AFTER: Duration = Duration::from_secs(2);

#[derive(Debug, Message)]
#[rtype(result = "()")]
pub struct WindowDataMsg {
    pub change: WindowChange,
    pub container: Node,
}

/// Focus moved to a workspace with no windows: remove every overlay.
#[derive(Debug, Message)]
#[rtype(result = "()")]
pub struct ClearMsg {}

#[derive(Debug, Message)]
#[rtype(result = "()")]
pub struct AttachSenderMsg {
    pub sender: Sender,
    /// The rules that add CSS classes to overlays.
    pub rules: SharedRules,
}

/// Turns i3 window events into overlay messages for the GTK thread, and
/// removes a window's overlay `dismount_after` its last event.
///
/// Every message to GTK is sent from here, one handler at a time, so they
/// reach GTK in the order the events happened: an event either comes before
/// a window's removal (and postpones it) or after (and draws the overlay
/// again). Glimmer used to give each window an actor that stopped itself
/// after two seconds; events that reached it while it was stopping were lost,
/// and its messages could overtake the manager's, leaving a focused window
/// without an overlay or a stale overlay on screen.
pub struct GlimmerManager {
    /// The pending removal for each window with an overlay, and its serial.
    dismounts: HashMap<usize, (u64, SpawnHandle)>,
    /// Numbers the removals: actix can still run a timer that was cancelled
    /// while it was already due, so a timer acts only if it is the current one.
    serial: u64,
    sender: Option<Sender>,
    rules: SharedRules,
    dismount_after: Duration,
}

impl Default for GlimmerManager {
    fn default() -> Self {
        Self::new(dismount_after_from_env())
    }
}

/// The overlay lifetime: `DISMOUNT_AFTER`, or GLIMMER_DISMOUNT_MS for tests
/// (tools/probe-overlay.sh raises it so slow CI machines can see overlays).
fn dismount_after_from_env() -> Duration {
    match std::env::var("GLIMMER_DISMOUNT_MS").map(|v| v.parse::<u64>()) {
        Ok(Ok(ms)) => Duration::from_millis(ms),
        Ok(Err(_)) => {
            log::warn!("ignoring GLIMMER_DISMOUNT_MS: not a number of milliseconds");
            DISMOUNT_AFTER
        }
        Err(_) => DISMOUNT_AFTER,
    }
}

impl Supervised for GlimmerManager {}
impl SystemService for GlimmerManager {}

impl Actor for GlimmerManager {
    type Context = Context<Self>;
}

impl GlimmerManager {
    pub fn new(dismount_after: Duration) -> Self {
        Self {
            dismounts: HashMap::new(),
            serial: 0,
            sender: None,
            rules: Arc::default(),
            dismount_after,
        }
    }

    fn send(&self, message: Messages) {
        if let Some(sender) = &self.sender {
            if sender.unbounded_send(message).is_err() {
                log::warn!("GTK stopped receiving overlay messages");
            }
        }
    }
}

impl Handler<WindowDataMsg> for GlimmerManager {
    type Result = ();

    fn handle(&mut self, msg: WindowDataMsg, ctx: &mut Context<Self>) {
        if self.sender.is_none() {
            log::debug!("dropping a window event that came before GTK was attached");
            return;
        }
        let id = msg.container.id;
        let rules = self.rules.read().map(|r| r.clone()).unwrap_or_default();
        let Some(message) = overlay::message_for(msg, &rules) else {
            return;
        };
        if let Messages::Retitle(_) = message {
            // Restyle only a shown overlay, and don't keep it up longer:
            // a busy terminal changes its title all the time.
            if self.dismounts.contains_key(&id) {
                self.send(message);
            }
            return;
        }
        let closed = matches!(message, Messages::Destroy(_));
        self.send(message);

        if let Some((_, pending)) = self.dismounts.remove(&id) {
            ctx.cancel_future(pending);
        }
        if !closed {
            self.serial += 1;
            let serial = self.serial;
            let dismount = ctx.run_later(self.dismount_after, move |act, _ctx| {
                if matches!(act.dismounts.get(&id), Some((current, _)) if *current == serial) {
                    act.dismounts.remove(&id);
                    act.send(Messages::Destroy(id));
                }
            });
            self.dismounts.insert(id, (serial, dismount));
        }
    }
}

impl Handler<ClearMsg> for GlimmerManager {
    type Result = ();

    fn handle(&mut self, _msg: ClearMsg, ctx: &mut Context<Self>) {
        for (_, (_, pending)) in self.dismounts.drain() {
            ctx.cancel_future(pending);
        }
        self.send(Messages::Clear);
    }
}

impl Handler<AttachSenderMsg> for GlimmerManager {
    type Result = ();

    fn handle(&mut self, msg: AttachSenderMsg, _ctx: &mut Self::Context) -> Self::Result {
        self.sender = Some(msg.sender);
        self.rules = msg.rules;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i3_event_codec::fixtures;

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Seen {
        Create(usize),
        Update(usize),
        Retitle(usize),
        Destroy(usize),
        Clear,
    }

    /// Runs `script` against a manager with the given dismount delay and
    /// returns the overlay messages GTK received, in order.
    fn run<F, Fut>(dismount_after: Duration, script: F) -> Vec<Seen>
    where
        F: FnOnce(Addr<GlimmerManager>) -> Fut,
        Fut: std::future::Future<Output = ()>,
    {
        let (sender, mut receiver) = futures_channel::mpsc::unbounded::<Messages>();

        actix::System::new().block_on(async move {
            let manager = GlimmerManager::new(dismount_after).start();
            manager
                .send(AttachSenderMsg {
                    sender,
                    rules: Arc::default(),
                })
                .await
                .unwrap();
            script(manager).await;
        });

        let mut seen = Vec::new();
        while let Ok(Some(msg)) = receiver.try_next() {
            seen.push(match msg {
                Messages::Create(w) => Seen::Create(w.id),
                Messages::Update(w) => Seen::Update(w.id),
                Messages::Retitle(w) => Seen::Retitle(w.id),
                Messages::Destroy(id) => Seen::Destroy(id),
                Messages::Clear => Seen::Clear,
                Messages::Reload => panic!("the manager never sends Reload"),
            });
        }
        seen
    }

    fn event(change: WindowChange, id: usize) -> WindowDataMsg {
        WindowDataMsg {
            change,
            container: fixtures::container(id),
        }
    }

    async fn sleep_ms(ms: u64) {
        actix::clock::sleep(Duration::from_millis(ms)).await;
    }

    #[test]
    fn removes_the_overlay_after_the_last_event() {
        let seen = run(Duration::from_millis(50), |m| async move {
            m.send(event(WindowChange::Focus, 1)).await.unwrap();
            sleep_ms(150).await;
        });
        assert_eq!(seen, vec![Seen::Create(1), Seen::Destroy(1)]);
    }

    #[test]
    fn a_new_event_postpones_the_removal() {
        let seen = run(Duration::from_millis(100), |m| async move {
            m.send(event(WindowChange::Focus, 1)).await.unwrap();
            sleep_ms(60).await;
            m.send(event(WindowChange::Move, 1)).await.unwrap();
            sleep_ms(60).await;
            // 120 ms after the focus, but only 60 after the move: still shown.
            m.send(event(WindowChange::Focus, 2)).await.unwrap();
            sleep_ms(250).await;
        });
        assert_eq!(
            seen,
            vec![
                Seen::Create(1),
                Seen::Update(1),
                Seen::Create(2),
                Seen::Destroy(1),
                Seen::Destroy(2),
            ]
        );
    }

    #[test]
    fn an_event_after_the_removal_draws_the_overlay_again() {
        let seen = run(Duration::from_millis(30), |m| async move {
            m.send(event(WindowChange::Focus, 1)).await.unwrap();
            sleep_ms(100).await;
            m.send(event(WindowChange::Focus, 1)).await.unwrap();
            sleep_ms(10).await;
        });
        assert_eq!(
            seen,
            vec![Seen::Create(1), Seen::Destroy(1), Seen::Create(1)]
        );
    }

    /// The bug the probe found: focus events that arrived just as an instance
    /// was dismounting itself were lost. Fire events around the dismount
    /// deadline, over and over; every one must reach GTK, and a Destroy must
    /// only ever follow the window's own Create.
    #[test]
    fn no_event_is_lost_around_the_removal_deadline() {
        const EVENTS: usize = 150;
        let seen = run(Duration::from_millis(3), |m| async move {
            for i in 0..EVENTS {
                m.do_send(event(WindowChange::Focus, 7));
                sleep_ms([1, 2, 3, 4][i % 4]).await;
            }
            sleep_ms(30).await;
        });

        let creates = seen.iter().filter(|s| **s == Seen::Create(7)).count();
        assert_eq!(creates, EVENTS, "lost focus events: {:?}", seen);
        assert_eq!(seen.last(), Some(&Seen::Destroy(7)));
        for pair in seen.windows(2) {
            assert_ne!(pair, [Seen::Destroy(7), Seen::Destroy(7)], "{:?}", seen);
        }
    }

    #[test]
    fn clear_removes_overlays_and_cancels_their_removal() {
        let seen = run(Duration::from_millis(50), |m| async move {
            m.send(event(WindowChange::Focus, 1)).await.unwrap();
            m.send(ClearMsg {}).await.unwrap();
            sleep_ms(120).await;
        });
        assert_eq!(seen, vec![Seen::Create(1), Seen::Clear]);
    }

    #[test]
    fn a_title_change_restyles_a_shown_overlay_without_extending_it() {
        let seen = run(Duration::from_millis(100), |m| async move {
            m.send(event(WindowChange::Focus, 1)).await.unwrap();
            sleep_ms(60).await;
            m.send(event(WindowChange::Title, 1)).await.unwrap();
            // 120 ms after the focus: removed on time despite the title change.
            sleep_ms(60).await;
            m.send(event(WindowChange::Title, 1)).await.unwrap();
            sleep_ms(20).await;
        });
        assert_eq!(
            seen,
            vec![Seen::Create(1), Seen::Retitle(1), Seen::Destroy(1)]
        );
    }

    #[test]
    fn a_title_change_without_an_overlay_draws_nothing() {
        let seen = run(Duration::from_millis(50), |m| async move {
            m.send(event(WindowChange::Title, 1)).await.unwrap();
            sleep_ms(80).await;
        });
        assert!(seen.is_empty(), "{:?}", seen);
    }

    #[test]
    fn events_before_gtk_is_attached_are_dropped() {
        // The manager used to unwrap the missing sender and panic.
        actix::System::new().block_on(async {
            let manager = GlimmerManager::new(Duration::from_millis(10)).start();
            manager.send(event(WindowChange::Focus, 1)).await.unwrap();
            sleep_ms(30).await;
            assert!(manager.connected(), "the manager stopped");
        });
    }
}
