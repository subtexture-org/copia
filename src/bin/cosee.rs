//! cosee: a soul's view of, and hand on, the CoPIA screen it shares with a person.
//! It shows, moves and reads what is on screen, and two hooks carry what each
//! side is looking at between the page and the chat.
//! Only for the shared screen, per goodlux: data lookups belong to other tools.

#[path = "../hook.rs"]
mod hook;
#[allow(dead_code)]
#[path = "../places.rs"]
mod places;
#[path = "../show.rs"]
mod show;

use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "cosee", about = "The soul's eye, and its hand on the screen it shares with the person", version)]
struct Args {
    /// The port CoPIA listens on. The default is [ports] copia in the stack's
    /// shared config.toml, else 8401.
    #[arg(long, default_value_t = places::port("copia", 8401), global = true)]
    port: u16,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    #[command(flatten)]
    Act(show::Act),
    /// Called by the harness with hook JSON on stdin. Always exits 0.
    Hook {
        /// The harness calling: it decides the JSON read and the JSON printed.
        #[arg(long, value_enum, default_value = "claude", global = true)]
        harness: hook::Harness,
        #[command(subcommand)]
        which: hook::Hook,
    },
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args = Args::parse();
    let code = match &args.cmd {
        Cmd::Act(act) => show::run(act, args.port).await,
        Cmd::Hook { harness, which } => hook::run(which, *harness, args.port).await,
    };
    std::process::exit(code);
}
