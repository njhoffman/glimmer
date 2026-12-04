use actix::prelude::*;
use actors::glimmer_manager::AttachSenderMsg;
use clap::Parser;
use cli::{Cli, Command};
use std::thread;
mod actors;
mod cli;
mod gtk_utils;
mod i3_event_codec;
mod overlay;
mod rules;

fn main() {
    let opts = Cli::parse();

    let styles = match opts.command {
        Some(Command::Completions { shell }) => {
            cli::write_completions(shell, &mut std::io::stdout());
            return;
        }
        Some(Command::Help { command }) => {
            cli::print_help(command.as_deref()).expect("could not write the help");
            return;
        }
        None => opts
            .styles
            .expect("clap requires --styles when no command is given"),
    };

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();

    let rules = match rules::Rules::load(opts.rules.as_deref()) {
        Ok(rules) => std::sync::Arc::new(rules),
        Err(e) => {
            eprintln!("glimmer: {e}");
            std::process::exit(1);
        }
    };

    gtk::init().expect("Failed to initialize GTK.");
    gtk_utils::setup(styles);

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
