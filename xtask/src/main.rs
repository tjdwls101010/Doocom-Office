//! 개발용 명령. `cargo xtask --help`로 목록을 본다.

mod api;
mod bundle;
mod ci;
mod engine;
mod feed;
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
    /// 릴리스에 올릴 파일을 dist/에 만든다: 앱의 dmg, CLI의 압축 파일, 해시. 올리는 차례는 docs/releasing.md에 있다.
    Dmg {
        /// 앱의 업데이트 창에 보일 바뀐 점(마크다운). 주면 키체인의 열쇠로 서명하고 새 판의 목록(appcast.xml)까지 만든다. 없으면 시험용이라 목록이 없다.
        #[arg(long)]
        news: Option<PathBuf>,
        /// 서명할 열쇠가 든 키체인의 계정. 시험할 때만 바꾼다.
        #[arg(long, default_value = "doocom-office", requires = "news")]
        account: String,
        /// 파일을 둘 폴더. dist가 아니면 시험용으로 보아 버전 태그를 따지지 않는다. 올릴 파일을 시험용이 덮지 않게 한다.
        #[arg(long, default_value = "dist")]
        out: PathBuf,
    },
    /// 이미 만든 dmg의 새 판 목록만 다시 만든다(dmg의 옆에). 게시한 목록이 틀렸을 때 쓴다. `dmg`로 고치면 dmg가 새로 만들어져, 게시한 dmg와 서명이 어긋난다.
    Feed {
        /// 게시한 릴리스에서 받은 dmg
        dmg: PathBuf,
        /// 바뀐 점(마크다운)
        #[arg(long)]
        news: PathBuf,
        /// 서명할 열쇠가 든 키체인의 계정. 시험할 때만 바꾼다.
        #[arg(long, default_value = "doocom-office")]
        account: String,
    },
    /// dmg와 목록을 앱이 스스로 받아들일지 서명과 앱 ID와 버전과 받는 주소를 본다. 버전과 주소는 지금 brand.toml의 것이어야 한다.
    CheckFeed {
        dmg: PathBuf,
        feed: PathBuf,
        /// 이미 설치된 앞 버전의 앱. 주면 그 앱의 열쇠와 앱 ID로도 본다.
        #[arg(long)]
        by: Option<PathBuf>,
    },
    /// 창 없이 도는 화면·입력 시험을 돌린다.
    MacTest {
        /// 시험을 기계 여럿에 나눌 때 이 기계의 몫. 1/2과 2/2를 합치면 전부다.
        #[arg(long, default_value = "1/1")]
        part: bundle::Part,
        /// `test-engine`이 채운 폴더의 엔진을 쓴다. 없으면 엔진부터 빌드한다.
        #[arg(long)]
        engine: Option<PathBuf>,
    },
    /// 화면 시험이 쓸 엔진을 빌드해 폴더에 담는다. 온전한 것이 이미 있으면 빌드하지 않는다. GitHub의 검사가 저장해 두고 쓴다.
    TestEngine { folder: PathBuf },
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
        Command::Dmg { news, account, out } => package::package(news.as_deref(), &account, &out),
        Command::Feed { dmg, news, account } => package::relist(&dmg, &news, &account),
        Command::CheckFeed { dmg, feed, by } => package::check_feed(&dmg, &feed, by.as_deref()),
        Command::MacTest { part, engine } => bundle::test(part, engine.as_deref()),
        Command::TestEngine { folder } => bundle::keep_engine(&folder),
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
