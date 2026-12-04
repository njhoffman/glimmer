//! Command-line interface: arguments, colored help and shell completions.
//!
//! The help follows the layout of the other tools in this setup: lowercase
//! bold-blue section headings, the program name in magenta, flags and
//! commands in green, then examples, environment and a pointer to glimmer(1).
//! clap writes through anstream, so the colors are dropped when the output is
//! not a terminal or NO_COLOR is set.

use clap::builder::styling::{AnsiColor, Effects, Style, Styles};
use clap::{ArgAction, CommandFactory, Parser, Subcommand, ValueHint};
use clap_complete::Shell;
use std::io;
use std::path::PathBuf;

const HEADING: Style = AnsiColor::Blue.on_default().effects(Effects::BOLD);
const PROGRAM: Style = AnsiColor::Magenta.on_default().effects(Effects::BOLD);
const LITERAL: Style = AnsiColor::Green.on_default().effects(Effects::BOLD);
const PLACEHOLDER: Style = AnsiColor::Cyan.on_default();

const STYLES: Styles = Styles::styled()
    .header(HEADING)
    .usage(HEADING)
    .literal(LITERAL)
    .placeholder(PLACEHOLDER)
    .error(AnsiColor::Red.on_default().effects(Effects::BOLD))
    .valid(AnsiColor::Green.on_default())
    .invalid(AnsiColor::Yellow.on_default().effects(Effects::BOLD));

const ABOUT: &str = "Animated decorations for the focused i3 window: click-through GTK overlays \
                     drawn over it, styled with a CSS theme.";

#[derive(Parser, Debug)]
#[command(
    name = "glimmer",
    version,
    about = ABOUT,
    styles = STYLES,
    help_template = help_template(),
    override_usage = usage(),
    after_help = after_help(),
    disable_help_flag = true,
    disable_version_flag = true,
    disable_help_subcommand = true,
    subcommand_negates_reqs = true,
    args_conflicts_with_subcommands = true,
    subcommand_value_name = "COMMAND"
)]
pub struct Cli {
    /// GTK CSS theme for the overlay (#box, #label, .animate; see glimmer(1));
    /// default: ~/.config/glimmer/theme.css
    #[arg(
        short,
        long,
        value_name = "FILE",
        value_hint = ValueHint::FilePath
    )]
    pub styles: Option<PathBuf>,

    /// rules adding CSS classes to overlays by window class, instance or title
    /// (default: ~/.config/glimmer/rules.toml, if it exists)
    #[arg(short, long, value_name = "FILE", value_hint = ValueHint::FilePath)]
    pub rules: Option<PathBuf>,

    /// keep an overlay whose window lost focus for MS, with .leaving, so the
    /// theme can animate it out (default 0: remove it at once)
    #[arg(short, long, value_name = "MS", default_value_t = 0)]
    pub linger: u64,

    /// append log messages to FILE, with timestamps, instead of stderr (a
    /// glimmer started by i3 has nowhere to show them); RUST_LOG sets the level
    #[arg(long, value_name = "FILE", value_hint = ValueHint::FilePath)]
    pub log: Option<PathBuf>,

    /// take over from a glimmer already running on this display (it is
    /// asked to exit); without this, a second glimmer exits with an error
    #[arg(long)]
    pub replace: bool,

    /// show this help and exit
    #[arg(short = 'h', long, action = ArgAction::Help, global = true)]
    help: Option<bool>,

    /// print the version and exit
    #[arg(short = 'V', long, action = ArgAction::Version)]
    version: Option<bool>,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// print a shell completion script
    #[command(
        help_template = subcommand_template(),
        after_help = completions_after_help(),
        disable_help_flag = true
    )]
    Completions {
        /// shell to write the script for
        #[arg(value_name = "SHELL")]
        shell: Shell,
    },

    /// draw one overlay over the focused window with a theme, then exit
    #[command(
        help_template = subcommand_template(),
        after_help = preview_after_help(),
        disable_help_flag = true
    )]
    Preview {
        /// the GTK CSS theme to try; read fresh on every run
        #[arg(value_name = "THEME", value_hint = ValueHint::FilePath)]
        theme: PathBuf,

        /// rules adding CSS classes (default: ~/.config/glimmer/rules.toml, if it exists)
        #[arg(short, long, value_name = "FILE", value_hint = ValueHint::FilePath)]
        rules: Option<PathBuf>,

        /// how long the overlay stays, in milliseconds
        #[arg(short, long, value_name = "MS", default_value_t = 2000)]
        duration: u64,
    },

    /// show help for glimmer or one of its commands
    #[command(help_template = subcommand_template(), disable_help_flag = true)]
    Help {
        /// command to show help for
        #[arg(value_name = "COMMAND")]
        command: Option<String>,
    },
}

fn heading(text: &str) -> String {
    format!("{HEADING}{text}:{HEADING:#}")
}

fn help_template() -> String {
    // Headings are written here rather than left to clap, which would list
    // the commands before the options.
    format!(
        "{PROGRAM}{{name}}{PROGRAM:#} {{version}}\n{{about-with-newline}}\n{} {{usage}}\n\n\
         {}\n{{options}}\n\n{}\n{{subcommands}}{{after-help}}",
        heading("usage"),
        heading("options"),
        heading("commands")
    )
}

fn subcommand_template() -> String {
    format!(
        "{{about-with-newline}}\n{} {{usage}}\n\n{}\n{{positionals}}\n\n{}\n{{options}}{{after-help}}",
        heading("usage"),
        heading("arguments"),
        heading("options")
    )
}

fn usage() -> String {
    let glimmer = format!("{PROGRAM}glimmer{PROGRAM:#}");
    format!(
        "{glimmer} [{LITERAL}--styles{LITERAL:#} {PLACEHOLDER}FILE{PLACEHOLDER:#}] [{LITERAL}--rules{LITERAL:#} {PLACEHOLDER}FILE{PLACEHOLDER:#}] [{LITERAL}--linger{LITERAL:#} {PLACEHOLDER}MS{PLACEHOLDER:#}] [{LITERAL}--replace{LITERAL:#}] [{LITERAL}--log{LITERAL:#} {PLACEHOLDER}FILE{PLACEHOLDER:#}]\n       \
         {glimmer} {LITERAL}COMMAND{LITERAL:#} ..."
    )
}

fn after_help() -> String {
    format!(
        "{}
  glimmer                                         decorate focused windows with ~/.config/glimmer/theme.css
  glimmer --styles ~/themes/slow.css              ... or with another theme
  glimmer --styles themes/flash.css               try a bundled theme from a checkout
  glimmer -s theme.css --rules rules.toml         style windows by title (see glimmer(1), RULES)
  RUST_LOG=glimmer=debug glimmer --styles t.css   also log every i3 event glimmer receives
  glimmer preview themes/flash.css                try a theme on the focused window
  glimmer completions zsh > _glimmer              write the zsh completion script

{}
  RUST_LOG   log filter (default warn); glimmer=debug traces i3 events
  I3SOCK     i3 IPC socket to use (default: i3 --get-socketpath)
  NO_COLOR   turn off colored output

needs i3 (not Sway) and a running compositor such as picom; see glimmer(1).",
        heading("examples"),
        heading("environment")
    )
}

fn preview_after_help() -> String {
    format!(
        "{}
  glimmer preview themes/flash.css              try a theme on the focused window
  glimmer preview -d 4000 ~/.config/glimmer/themes/slow.css
  glimmer-themes                                pick themes to preview in rofi

Runs beside a running glimmer and changes nothing there; needs a compositor.",
        heading("examples")
    )
}

fn completions_after_help() -> String {
    format!(
        "{}
  glimmer completions zsh  > ~/.local/share/zsh/site-functions/_glimmer
  glimmer completions bash > ~/.local/share/bash-completion/completions/glimmer
  glimmer completions fish > ~/.config/fish/completions/glimmer.fish

`just install` in a checkout writes all three.",
        heading("install")
    )
}

/// Writes the completion script for `shell` to `out`.
pub fn write_completions(shell: Shell, out: &mut dyn io::Write) {
    clap_complete::generate(shell, &mut Cli::command(), "glimmer", out);
}

/// Prints the help for glimmer, or for one of its commands. Exits with status
/// 2 (clap's usage error status) for an unknown command.
pub fn print_help(command: Option<&str>) -> io::Result<()> {
    let mut cli = Cli::command();
    cli.build(); // gives subcommands their full name ("glimmer completions") in usage
    match command {
        None => cli.print_help(),
        Some(name) => match cli.find_subcommand_mut(name) {
            Some(sub) => sub.print_help(),
            None => cli
                .error(
                    clap::error::ErrorKind::InvalidSubcommand,
                    format!("no such command: {name}"),
                )
                .exit(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::error::ErrorKind;

    const MAN_PAGE: &str = include_str!("../share/man/man1/glimmer.1");

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("glimmer").chain(args.iter().copied()))
    }

    #[test]
    fn definition_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn styles_runs_glimmer() {
        let cli = parse(&["--styles", "themes/example.css"]).unwrap();
        assert_eq!(cli.styles, Some(PathBuf::from("themes/example.css")));
        assert_eq!(cli.rules, None);
        assert_eq!(cli.linger, 0);
        assert_eq!(parse(&["--linger", "300"]).unwrap().linger, 300);
        assert!(!cli.replace);
        assert!(parse(&["--replace"]).unwrap().replace);
        assert_eq!(cli.log, None);
        assert_eq!(
            parse(&["--log", "/tmp/g.log"]).unwrap().log,
            Some(PathBuf::from("/tmp/g.log"))
        );

        let with_rules = parse(&["-s", "t.css", "--rules", "r.toml"]).unwrap();
        assert_eq!(with_rules.rules, Some(PathBuf::from("r.toml")));
        assert!(cli.command.is_none());

        let short = parse(&["-s", "t.css"]).unwrap();
        assert_eq!(short.styles, Some(PathBuf::from("t.css")));
    }

    #[test]
    fn styles_is_optional() {
        let cli = parse(&[]).unwrap();
        assert_eq!(cli.styles, None);
        assert!(cli.command.is_none());
    }

    #[test]
    fn commands_do_not_need_styles() {
        let cli = parse(&["completions", "zsh"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Completions { shell: Shell::Zsh })
        ));

        let help = parse(&["help", "completions"]).unwrap();
        assert!(
            matches!(help.command, Some(Command::Help { command: Some(ref c) }) if c == "completions")
        );
    }

    #[test]
    fn preview_takes_a_theme_and_options() {
        let cli = parse(&["preview", "t.css"]).unwrap();
        match cli.command {
            Some(Command::Preview {
                theme,
                rules,
                duration,
            }) => {
                assert_eq!(theme, PathBuf::from("t.css"));
                assert_eq!(rules, None);
                assert_eq!(duration, 2000);
            }
            other => panic!("expected preview, got {:?}", other),
        }
        let cli = parse(&["preview", "-d", "500", "--rules", "r.toml", "t.css"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Preview {
                duration: 500,
                rules: Some(_),
                ..
            })
        ));
        assert_eq!(
            parse(&["preview"]).unwrap_err().kind(),
            ErrorKind::MissingRequiredArgument
        );
    }

    #[test]
    fn styles_and_a_command_conflict() {
        let err = parse(&["--styles", "t.css", "completions", "zsh"]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::ArgumentConflict);
    }

    #[test]
    fn rejects_an_unknown_shell() {
        let err = parse(&["completions", "tcsh"]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidValue);
    }

    #[test]
    fn version_flag_prints_the_crate_version() {
        let err = parse(&["--version"]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::DisplayVersion);
        assert_eq!(
            err.to_string().trim(),
            format!("glimmer {}", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn help_shows_version_sections_and_no_color_when_rendered_plain() {
        let help = Cli::command().render_help().to_string();

        assert!(help.starts_with(&format!("glimmer {}\n", env!("CARGO_PKG_VERSION"))));
        for section in [
            "usage:",
            "options:",
            "commands:",
            "examples:",
            "environment:",
        ] {
            assert!(
                help.contains(section),
                "help lacks {:?}:\n{}",
                section,
                help
            );
        }
        assert!(help.contains("see glimmer(1)"));
        assert!(!help.contains('\x1b'), "plain rendering kept ANSI codes");
    }

    #[test]
    fn help_is_colored_when_rendered_ansi() {
        let help = Cli::command().render_help().ansi().to_string();
        assert!(help.contains(&format!("{HEADING}usage:{HEADING:#}")));
        assert!(help.contains(&format!("{PROGRAM}glimmer{PROGRAM:#}")));
    }

    #[test]
    fn completions_cover_every_supported_shell() {
        for (shell, marker) in [
            (Shell::Zsh, "#compdef glimmer"),
            (Shell::Bash, "complete -F _glimmer"),
            (Shell::Fish, "complete -c glimmer"),
        ] {
            let mut out = Vec::new();
            write_completions(shell, &mut out);
            let script = String::from_utf8(out).unwrap();
            assert!(
                script.contains(marker),
                "{:?} script lacks {:?}",
                shell,
                marker
            );
            assert!(
                script.contains("styles"),
                "{:?} script lacks --styles",
                shell
            );
            assert!(
                script.contains("completions"),
                "{:?} script lacks the command",
                shell
            );
        }
    }

    #[test]
    fn man_page_matches_the_cli() {
        let title = format!("\"glimmer {}\"", env!("CARGO_PKG_VERSION"));
        assert!(
            MAN_PAGE
                .lines()
                .any(|l| l.starts_with(".TH ") && l.contains(&title)),
            "glimmer.1's .TH line should name version {}",
            env!("CARGO_PKG_VERSION")
        );

        let synopsis = MAN_PAGE
            .split(".SH SYNOPSIS")
            .nth(1)
            .and_then(|rest| rest.split(".SH ").next())
            .expect("glimmer.1 has a SYNOPSIS");
        let cli = Cli::command();
        for arg in cli.get_arguments() {
            if let Some(long) = arg.get_long() {
                let roff = format!("\\-\\-{long}");
                assert!(
                    MAN_PAGE.contains(&roff),
                    "glimmer.1 doesn't document --{}",
                    long
                );
                // --help and --version are global, not part of the usage.
                if long != "help" && long != "version" {
                    assert!(
                        synopsis.contains(&roff),
                        "glimmer.1's SYNOPSIS leaves out --{}",
                        long
                    );
                }
            }
        }
        for sub in cli.get_subcommands() {
            let name = sub.get_name();
            assert!(
                MAN_PAGE.contains(&format!(".B {name}"))
                    || MAN_PAGE.contains(&format!(".BI \"{name} ")),
                "glimmer.1 doesn't document the {} command",
                name
            );
        }
    }
}
