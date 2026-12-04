//! Converting i3 window events into overlay messages for the GTK thread.

use crate::actors::glimmer_manager::WindowDataMsg;
use crate::gtk_utils::{Messages, WindowShim};
use tokio_i3ipc::event::WindowChange;
use tokio_i3ipc::reply::Rect;

#[derive(Debug)]
pub struct Geometry {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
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

impl From<WindowDataMsg> for WindowShim {
    fn from(window_data: WindowDataMsg) -> WindowShim {
        let rect = window_data.container.rect;
        WindowShim {
            id: window_data.container.id,
            label: window_data.container.name,
            geometry: rect.into(),
        }
    }
}

impl From<WindowDataMsg> for usize {
    fn from(window_data: WindowDataMsg) -> usize {
        window_data.container.id
    }
}

/// The GTK message for a window event, if the event changes its overlay.
pub fn message_for(msg: WindowDataMsg) -> Option<Messages> {
    match msg.change {
        WindowChange::Focus => Some(Messages::Create(msg.into())),
        WindowChange::Close => Some(Messages::Destroy(msg.into())),
        WindowChange::Move | WindowChange::FullscreenMode => Some(Messages::Update(msg.into())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i3_event_codec::fixtures;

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

    #[test]
    fn focus_creates_an_overlay_with_the_title_and_rect() {
        match message_for(event(WindowChange::Focus)) {
            Some(Messages::Create(w)) => {
                assert_eq!(w.id, 42);
                assert_eq!(w.label.as_deref(), Some("terminal"));
                assert_eq!((w.geometry.x, w.geometry.width), (1920, 960));
            }
            other => panic!("expected Create, got {:?}", other),
        }
    }

    #[test]
    fn close_destroys_and_moves_update() {
        assert!(matches!(
            message_for(event(WindowChange::Close)),
            Some(Messages::Destroy(42))
        ));
        assert!(matches!(
            message_for(event(WindowChange::Move)),
            Some(Messages::Update(_))
        ));
        assert!(matches!(
            message_for(event(WindowChange::FullscreenMode)),
            Some(Messages::Update(_))
        ));
    }

    #[test]
    fn other_changes_leave_the_overlay_alone() {
        for change in [
            WindowChange::New,
            WindowChange::Title,
            WindowChange::Mark,
            WindowChange::Urgent,
            WindowChange::Floating,
        ] {
            assert!(
                message_for(event(change)).is_none(),
                "{:?} should not touch the overlay",
                change
            );
        }
    }
}
