//! 개발용 명령. `cargo xtask --help`로 목록을 본다.

mod api;
mod bundle;
mod ci;
mod corpus;
mod r#gen;
mod layers;
mod lines;
mod package;
mod probe;
mod requests;
mod roundtrip;
mod volume;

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
    /// 코드에서 만드는 파일(C 헤더)을 다시 만든다.
    Gen,
    /// dist/에 앱 묶음을 만든다.
    Bundle,
    /// 릴리스에 올릴 파일을 dist/에 만든다: 앱의 dmg, CLI의 압축 파일, 해시.
    Dmg,
    /// 창 없이 도는 화면·입력 시험을 돌린다.
    MacTest,
    /// 저장 보호를 exFAT 볼륨에서 시험한다(macOS). 볼륨은 임시로 만들고 지운다.
    ExfatTest,
    /// 가득 찬 디스크에 저장해 원본이 그대로인지 본다(macOS). 볼륨은 임시로 만들고 지운다.
    FullDiskTest,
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
        Command::Gen => r#gen::write(),
        Command::Bundle => bundle::bundle(),
        Command::Dmg => package::package(),
        Command::MacTest => bundle::test(),
        Command::ExfatTest => volume::exfat(),
        Command::FullDiskTest => volume::full_disk(),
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
