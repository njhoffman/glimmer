//! `glimmer preview THEME`: draw one overlay over the focused window with a
//! theme, then exit. For trying out themes (see scripts/glimmer-themes); it
//! runs beside a glimmer that is already running and changes nothing there.

use crate::gtk_utils::{self, Messages};
use crate::overlay;
use crate::rules::Rules;
use std::path::Path;
use std::time::Duration;
use tokio_i3ipc::{reply::Node, I3};

/// The focused node in an i3 tree.
fn focused(node: Node) -> Option<Node> {
    if node.focused {
        return Some(node);
    }
    node.nodes
        .into_iter()
        .chain(node.floating_nodes)
        .find_map(focused)
}

/// The window i3 has focused, or an error saying why there is none.
fn focused_window() -> Result<Node, String> {
    let tree = actix::System::new()
        .block_on(async {
            let mut i3 = I3::connect().await?;
            i3.get_tree().await
        })
        .map_err(|e| format!("could not get the window tree from i3: {e}"))?;
    match focused(tree) {
        Some(node) if node.window.is_some() => Ok(node),
        Some(_) => Err("i3 has no window focused (an empty workspace?)".into()),
        None => Err("i3 reports nothing focused".into()),
    }
}

/// Draws THEME's overlay over the focused window for DURATION.
pub fn run(theme: &Path, rules: &Rules, duration: Duration) -> Result<(), String> {
    let window = focused_window()?;
    gtk::init().map_err(|e| format!("could not start GTK: {e}"))?;
    if !gtk_utils::is_composited() {
        return Err("no compositor is running; previews need one (such as picom)".into());
    }
    gtk_utils::setup(theme)?;

    let shim = overlay::shim(window, rules);
    log::info!(
        "previewing {} on window {} with classes {:?}",
        theme.display(),
        shim.id,
        shim.classes
    );
    let sender = gtk_utils::handle_messages(|| {}, Duration::ZERO);
    sender
        .unbounded_send(Messages::Create(shim))
        .map_err(|_| "the GTK side stopped".to_string())?;
    glib::timeout_add_local_once(duration, gtk::main_quit);
    gtk::main();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i3_event_codec::fixtures;

    fn node(id: usize, focused: bool) -> Node {
        let mut n = fixtures::container(id);
        n.focused = focused;
        n
    }

    #[test]
    fn finds_the_focused_window_tiled_or_floating() {
        let mut root = node(1, false);
        let mut ws = node(2, false);
        ws.nodes.push(node(3, false));
        ws.floating_nodes.push(node(4, true));
        root.nodes.push(ws);
        assert_eq!(focused(root).map(|n| n.id), Some(4));
    }

    #[test]
    fn nothing_focused_is_none() {
        let mut root = node(1, false);
        root.nodes.push(node(2, false));
        assert!(focused(root).is_none());
    }
}
