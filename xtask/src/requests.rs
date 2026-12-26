//! 두컴 AI에게 진짜 요청을 시켜 보고 기대값을 센다. 요청과 기대값은 `corpus/requests.toml`에 있다.
//!
//! 판정은 AI의 말이 아니라 고친 문서로 한다(`grade`). 바뀌어도 되는 곳 밖의 문단이 하나라도 달라졌는지, 숫자가 말없이 바뀌었는지, 저장한 것을 다시 열면 같은지, 적어 둔 글과 모양이 그 자리에 있는지 본다. 사람에게 보이는 확인할 곳(`review`)과는 다른 길로 세어, 그것이 놓친 것도 잡는다.

mod grade;

use anyhow::{Context, Result, bail};
use clap::Args;
use doocom_assist::{Ask, Choice, Desk, Event, Kind, Mode, Room, Setup, Sight, find, shell_path};
use doocom_engine::{Address, Operation, Session};
use doocom_fonts::Fonts;
use grade::{Given, Outcome, Request, grade, unsaved};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, mpsc::channel},
    time::{Duration, Instant},
};

const LIST: &str = "corpus/requests.toml";
/// 얻은 답과 고친 문서를 남기는 곳
const KEPT: &str = "target/requests";
/// 합격: 고치는 것 25개 가운데 이만큼
const PASSING: usize = 23;

#[derive(Args)]
pub struct RequestsArgs {
    /// 시킬 AI. 없으면 셋 다다. claude, codex, agy
    #[arg(long)]
    agent: Vec<String>,
    /// 이름에 이 말이 든 요청만
    #[arg(long)]
    only: Option<String>,
    /// 한 번에 나란히 시킬 수
    #[arg(long, default_value_t = 3)]
    jobs: usize,
    /// 기본이 아닌 모델
    #[arg(long)]
    model: Option<String>,
    #[arg(long)]
    effort: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    root: PathBuf,
    documents: HashMap<String, Source>,
    request: Vec<Request>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    path: Option<PathBuf>,
    #[serde(default)]
    ops: Vec<Value>,
    /// 앞의 것이 만든 문단들에 이어서 할 것
    #[serde(default)]
    more: Vec<Value>,
}

pub fn run(args: RequestsArgs) -> Result<()> {
    let list: List = toml::from_str(&std::fs::read_to_string(LIST)?).context("요청 묶음의 꼴이 틀렸다")?;
    let chosen: Vec<&Request> = list
        .request
        .iter()
        .filter(|own| args.only.as_ref().is_none_or(|only| own.name.contains(&only[..])))
        .collect();
    if chosen.is_empty() {
        bail!("이름이 맞는 요청이 없다");
    }
    if let Some(name) = args
        .agent
        .iter()
        .find(|name| Kind::ALL.iter().all(|own| own.program() != &name[..]))
    {
        bail!("`{name}`라는 AI는 모른다. claude, codex, agy 가운데 하나다");
    }
    let path = shell_path().context("로그인 셸의 PATH를 읽지 못했다")?;
    let known = |own: &Kind| args.agent.is_empty() || args.agent.iter().any(|name| name == own.program());
    let mut failed = false;
    // 도구가 부를 `doocom`도 지금 코드로 만든다.
    let built = std::process::Command::new(env!("CARGO"))
        .args(["build", "--quiet", "--locked", "--package", "doocom-cli"])
        .status()?;
    if !built.success() {
        bail!("doocom을 빌드하지 못했다");
    }
    for kind in Kind::ALL.into_iter().filter(known) {
        let Some(program) = find(kind, &path) else {
            println!("{}: 이 Mac에 없다", kind.program());
            failed = true;
            continue;
        };
        let (model, effort) = kind.usual();
        let choice = Choice {
            kind,
            program,
            path: Some(path.clone()),
            model: args.model.clone().or(model.map(Into::into)),
            effort: args.effort.clone().or(effort.map(Into::into)),
        };
        let folder = Path::new(KEPT).join(kind.program());
        std::fs::create_dir_all(&folder)?;
        println!("\n== {} ({:?} {:?})", kind.program(), choice.model, choice.effort);
        let queue = Mutex::new(chosen.iter());
        let done = Mutex::new(vec![]);
        std::thread::scope(|scope| {
            for _ in 0..args.jobs.max(1) {
                scope.spawn(|| {
                    while let Some(own) = queue.lock().ok().and_then(|mut own| own.next()) {
                        let outcome = ask(&list, own, &choice, &folder).and_then(|()| regrade(&list, own, &folder));
                        let outcome = outcome.unwrap_or_else(|error| Outcome {
                            name: own.name.clone(),
                            asks: own.only.is_none(),
                            seconds: 0.0,
                            misses: vec![format!("돌리지 못했다: {error:#}")],
                            strays: vec![],
                            figures: vec![],
                            answer: String::new(),
                        });
                        tell(&outcome);
                        if let Ok(mut done) = done.lock() {
                            done.push(outcome);
                        }
                    }
                });
            }
        });
        failed |= !summarize(
            kind,
            done.into_inner().unwrap_or_default(),
            chosen.len() == list.request.len(),
        )?;
    }
    if failed {
        bail!("합격하지 못했다");
    }
    Ok(())
}

fn tell(own: &Outcome) {
    println!(
        "{} {:<22} {:>5.1}초",
        if own.passes() { "○" } else { "×" },
        own.name,
        own.seconds
    );
    for (what, all) in [
        ("어긋남", &own.misses),
        ("요청하지 않은 변화", &own.strays),
        ("숫자", &own.figures),
    ] {
        all.iter().take(6).for_each(|own| println!("    {what}: {own}"));
    }
}

fn summarize(kind: Kind, mut all: Vec<Outcome>, is_whole: bool) -> Result<bool> {
    all.sort_by(|a, b| a.name.cmp(&b.name));
    let count = |asks: bool| all.iter().filter(|own| own.asks == asks).count();
    let passed = |asks: bool| all.iter().filter(|own| own.asks == asks && own.passes()).count();
    let strays: usize = all.iter().map(|own| own.strays.len()).sum();
    let figures: usize = all.iter().map(|own| own.figures.len()).sum();
    let mut seconds: Vec<f64> = all.iter().map(|own| own.seconds).collect();
    seconds.sort_by(f64::total_cmp);
    println!(
        "{}: 고치기 {}/{}, 묻기 {}/{}, 요청하지 않은 변화 {strays}, 말없이 바뀐 숫자 {figures}, 걸린 시간 가운데 값 {:.1}초·가장 긴 것 {:.1}초",
        kind.program(),
        passed(false),
        count(false),
        passed(true),
        count(true),
        seconds.get(seconds.len() / 2).copied().unwrap_or(0.0),
        seconds.last().copied().unwrap_or(0.0)
    );
    let folder = Path::new("target/requests");
    std::fs::create_dir_all(folder)?;
    let told: Vec<Value> = all
        .iter()
        .map(|own| {
            json!({ "name": own.name, "passes": own.passes(), "seconds": own.seconds, "misses": own.misses, "strays": own.strays, "figures": own.figures, "answer": own.answer })
        })
        .collect();
    std::fs::write(
        folder.join(format!("{}.json", kind.program())),
        serde_json::to_string_pretty(&told)?,
    )?;
    let asked = passed(true) == count(true);
    Ok(!is_whole && passed(false) == count(false) && asked
        || is_whole && passed(false) >= PASSING && asked && strays == 0 && figures == 0)
}

fn open(list: &List, name: &str) -> Result<Session> {
    let own = list.documents.get(name).with_context(|| format!("{name}: 없는 문서"))?;
    let fonts = Fonts::installed()?;
    if let Some(path) = &own.path {
        return Ok(Session::open(&list.root.join(path), None, fonts)?);
    }
    let mut session = Session::new(doocom_engine::FileFormat::Hwpx, fonts);
    for batch in [&own.ops, &own.more] {
        let ops: Vec<Operation> = serde_json::from_value(json!(batch))?;
        session.run_all(ops, None)?;
    }
    Ok(session)
}

/// 시키고, 얻은 것과 고친 문서를 `folder`에 남긴다.
fn ask(list: &List, own: &Request, choice: &Choice, to: &Path) -> Result<()> {
    let mut session = open(list, &own.document)?;
    let folder = tempfile::tempdir()?;
    let helper = std::env::current_dir()?.join("target/debug/doocom");
    let desk = Desk::open(Setup::new(folder.path().join("ai"), helper))?;
    let (put, events) = channel();
    let room = Room::new(&desk, move |event| _ = put.send(event))?;
    let select = own.select.as_ref().map(|own| {
        own.iter()
            .map(|own| own.parse::<Address>())
            .collect::<Result<Vec<_>, _>>()
    });
    let sight = match select.transpose().map_err(anyhow::Error::msg)? {
        Some(own) => Sight::Chosen(own),
        None => Sight::Document,
    };
    let name = list.documents[&own.document].path.as_ref();
    let name = name
        .and_then(|own| own.file_name())
        .map_or("보고서.hwpx".into(), |own| own.to_string_lossy().into_owned());
    let start = Instant::now();
    room.ask(
        Ask {
            choice: choice.clone(),
            mode: Mode::Review,
            text: own.text.clone(),
            name,
            sight,
            visible: vec![1],
            attachments: vec![],
        },
        &session,
    )?;
    // 화면이 답으로 보이는 것과 같다: 마지막으로 도구를 부른 뒤의 말이고, 그 뒤로 말이 없으면 그 앞의 말이다. 고치기를 부르기 전의 말은 고친 뒤의 답이 아니다.
    let (mut answer, mut last, mut report) = (String::new(), String::new(), None);
    loop {
        match events
            .recv_timeout(Duration::from_secs(240))
            .context("답이 오지 않는다")?
        {
            Event::Text { text, .. } => answer += &text,
            Event::Aside { .. } => last = std::mem::take(&mut answer),
            Event::Editing { .. } => (answer, last) = (String::new(), String::new()),
            Event::Message { .. } if !answer.is_empty() => answer += "\n\n",
            Event::Finished { has_changes: false, .. } => break,
            Event::Finished { .. } => room.fit(session.twin()),
            Event::Fitted { report: own, .. } => {
                room.take(&mut session)?;
                report = own;
                break;
            }
            Event::Failed { reason, said, .. } => bail!("{reason:?}: {said}"),
            Event::Clashed { told, .. } => bail!("{told}"),
            _ => {}
        }
    }
    let seconds = start.elapsed().as_secs_f64();
    room.close();
    let (bytes, _) = session.to_bytes()?;
    let mut again = Session::from_bytes(&bytes, Fonts::installed()?)?;
    let figures = report.iter().flat_map(|report| &report.figures);
    let given = Given {
        seconds,
        answer: if answer.is_empty() { last } else { answer },
        figures: figures
            .map(|own| (own.at.to_string(), own.before.clone(), own.after.clone()))
            .collect(),
        unsaved: unsaved(&mut session, &mut again)?,
    };
    std::fs::write(to.join(format!("{}.document", own.name)), bytes)?;
    std::fs::write(
        to.join(format!("{}.json", own.name)),
        serde_json::to_string_pretty(&given)?,
    )?;
    Ok(())
}

/// 남겨 둔 것으로 판정한다.
fn regrade(list: &List, own: &Request, from: &Path) -> Result<Outcome> {
    let given = std::fs::read_to_string(from.join(format!("{}.json", own.name)))?;
    let bytes = std::fs::read(from.join(format!("{}.document", own.name)))?;
    let mut now = Session::from_bytes(&bytes, Fonts::installed()?)?;
    grade(
        own,
        serde_json::from_str(&given)?,
        &mut open(list, &own.document)?,
        &mut now,
    )
}
