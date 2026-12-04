use crate::gtk_utils::{Messages, Sender};
use crate::overlay::{self, Geometry};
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

/// Which windows have an overlay up: the i3 actor re-reads their containers
/// (`PolledMsg`) while there are any.
#[derive(Debug, Message)]
#[rtype(result = "Vec<usize>")]
pub struct ShownMsg {}

/// A window's container re-read from i3's tree while its overlay is up. i3
/// sends no event when a window is resized or its layout changes, so this is
/// how the overlay follows it. Moves the overlay if the rect changed; doesn't
/// keep it up longer.
#[derive(Debug, Message)]
#[rtype(result = "()")]
pub struct PolledMsg {
    pub container: Node,
}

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
    /// Where each shown overlay was last drawn, to tell when a polled rect
    /// changed.
    drawn: HashMap<usize, Geometry>,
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
            drawn: HashMap::new(),
        }
    }

    /// Takes every overlay down and cancels their removals.
    fn clear(&mut self, ctx: &mut Context<Self>) {
        for (_, (_, pending)) in self.dismounts.drain() {
            ctx.cancel_future(pending);
        }
        self.drawn.clear();
        self.send(Messages::Clear);
    }

    fn current_rules(&self) -> Arc<crate::rules::Rules> {
        self.rules.read().map(|r| r.clone()).unwrap_or_default()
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
        let rules = self.current_rules();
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
        if let Messages::Clear = message {
            // Focus went to a skipped window: like an empty workspace.
            self.clear(ctx);
            return;
        }
        let closed = matches!(message, Messages::Destroy(_));
        match &message {
            Messages::Create(w) | Messages::Update(w) => {
                self.drawn.insert(id, w.geometry);
            }
            _ => {
                self.drawn.remove(&id);
            }
        }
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
                    act.drawn.remove(&id);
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
        self.clear(ctx);
    }
}

impl Handler<ShownMsg> for GlimmerManager {
    type Result = MessageResult<ShownMsg>;

    fn handle(&mut self, _msg: ShownMsg, _ctx: &mut Context<Self>) -> Self::Result {
        MessageResult(self.dismounts.keys().copied().collect())
    }
}

impl Handler<PolledMsg> for GlimmerManager {
    type Result = ();

    fn handle(&mut self, msg: PolledMsg, _ctx: &mut Context<Self>) {
        let id = msg.container.id;
        if !self.dismounts.contains_key(&id) {
            return;
        }
        let shim = overlay::shim(msg.container, &self.current_rules());
        if self.drawn.get(&id) == Some(&shim.geometry) {
            return;
        }
        log::debug!("window {} moved without an event; following it", id);
        self.drawn.insert(id, shim.geometry);
        self.send(Messages::Update(shim));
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

    fn polled(id: usize, width: usize) -> PolledMsg {
        let mut container = fixtures::container(id);
        container.rect.width = width as _;
        PolledMsg { container }
    }

    #[test]
    fn a_polled_rect_that_changed_moves_the_overlay() {
        let seen = run(Duration::from_millis(80), |m| async move {
            m.send(event(WindowChange::Focus, 1)).await.unwrap();
            let width = fixtures::container(1).rect.width as usize;
            // Same rect: nothing to do.
            m.send(polled(1, width)).await.unwrap();
            // Resized without an event: follow it, once.
            m.send(polled(1, width + 10)).await.unwrap();
            m.send(polled(1, width + 10)).await.unwrap();
            sleep_ms(120).await;
        });
        assert_eq!(seen, [Seen::Create(1), Seen::Update(1), Seen::Destroy(1)]);
    }

    #[test]
    fn polling_does_not_keep_an_overlay_up() {
        let seen = run(Duration::from_millis(80), |m| async move {
            m.send(event(WindowChange::Focus, 1)).await.unwrap();
            let width = fixtures::container(1).rect.width as usize;
            for step in 1..=6 {
                sleep_ms(20).await;
                m.send(polled(1, width + step)).await.unwrap();
            }
            sleep_ms(60).await;
        });
        // Removed at ~80 ms although polls kept arriving until ~120 ms; the
        // ones after the removal draw nothing.
        assert_eq!(seen.first(), Some(&Seen::Create(1)));
        assert_eq!(seen.last(), Some(&Seen::Destroy(1)));
        assert_eq!(seen.iter().filter(|s| **s == Seen::Destroy(1)).count(), 1);
    }

    #[test]
    fn only_windows_with_an_overlay_are_polled() {
        let (seen, shown) = {
            let shown = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let out = shown.clone();
            let seen = run(Duration::from_millis(50), |m| async move {
                m.send(event(WindowChange::Focus, 1)).await.unwrap();
                let ids = m.send(ShownMsg {}).await.unwrap();
                out.borrow_mut().push(ids);
                m.send(polled(2, 5)).await.unwrap();
                sleep_ms(80).await;
                let ids = m.send(ShownMsg {}).await.unwrap();
                out.borrow_mut().push(ids);
            });
            let shown = shown.borrow().clone();
            (seen, shown)
        };
        assert_eq!(shown, [vec![1], vec![]]);
        assert_eq!(seen, [Seen::Create(1), Seen::Destroy(1)]);
    }
}
