use actix::prelude::*;
use actors::glimmer_manager::AttachSenderMsg;
use clap::Parser;
use cli::{Cli, Command};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;
mod actors;
mod cli;
mod config;
mod gtk_utils;
mod i3_event_codec;
mod instance;
mod overlay;
mod preview;
mod reload;
mod rules;

/// Prints an error the way glimmer's other errors look, and exits with 1.
fn fail(message: &str) -> ! {
    // Also into the log file (--log), where a daemon started by i3 keeps it;
    // nothing when logging isn't set up yet.
    log::error!("{message}");
    eprintln!("glimmer: {message}");
    std::process::exit(1);
}

/// Sets up logging: RUST_LOG, default `warn`, to stderr; with LOG_FILE,
/// appended to it instead, each line with a timestamp.
fn init_logging(log_file: Option<&std::path::Path>) {
    let mut builder =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"));
    match log_file {
        Some(path) => {
            let file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .unwrap_or_else(|e| fail(&format!("{}: {e}", path.display())));
            builder
                .target(env_logger::Target::Pipe(Box::new(file)))
                .format_timestamp_millis();
        }
        None => {
            builder.format_timestamp(None);
        }
    }
    builder.init();
}

/// Ignores SIGUSR1, whose default action ends the process. The daemon's
/// reload handler replaces this once it runs; until then, and in
/// `glimmer preview`, a `pkill -USR1 -x glimmer` meant for a running daemon
/// does nothing instead of killing this one.
fn ignore_sigusr1() {
    // SAFETY: setting a signal's disposition to SIG_IGN at the start of
    // main, before any other thread exists, has no preconditions.
    unsafe {
        libc::signal(libc::SIGUSR1, libc::SIG_IGN);
    }
}

fn main() {
    ignore_sigusr1();
    let opts = Cli::parse();

    let load_rules = |path: Option<&std::path::Path>| match rules::Rules::load(path) {
        Ok(rules) => rules,
        Err(e) => fail(&e.to_string()),
    };

    let styles = match opts.command {
        Some(Command::Completions { shell }) => {
            cli::write_completions(shell, &mut std::io::stdout());
            return;
        }
        Some(Command::Help { command }) => {
            cli::print_help(command.as_deref()).expect("could not write the help");
            return;
        }
        Some(Command::Preview {
            theme,
            rules,
            duration,
        }) => {
            init_logging(None);
            let rules = load_rules(rules.as_deref());
            if let Err(e) = preview::run(&theme, &rules, Duration::from_millis(duration)) {
                fail(&e);
            }
            return;
        }
        None => {
            init_logging(opts.log.as_deref());
            match config::theme(opts.styles) {
                Ok(path) => path,
                Err(e) => fail(&e),
            }
        }
    };

    // Held until the process exits: one daemon per display.
    let _instance = instance::acquire(opts.replace).unwrap_or_else(|e| fail(&e));
    let rules: rules::SharedRules =
        Arc::new(RwLock::new(Arc::new(load_rules(opts.rules.as_deref()))));

    gtk::init().expect("Failed to initialize GTK.");
    let theme = gtk_utils::setup(&styles).unwrap_or_else(|e| fail(&e));

    // Reload the theme and the rules when their files change, or on SIGUSR1.
    let rules_given = opts.rules.is_some();
    let rules_path = opts.rules.or_else(config::default_rules);
    let reloader = reload::Reloader::new(theme, rules_path, rules_given, rules.clone());
    let sender = gtk_utils::handle_messages(
        move || reload::Reloader::reload_all(&reloader),
        Duration::from_millis(opts.linger),
    );
    let signal_sender = sender.clone();

    thread::spawn(move || {
        let system = System::new();

        system.block_on(async {
            let manager = actors::glimmer_manager::GlimmerManager::from_registry();
            manager.do_send(AttachSenderMsg { sender, rules });

            actors::i3_ipc::I3Ipc {}.start();
            actix::spawn(reload_on_sigusr1(signal_sender));
        });

        system.run().unwrap();
    });

    gtk::main();
}

/// Asks the GTK side to reload the theme and the rules on every SIGUSR1.
async fn reload_on_sigusr1(sender: gtk_utils::Sender) {
    use tokio::signal::unix::{signal, SignalKind};
    let mut usr1 = match signal(SignalKind::user_defined1()) {
        Ok(s) => s,
        Err(e) => {
            log::warn!("can't listen for SIGUSR1: {e}");
            return;
        }
    };
    while usr1.recv().await.is_some() {
        log::info!("SIGUSR1: reloading the theme and the rules");
        if sender.unbounded_send(gtk_utils::Messages::Reload).is_err() {
            return;
        }
    }
}
