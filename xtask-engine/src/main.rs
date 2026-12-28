//! 엔진을 써서 실제 문서와 AI로 재는 개발용 명령. `cargo xtask <명령>`이 이것을 부른다.

mod corpus;
mod lines;
mod probe;
mod requests;
mod roundtrip;

use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "cargo xtask", about = "Doocom Office 개발용 명령 가운데 엔진을 쓰는 것")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 엔진의 조판을 한글이 만든 PDF와 비교한다. 규칙은 docs/fidelity.md에 있다.
    Corpus(corpus::RunArgs),
    /// 문서와 정답 PDF의 짝을 찾아 목록을 만든다.
    CorpusList(corpus::ListArgs),
    /// 저장된 줄 없이 다시 나눈 줄을 한글이 저장한 줄과 견준다.
    Lines(lines::LinesArgs),
    /// 실제 문서를 우리 형식 crate로 읽고 다시 써서 달라진 것이 없는지 본다.
    Roundtrip(roundtrip::RoundtripArgs),
    /// 두컴 AI에게 진짜 요청 30개를 시켜 보고 기대값을 센다. 구독을 쓴다. 요청은 corpus/requests.toml에 있다.
    Requests(requests::RequestsArgs),
    /// 우리 엔진을 채점기의 엔진 규약대로 부른다. `corpus --engine doocom`이 쓴다.
    #[command(hide = true)]
    Probe { mode: String, file: PathBuf },
    /// 처음 보는 문서 목록의 파일을 내려받고 해시를 확인한다.
    Holdout {
        #[arg(long, default_value = "corpus/holdout.toml")]
        list: PathBuf,
    },
    /// 한글이 저장한 줄 정보를 지운 사본을 만든다.
    CorpusStrip { input: PathBuf, output: PathBuf },
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Corpus(args) => corpus::run(args),
        Command::CorpusList(args) => corpus::list(args),
        Command::Lines(args) => lines::run(args),
        Command::Roundtrip(args) => roundtrip::run(args),
        Command::Requests(args) => requests::run(args),
        Command::Probe { mode, file } => {
            probe::run(&mode, &file);
            Ok(())
        }
        Command::Holdout { list } => corpus::fetch(&list),
        Command::CorpusStrip { input, output } => corpus::strip_file(&input, &output),
    }
}
