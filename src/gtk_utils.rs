use cairo::{RectangleInt, Region};
use futures_channel::mpsc::{self, UnboundedSender};
use futures_util::StreamExt;
use gtk::prelude::*;
use gtk::{Window, WindowType};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use crate::overlay::Geometry;

const MAIN_WINDOW_TITLE: &str = "__GLIMMER_WINDOW__";

/// Loads the theme at STYLES for every window on the screen. The file is read
/// fresh each time; errors name the file (and, for CSS, the line).
/// The priority of glimmer's theme among the screen's style providers:
/// `USER` (800), the priority of `~/.config/gtk-3.0/gtk.css`, where the more
/// specific `#box`/`#label` selectors win. Upstream used 1 (`FALLBACK`), so a
/// user gtk.css styling `label` or `box` overrode the theme. Properties the
/// theme doesn't set still come from the GTK theme and gtk.css.
const THEME_PRIORITY: u32 = gtk::STYLE_PROVIDER_PRIORITY_USER;

/// A loaded theme: its file and the CSS provider applied to the screen.
pub struct Theme {
    pub path: PathBuf,
    provider: gtk::CssProvider,
}

impl Theme {
    /// Reads and parses the theme at PATH, fresh from disk. Errors name the
    /// file (and, for CSS, the line).
    fn parse(path: &Path) -> Result<gtk::CssProvider, String> {
        if !path.is_file() {
            return Err(format!("{}: no such file", path.display()));
        }
        let provider = gtk::CssProvider::new();
        provider
            .load_from_path(&path.to_string_lossy())
            .map_err(|e| format!("{}: invalid CSS: {}", path.display(), e))?;
        Ok(provider)
    }

    /// Loads the theme at PATH for every window on the screen.
    pub fn load(path: &Path) -> Result<Theme, String> {
        let provider = Theme::parse(path)?;
        let screen = gdk::Screen::default().ok_or("GTK has no default screen")?;
        gtk::StyleContext::add_provider_for_screen(&screen, &provider, THEME_PRIORITY);
        Ok(Theme {
            path: path.to_path_buf(),
            provider,
        })
    }

    /// Reads the theme again. The new CSS replaces the old only if it parses,
    /// so a half-finished edit keeps the overlays styled; the error says why.
    pub fn reload(&mut self) -> Result<(), String> {
        let provider = Theme::parse(&self.path)?;
        if let Some(screen) = gdk::Screen::default() {
            gtk::StyleContext::remove_provider_for_screen(&screen, &self.provider);
            gtk::StyleContext::add_provider_for_screen(&screen, &provider, THEME_PRIORITY);
        }
        self.provider = provider;
        Ok(())
    }
}

/// Checks the display and loads the theme at STYLES.
pub fn setup(styles: &Path) -> Result<Theme, String> {
    let screen = gdk::Screen::default().ok_or("GTK has no default screen")?;
    if screen.rgba_visual().is_none() {
        return Err("the display has no RGBA visual, which overlays need".into());
    }
    let theme = Theme::load(styles)?;

    if !screen.is_composited() {
        log::warn!(
            "no compositor is running, so overlays would be opaque; \
             they will appear once one starts (such as picom)"
        );
    }

    log_monitors(&screen.display());
    Ok(theme)
}

/// Whether a compositor is running, so overlays can be drawn.
pub fn is_composited() -> bool {
    gdk::Screen::default().is_some_and(|s| s.is_composited())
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

/// One overlay window and the widgets a theme styles.
struct Overlay {
    window: Window,
    /// `#container`: carries `.animate` and the window's classes.
    container: gtk::Fixed,
    /// `#box`, sized to the window.
    frame: gtk::Box,
    /// `#label`, the window's title.
    label: gtk::Label,
    /// The window as last drawn: kept to draw it again (a compositor that
    /// stopped and started) and to diff classes on a retitle.
    shim: WindowShim,
}

impl Overlay {
    fn new(shim: WindowShim) -> Overlay {
        let window = Window::new(WindowType::Popup);
        window.set_title(MAIN_WINDOW_TITLE);
        window.set_default_size(1, 1);
        window.set_can_focus(false);
        window.set_resizable(false);
        window.set_app_paintable(true);
        window.set_keep_above(true);

        // Let every click through to the window below.
        window.connect_draw(|w, _c| {
            let region = Region::create_rectangle(&RectangleInt::new(0, 0, 0, 0));
            if let Some(gdk_window) = w.window() {
                gdk_window.input_shape_combine_region(&region, 0, 0);
            }
            glib::Propagation::Proceed
        });

        let container = gtk::Fixed::builder().name("container").build();
        let frame = gtk::Box::builder().name("box").build();
        let label = gtk::Label::builder()
            .name("label")
            .label(shim.label.as_deref().unwrap_or_default())
            .build();
        container.add(&frame);
        container.add(&label);
        window.add(&container);

        let style = container.style_context();
        for class in &shim.classes {
            style.add_class(class);
        }

        let visual = gdk::Screen::default()
            .and_then(|screen| screen.rgba_visual())
            .expect("No RGBA supported -- this utility makes no sense without it");
        window.set_visual(Some(&visual));

        let geometry = shim.geometry;
        let overlay = Overlay {
            window,
            container,
            frame,
            label,
            shim,
        };

        // Position before showing (which realizes the window), and again
        // after, for placement across monitors.
        overlay.move_to(&geometry);
        overlay.window.show_all();
        overlay.move_to(&geometry);

        overlay.container.style_context().add_class("animate");
        overlay
    }

    /// Moves and sizes the overlay over GEOMETRY, a rect in i3's device pixels.
    fn move_to(&self, geometry: &Geometry) {
        let geometry = geometry.to_logical(self.window.scale_factor());
        self.frame.set_size_request(geometry.width, geometry.height);
        self.window.resize(geometry.width, geometry.height);

        if !self.window.is_realized() {
            self.window.realize();
        }
        // Move the GDK window, so X11 root coordinates hold across monitors.
        match self.window.window() {
            Some(gdk_window) => gdk_window.move_(geometry.x, geometry.y),
            None => self.window.move_(geometry.x, geometry.y),
        }
    }

    /// Shows a new title and swaps the window's classes, leaving `.animate`
    /// and classes in both sets alone, so transitions run only for changes.
    fn retitle(&mut self, label: Option<String>, classes: Vec<String>) {
        self.label.set_text(label.as_deref().unwrap_or_default());
        let style = self.container.style_context();
        for old in self.shim.classes.iter().filter(|c| !classes.contains(c)) {
            style.remove_class(old);
        }
        for new in classes.iter().filter(|c| !self.shim.classes.contains(c)) {
            style.add_class(new);
        }
        self.shim.label = label;
        self.shim.classes = classes;
    }

    fn close(&self) {
        self.window.close();
    }
}

#[derive(Debug)]
pub struct WindowShim {
    pub id: usize,
    pub label: Option<String>,
    pub geometry: Geometry,
    /// CSS classes for the overlay, from `rules::Rules::classes_for`.
    pub classes: Vec<String>,
}

/// Carries overlay messages from the actix thread to the GTK main loop.
pub type Sender = UnboundedSender<Messages>;

#[derive(Debug)]
pub enum Messages {
    Create(WindowShim),
    Update(WindowShim),
    /// The window's title changed: new label and classes, same place.
    Retitle(WindowShim),
    Destroy(usize),
    /// Remove every overlay: focus moved to a workspace with no windows.
    Clear,
    /// Read the theme and rules again (SIGUSR1).
    Reload,
}

/// The overlays on screen, and the one waiting for a compositor.
///
/// Without a compositor an RGBA window is drawn opaque black, so while none
/// runs the focused window's overlay is kept here instead of drawn, and drawn
/// once a compositor starts. If the compositor stops, the overlays are removed.
#[derive(Default)]
struct Overlays {
    windows: HashMap<usize, Overlay>,
    waiting: Option<WindowShim>,
    /// How long an overlay whose window lost focus stays, with `.leaving`,
    /// so a theme can animate it out. Zero closes it at once.
    linger: Duration,
    /// Overlays lingering after their window lost focus, by window id, each
    /// closed by a timer. The serial keeps an old timer from closing a newer
    /// lingering overlay of the same window.
    leaving: Rc<RefCell<HashMap<usize, (u64, Window)>>>,
    next_leaving: u64,
}

impl Overlays {
    fn new(linger: Duration) -> Overlays {
        Overlays {
            linger,
            ..Overlays::default()
        }
    }

    /// Takes OVERLAY off the focused set: with a linger, it gets `.leaving`
    /// and closes when the linger ends; without one, it closes now.
    fn leave(&mut self, id: usize, overlay: Overlay) {
        if self.linger.is_zero() {
            overlay.close();
            return;
        }
        overlay.container.style_context().add_class("leaving");
        let serial = self.next_leaving;
        self.next_leaving += 1;
        let previous = self
            .leaving
            .borrow_mut()
            .insert(id, (serial, overlay.window.clone()));
        if let Some((_, window)) = previous {
            window.close();
        }
        let leaving = Rc::downgrade(&self.leaving);
        glib::timeout_add_local_once(self.linger, move || {
            let Some(leaving) = leaving.upgrade() else {
                return;
            };
            let mut leaving = leaving.borrow_mut();
            if leaving.get(&id).is_some_and(|(s, _)| *s == serial) {
                if let Some((_, window)) = leaving.remove(&id) {
                    window.close();
                }
            }
        });
    }

    /// Closes ID's lingering overlay, if it has one: its window is focused
    /// again (and gets a fresh overlay) or closed.
    fn stop_leaving(&mut self, id: usize) {
        let lingering = self.leaving.borrow_mut().remove(&id);
        if let Some((_, window)) = lingering {
            window.close();
        }
    }

    /// Closes the lingering overlays now.
    fn close_leaving(&mut self) {
        let all: Vec<(u64, Window)> = self.leaving.borrow_mut().drain().map(|(_, v)| v).collect();
        for (_, window) in all {
            window.close();
        }
    }

    /// Lets go of every overlay but ID's: only the focused window is decorated.
    fn close_others(&mut self, id: usize) {
        let others: Vec<usize> = self.windows.keys().filter(|k| **k != id).copied().collect();
        for key in others {
            if let Some(overlay) = self.windows.remove(&key) {
                self.leave(key, overlay);
            }
        }
    }

    fn create(&mut self, w: WindowShim, composited: bool) {
        self.close_others(w.id);
        self.stop_leaving(w.id);
        if !composited {
            log::debug!("gtk: no compositor; holding overlay {}", w.id);
            if let Some(old) = self.windows.remove(&w.id) {
                old.close();
            }
            self.waiting = Some(w);
            return;
        }
        self.waiting = None;
        if let Some(old) = self.windows.insert(w.id, Overlay::new(w)) {
            old.close();
        }
    }

    fn update(&mut self, w: WindowShim) {
        if let Some(overlay) = self.windows.get_mut(&w.id) {
            overlay.move_to(&w.geometry);
            overlay.shim.geometry = w.geometry;
        } else if let Some(waiting) = self.waiting.as_mut().filter(|o| o.id == w.id) {
            waiting.geometry = w.geometry;
        }
    }

    fn retitle(&mut self, w: WindowShim) {
        if let Some(overlay) = self.windows.get_mut(&w.id) {
            overlay.retitle(w.label, w.classes);
        } else if let Some(waiting) = self.waiting.as_mut().filter(|o| o.id == w.id) {
            waiting.label = w.label;
            waiting.classes = w.classes;
        }
    }

    fn destroy(&mut self, id: usize) {
        if let Some(overlay) = self.windows.remove(&id) {
            overlay.close();
        }
        self.stop_leaving(id);
        if self.waiting.as_ref().map(|o| o.id) == Some(id) {
            self.waiting = None;
        }
    }

    /// Focus moved to an empty workspace: the overlays leave as on a focus
    /// change.
    fn clear(&mut self) {
        let all: Vec<usize> = self.windows.keys().copied().collect();
        for key in all {
            if let Some(overlay) = self.windows.remove(&key) {
                self.leave(key, overlay);
            }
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
            // Only the focused window has an overlay here (the rest linger,
            // if anything); hold it to draw again when a compositor starts.
            for (_, overlay) in self.windows.drain() {
                overlay.close();
                self.waiting = Some(overlay.shim);
            }
            self.close_leaving();
        }
    }
}

/// Starts handling overlay messages on the GTK main loop; returns the
/// sender for the actix thread. ON_RELOAD runs for `Messages::Reload`;
/// LINGER is how long an overlay that lost focus stays (see `Overlays`).
pub fn handle_messages(on_reload: impl Fn() + 'static, linger: Duration) -> Sender {
    let (sender, mut receiver) = mpsc::unbounded::<Messages>();
    let screen = gdk::Screen::default().expect("GTK has no default screen");
    let overlays = Rc::new(RefCell::new(Overlays::new(linger)));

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
                    log::debug!(
                        "gtk: create overlay {} at {:?} with classes {:?}",
                        w.id,
                        w.geometry,
                        w.classes
                    );
                    overlays.create(w, screen.is_composited());
                }
                Messages::Update(w) => {
                    log::debug!("gtk: update overlay {} to {:?}", w.id, w.geometry);
                    overlays.update(w);
                }
                Messages::Retitle(w) => {
                    log::debug!("gtk: retitle overlay {} with classes {:?}", w.id, w.classes);
                    overlays.retitle(w);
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
                Messages::Reload => on_reload(),
            }
        }
    });

    sender
}
