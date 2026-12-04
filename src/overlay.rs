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
