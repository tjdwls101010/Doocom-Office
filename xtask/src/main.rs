//! 개발용 명령. `cargo xtask --help`로 목록을 본다.

mod api;
mod ci;
mod layers;

use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "xtask", about = "Doocom Office 개발용 명령")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 형식·층·린트·시험을 차례로 돌린다. 하나라도 실패하면 거기서 멈춘다.
    Ci,
    /// crate의 의존 방향과 입구 규칙(docs/architecture.md)을 검사한다.
    Layers(Root),
    /// 공개된 이름의 목록 crates/*/api.txt를 지금 코드대로 다시 쓴다.
    Api(Root),
}

#[derive(Args)]
struct Root {
    /// 검사할 작업 공간의 뿌리
    #[arg(long, default_value = ".")]
    root: PathBuf,
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Ci => ci::run(),
        Command::Layers(Root { root }) => layers::run(&root),
        Command::Api(Root { root }) => api::update(&root),
    }
}
