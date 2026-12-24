//! 개발용 명령. `cargo xtask --help`로 목록을 본다.

mod ci;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "xtask", about = "Doocom Office 개발용 명령")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 형식·린트·시험을 차례로 돌린다. 하나라도 실패하면 거기서 멈춘다.
    Ci,
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Ci => ci::run(),
    }
}
