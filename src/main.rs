use actix::prelude::*;
use actors::glimmer_manager::AttachSenderMsg;
use clap::Parser;
use cli::{Cli, Command};
use std::thread;
use std::time::Duration;
mod actors;
mod cli;
mod config;
mod gtk_utils;
mod i3_event_codec;
mod overlay;
mod preview;
mod rules;

/// Prints an error the way glimmer's other errors look, and exits with 1.
fn fail(message: &str) -> ! {
    eprintln!("glimmer: {message}");
    std::process::exit(1);
}

fn main() {
    let opts = Cli::parse();

    let init_logging = || {
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init()
    };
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
            init_logging();
            let rules = load_rules(rules.as_deref());
            if let Err(e) = preview::run(&theme, &rules, Duration::from_millis(duration)) {
                fail(&e);
            }
            return;
        }
        None => match config::theme(opts.styles) {
            Ok(path) => path,
            Err(e) => fail(&e),
        },
    };

    init_logging();
    let rules = std::sync::Arc::new(load_rules(opts.rules.as_deref()));

    gtk::init().expect("Failed to initialize GTK.");
    if let Err(e) = gtk_utils::setup(&styles) {
        fail(&e);
    }

    let sender = gtk_utils::handle_messages();

    thread::spawn(move || {
        let system = System::new();

        system.block_on(async {
            let manager = actors::glimmer_manager::GlimmerManager::from_registry();
            manager.do_send(AttachSenderMsg { sender, rules });

            actors::i3_ipc::I3Ipc {}.start();
        });

        system.run().unwrap();
    });

    gtk::main();
}
