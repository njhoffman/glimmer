//! Converting i3 window events into overlay messages for the GTK thread.

use crate::actors::glimmer_manager::WindowDataMsg;
use crate::gtk_utils::{Messages, WindowShim};
use crate::rules::{self, Rules};
use tokio_i3ipc::event::WindowChange;
use tokio_i3ipc::reply::{Node, Rect};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Geometry {
    /// The rect in GTK's logical pixels. i3 reports device pixels, while GTK
    /// positions and sizes windows in logical pixels, which are SCALE device
    /// pixels each (GDK_SCALE on X11). Rounds outward, so the overlay covers
    /// the whole window when a rect isn't a multiple of the scale.
    pub fn to_logical(self, scale: i32) -> Geometry {
        let scale = scale.max(1);
        let x = self.x.div_euclid(scale);
        let y = self.y.div_euclid(scale);
        let right = (self.x + self.width + scale - 1).div_euclid(scale);
        let bottom = (self.y + self.height + scale - 1).div_euclid(scale);
        Geometry {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }
}

impl From<Rect> for Geometry {
    fn from(rect: Rect) -> Geometry {
        Geometry {
            x: rect.x as i32,
            y: rect.y as i32,
            width: rect.width as i32,
            height: rect.height as i32,
        }
    }
}

/// The overlay data for a window: its id, title, rect and CSS classes.
pub fn shim(container: Node, rules: &Rules) -> WindowShim {
    let classes = rules.classes_for(&rules::Window::from(&container));
    WindowShim {
        id: container.id,
        label: container.name,
        geometry: container.rect.into(),
        classes,
    }
}

/// What glimmer needs from i3 before it can handle a window event.
#[derive(Debug, PartialEq)]
pub enum Needs {
    /// The event can't change an overlay (title, mark, urgent, ...): skip it.
    Nothing,
    /// The event's own container is enough (close needs the id, a title
    /// change the new title).
    Event,
    /// The window's current rect, from the tree: the event's copy of the
    /// container can be out of date.
    Tree,
}

pub fn needs(change: &WindowChange) -> Needs {
    match change {
        WindowChange::Focus
        | WindowChange::Move
        | WindowChange::FullscreenMode
        | WindowChange::Floating => Needs::Tree,
        WindowChange::Close | WindowChange::Title => Needs::Event,
        _ => Needs::Nothing,
    }
}

/// Whether a container (a workspace, say) holds any window, tiled or floating.
/// Focusing a workspace without one sends no window focus event, so its
/// overlay must be cleared from the workspace event instead.
pub fn has_windows(node: &Node) -> bool {
    node.window.is_some()
        || node
            .nodes
            .iter()
            .chain(node.floating_nodes.iter())
            .any(has_windows)
}

/// The GTK message for a window event, if the event changes its overlay.
pub fn message_for(msg: WindowDataMsg, rules: &Rules) -> Option<Messages> {
    let container = msg.container;
    if msg.change != WindowChange::Close && rules.skips(&rules::Window::from(&container)) {
        return match msg.change {
            // Focus moved to a window that gets no overlay: the others go,
            // as on an empty workspace.
            WindowChange::Focus => Some(Messages::Clear),
            // It became one (went fullscreen, say): take its overlay down.
            WindowChange::Move
            | WindowChange::FullscreenMode
            | WindowChange::Floating
            | WindowChange::Title => Some(Messages::Destroy(container.id)),
            _ => None,
        };
    }
    match msg.change {
        WindowChange::Focus => Some(Messages::Create(shim(container, rules))),
        // The focused window entering or leaving fullscreen is drawn afresh:
        // a skip rule may have taken its overlay down when it went
        // fullscreen, and leaving brings it back.
        WindowChange::FullscreenMode if container.focused => {
            Some(Messages::Create(shim(container, rules)))
        }
        WindowChange::Close => Some(Messages::Destroy(container.id)),
        // Floating toggled: the window has a new rect.
        WindowChange::Move | WindowChange::FullscreenMode | WindowChange::Floating => {
            Some(Messages::Update(shim(container, rules)))
        }
        WindowChange::Title => Some(Messages::Retitle(shim(container, rules))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i3_event_codec::fixtures;

    fn message_for_default(msg: WindowDataMsg) -> Option<Messages> {
        message_for(msg, &Rules::default())
    }

    fn event(change: WindowChange) -> WindowDataMsg {
        WindowDataMsg {
            change,
            container: fixtures::container(42),
        }
    }

    #[test]
    fn geometry_copies_the_rect() {
        let rect = fixtures::container(1).rect; // 960x1080 at 1920,0
        let g = Geometry::from(rect);
        assert_eq!((g.x, g.y, g.width, g.height), (1920, 0, 960, 1080));
    }

    fn rect(x: i32, y: i32, width: i32, height: i32) -> Geometry {
        Geometry {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn scale_one_keeps_device_pixels() {
        assert_eq!(
            rect(1280, 0, 1024, 768).to_logical(1),
            rect(1280, 0, 1024, 768)
        );
        assert_eq!(rect(5, 7, 9, 11).to_logical(0), rect(5, 7, 9, 11));
    }

    #[test]
    fn scale_two_halves_the_rect() {
        assert_eq!(
            rect(1280, 0, 1024, 768).to_logical(2),
            rect(640, 0, 512, 384)
        );
    }

    #[test]
    fn odd_rects_round_outward() {
        // Device pixels 3..10 lie in logical pixels 1..5.
        assert_eq!(rect(3, 3, 7, 7).to_logical(2), rect(1, 1, 4, 4));
    }

    #[test]
    fn negative_positions_round_down() {
        assert_eq!(rect(-3, 0, 4, 2).to_logical(2), rect(-2, 0, 3, 1));
    }

    #[test]
    fn focus_creates_an_overlay_with_the_title_and_rect() {
        match message_for_default(event(WindowChange::Focus)) {
            Some(Messages::Create(w)) => {
                assert_eq!(w.id, 42);
                assert_eq!(w.label.as_deref(), Some("terminal"));
                assert_eq!(w.classes, ["class-Alacritty", "instance-Alacritty"]);
                assert_eq!((w.geometry.x, w.geometry.width), (1920, 960));
            }
            other => panic!("expected Create, got {:?}", other),
        }
    }

    #[test]
    fn close_destroys_and_moves_update() {
        assert!(matches!(
            message_for_default(event(WindowChange::Close)),
            Some(Messages::Destroy(42))
        ));
        assert!(matches!(
            message_for_default(event(WindowChange::Move)),
            Some(Messages::Update(_))
        ));
        // The focused window going (or leaving) fullscreen is drawn afresh;
        // another window's overlay just moves.
        assert!(matches!(
            message_for_default(event(WindowChange::FullscreenMode)),
            Some(Messages::Create(_))
        ));
        let mut unfocused = event(WindowChange::FullscreenMode);
        unfocused.container.focused = false;
        assert!(matches!(
            message_for_default(unfocused),
            Some(Messages::Update(_))
        ));
        assert!(matches!(
            message_for_default(event(WindowChange::Floating)),
            Some(Messages::Update(_))
        ));
    }

    #[test]
    fn only_events_that_draw_an_overlay_fetch_the_tree() {
        assert_eq!(needs(&WindowChange::Focus), Needs::Tree);
        assert_eq!(needs(&WindowChange::Move), Needs::Tree);
        assert_eq!(needs(&WindowChange::FullscreenMode), Needs::Tree);
        assert_eq!(needs(&WindowChange::Floating), Needs::Tree);
        assert_eq!(needs(&WindowChange::Close), Needs::Event);
        assert_eq!(needs(&WindowChange::Title), Needs::Event);
        assert_eq!(needs(&WindowChange::Mark), Needs::Nothing);
    }

    /// `needs` and `message_for` must agree: every event that is skipped
    /// produces no message, and every other one does.
    #[test]
    fn needs_matches_message_for() {
        for change in [
            WindowChange::New,
            WindowChange::Close,
            WindowChange::Focus,
            WindowChange::Title,
            WindowChange::FullscreenMode,
            WindowChange::Move,
            WindowChange::Floating,
            WindowChange::Urgent,
            WindowChange::Mark,
        ] {
            let skipped = needs(&change) == Needs::Nothing;
            assert_eq!(
                skipped,
                message_for_default(event(change)).is_none(),
                "{:?}",
                change
            );
        }
    }

    fn workspace() -> Node {
        let mut ws = fixtures::container(10);
        ws.window = None;
        ws
    }

    #[test]
    fn an_empty_workspace_has_no_windows() {
        let mut ws = workspace();
        assert!(!has_windows(&ws));
        let mut split = fixtures::container(11);
        split.window = None;
        ws.nodes.push(split);
        assert!(!has_windows(&ws), "a split container is not a window");
    }

    #[test]
    fn finds_tiled_and_floating_windows() {
        let mut tiled = workspace();
        let mut split = fixtures::container(11);
        split.window = None;
        split.nodes.push(fixtures::container(12)); // has an X window
        tiled.nodes.push(split);
        assert!(has_windows(&tiled));

        let mut floating = workspace();
        floating.floating_nodes.push(fixtures::container(13));
        assert!(has_windows(&floating));
    }

    #[test]
    fn a_title_change_restyles_with_the_rules() {
        let rules = Rules::parse("[[rule]]\ntitle = \"^term\"\nadd = \"shell\"", "test").unwrap();
        match message_for(event(WindowChange::Title), &rules) {
            Some(Messages::Retitle(w)) => {
                assert_eq!(w.label.as_deref(), Some("terminal"));
                assert_eq!(
                    w.classes,
                    ["class-Alacritty", "instance-Alacritty", "shell"]
                );
            }
            other => panic!("expected Retitle, got {:?}", other),
        }
    }

    #[test]
    fn other_changes_leave_the_overlay_alone() {
        for change in [WindowChange::New, WindowChange::Mark, WindowChange::Urgent] {
            assert!(
                message_for_default(event(change)).is_none(),
                "{:?} should not touch the overlay",
                change
            );
        }
    }

    #[test]
    fn skipped_windows_get_no_overlay() {
        let rules = Rules::parse("[[rule]]\nclass = \"^Alacritty$\"\nskip = true", "t").unwrap();
        let skip = |change| message_for(event(change), &rules);
        // Focusing it lets the other overlays go; nothing is drawn.
        assert!(matches!(skip(WindowChange::Focus), Some(Messages::Clear)));
        // A change that would redraw it takes its overlay down instead.
        for change in [
            WindowChange::Move,
            WindowChange::FullscreenMode,
            WindowChange::Floating,
            WindowChange::Title,
            WindowChange::Close,
        ] {
            assert!(
                matches!(skip(change), Some(Messages::Destroy(42))),
                "{:?}",
                change
            );
        }
        assert!(skip(WindowChange::Mark).is_none());
    }
}
