use cairo::{RectangleInt, Region};
use glib::Sender;
use gtk::prelude::*;
use gtk::{Window, WindowType};
use std::collections::HashMap;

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
                g.width,
                g.height,
                g.x,
                g.y
            )
        })
        .collect();
    log::info!(
        "GTK sees {} monitor(s): {}",
        monitors.len(),
        monitors.join(", ")
    );
}

pub fn update_window_position(window: &Window, geometry: &Geometry) {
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
        let rect: RectangleInt = RectangleInt {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
        let region: Region = Region::create_rectangle(&rect);

        w.window()
            .unwrap()
            .input_shape_combine_region(&region, 0, 0);

        gtk::Inhibit(false)
    });

    let container = gtk::FixedBuilder::new().name("container").build();
    let b = gtk::BoxBuilder::new().name("box").build();

    let label = gtk::LabelBuilder::new()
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

#[derive(Debug)]
pub enum Messages {
    Create(WindowShim),
    Update(WindowShim),
    Destroy(usize),
}

// TODO: remove me in favor of adding classes representing state
pub fn destroy_other_windows(windows: &mut HashMap<usize, Window>, selected_id: &usize) {
    let keys: Vec<usize> = windows.keys().cloned().collect();

    keys.iter()
        .filter(|&key| selected_id != key)
        .for_each(|key| windows.remove(key).unwrap().close());
}

pub fn handle_messages() -> Sender<Messages> {
    let ctx = glib::MainContext::default();
    let _guard = ctx.acquire();

    let (sender, receiver) = glib::MainContext::channel::<Messages>(glib::PRIORITY_DEFAULT);
    let mut windows: HashMap<usize, Window> = HashMap::new();

    receiver.attach(None, move |msg| {
        match msg {
            Messages::Create(w) => {
                log::debug!("gtk: create overlay {} at {:?}", w.id, w.geometry);
                destroy_other_windows(&mut windows, &w.id);

                if let Some(old_window) = windows.insert(
                    w.id,
                    build_window(&w.label.unwrap_or_else(|| String::from("")), w.geometry),
                ) {
                    old_window.close();
                }
            }

            Messages::Update(w) => {
                log::debug!("gtk: update overlay {} to {:?}", w.id, w.geometry);
                if let Some(window) = windows.get(&w.id) {
                    update_window_position(window, &w.geometry);
                }
            }

            Messages::Destroy(id) => {
                log::debug!(
                    "gtk: destroy overlay {} (shown: {})",
                    id,
                    windows.contains_key(&id)
                );
                if let Some(window) = windows.remove(&id) {
                    window.close();
                }
            }
        }

        glib::Continue(true)
    });

    sender
}
