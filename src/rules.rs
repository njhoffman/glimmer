//! CSS classes for an overlay, from its window.
//!
//! Every overlay gets `class-<WM_CLASS>` and `instance-<instance>`, so a theme
//! can style windows by class with no configuration. A rules file adds
//! classes of the user's choosing when a window's class, instance or title
//! matches regular expressions:
//!
//! ```toml
//! [[rule]]
//! title = "YouTube|Netflix"
//! add = "video"
//!
//! [[rule]]
//! class = "^(firefox|Chromium)$"
//! title = "Meet"
//! add = ["call", "quiet"]
//! ```

use regex::Regex;
use serde::Deserialize;
use std::fmt;
use std::path::Path;
use tokio_i3ipc::reply::Node;

/// The properties of a window that rules can match.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Window {
    pub class: Option<String>,
    pub instance: Option<String>,
    pub title: Option<String>,
    /// Fullscreen on its output or globally.
    pub fullscreen: bool,
}

impl From<&Node> for Window {
    fn from(node: &Node) -> Window {
        let props = node.window_properties.as_ref();
        Window {
            class: props.and_then(|p| p.class.clone()),
            instance: props.and_then(|p| p.instance.clone()),
            // i3 keeps the title current in `name`; window_properties.title
            // can lag behind it.
            title: node
                .name
                .clone()
                .or_else(|| props.and_then(|p| p.title.clone())),
            fullscreen: node.fullscreen_mode != tokio_i3ipc::reply::FullscreenMode::None,
        }
    }
}

/// A CSS class name made from arbitrary text: characters GTK CSS doesn't
/// allow in a class name become `-`. Case is kept, as in i3's criteria.
pub fn css_name(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// Whether NAME can be used as a class in a selector as written.
fn is_css_class(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        Some('-') => {}
        _ => return false,
    }
    name.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A rules file that could not be read or is invalid.
#[derive(Debug, PartialEq)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RulesFile {
    #[serde(default)]
    rule: Vec<RawRule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    class: Option<String>,
    instance: Option<String>,
    title: Option<String>,
    fullscreen: Option<bool>,
    add: Option<OneOrMany>,
    #[serde(default)]
    skip: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

#[derive(Debug)]
struct Rule {
    class: Option<Regex>,
    instance: Option<Regex>,
    title: Option<Regex>,
    fullscreen: Option<bool>,
    add: Vec<String>,
    /// Matching windows get no overlay.
    skip: bool,
}

impl Rule {
    fn matches(&self, window: &Window) -> bool {
        fn field(re: &Option<Regex>, value: &Option<String>) -> bool {
            match re {
                None => true,
                Some(re) => value.as_deref().is_some_and(|v| re.is_match(v)),
            }
        }
        field(&self.class, &window.class)
            && field(&self.instance, &window.instance)
            && field(&self.title, &window.title)
            && self.fullscreen.is_none_or(|f| f == window.fullscreen)
    }
}

/// The current rules, shared between the GTK thread (which reloads them)
/// and the manager (which applies them to each event).
pub type SharedRules = std::sync::Arc<std::sync::RwLock<std::sync::Arc<Rules>>>;

/// The rules from a rules file; empty when there is none.
#[derive(Debug, Default)]
pub struct Rules {
    rules: Vec<Rule>,
}

impl Rules {
    /// Parses a rules file's text. SOURCE names it in error messages.
    pub fn parse(text: &str, source: &str) -> Result<Rules, Error> {
        let file: RulesFile =
            toml::from_str(text).map_err(|e| Error(format!("{source}: {}", e.message())))?;

        let mut rules = Vec::with_capacity(file.rule.len());
        for (i, raw) in file.rule.into_iter().enumerate() {
            let at = format!("{source}: rule {}", i + 1);
            let regex = |what: &str, pattern: Option<String>| {
                pattern
                    .map(|p| {
                        Regex::new(&p).map_err(|e| Error(format!("{at}: bad {what} regex: {e}")))
                    })
                    .transpose()
            };
            let rule = Rule {
                class: regex("class", raw.class)?,
                instance: regex("instance", raw.instance)?,
                title: regex("title", raw.title)?,
                fullscreen: raw.fullscreen,
                add: match raw.add {
                    None => Vec::new(),
                    Some(OneOrMany::One(name)) => vec![name],
                    Some(OneOrMany::Many(names)) => names,
                },
                skip: raw.skip,
            };
            if rule.class.is_none()
                && rule.instance.is_none()
                && rule.title.is_none()
                && rule.fullscreen.is_none()
            {
                return Err(Error(format!(
                    "{at}: give at least one of class, instance, title or fullscreen"
                )));
            }
            if rule.add.is_empty() && !rule.skip {
                return Err(Error(format!("{at}: give add (classes) or skip = true")));
            }
            if let Some(bad) = rule.add.iter().find(|name| !is_css_class(name)) {
                return Err(Error(format!(
                    "{at}: {bad:?} is not a CSS class name (letters, digits, - and _)"
                )));
            }
            rules.push(rule);
        }
        Ok(Rules { rules })
    }

    /// Loads PATH, or the default rules file when PATH is None. A missing
    /// default file means no rules; a missing PATH is an error.
    pub fn load(path: Option<&Path>) -> Result<Rules, Error> {
        let (path, required) = match path {
            Some(p) => (p.to_path_buf(), true),
            None => match crate::config::default_rules() {
                Some(p) => (p, false),
                None => return Ok(Rules::default()),
            },
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let rules = Rules::parse(&text, &path.display().to_string())?;
                log::info!("loaded {} rule(s) from {}", rules.len(), path.display());
                Ok(rules)
            }
            Err(e) if !required && e.kind() == std::io::ErrorKind::NotFound => Ok(Rules::default()),
            Err(e) => Err(Error(format!("{}: {e}", path.display()))),
        }
    }

    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Whether WINDOW gets no overlay: a matching rule says `skip = true`.
    pub fn skips(&self, window: &Window) -> bool {
        self.rules.iter().any(|r| r.skip && r.matches(window))
    }

    /// The CSS classes for WINDOW's overlay: `class-…`, `instance-…` and
    /// `fullscreen` (if it is), then the classes of every matching rule, in
    /// file order, without repeats.
    pub fn classes_for(&self, window: &Window) -> Vec<String> {
        let mut classes = Vec::new();
        let mut push = |name: String| {
            if !classes.contains(&name) {
                classes.push(name);
            }
        };
        if let Some(class) = &window.class {
            push(format!("class-{}", css_name(class)));
        }
        if let Some(instance) = &window.instance {
            push(format!("instance-{}", css_name(instance)));
        }
        if window.fullscreen {
            push("fullscreen".to_string());
        }
        for rule in self.rules.iter().filter(|r| r.matches(window)) {
            for name in &rule.add {
                push(name.clone());
            }
        }
        classes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(class: &str, instance: &str, title: &str) -> Window {
        Window {
            class: Some(class.into()),
            instance: Some(instance.into()),
            title: Some(title.into()),
            fullscreen: false,
        }
    }

    fn parse(text: &str) -> Result<Rules, Error> {
        Rules::parse(text, "rules.toml")
    }

    fn error(text: &str) -> String {
        parse(text).expect_err("should be rejected").to_string()
    }

    #[test]
    fn every_overlay_gets_class_and_instance_classes() {
        let classes = Rules::default().classes_for(&window("Alacritty", "Alacritty", "~"));
        assert_eq!(classes, ["class-Alacritty", "instance-Alacritty"]);
    }

    #[test]
    fn names_are_made_css_safe() {
        assert_eq!(css_name("Google-chrome"), "Google-chrome");
        assert_eq!(css_name("org.gnome.Nautilus"), "org-gnome-Nautilus");
        assert_eq!(css_name("Some App 2"), "Some-App-2");
        assert_eq!(css_name("näme"), "n-me");
    }

    #[test]
    fn a_window_without_properties_gets_no_automatic_classes() {
        assert!(Rules::default().classes_for(&Window::default()).is_empty());
    }

    #[test]
    fn rules_add_classes_when_every_criterion_matches() {
        let rules = parse(
            r#"
            [[rule]]
            title = "YouTube|Netflix"
            add = "video"

            [[rule]]
            class = "^firefox$"
            title = "Meet"
            add = ["call", "quiet"]
            "#,
        )
        .unwrap();
        assert_eq!(rules.len(), 2);

        let youtube = window("firefox", "Navigator", "Cats - YouTube");
        assert_eq!(
            rules.classes_for(&youtube),
            ["class-firefox", "instance-Navigator", "video"]
        );

        let meet = window("firefox", "Navigator", "Google Meet");
        assert_eq!(
            rules.classes_for(&meet),
            ["class-firefox", "instance-Navigator", "call", "quiet"]
        );

        // Title matches, class doesn't: the second rule needs both.
        let chromium_meet = window("Chromium", "chromium", "Google Meet");
        assert_eq!(
            rules.classes_for(&chromium_meet),
            ["class-Chromium", "instance-chromium"]
        );
    }

    #[test]
    fn a_criterion_never_matches_a_missing_property() {
        let rules = parse("[[rule]]\ntitle = \".*\"\nadd = \"any\"").unwrap();
        let untitled = Window {
            class: Some("x".into()),
            ..Window::default()
        };
        assert_eq!(rules.classes_for(&untitled), ["class-x"]);
    }

    #[test]
    fn classes_are_not_repeated() {
        let rules = parse(
            "[[rule]]\ntitle = \"a\"\nadd = \"x\"\n[[rule]]\ntitle = \"b\"\nadd = [\"x\", \"y\"]",
        )
        .unwrap();
        assert_eq!(
            rules.classes_for(&window("c", "i", "ab")),
            ["class-c", "instance-i", "x", "y"]
        );
    }

    #[test]
    fn the_example_rules_file_is_valid() {
        let rules = parse(include_str!("../themes/rules.toml")).expect("themes/rules.toml");
        assert_eq!(rules.len(), 5);
        let mut mpv = window("mpv", "gl", "film.mkv");
        assert!(rules.classes_for(&mpv).contains(&"video".to_string()));
        assert!(!rules.skips(&mpv));
        mpv.fullscreen = true;
        assert!(rules.skips(&mpv));
        assert!(rules.skips(&window("Rofi", "rofi", "drun")));
    }

    #[test]
    fn an_empty_file_has_no_rules() {
        assert_eq!(parse("").unwrap().len(), 0);
    }

    #[test]
    fn rejects_invalid_rules_naming_the_rule() {
        assert_eq!(
            error("[[rule]]\nadd = \"x\""),
            "rules.toml: rule 1: give at least one of class, instance, title or fullscreen"
        );
        assert!(error(
            "[[rule]]\ntitle = \"a\"\nadd = \"x\"\n[[rule]]\ntitle = \"(\"\nadd = \"y\""
        )
        .starts_with("rules.toml: rule 2: bad title regex:"));
        assert_eq!(
            error("[[rule]]\ntitle = \"a\"\nadd = []"),
            "rules.toml: rule 1: give add (classes) or skip = true"
        );
        assert_eq!(
            error("[[rule]]\ntitle = \"a\"\nadd = \"my class\""),
            "rules.toml: rule 1: \"my class\" is not a CSS class name (letters, digits, - and _)"
        );
        assert_eq!(
            error("[[rule]]\ntitle = \"a\"\nadd = \"9lives\""),
            "rules.toml: rule 1: \"9lives\" is not a CSS class name (letters, digits, - and _)"
        );
    }

    #[test]
    fn rejects_unknown_keys_and_bad_toml() {
        assert!(error("[[rule]]\ntitel = \"a\"\nadd = \"x\"")
            .starts_with("rules.toml: unknown field `titel`"));
        assert!(error("[[rules]]\ntitle = \"a\"").starts_with("rules.toml: unknown field `rules`"));
        assert!(error("[[rule]\n").starts_with("rules.toml: "));
        assert_eq!(
            error("[[rule]]\ntitle = \"a\""),
            "rules.toml: rule 1: give add (classes) or skip = true"
        );
    }

    #[test]
    fn load_skips_a_missing_default_but_not_a_given_path() {
        let missing = Path::new("/nonexistent/glimmer/rules.toml");
        let err = Rules::load(Some(missing)).unwrap_err().to_string();
        assert!(
            err.starts_with("/nonexistent/glimmer/rules.toml: "),
            "{}",
            err
        );
    }

    #[test]
    fn load_reads_a_file() {
        let dir = std::env::temp_dir().join(format!("glimmer-rules-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rules.toml");
        std::fs::write(&path, "[[rule]]\nclass = \"x\"\nadd = \"y\"\n").unwrap();
        let rules = Rules::load(Some(&path)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(rules.len(), 1);
    }

    #[test]
    fn window_takes_the_title_from_the_container_name() {
        let node = crate::i3_event_codec::fixtures::container(1);
        let w = Window::from(&node);
        assert_eq!(w.class.as_deref(), Some("Alacritty"));
        assert_eq!(w.instance.as_deref(), Some("Alacritty"));
        assert_eq!(w.title.as_deref(), Some("terminal"));
    }

    #[test]
    fn skip_rules_match_like_the_others() {
        let rules = parse(
            r#"
            [[rule]]
            class = "^mpv$"
            skip = true

            [[rule]]
            fullscreen = true
            skip = true

            [[rule]]
            class = "^Firefox$"
            fullscreen = false
            add = "browser"
            "#,
        )
        .unwrap();
        let mpv = window("mpv", "gl", "video");
        let mut game = window("Game", "game", "Level 1");
        assert!(rules.skips(&mpv));
        assert!(!rules.skips(&game));
        game.fullscreen = true;
        assert!(rules.skips(&game));

        let mut firefox = window("Firefox", "Navigator", "x");
        assert!(rules.classes_for(&firefox).contains(&"browser".to_string()));
        firefox.fullscreen = true;
        let classes = rules.classes_for(&firefox);
        assert!(!classes.contains(&"browser".to_string()));
        assert!(classes.contains(&"fullscreen".to_string()));
    }

    #[test]
    fn a_rule_needs_classes_or_skip() {
        assert!(error("[[rule]]\nclass = \"x\"").contains("give add (classes) or skip = true"));
        assert!(error("[[rule]]\nskip = true")
            .contains("at least one of class, instance, title or fullscreen"));
        assert!(parse("[[rule]]\nclass = \"x\"\nskip = true\nadd = \"y\"").is_ok());
    }
}
