//! Reloading the theme and the rules while glimmer runs: when their files
//! change on disk, and on SIGUSR1 (`Messages::Reload`).
//!
//! The directories are watched rather than the files: editors such as vim
//! save by writing a new file and renaming it over the old one, which a
//! watch on the file itself would lose. A theme that is a symlink is watched
//! in its target's directory too, so editing the target or pointing the link
//! elsewhere both reload it. Bursts of events (a save is several) are
//! coalesced into one reload.

use crate::gtk_utils::Theme;
use crate::rules::{Rules, SharedRules};
use gtk::gio::{self, prelude::*};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// How long to wait after a file event for the rest of a save.
const SETTLE: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Theme,
    Rules,
}

pub struct Reloader {
    theme: Theme,
    /// The rules file: the one given, or the default (which may not exist).
    rules_path: Option<PathBuf>,
    /// Whether the rules file was given (`--rules`): then it must stay valid
    /// and readable; the default may come and go.
    rules_given: bool,
    rules: SharedRules,
    monitors: Vec<gio::FileMonitor>,
    pending: Option<glib::SourceId>,
    pending_what: Vec<What>,
}

/// PATH made absolute without resolving symlinks, as file monitors report
/// paths.
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The files to react to for each kind: the theme as given and, if it is a
/// symlink, its target; the rules file.
fn targets(theme: &Path, rules: Option<&Path>) -> Vec<(PathBuf, What)> {
    let mut targets = vec![(absolute(theme), What::Theme)];
    if let Ok(real) = std::fs::canonicalize(theme) {
        if real != targets[0].0 {
            targets.push((real, What::Theme));
        }
    }
    if let Some(rules) = rules {
        targets.push((absolute(rules), What::Rules));
    }
    targets
}

/// Which kinds a file event touching FILE (and OTHER, for renames) concerns.
fn hit(targets: &[(PathBuf, What)], file: Option<&Path>, other: Option<&Path>) -> Vec<What> {
    let mut hits = Vec::new();
    for (target, what) in targets {
        if (file == Some(target.as_path()) || other == Some(target.as_path()))
            && !hits.contains(what)
        {
            hits.push(*what);
        }
    }
    hits
}

impl Reloader {
    pub fn new(
        theme: Theme,
        rules_path: Option<PathBuf>,
        rules_given: bool,
        rules: SharedRules,
    ) -> Rc<RefCell<Reloader>> {
        let this = Rc::new(RefCell::new(Reloader {
            theme,
            rules_path,
            rules_given,
            rules,
            monitors: Vec::new(),
            pending: None,
            pending_what: Vec::new(),
        }));
        Reloader::watch(&this);
        this
    }

    /// Reads the theme and the rules again now.
    pub fn reload_all(this: &Rc<RefCell<Reloader>>) {
        this.borrow_mut().reload(&[What::Theme, What::Rules]);
        Reloader::watch(this);
    }

    fn reload(&mut self, what: &[What]) {
        if what.contains(&What::Theme) {
            match self.theme.reload() {
                Ok(()) => log::info!("reloaded the theme from {}", self.theme.path.display()),
                Err(e) => log::warn!("keeping the previous theme: {e}"),
            }
        }
        if what.contains(&What::Rules) {
            let path = self.rules_path.as_deref();
            let result = match path {
                Some(p) if !self.rules_given && !p.exists() => Ok(Rules::default()),
                Some(p) => Rules::load(Some(p)),
                None => Ok(Rules::default()),
            };
            match result {
                Ok(rules) => {
                    log::info!("reloaded {} rule(s)", rules.len());
                    if let Ok(mut current) = self.rules.write() {
                        *current = Arc::new(rules);
                    }
                }
                Err(e) => log::warn!("keeping the previous rules: {e}"),
            }
        }
    }

    /// (Re)creates the directory monitors for the current targets; a theme
    /// link pointed elsewhere moves the watch with it.
    fn watch(this: &Rc<RefCell<Reloader>>) {
        let targets = {
            let me = this.borrow();
            targets(&me.theme.path, me.rules_path.as_deref())
        };
        let mut dirs: Vec<PathBuf> = targets
            .iter()
            .filter_map(|(t, _)| t.parent().map(Path::to_path_buf))
            .collect();
        dirs.sort();
        dirs.dedup();

        let mut monitors = Vec::new();
        for dir in dirs.iter().filter(|d| d.is_dir()) {
            let monitor = match gio::File::for_path(dir)
                .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
            {
                Ok(m) => m,
                Err(e) => {
                    log::warn!("can't watch {} for changes: {e}", dir.display());
                    continue;
                }
            };
            let weak = Rc::downgrade(this);
            let targets = targets.clone();
            monitor.connect_changed(move |_, file, other, _event| {
                let file = file.path();
                let other = other.and_then(|o| o.path());
                let hits = hit(&targets, file.as_deref(), other.as_deref());
                if let (false, Some(this)) = (hits.is_empty(), weak.upgrade()) {
                    Reloader::schedule(&this, &hits);
                }
            });
            log::debug!("watching {} for theme and rules changes", dir.display());
            monitors.push(monitor);
        }
        this.borrow_mut().monitors = monitors;
    }

    /// Reloads WHAT once events stop arriving for `SETTLE`.
    fn schedule(this: &Rc<RefCell<Reloader>>, what: &[What]) {
        let mut me = this.borrow_mut();
        for w in what {
            if !me.pending_what.contains(w) {
                me.pending_what.push(*w);
            }
        }
        if let Some(id) = me.pending.take() {
            id.remove();
        }
        let weak = Rc::downgrade(this);
        me.pending = Some(glib::timeout_add_local_once(SETTLE, move || {
            let Some(this) = weak.upgrade() else { return };
            let what = {
                let mut me = this.borrow_mut();
                me.pending = None;
                std::mem::take(&mut me.pending_what)
            };
            this.borrow_mut().reload(&what);
            Reloader::watch(&this);
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_link_is_watched_with_its_target() {
        let dir = std::env::temp_dir().join(format!("glimmer-reload-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("styles")).unwrap();
        let target = dir.join("styles/blue.css");
        std::fs::write(&target, "").unwrap();
        let link = dir.join("theme.css");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&target, &link).unwrap();

        let t = targets(&link, Some(&dir.join("rules.toml")));
        let real_target = std::fs::canonicalize(&target).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(
            t,
            vec![
                (link, What::Theme),
                (real_target, What::Theme),
                (dir.join("rules.toml"), What::Rules),
            ]
        );
    }

    #[test]
    fn relative_paths_become_absolute() {
        let t = targets(Path::new("themes/x.css"), None);
        assert!(t[0].0.is_absolute());
        assert!(t[0].0.ends_with("themes/x.css"));
    }

    #[test]
    fn events_are_matched_by_path_including_renames() {
        let targets = vec![
            (PathBuf::from("/c/theme.css"), What::Theme),
            (PathBuf::from("/c/rules.toml"), What::Rules),
        ];
        let p = |s: &'static str| Some(Path::new(s));

        assert_eq!(hit(&targets, p("/c/theme.css"), None), [What::Theme]);
        assert_eq!(hit(&targets, p("/c/rules.toml"), None), [What::Rules]);
        // vim: writes theme.css~ or a temp file, then renames it over.
        assert_eq!(
            hit(&targets, p("/c/.theme.css.swp"), p("/c/theme.css")),
            [What::Theme]
        );
        assert!(hit(&targets, p("/c/other.css"), None).is_empty());
        assert!(hit(&targets, p("/elsewhere/theme.css"), None).is_empty());
    }
}
