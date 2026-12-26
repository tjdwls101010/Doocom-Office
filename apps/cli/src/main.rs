//! `doocom` 명령. 인자를 해석하고 `engine`을 불러 결과를 JSON으로 내보낸다. 무엇을 어떻게 할지는 여기서 정하지 않는다.

mod bridge;
mod extract;
mod help;
mod output;

use clap::{CommandFactory, Parser, Subcommand};
use doocom_engine::{
    CommandError, FileFormat, Part, Password, SaveError, Scope, Script, ScriptError, Session, Summary, View, areas,
    commands,
};
use doocom_fonts::Fonts;
use output::Failure;
use serde_json::{Map, Value, json};
use std::{io::Read, path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(
    name = "doocom",
    version = output::version(),
    about = "한글 문서(hwp, hwpx)를 읽고 고친다. 원본에서 건드리지 않은 부분은 바이트 그대로 남는다.",
    after_help = help::MAP,
    // 폭에 맞춰 접으면 문단이 줄마다 끊겨, 줄 단위로 찾는 쪽이 조각을 얻는다.
    term_width = 0
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 두컴오피스가 띄운 AI에게 열린 문서를 이어 준다. 앱이 띄우며 사람이 부를 일은 없다.
    #[command(hide = true)]
    Mcp {
        /// 도구를 부르기 전에 묻는 말 하나에 답한다. 열린 문서의 도구만 허락한다.
        #[arg(long)]
        gate: bool,
    },
    /// 문서를 바꾸지 않고 들여다본다. --part 없이 부르면 요약만 준다.
    #[command(after_help = help::inspect())]
    Inspect(Inspect),
    /// 문서를 고치는 명령들을 영역으로 묶어 보인다. 이름을 주면 그 명령의 인자 스키마와 예와 자주 나는 실패를 준다.
    Commands {
        /// 명령의 이름. 예: table.create
        name: Option<String>,
        /// 이름과 설명에 이 말이 든 명령과 그 설명만
        #[arg(long, value_name = "말")]
        search: Option<String>,
        /// 이 명령의 스키마에서 줄여 적은 묶음 하나를 모두 펼친다. 예: doocom commands char.format --expand CharFormat
        #[arg(long, value_name = "묶음", requires = "name")]
        expand: Option<String>,
    },
    /// 스크립트의 명령들을 한 묶음으로 실행한다. 하나라도 실패하면 아무것도 저장하지 않는다.
    #[command(after_help = help::run())]
    Run {
        /// 고칠 문서. 새 문서를 만들려면 대신 --new를 쓴다.
        #[arg(conflicts_with_all = ["new", "open"])]
        file: Option<PathBuf>,
        /// 빈 문서에서 시작한다. --out의 확장자가 형식을 정한다.
        #[arg(long, conflicts_with_all = ["in_place", "password_env", "password_file", "open"])]
        new: bool,
        #[command(flatten)]
        open: Opened,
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
        #[arg(long, help = help::full())]
        full: bool,
    },
    /// 쪽을 PNG 그림으로 만든다. 고친 결과가 어떻게 보이는지 눈으로 확인할 때 쓴다.
    #[command(after_help = help::RENDER)]
    Render {
        /// 그릴 문서
        #[arg(required_unless_present = "open", conflicts_with = "open")]
        file: Option<PathBuf>,
        #[command(flatten)]
        open: Opened,
        #[command(flatten)]
        secret: Secret,
        /// 만들 쪽. 예: 1-3,7. 없으면 모든 쪽이다.
        #[arg(long)]
        pages: Option<PageRanges>,
        /// 그림을 둘 폴더. 없으면 만든다. 파일의 이름은 문서이름-003.png 꼴이다.
        #[arg(long)]
        out: PathBuf,
        /// 1인치의 점 수
        #[arg(long, default_value_t = 144, value_parser = dpi)]
        dpi: u16,
        /// 같은 이름의 파일이 있어도 덮어쓴다.
        #[arg(long)]
        overwrite: bool,
    },
    /// 문서에 든 그림을 넣은 그대로의 파일로 꺼낸다.
    #[command(after_help = help::EXTRACT)]
    Extract(extract::Extract),
    /// 문서를 다른 형식의 새 파일로 만든다: hwp, hwpx, pdf, md, txt.
    #[command(after_help = help::CONVERT)]
    Convert {
        /// 원본 문서
        input: PathBuf,
        /// 만들 파일
        output: PathBuf,
        #[command(flatten)]
        secret: Secret,
        /// OUTPUT이 이미 있어도 덮어쓴다.
        #[arg(long)]
        overwrite: bool,
        /// 옮기지 못하는 것이 있어도 만든다. 무엇인지는 이 옵션 없이 실행하면 알려 준다.
        #[arg(long)]
        allow_loss: bool,
    },
}

/// `1-3,7` 꼴의 쪽들
#[derive(Clone)]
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
    /// 볼 문서
    #[arg(required_unless_present = "open", conflicts_with = "open")]
    file: Option<PathBuf>,
    #[command(flatten)]
    open: Opened,
    #[command(flatten)]
    secret: Secret,
    /// 볼 부분. 아래의 범위만 주면 text다.
    #[arg(long, value_parser = part)]
    part: Option<Part>,
    #[arg(long, value_name = "주소", help = help::narrowing("--at", "이 주소와 거기 든 것만. s1(구역), s1/p12(문단), s1/p12/t1(표나 개체), s1/p12/t1/r2c3(칸)"))]
    at: Option<Scope>,
    #[arg(long, value_name = "쪽", help = help::narrowing("--pages", "이 쪽에 보이는 것만. 예: 1-3,7"))]
    pages: Option<PageRanges>,
    #[arg(long, value_name = "말", help = help::narrowing("--query", "이 말이 든 문단, 제목, 칸, 스타일만. 대소문자를 가린다"))]
    query: Option<String>,
    /// 앞 결과의 next. 거기서부터 이어 읽는다.
    #[arg(long, value_name = "토큰")]
    cursor: Option<String>,
    #[arg(long, value_name = "수", value_parser = limit, help = help::limits())]
    limit: Option<usize>,
}

fn part(name: &str) -> Result<Part, String> {
    let known = || Part::ALL.map(Part::name).join(", ");
    let found = Part::ALL.into_iter().find(|part| part.name() == name);
    found.ok_or_else(|| format!("쓸 수 있는 것: {}", known()))
}

fn dpi(text: &str) -> Result<u16, String> {
    let number = text.parse().ok().filter(|number| *number > 0);
    number.ok_or_else(|| format!("1부터 {}까지의 수를 적는다", u16::MAX))
}

fn limit(text: &str) -> Result<usize, String> {
    let number = text.parse().ok().filter(|number| *number > 0);
    number.ok_or_else(|| "1부터의 수를 적는다".to_owned())
}

/// 파일 대신 두컴오피스에 열려 있는 문서
#[derive(clap::Args)]
struct Opened {
    /// 두컴오피스에 열린 문서. 하나면 이름 생략
    #[arg(long, value_name = "이름", num_args = 0..=1, conflicts_with_all = ["password_env", "password_file"])]
    open: Option<Option<String>>,
}

/// 명령이 볼 문서
enum Source {
    File(PathBuf),
    /// 앱에 열린 문서. 이름을 적지 않았으면 `None`이다.
    Open(Option<String>),
}

impl Source {
    fn of(file: Option<PathBuf>, open: Opened) -> Option<Source> {
        open.open.map(Source::Open).or(file.map(Source::File))
    }

    /// 다른 명령에 이 문서를 줄 때 적는 말
    fn told(&self) -> String {
        match self {
            Source::File(file) => output::quoted(file),
            Source::Open(Some(name)) => format!("--open {}", output::quoted(std::path::Path::new(name))),
            Source::Open(None) => "--open".into(),
        }
    }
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
#[group(multiple = false)]
struct Target {
    /// 결과를 저장할 새 파일. 확장자(.hwp, .hwpx)가 형식을 정한다.
    #[arg(long)]
    out: Option<PathBuf>,
    /// 원본에 저장한다.
    #[arg(long)]
    in_place: bool,
    /// 실행만 해 보고 저장하지 않는다.
    #[arg(long)]
    dry_run: bool,
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        // 도움말과 버전은 오류가 아니다.
        Err(help) if !help.use_stderr() => {
            output::say(&help.to_string());
            return ExitCode::SUCCESS;
        }
        Err(error) => return output::finish(Err(Failure::usage(wrong_arguments(&error)))),
    };
    output::finish(match cli.command {
        Command::Mcp { gate } => return mcp(gate),
        Command::Inspect(args) => inspect(args),
        Command::Commands { name, search, expand } => list_commands(name, search, expand),
        Command::Run {
            file,
            new,
            open,
            secret,
            script,
            target,
            overwrite,
            allow_loss,
            full,
        } => {
            let source = Source::of(file, open);
            let has_target = target.out.is_some() || target.in_place || target.dry_run;
            match source {
                None if !new => Err(Failure::usage(
                    "고칠 문서 FILE이나 앱에 열린 문서 --open, 빈 문서에서 시작하는 --new 가운데 하나를 준다".into(),
                )),
                Some(Source::Open(name)) if !target.dry_run => match has_target {
                    true => Err(Failure::usage(
                        "--open은 열린 문서에 넣고 저장하지 않는다. 저장은 사람이 앱에서 한다. --out과 --in-place를 빼거나, 해 보기만 하려면 --dry-run을 준다".into(),
                    )),
                    false => bridge::run(name.as_deref(), &script, full),
                },
                _ if !has_target => Err(Failure::usage(
                    "결과를 둘 곳을 정한다: --out 새파일, --in-place(원본에 저장), --dry-run(저장하지 않음) 가운데 하나".into(),
                )),
                source => run(source.as_ref(), &secret, &script, target, (overwrite, allow_loss, full)),
            }
        }
        Command::Render {
            file,
            open,
            secret,
            pages,
            out,
            dpi,
            overwrite,
        } => Source::of(file, open)
            .ok_or_else(no_document)
            .and_then(|source| render(source, &secret, pages, &out, dpi, overwrite)),
        Command::Extract(args) => extract::extract(&args),
        Command::Convert {
            input,
            output,
            secret,
            overwrite,
            allow_loss,
        } => convert(&input, &output, &secret, overwrite, allow_loss),
    })
}

/// 다른 명령과 달리 표준 입출력으로 규격의 말을 주고받는다.
fn mcp(gate: bool) -> ExitCode {
    let (input, output) = (std::io::stdin(), std::io::stdout().lock());
    let served = match (gate, std::env::var("DOOCOM_SOCKET"), std::env::var("DOOCOM_KEY")) {
        (true, ..) => doocom_assist::gate(input, output),
        (false, Ok(socket), Ok(key)) => doocom_assist::serve(input, output, &socket, &key),
        _ => {
            return output::finish(Err(Failure::usage(
                "두컴오피스가 AI를 띄울 때 쓰는 명령이다. 파일을 읽고 고치려면 inspect와 run을 쓴다".into(),
            )));
        }
    };
    match served {
        Ok(()) => ExitCode::SUCCESS,
        // 부른 쪽이 먼저 닫은 것이다. 알릴 곳이 없다.
        Err(_) => ExitCode::FAILURE,
    }
}

/// 틀린 인자와, 그 명령의 도움말을 부르는 법
fn wrong_arguments(error: &clap::Error) -> String {
    let given = std::env::args().nth(1).unwrap_or_default();
    let known = Cli::command().find_subcommand(&given).is_some();
    let command = if known { format!("{given} ") } else { String::new() };
    let shown = Cli::command();
    let shown = shown.get_subcommands().filter(|own| !own.is_hide_set());
    format!(
        "{}. 쓰는 법은 `doocom {command}--help`에 있다",
        output::wrong_argument(error, shown.map(clap::Command::get_name))
    )
}

fn fonts() -> Result<Fonts, Failure> {
    Fonts::installed().map_err(|error| Failure::run(error.to_string()))
}

fn open(file: &std::path::Path, secret: &Secret) -> Result<Session, Failure> {
    let password = secret.read()?;
    Session::open(file, password.as_ref(), fonts()?).map_err(|error| Failure::open(file, &error))
}

/// 파일이나 앱에 열린 문서를 연다. 이름을 적지 않은 열린 문서는 어느 것이었는지 함께 준다.
fn open_source(source: Source, secret: &Secret) -> Result<bridge::Found, Failure> {
    match source {
        Source::File(file) => Ok(bridge::Found::One(Box::new(open(&file, secret)?), Source::File(file))),
        Source::Open(name) => bridge::open(name.as_deref()),
    }
}

fn open_one(source: Source, secret: &Secret) -> Result<(Session, Source), Failure> {
    match open_source(source, secret)? {
        bridge::Found::One(session, source) => Ok((*session, source)),
        bridge::Found::Many(all) => Err(bridge::choose(&all)),
    }
}

fn no_document() -> Failure {
    Failure::usage("볼 문서 FILE이나, 앱에 열린 문서 --open을 준다".into())
}

fn inspect(args: Inspect) -> Result<Value, Failure> {
    let view = View {
        at: args.at,
        pages: args.pages.map_or(vec![], |PageRanges(pages)| pages),
        query: args.query,
        cursor: args.cursor,
        limit: args.limit,
    };
    // 볼 곳을 정했으면 요약이 아니라 글을 보려는 것이다.
    let narrowed = view.at.is_some()
        || !view.pages.is_empty()
        || view.query.is_some()
        || view.cursor.is_some()
        || view.limit.is_some();
    let part = args.part.or(narrowed.then_some(Part::Text));
    let wrong = |error: CommandError| match error {
        CommandError::BadParams(_) => Failure::usage(error.to_string()),
        _ => Failure::run(error.to_string()),
    };
    if let Some(part) = part {
        view.fits(part).map_err(wrong)?;
    }
    let source = Source::of(args.file, args.open).ok_or_else(no_document)?;
    if part == Some(Part::Check) && matches!(source, Source::Open(_)) {
        return Err(Failure::usage(
            "check는 저장한 파일의 구조를 보는 것이라 --open과 함께 쓰지 못한다. 저장한 파일을 준다".into(),
        ));
    }
    let (mut session, source) = match open_source(source, &args.secret)? {
        bridge::Found::One(session, source) => (session, source),
        bridge::Found::Many(all) => return Ok(json!({ "open": all, "next": "doocom inspect --open 이름" })),
    };
    let Some(part) = part else {
        let summary = session.summary();
        let next = what_next(&mut session, &source, &summary);
        let mut summary = output::value(summary)?;
        summary["next"] = json!(next);
        return Ok(summary);
    };
    let file = match &source {
        Source::File(file) => file.clone(),
        Source::Open(name) => name.clone().unwrap_or_default().into(),
    };
    session.inspect(part, &view, &file).map_err(wrong)
}

/// 이 문서에 있는 것을 보는 명령들
fn what_next(session: &mut Session, source: &Source, summary: &Summary) -> Vec<String> {
    let file = source.told();
    let mut out = vec![];
    if !session.outline().is_empty() {
        out.push(format!(
            "doocom inspect {file} --part outline  (제목으로 짜임새를 본다)"
        ));
    }
    out.push(format!(
        "doocom inspect {file} --part text  (글과 주소를 차례로 읽는다)"
    ));
    out.push(format!("doocom inspect {file} --query 말  (그 말이 든 문단을 찾는다)"));
    let kinds = &summary.objects;
    if kinds.contains_key("table") {
        out.push(format!(
            "doocom inspect {file} --part tables  (표마다 칸의 주소와 글. 빈칸도 나온다)"
        ));
    }
    let elsewhere = ["table", "note", "header_footer", "field", "form", "bookmark"];
    if kinds.keys().any(|kind| !elsewhere.contains(kind)) {
        out.push(format!(
            "doocom inspect {file} --part objects  (그림, 도형, 수식의 주소와 크기)"
        ));
    }
    out
}

fn list_commands(name: Option<String>, search: Option<String>, expand: Option<String>) -> Result<Value, Failure> {
    if let Some(name) = name {
        let known: Vec<&str> = commands().iter().map(|c| c.id).collect();
        let command = commands()
            .iter()
            .find(|c| c.id == name)
            .ok_or_else(|| Failure::usage(format!("`{name}`라는 명령은 없다. 있는 명령: {}", known.join(", "))))?;
        let how = |name: &str| format!("doocom commands {} --expand {name}", command.id);
        if let Some(wanted) = expand {
            return command.expanded(&wanted, &how).map_err(Failure::usage);
        }
        let example: Value = serde_json::from_str(command.example).unwrap_or_default();
        return Ok(json!({
            "id": command.id,
            "title": command.title,
            "description": command.description,
            "params": command.params(&how),
            "example": { "do": command.id, "with": example },
            "failures": command.failures
        }));
    }
    let Some(search) = search else {
        let areas = areas().iter().map(|(area, about)| {
            let inside = commands().iter().filter(|own| own.id.split('.').next() == Some(*area));
            let inside: Map<String, Value> = inside.map(|own| (own.id.to_owned(), json!(own.title))).collect();
            json!({ "area": area, "about": about, "commands": inside })
        });
        return Ok(json!({ "areas": areas.collect::<Vec<_>>(), "next": "doocom commands ID" }));
    };
    let has = |own: &str| own.contains(&search[..]);
    let matching = commands()
        .iter()
        // 인자의 영어 이름(template, find)으로도 찾는다.
        .filter(|own| [own.id, own.title, own.description, own.example].into_iter().any(has));
    let list: Vec<Value> = matching
        .map(|own| json!({ "id": own.id, "title": own.title, "description": own.description }))
        .collect();
    if list.is_empty() {
        return Ok(json!({
            "commands": list,
            "note": "이 말이 이름이나 설명에 든 명령이 없다. 다른 말로 찾거나, `doocom commands`로 모든 명령을 영역별로 본다"
        }));
    }
    Ok(json!({ "commands": list, "next": "doocom commands ID" }))
}

/// `source`가 없으면 새 문서다. 열린 문서는 해 보기만 할 때 이리로 온다.
fn run(
    source: Option<&Source>,
    secret: &Secret,
    script: &str,
    target: Target,
    (overwrite, allow_loss, full): (bool, bool, bool),
) -> Result<Value, Failure> {
    let format = target.out.as_ref().map(|out| {
        FileFormat::of_name(out).ok_or_else(|| {
            Failure::usage(format!(
                "--out {}의 형식을 알 수 없다. 쓸 수 있는 확장자: .hwp, .hwpx. pdf, md, txt는 저장한 뒤 doocom convert로 만든다",
                out.display()
            ))
        })
    });
    let format = format.transpose()?;
    let script = read_script(script, source)?;
    let file = match source {
        Some(Source::File(file)) => Some(file.as_path()),
        _ => None,
    };
    if let (Some(out), Some(file)) = (&target.out, file)
        && is_same_file(out, file)
    {
        return Err(Failure::refused(
            "--out이 원본과 같은 파일이다. 원본에 저장하려면 --in-place를 쓴다".into(),
        ));
    }

    let out = target.out.as_deref().map(whole_path).transpose()?;

    let mut session = match source {
        Some(Source::File(file)) => open(file, secret)?,
        Some(Source::Open(name)) => open_one(Source::Open(name.clone()), secret)?.0,
        None => Session::new(format.unwrap_or(FileFormat::Hwpx), fonts()?),
    };
    let before = session.document().clone();
    let outcome = session.run_script(script).map_err(|error| match &error {
        // 파일이 바뀐 것을 저장하기 전에 알았을 뿐, 저장하다 안 것과 같은 거절이다.
        ScriptError::StaleRevision { .. } | ScriptError::Distribution => Failure::refused(error.to_string()),
        ScriptError::Command {
            command,
            source: CommandError::BadParams(_),
            ..
        } => Failure::usage(format!("{error}. 인자의 뜻은 `doocom commands {command}`에 있다")),
        ScriptError::Command {
            source: CommandError::Unknown { .. },
            ..
        } => Failure::usage(error.to_string()),
        _ => Failure::run(error.to_string()),
    })?;
    let (report, saved) = match &target {
        Target { dry_run: true, .. } => (session.to_bytes().map(|(_, report)| report), Value::Null),
        _ => match &out {
            Some(whole) => (session.save_as(whole, overwrite, allow_loss), json!(target.out)),
            None => (session.save(allow_loss), json!(file)),
        },
    };
    let report = report.map_err(|error| Failure::save(&session, &error))?;
    let mut result = json!({ "saved": saved });
    if !target.dry_run {
        result["rev"] = json!(session.revision());
    }
    if let (Some(result), Value::Object(outcome)) = (result.as_object_mut(), output::value(outcome)?) {
        result.extend(outcome);
    }
    let most = |own: usize| if full { usize::MAX } else { own };
    output::shorten(&mut result, "changed", most(output::MOST_CHANGED));
    let report = session.located_report(&report, &before);
    result["save"] = match source {
        Some(_) => json!({
            "preserved": report.preserved,
            "rewritten": output::first(report.rewritten, most(output::MOST_REWRITTEN)),
            "relined": output::first(report.relined, most(output::MOST_REWRITTEN)),
            "removed": report.removed,
            "lost": report.lost
        }),
        // 새 문서에는 견줄 원본이 없어 모든 문단이 다시 쓴 것으로 나온다.
        None => json!({ "lost": report.lost }),
    };
    Ok(result)
}

/// 스크립트를 읽고, 파일을 열지 않고도 알 수 있는 잘못을 먼저 말한다.
fn read_script(from: &str, source: Option<&Source>) -> Result<Script, Failure> {
    let text = if from == "-" {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text).map(|_| text)
    } else {
        std::fs::read_to_string(from)
    };
    let text = text.map_err(|error| Failure::usage(format!("스크립트 {from}를 읽지 못했다: {error}")))?;
    // 배열을 객체의 필드 목록으로 읽어 보려다 나는 오류는 무엇이 틀렸는지 말해 주지 않는다.
    if text.trim_start().starts_with('[') {
        let message =
            "스크립트의 맨 위는 명령의 배열이 아니라 {\"ops\": [명령, …]}이다. 있는 문서를 고치면 rev도 함께 적는다";
        return Err(Failure::usage(message.into()));
    }
    let mut script: Script = serde_json::from_str(&text).map_err(|error| {
        Failure::usage(format!(
            "스크립트의 꼴이 틀렸다: {}. 꼴과 예는 `doocom run --help`에 있다",
            doocom_engine::wrong_json(&error)
        ))
    })?;
    match (source, &script.rev) {
        (Some(source), None) => {
            return Err(Failure::usage(format!(
                "{}. `doocom inspect {}`가 준다",
                ScriptError::NoRevision,
                source.told()
            )));
        }
        (None, Some(_)) => return Err(Failure::usage(ScriptError::NewDocument.to_string())),
        _ => {}
    }
    if from != "-"
        && let Some(folder) = std::path::Path::new(from).parent()
    {
        script.find_files_in(folder);
    }
    Ok(script)
}

#[cfg(target_os = "macos")]
fn render(
    source: Source,
    secret: &Secret,
    pages: Option<PageRanges>,
    out: &std::path::Path,
    dpi: u16,
    overwrite: bool,
) -> Result<Value, Failure> {
    let (mut session, source) = open_one(source, secret)?;
    let file = match source {
        Source::File(file) => file,
        Source::Open(name) => name.unwrap_or_default().into(),
    };
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    let pages = pages.map_or(vec![], |PageRanges(pages)| pages);
    // 없는 쪽을 달라고 했으면 폴더도 만들지 않는다.
    session
        .check_pages(&pages)
        .map_err(|error| Failure::export(&session, &error))?;
    std::fs::create_dir_all(out)
        .map_err(|error| Failure::run(format!("폴더 {}를 만들지 못했다: {error}", out.display())))?;
    let made = session.render_pages(&pages, f64::from(dpi), &whole_path(out)?, &name, overwrite);
    let made = made.map_err(|error| Failure::export(&session, &error))?;
    let made: Vec<Value> = made
        .iter()
        .map(|own| json!({ "page": own.page, "file": out.join(own.file.file_name().unwrap_or_default()) }))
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
    let place = &whole_path(out)?;
    let mut result = json!({ "saved": out });
    match &extension[..] {
        "hwp" | "hwpx" => {
            let report = session.save_as(place, overwrite, allow_loss);
            let report = report.map_err(|error| Failure::save(&session, &error))?;
            result["lost"] = json!(session.located(&report.lost));
            result["rev"] = json!(session.revision());
        }
        "pdf" => {
            export_pdf(&mut session, place, overwrite)?;
            result["pages"] = json!(session.pages().iter().len());
        }
        text => {
            let markdown = text == "md";
            let made = session.export_text(place, markdown, overwrite, allow_loss);
            made.map_err(|error| match error {
                SaveError::WouldLose(_) => Failure::would_lose(session.left_out(markdown)),
                error => Failure::save(&session, &error),
            })?;
            result["lost"] = json!(session.left_out(markdown));
        }
    }
    if session.document().protection.password().is_some() && !extension.starts_with("hwp") {
        result["note"] = json!("원본에는 암호가 걸려 있지만 이 파일에는 암호가 없다");
    }
    Ok(result)
}

/// 저장 잠금은 새 파일을 적힌 경로로 알아본다. 상대 경로면 다른 폴더에서 같은 이름으로 저장하는 명령과 서로를 막는다.
fn whole_path(out: &std::path::Path) -> Result<PathBuf, Failure> {
    let whole = std::path::absolute(out).map_err(|error| Failure::usage(format!("{}: {error}", out.display())))?;
    // 저장하면서 알게 되면 디스크가 빠진 것과 구별하지 못한다.
    match out
        .parent()
        .filter(|_| whole.parent().is_some_and(|folder| !folder.is_dir()))
    {
        Some(folder) => Err(Failure::run(format!(
            "저장할 폴더 {}가 없다. 이름을 확인하거나 `mkdir -p {}`로 만든 뒤 다시 한다",
            folder.display(),
            output::quoted(folder)
        ))),
        None => Ok(whole),
    }
}

fn is_same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

#[cfg(target_os = "macos")]
fn export_pdf(session: &mut Session, out: &std::path::Path, overwrite: bool) -> Result<(), Failure> {
    let made = session.export_pdf(out, overwrite);
    made.map_err(|error| Failure::export(session, &error))
}

#[cfg(not(target_os = "macos"))]
fn render(
    _: Source,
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
