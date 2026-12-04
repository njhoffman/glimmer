//! Where glimmer looks for its files when none are given.

use std::path::PathBuf;

/// `$XDG_CONFIG_HOME/glimmer`, or `~/.config/glimmer`.
pub fn dir() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config.join("glimmer"))
}

/// The theme used when `--styles` isn't given.
pub fn default_theme() -> Option<PathBuf> {
    dir().map(|d| d.join("theme.css"))
}

/// The rules file read when `--rules` isn't given, if it exists.
pub fn default_rules() -> Option<PathBuf> {
    dir().map(|d| d.join("rules.toml"))
}

/// The theme to use: STYLES when given, else the default theme if it
/// exists, else an error saying how to give one.
pub fn theme(styles: Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(path) = styles {
        return Ok(path);
    }
    match default_theme() {
        Some(path) if path.is_file() => Ok(path),
        Some(path) => Err(format!(
            "no theme: pass --styles FILE, or create {}",
            path.display()
        )),
        None => Err("no theme: pass --styles FILE (HOME is not set)".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_given_theme_is_used_as_is() {
        let given = PathBuf::from("/some/where.css");
        assert_eq!(theme(Some(given.clone())), Ok(given));
    }

    #[test]
    fn the_default_theme_lives_in_the_config_dir() {
        let theme = default_theme().expect("HOME is set in tests");
        assert!(theme.ends_with("glimmer/theme.css"), "{}", theme.display());
        let rules = default_rules().unwrap();
        assert!(rules.ends_with("glimmer/rules.toml"), "{}", rules.display());
    }
}
