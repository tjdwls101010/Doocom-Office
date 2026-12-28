//! 개발용 명령. `cargo xtask --help`로 목록을 본다.

mod api;
mod bundle;
mod ci;
mod engine;
mod r#gen;
mod layers;
mod package;
mod volume;

use clap::{Args, CommandFactory, Parser, Subcommand};
use std::{ffi::OsString, path::PathBuf};

#[derive(Parser)]
#[command(name = "xtask", about = "Doocom Office 개발용 명령", after_help = engine::help())]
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
    /// 코드에서 만드는 파일(C 헤더)을 다시 만든다.
    Gen,
    /// dist/에 앱 묶음을 만든다.
    Bundle,
    /// 릴리스에 올릴 파일을 dist/에 만든다: 앱의 dmg, CLI의 압축 파일, 해시.
    Dmg,
    /// 창 없이 도는 화면·입력 시험을 돌린다.
    MacTest {
        /// 시험을 기계 여럿에 나눌 때 이 기계의 몫. 1/2과 2/2를 합치면 전부다.
        #[arg(long, default_value = "1/1")]
        part: bundle::Part,
    },
    /// 저장 보호를 exFAT 볼륨에서 시험한다(macOS). 볼륨은 임시로 만들고 지운다.
    ExfatTest,
    /// 가득 찬 디스크에 저장해 원본이 그대로인지 본다(macOS). 볼륨은 임시로 만들고 지운다.
    FullDiskTest,
    #[command(external_subcommand)]
    Other(Vec<OsString>),
}

#[derive(Args)]
struct Root {
    /// 검사할 작업 공간의 뿌리
    #[arg(long, default_value = ".")]
    root: PathBuf,
}

fn main() -> anyhow::Result<()> {
    // `cargo xtask help corpus`. clap은 넘겨주는 명령의 도움말을 모른다.
    let given: Vec<OsString> = std::env::args_os().skip(1).collect();
    if given.first().is_some_and(|own| own == "help") && engine::knows(&given[1..]) {
        return engine::run(&[given[1].clone(), "--help".into()]);
    }
    match Cli::parse().command {
        Command::Ci => ci::run(),
        Command::Layers(Root { root }) => layers::run(&root),
        Command::Api(Root { root }) => api::update(&root),
        Command::Gen => r#gen::write(),
        Command::Bundle => bundle::bundle(),
        Command::Dmg => package::package(),
        Command::MacTest { part } => bundle::test(part),
        Command::ExfatTest => volume::exfat(),
        Command::FullDiskTest => volume::full_disk(),
        Command::Other(args) if engine::knows(&args) => engine::run(&args),
        Command::Other(args) => {
            let name = args.first().map(|own| own.to_string_lossy().into_owned());
            let said = format!("모르는 명령: {}", name.unwrap_or_default());
            Cli::command()
                .error(clap::error::ErrorKind::InvalidSubcommand, said)
                .exit()
        }
    }
}
