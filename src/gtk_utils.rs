use cairo::{RectangleInt, Region};
use futures_channel::mpsc::{self, UnboundedSender};
use futures_util::StreamExt;
use gtk::prelude::*;
use gtk::{Window, WindowType};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::overlay::Geometry;

const MAIN_WINDOW_TITLE: &str = "__GLIMMER_WINDOW__";

pub fn setup(styles_path: std::path::PathBuf) {
    let css_provider = gtk::CssProvider::new();
    let data = std::fs::read(styles_path).expect("Could not read css file!");
    css_provider
        .load_from_data(&data)
        .expect("Could not load css into GTK");

    let screen = gdk::Screen::default().unwrap();

    let _visual = screen
        .rgba_visual()
        .expect("No RGBA supported -- this utility makes no sense without it");

    gtk::StyleContext::add_provider_for_screen(&screen, &css_provider, 1);

    if !screen.is_composited() {
        log::warn!(
            "no compositor is running, so overlays would be opaque; \
             they will appear once one starts (such as picom)"
        );
    }

    log_monitors(&screen.display());
}

/// Logs the monitors GTK sees, which tells a placement problem on a
/// multi-monitor setup apart from a wrong rect from i3.
fn log_monitors(display: &gdk::Display) {
    let monitors: Vec<String> = (0..display.n_monitors())
        .filter_map(|i| display.monitor(i))
        .map(|m| {
            let g = m.geometry();
            format!(
                "{} {}x{}+{}+{}",
                m.model().map(|s| s.to_string()).unwrap_or_default(),
                g.width(),
                g.height(),
                g.x(),
                g.y()
            )
        })
        .collect();
    log::info!(
        "GTK sees {} monitor(s): {}",
        monitors.len(),
        monitors.join(", ")
    );
}

/// Moves and sizes an overlay over GEOMETRY, a rect in i3's device pixels.
pub fn update_window_position(window: &Window, geometry: &Geometry) {
    let geometry = &geometry.to_logical(window.scale_factor());
    let children = window.children();
    let fixed = children
        .first()
        .unwrap()
        .downcast_ref::<gtk::Fixed>()
        .unwrap();

    let fixed_children = fixed.children();
    let b = fixed_children
        .first()
        .unwrap()
        .downcast_ref::<gtk::Box>()
        .unwrap();

    b.set_size_request(geometry.width, geometry.height);

    window.resize(geometry.width, geometry.height);

    // Ensure window is realized before positioning for proper multi-monitor support
    if !window.is_realized() {
        window.realize();
    }

    // Use the GDK window for proper X11 absolute positioning across monitors
    if let Some(gdk_window) = window.window() {
        // Move using GDK directly to ensure X11 root window coordinates are respected
        gdk_window.move_(geometry.x, geometry.y);
    } else {
        // Fallback to GTK move if GDK window not available
        window.move_(geometry.x, geometry.y);
    }
}

pub fn build_window(label_string: &str, geometry: Geometry) -> Window {
    let window = Window::new(WindowType::Popup);
    window.set_title(MAIN_WINDOW_TITLE);
    window.set_default_size(1, 1);
    window.set_can_focus(false);
    window.set_resizable(false);
    window.set_app_paintable(true);
    window.set_keep_above(true);

    window.connect_draw(|w, _c| {
        let region = Region::create_rectangle(&RectangleInt::new(0, 0, 0, 0));

        w.window()
            .unwrap()
            .input_shape_combine_region(&region, 0, 0);

        glib::Propagation::Proceed
    });

    let container = gtk::Fixed::builder().name("container").build();
    let b = gtk::Box::builder().name("box").build();

    let label = gtk::Label::builder()
        .name("label")
        .label(label_string)
        .build();

    container.add(&b);
    container.add(&label);
    window.add(&container);

    let screen = gdk::Screen::default().unwrap();
    let visual = screen
        .rgba_visual()
        .expect("No RGBA supported -- this utility makes no sense without it");

    window.set_visual(Some(&visual));

    // Position before showing (will realize the window)
    update_window_position(&window, &geometry);

    window.show_all();

    // Position again after showing to ensure proper multi-monitor placement
    update_window_position(&window, &geometry);

    container.style_context().add_class("animate");

    window
}

#[derive(Debug)]
pub struct WindowShim {
    pub id: usize,
    pub label: Option<String>,
    pub geometry: Geometry,
}

/// Carries overlay messages from the actix thread to the GTK main loop.
pub type Sender = UnboundedSender<Messages>;

#[derive(Debug)]
pub enum Messages {
    Create(WindowShim),
    Update(WindowShim),
    Destroy(usize),
    /// Remove every overlay: focus moved to a workspace with no windows.
    Clear,
}

// TODO: remove me in favor of adding classes representing state
pub fn destroy_other_windows(windows: &mut HashMap<usize, Window>, selected_id: &usize) {
    let keys: Vec<usize> = windows.keys().cloned().collect();

    keys.iter()
        .filter(|&key| selected_id != key)
        .for_each(|key| windows.remove(key).unwrap().close());
}

/// The overlays on screen, and the one waiting for a compositor.
///
/// Without a compositor an RGBA window is drawn opaque black, so while none
/// runs the focused window's overlay is kept here instead of drawn, and drawn
/// once a compositor starts. If the compositor stops, the overlays are removed.
#[derive(Default)]
struct Overlays {
    windows: HashMap<usize, Window>,
    waiting: Option<WindowShim>,
}

impl Overlays {
    fn create(&mut self, w: WindowShim, composited: bool) {
        destroy_other_windows(&mut self.windows, &w.id);
        if !composited {
            log::debug!("gtk: no compositor; holding overlay {}", w.id);
            if let Some(old) = self.windows.remove(&w.id) {
                old.close();
            }
            self.waiting = Some(w);
            return;
        }
        self.waiting = None;
        let label = w.label.unwrap_or_default();
        if let Some(old) = self.windows.insert(w.id, build_window(&label, w.geometry)) {
            old.close();
        }
    }

    fn update(&mut self, w: WindowShim) {
        if let Some(window) = self.windows.get(&w.id) {
            update_window_position(window, &w.geometry);
        } else if let Some(waiting) = self.waiting.as_mut().filter(|o| o.id == w.id) {
            waiting.geometry = w.geometry;
        }
    }

    fn destroy(&mut self, id: usize) {
        if let Some(window) = self.windows.remove(&id) {
            window.close();
        }
        if self.waiting.as_ref().map(|o| o.id) == Some(id) {
            self.waiting = None;
        }
    }

    fn clear(&mut self) {
        for (_, window) in self.windows.drain() {
            window.close();
        }
        self.waiting = None;
    }

    fn compositor_changed(&mut self, composited: bool) {
        if composited {
            log::info!("a compositor started; drawing overlays");
            if let Some(w) = self.waiting.take() {
                self.create(w, true);
            }
        } else {
            log::warn!("the compositor stopped; overlays are hidden until one runs again");
            for (_, window) in self.windows.drain() {
                window.close();
            }
        }
    }
}

/// Starts handling overlay messages on the GTK main loop; returns the
/// sender for the actix thread.
pub fn handle_messages() -> Sender {
    let (sender, mut receiver) = mpsc::unbounded::<Messages>();
    let screen = gdk::Screen::default().expect("GTK has no default screen");
    let overlays = Rc::new(RefCell::new(Overlays::default()));

    let on_change = overlays.clone();
    screen.connect_composited_changed(move |screen| {
        on_change
            .borrow_mut()
            .compositor_changed(screen.is_composited());
    });

    glib::spawn_future_local(async move {
        while let Some(msg) = receiver.next().await {
            let mut overlays = overlays.borrow_mut();
            match msg {
                Messages::Create(w) => {
                    log::debug!("gtk: create overlay {} at {:?}", w.id, w.geometry);
                    overlays.create(w, screen.is_composited());
                }
                Messages::Update(w) => {
                    log::debug!("gtk: update overlay {} to {:?}", w.id, w.geometry);
                    overlays.update(w);
                }
                Messages::Destroy(id) => {
                    log::debug!(
                        "gtk: destroy overlay {} (shown: {})",
                        id,
                        overlays.windows.contains_key(&id)
                    );
                    overlays.destroy(id);
                }
                Messages::Clear => {
                    log::debug!("gtk: clear {} overlay(s)", overlays.windows.len());
                    overlays.clear();
                }
            }
        }
    });

    sender
}
