//! `doocom` 명령. 인자를 해석하고 `engine`을 불러 결과를 JSON으로 내보낸다. 무엇을 어떻게 할지는 여기서 정하지 않는다.

mod output;

use clap::{Parser, Subcommand, ValueEnum};
use doocom_engine::{Address, Password, SaveError, Script, Session, commands};
use doocom_fonts::Fonts;
use output::Failure;
use serde_json::{Value, json};
use std::{io::Read, path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(
    name = "doocom",
    version = output::version(),
    about = "한글 문서(hwp, hwpx)를 읽고 고친다. 원본에서 건드리지 않은 부분은 바이트 그대로 남는다.",
    after_help = "\
차례: inspect로 요약과 rev를 받고 → inspect --part text로 고칠 곳의 주소를 찾고 → commands로 명령의 인자를 보고 → run으로 실행하고 → render로 모습을 확인한다.

출력은 언제나 표준 출력의 JSON 하나다. 실패하면 {\"error\": {\"kind\", \"message\"}}이고 종료 코드가 이유를 나눈다.
0 성공 · 1 실행 실패 · 2 인자가 틀림 · 3 저장을 거부함(이미 있는 파일, 밖에서 바뀐 파일, 잃는 것이 있음) · 4 암호가 필요하거나 틀림"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 문서를 바꾸지 않고 들여다본다. --part 없이 부르면 요약만 준다.
    #[command(after_help = INSPECT_HELP)]
    Inspect(Inspect),
    /// 문서를 고치는 명령의 목록. 이름을 주면 그 명령의 인자 스키마와 예를 준다.
    Commands {
        name: Option<String>,
        /// 이름과 설명에 이 말이 든 명령만
        #[arg(long)]
        search: Option<String>,
    },
    /// 스크립트의 명령들을 한 묶음으로 실행한다. 하나라도 실패하면 아무것도 저장하지 않는다.
    #[command(after_long_help = script_help())]
    Run {
        file: PathBuf,
        #[command(flatten)]
        secret: Secret,
        /// 스크립트 파일. `-`면 표준 입력에서 읽는다.
        #[arg(long)]
        script: String,
        #[command(flatten)]
        target: Target,
        /// --out의 파일이 이미 있어도 덮어쓴다.
        #[arg(long, requires = "out")]
        overwrite: bool,
        /// 저장하면 잃는 것이 있어도 저장한다. 무엇을 잃는지는 이 옵션 없이 실행하면 알려 준다.
        #[arg(long)]
        allow_loss: bool,
    },
    /// 쪽을 PNG 그림으로 만든다. 고친 결과가 어떻게 보이는지 눈으로 확인할 때 쓴다.
    Render {
        file: PathBuf,
        #[command(flatten)]
        secret: Secret,
        /// 만들 쪽. 예: 1-3,7. 없으면 모든 쪽이다.
        #[arg(long)]
        pages: Option<PageRanges>,
        /// 그림을 둘 폴더. 없으면 만든다. 파일의 이름은 문서이름-003.png 꼴이다.
        #[arg(long)]
        out: PathBuf,
        /// 1인치의 점 수
        #[arg(long, default_value_t = 144)]
        dpi: u16,
        /// 같은 이름의 파일이 있어도 덮어쓴다.
        #[arg(long)]
        overwrite: bool,
    },
    /// 문서를 다른 형식의 새 파일로 만든다: hwp, hwpx, pdf, md, txt.
    #[command(
        after_help = "OUT의 확장자가 형식을 정한다. 옮기지 못하는 것이 있으면 만들지 않고 무엇인지 알려 준다. 그래도 되면 --allow-loss를 붙인다. md와 txt는 글과 표만 담으므로 글자의 꾸밈은 말없이 빠지고, 그림이나 도형은 옮기지 못하는 것으로 알린다. 암호 문서를 hwp나 hwpx로 바꾸면 같은 암호가 걸리고, pdf·md·txt에는 암호가 걸리지 않는다. 배포용 문서는 거절한다."
    )]
    Convert {
        /// 원본 문서
        input: PathBuf,
        /// 만들 파일
        output: PathBuf,
        #[command(flatten)]
        secret: Secret,
        /// OUT이 이미 있어도 덮어쓴다.
        #[arg(long)]
        overwrite: bool,
        /// 옮기지 못하는 것이 있어도 만든다. 무엇인지는 이 옵션 없이 실행하면 알려 준다.
        #[arg(long)]
        allow_loss: bool,
    },
}

/// `1-3,7` 꼴의 쪽들
#[derive(Clone)]
#[cfg_attr(not(target_os = "macos"), expect(dead_code, reason = "쪽은 macOS에서만 그린다"))]
struct PageRanges(Vec<usize>);

impl std::str::FromStr for PageRanges {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        const MOST: usize = 10_000;
        let wrong = |part: &str| format!("`{part}`는 쪽이 아니다. 1-3,7처럼 적는다");
        let mut out = vec![];
        for part in text.split(',') {
            let (from, to) = part.split_once('-').unwrap_or((part, part));
            let number = |text: &str| {
                text.trim()
                    .parse::<usize>()
                    .ok()
                    .filter(|page| (1..=MOST).contains(page))
            };
            let (Some(from), Some(to)) = (number(from), number(to)) else {
                return Err(wrong(part));
            };
            if from > to {
                return Err(wrong(part));
            }
            out.extend(from..=to);
        }
        Ok(PageRanges(out))
    }
}

#[derive(clap::Args)]
struct Inspect {
    file: PathBuf,
    #[command(flatten)]
    secret: Secret,
    /// 볼 것
    #[arg(long, value_enum)]
    part: Option<Part>,
    /// 이 문단 하나만 본다. 예: s1/p12
    #[arg(long, conflicts_with_all = ["cursor", "query"])]
    at: Option<Address>,
    /// 이 말이 든 문단만 본다.
    #[arg(long)]
    query: Option<String>,
    /// 앞 결과의 next. 거기서부터 이어 읽는다.
    #[arg(long)]
    cursor: Option<Address>,
    /// 한 번에 볼 문단의 수
    #[arg(long, default_value_t = 100)]
    limit: usize,
}

/// 암호를 명령줄에 바로 쓰게 하지 않는다. 다른 프로그램이 실행 중인 명령을 볼 수 있고 셸의 기록에도 남는다.
#[derive(clap::Args)]
#[group(multiple = false)]
struct Secret {
    /// 문서의 암호가 든 환경 변수의 이름
    #[arg(long, value_name = "이름")]
    password_env: Option<String>,
    /// 문서의 암호가 든 파일. 끝의 줄바꿈은 뺀다.
    #[arg(long, value_name = "파일")]
    password_file: Option<PathBuf>,
}

impl Secret {
    fn read(&self) -> Result<Option<Password>, Failure> {
        if let Some(name) = &self.password_env {
            let text = std::env::var(name);
            let text = text.map_err(|_| Failure::usage(format!("환경 변수 {name}이 없거나 UTF-8이 아니다")))?;
            return Ok(Some(Password::new(text)));
        }
        let Some(path) = &self.password_file else {
            return Ok(None);
        };
        let text = std::fs::read_to_string(path);
        let text =
            text.map_err(|error| Failure::usage(format!("암호 파일 {}을 읽지 못했다: {error}", path.display())))?;
        Ok(Some(Password::new(text.trim_end_matches(['\r', '\n']))))
    }
}

#[derive(clap::Args)]
#[group(required = true, multiple = false)]
struct Target {
    /// 결과를 저장할 새 파일. 확장자가 hwp나 hwpx면 그 형식으로 쓴다.
    #[arg(long)]
    out: Option<PathBuf>,
    /// 원본에 저장한다.
    #[arg(long)]
    in_place: bool,
    /// 실행만 해 보고 저장하지 않는다.
    #[arg(long)]
    dry_run: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum Part {
    /// 글과 주소. 표 칸과 글상자 안의 글까지
    Text,
}

const INSPECT_HELP: &str = "\
주소: s1/p12는 첫 구역의 12번째 문단, s1/p12@5는 그 문단의 다섯 글자 뒤다. 글자 자리만 0부터 UTF-16 단위로 세고 나머지는 1부터 센다. 모든 출력과 명령이 같은 꼴을 쓴다.

표·글상자·각주 안의 글은 그것이 놓인 문단에서 이어 적는다. s1/p12/t1/r2c3/p1은 그 문단에 든 첫 표의 2행 3열 칸의 첫 문단이다. 행과 열은 화면에 보이는 대로이고, 합친 칸은 덮는 자리 어디로 불러도 된다. 표는 t, 그림·글상자·도형은 o, 수식은 e, 각주·미주는 n, 머리말·꼬리말은 h, 바탕쪽은 m, 글을 품은 다른 것은 x다. 캡션은 s1/p12/t1/caption/p1, 묶인 도형의 둘째 글상자는 s1/p12/o1/b2/p1, 첫 구역의 둘째 바탕쪽은 s1/p1/m1/b2/p1이다.

--part text의 text는 글자 자리와 맞게 적는다. 표·그림·구역 정보 같은 컨트롤은 U+FFFC 한 글자, 문단 안의 줄 나눔은 U+2028이다. 첫 문단의 글은 보통 U+FFFC 뒤에서 시작한다.

예: doocom inspect 보고서.hwpx --part text --query 예산";

fn script_help() -> String {
    let schema = schemars::schema_for!(Script);
    let schema = serde_json::to_string_pretty(&schema).unwrap_or_default();
    let known: Vec<String> = commands().iter().map(|c| format!("  {}  {}", c.id, c.title)).collect();
    let example = json!({
        "rev": "inspect가 준 rev",
        "ops": commands().iter().filter_map(|c| Some(json!({ "do": c.id, "with": serde_json::from_str::<Value>(c.example).ok()? }))).collect::<Vec<_>>()
    });
    format!(
        "주소는 모두 문서를 연 시점의 것이다. 앞 명령이 문단을 늘리거나 줄여도 다시 계산하지 말고 inspect가 준 주소를 그대로 쓴다. 앞 명령이 지운 곳을 가리키면 전체가 실패한다.\n\n쓸 수 있는 명령 (인자는 `doocom commands 이름`):\n{}\n\n스크립트의 예:\n{example:#}\n\n스크립트의 스키마:\n{schema}",
        known.join("\n")
    )
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        // 도움말과 버전은 오류가 아니다.
        Err(help) if !help.use_stderr() => {
            print!("{help}");
            return ExitCode::SUCCESS;
        }
        Err(error) => return output::finish(Err(Failure::usage(error.to_string()))),
    };
    output::finish(match cli.command {
        Command::Inspect(args) => inspect(args),
        Command::Commands { name, search } => list_commands(name, search),
        Command::Run {
            file,
            secret,
            script,
            target,
            overwrite,
            allow_loss,
        } => run(&file, &secret, &script, target, overwrite, allow_loss),
        Command::Render {
            file,
            secret,
            pages,
            out,
            dpi,
            overwrite,
        } => render(&file, &secret, pages, &out, dpi, overwrite),
        Command::Convert {
            input,
            output,
            secret,
            overwrite,
            allow_loss,
        } => convert(&input, &output, &secret, overwrite, allow_loss),
    })
}

fn open(file: &std::path::Path, secret: &Secret) -> Result<Session, Failure> {
    let password = secret.read()?;
    let fonts = Fonts::installed().map_err(|error| Failure::run(error.to_string()))?;
    Session::open(file, password.as_ref(), fonts).map_err(|error| Failure::open(file, &error))
}

fn inspect(args: Inspect) -> Result<Value, Failure> {
    let Inspect {
        file,
        secret,
        part,
        at,
        query,
        cursor,
        limit,
    } = args;
    // 볼 곳을 정했으면 요약이 아니라 글을 보려는 것이다.
    let wants_text = part.is_some() || at.is_some() || query.is_some() || cursor.is_some();
    let mut session = open(&file, &secret)?;
    if !wants_text {
        let mut summary = output::value(session.summary())?;
        summary["next"] = json!("doocom inspect FILE --part text");
        return Ok(summary);
    }
    let only = at.is_some();
    let (from, limit) = if only { (at, 1) } else { (cursor, limit) };
    let text = session.text(from.as_ref(), limit, query.as_deref());
    let mut text = output::value(text.map_err(|error| Failure::run(error.to_string()))?)?;
    if only {
        // --at은 한 문단만 보는 것이라 이어 읽을 곳이 없다.
        text["next"] = Value::Null;
    }
    Ok(text)
}

fn list_commands(name: Option<String>, search: Option<String>) -> Result<Value, Failure> {
    if let Some(name) = name {
        let known: Vec<&str> = commands().iter().map(|c| c.id).collect();
        let command = commands()
            .iter()
            .find(|c| c.id == name)
            .ok_or_else(|| Failure::usage(format!("`{name}`라는 명령은 없다. 있는 명령: {}", known.join(", "))))?;
        let example: Value = serde_json::from_str(command.example).unwrap_or_default();
        return Ok(json!({
            "id": command.id,
            "title": command.title,
            "description": command.description,
            "params": command.schema(),
            "example": { "do": command.id, "with": example }
        }));
    }
    let matching = commands().iter().filter(|c| {
        search.as_ref().is_none_or(|s| {
            [c.id, c.title, c.description]
                .iter()
                .any(|text| text.contains(s.as_str()))
        })
    });
    let list: Vec<Value> = matching
        .map(|c| json!({ "id": c.id, "title": c.title, "description": c.description }))
        .collect();
    Ok(json!({ "commands": list, "next": "doocom commands ID" }))
}

fn run(
    file: &std::path::Path,
    secret: &Secret,
    script: &str,
    target: Target,
    overwrite: bool,
    allow_loss: bool,
) -> Result<Value, Failure> {
    let text = if script == "-" {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text).map(|_| text)
    } else {
        std::fs::read_to_string(script)
    };
    let text = text.map_err(|error| Failure::usage(format!("스크립트 {script}를 읽지 못했다: {error}")))?;
    let script: Script = serde_json::from_str(&text).map_err(|error| {
        Failure::usage(format!(
            "스크립트의 꼴이 틀렸다: {error}. 꼴과 예는 `doocom run --help`에 있다"
        ))
    })?;
    if target.out.as_ref().is_some_and(|out| is_same_file(out, file)) {
        return Err(Failure::refused(
            "--out이 원본과 같은 파일이다. 원본에 저장하려면 --in-place를 쓴다".into(),
        ));
    }

    let mut session = open(file, secret)?;
    let outcome = session
        .run_script(script)
        .map_err(|error| Failure::run(error.to_string()))?;
    let mut result = output::value(outcome)?;
    let (report, saved) = match &target {
        Target { dry_run: true, .. } => (session.to_bytes().map(|(_, report)| report), Value::Null),
        Target { out: Some(out), .. } => (session.save_as(out, overwrite, allow_loss), json!(out)),
        _ => (session.save(allow_loss), json!(file)),
    };
    let report = report.map_err(|error| Failure::save(&error))?;
    result["saved"] = saved;
    if !target.dry_run {
        result["rev"] = json!(session.revision());
    }
    result["save"] = json!({
        "preserved": report.preserved,
        "rewritten": report.rewritten,
        "removed": report.removed,
        "lost": report.lost
    });
    Ok(result)
}

#[cfg(target_os = "macos")]
fn render(
    file: &std::path::Path,
    secret: &Secret,
    pages: Option<PageRanges>,
    out: &std::path::Path,
    dpi: u16,
    overwrite: bool,
) -> Result<Value, Failure> {
    let mut session = open(file, secret)?;
    std::fs::create_dir_all(out)
        .map_err(|error| Failure::run(format!("폴더 {}를 만들지 못했다: {error}", out.display())))?;
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    let pages = pages.map_or(vec![], |PageRanges(pages)| pages);
    let made = session.render_pages(&pages, f64::from(dpi), out, &name, overwrite);
    let made = made.map_err(|error| Failure::export(&error))?;
    let made: Vec<Value> = made
        .iter()
        .map(|own| json!({ "page": own.page, "file": own.file }))
        .collect();
    Ok(json!({ "pages": session.pages().iter().len(), "rendered": made }))
}

fn convert(
    input: &std::path::Path,
    out: &std::path::Path,
    secret: &Secret,
    overwrite: bool,
    allow_loss: bool,
) -> Result<Value, Failure> {
    let extension = out.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if !["hwp", "hwpx", "pdf", "md", "txt"].contains(&&extension[..]) {
        return Err(Failure::usage(format!(
            "{}의 형식으로는 만들지 못한다. 쓸 수 있는 확장자: .hwp, .hwpx, .pdf, .md, .txt",
            out.display()
        )));
    }
    if is_same_file(input, out) {
        return Err(Failure::refused(
            "만들 파일이 원본과 같은 파일이다. 다른 이름을 준다".into(),
        ));
    }
    let mut session = open(input, secret)?;
    let refused = |error: SaveError| Failure::save(&error);
    let mut result = json!({ "saved": out });
    match &extension[..] {
        "hwp" | "hwpx" => {
            let report = session.save_as(out, overwrite, allow_loss).map_err(refused)?;
            result["lost"] = json!(report.lost);
            result["rev"] = json!(session.revision());
        }
        "pdf" => {
            export_pdf(&mut session, out, overwrite)?;
            result["pages"] = json!(session.pages().iter().len());
        }
        text => {
            let left_out = session.export_text(out, text == "md", overwrite, allow_loss);
            result["lost"] = json!(left_out.map_err(refused)?);
        }
    }
    if session.document().protection.password().is_some() && !extension.starts_with("hwp") {
        result["note"] = json!("원본에는 암호가 걸려 있지만 이 파일에는 암호가 없다");
    }
    Ok(result)
}

fn is_same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

#[cfg(target_os = "macos")]
fn export_pdf(session: &mut Session, out: &std::path::Path, overwrite: bool) -> Result<(), Failure> {
    let made = session.export_pdf(out, overwrite);
    made.map_err(|error| Failure::export(&error))
}

#[cfg(not(target_os = "macos"))]
fn render(
    _: &std::path::Path,
    _: &Secret,
    _: Option<PageRanges>,
    _: &std::path::Path,
    _: u16,
    _: bool,
) -> Result<Value, Failure> {
    Err(Failure::run("쪽을 그리는 일은 macOS에서만 한다".into()))
}

#[cfg(not(target_os = "macos"))]
fn export_pdf(_: &mut Session, _: &std::path::Path, _: bool) -> Result<(), Failure> {
    Err(Failure::run("PDF를 만드는 일은 macOS에서만 한다".into()))
}
