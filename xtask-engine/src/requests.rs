//! 두컴 AI에게 진짜 요청을 시켜 보고 기대값을 센다. 요청과 기대값은 `corpus/requests.toml`에 있다.
//!
//! 판정은 AI의 말이 아니라 고친 문서로 한다(`grade`). 바뀌어도 되는 곳 밖의 문단이 하나라도 달라졌는지, 숫자가 말없이 바뀌었는지, 저장한 것을 다시 열면 같은지, 적어 둔 글과 모양이 그 자리에 있는지 본다. 사람에게 보이는 확인할 곳(`review`)과는 다른 길로 세어, 그것이 놓친 것도 잡는다.

mod grade;
mod random;

use anyhow::{Context, Result, bail};
use clap::Args;
use doocom_assist::{
    Ask, Attachment, Choice, Desk, Event, Folder, Kind, Mode, Readers, Room, Setup, Sight, find, shell_path,
};
use doocom_engine::{Address, Operation, ReviewReport, Session};
use doocom_fonts::Fonts;
use grade::{Given, Outcome, Request, grade, is_unfinished, unsaved};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        mpsc::{Receiver, channel},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const LIST: &str = "corpus/requests.toml";
/// 얻은 답과 고친 문서를 남기는 곳
const KEPT: &str = "target/requests";
/// 합격: 고치는 것 38개 가운데 이만큼
const PASSING: usize = 36;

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
    /// 손으로 적은 묶음 대신, 개발용 문서에서 무작위로 뽑은 요청을 이만큼 시킨다. 합격은 요청하지 않은 변화와 말없이 바뀐 숫자가 0인 것이고, 답은 사람이 읽는다
    #[arg(long, conflicts_with = "regrade")]
    random: Option<usize>,
    /// 무작위로 뽑을 씨앗. 같은 씨앗이면 같은 요청이다. 없으면 오늘 날짜로 정한다
    #[arg(long, requires = "random")]
    seed: Option<u64>,
    /// 시키지 않고, 전에 남긴 폴더(target/requests/…)를 지금 채점기로 다시 판정한다
    #[arg(long)]
    regrade: Option<PathBuf>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    root: PathBuf,
    /// 무작위로 뽑은 것인가
    #[serde(default)]
    is_random: bool,
    documents: HashMap<String, Source>,
    request: Vec<Request>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    path: Option<PathBuf>,
    /// 앱의 템플릿. 갤러리에서 고른 것과 같은 문서다.
    template: Option<String>,
    #[serde(default)]
    ops: Vec<Value>,
    /// 앞의 것이 만든 문단들에 이어서 할 것
    #[serde(default)]
    more: Vec<Value>,
}

impl Source {
    fn at(path: PathBuf) -> Source {
        Source {
            path: Some(path),
            template: None,
            ops: vec![],
            more: vec![],
        }
    }
}

pub fn run(args: RequestsArgs) -> Result<()> {
    let (list, kept) = match (&args.regrade, args.random) {
        (Some(folder), _) => {
            let list = std::fs::read_to_string(folder.join("list.json")).context("전에 남긴 폴더가 아니다")?;
            let list: List = serde_json::from_str(&list)?;
            // 손으로 적은 묶음은 기대값을 고쳤을 수 있다. 무작위로 뽑은 것의 기대값은 뽑을 때 정해진다.
            (if list.is_random { list } else { written()? }, folder.clone())
        }
        (_, Some(count)) => {
            let days = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() / 86_400;
            let seed = args.seed.unwrap_or(days);
            println!("씨앗 {seed}");
            (
                random::list(count, seed)?,
                Path::new(KEPT).join(format!("random-{seed}")),
            )
        }
        _ => (written()?, Path::new(KEPT).join("list")),
    };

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
    let known = |own: &Kind| args.agent.is_empty() || args.agent.iter().any(|name| name == own.program());
    let mut failed = false;
    if args.regrade.is_some() {
        for kind in Kind::ALL.into_iter().filter(known) {
            let folder = kept.join(kind.program());
            if folder.is_dir() {
                println!("\n== {}", kind.program());
                let done = each(&chosen, args.jobs, |own| regrade(&list, own, &folder));
                failed |= !summarize(kind, done, &list, &kept)?;
            }
        }
        return if failed {
            bail!("합격하지 못했다")
        } else {
            Ok(())
        };
    }
    std::fs::create_dir_all(&kept)?;
    std::fs::write(kept.join("list.json"), serde_json::to_string_pretty(&list)?)?;
    let path = shell_path().context("로그인 셸의 PATH를 읽지 못했다")?;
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
        let folder = kept.join(kind.program());
        std::fs::create_dir_all(&folder)?;
        println!("\n== {} ({:?} {:?})", kind.program(), choice.model, choice.effort);
        let done = each(&chosen, args.jobs, |own| {
            ask(&list, own, &choice, &folder)?;
            regrade(&list, own, &folder)
        });
        failed |= !summarize(kind, done, &list, &kept)?;
    }
    if failed {
        bail!("합격하지 못했다");
    }
    Ok(())
}

/// 손으로 적은 묶음
fn written() -> Result<List> {
    toml::from_str(&std::fs::read_to_string(LIST)?).context("요청 묶음의 꼴이 틀렸다")
}

/// 몇 개씩 나란히 하고, 끝나는 대로 보인다.
fn each(all: &[&Request], jobs: usize, work: impl Fn(&Request) -> Result<Outcome> + Sync) -> Vec<Outcome> {
    let queue = Mutex::new(all.iter());
    let done = Mutex::new(vec![]);
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            scope.spawn(|| {
                while let Some(own) = queue.lock().ok().and_then(|mut own| own.next()) {
                    let outcome = work(own).unwrap_or_else(|error| Outcome::broken(own, &error));
                    tell(&outcome);
                    if let Ok(mut done) = done.lock() {
                        done.push(outcome);
                    }
                }
            });
        }
    });
    done.into_inner().unwrap_or_default()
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

fn summarize(kind: Kind, mut all: Vec<Outcome>, list: &List, kept: &Path) -> Result<bool> {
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
    let unfinished = all.iter().filter(|own| is_unfinished(&own.answer)).count();
    println!(
        "하는 중이라는 말로 끝난 답 {unfinished}. 답과 고친 문서: {}",
        kept.display()
    );
    let told: Vec<Value> = all
        .iter()
        .map(|own| {
            json!({ "name": own.name, "passes": own.passes(), "seconds": own.seconds, "misses": own.misses, "strays": own.strays, "figures": own.figures, "answer": own.answer })
        })
        .collect();
    std::fs::write(
        kept.join(format!("{}.json", kind.program())),
        serde_json::to_string_pretty(&told)?,
    )?;
    if list.is_random {
        return Ok(strays == 0 && figures == 0 && !all.iter().any(|own| own.is_broken));
    }
    let (asked, is_whole) = (passed(true) == count(true), all.len() == list.request.len());
    Ok(!is_whole && passed(false) == count(false) && asked
        || is_whole && passed(false) >= PASSING && asked && strays == 0 && figures == 0)
}

fn open(list: &List, name: &str) -> Result<Session> {
    let own = list.documents.get(name).with_context(|| format!("{name}: 없는 문서"))?;
    let fonts = Fonts::installed()?;
    if let Some(path) = &own.path {
        return Ok(Session::open(&list.root.join(path), None, fonts)?);
    }
    let format = doocom_engine::FileFormat::Hwpx;
    let mut session = match &own.template {
        Some(key) => Session::from_template(key, format, fonts).map_err(anyhow::Error::msg)?,
        None => Session::new(format, fonts),
    };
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
    let fonts = Fonts::installed()?;
    let attach = own.attach.iter().map(|path| Attachment::open(path, &fonts));
    let mut attachments = attach.collect::<Result<Vec<_>, _>>()?;
    // 폴더의 자료는 모두 글이라 바꿀 것이 없다.
    let readers = || Readers {
        pdf: Box::new(|_| None),
        picture: Box::new(|_| None),
    };
    let folder = own.folder.iter().map(|path| Folder::open(path, &fonts, readers()));
    let mut folders = folder.collect::<Result<Vec<_>, _>>()?;
    folders.iter().for_each(Folder::prepare);
    let start = Instant::now();
    let (mut answer, mut last, mut figures, mut read) = (String::new(), String::new(), vec![], vec![]);
    for text in std::iter::once(&own.text).chain(&own.then) {
        room.ask(
            Ask {
                choice: choice.clone(),
                mode: Mode::Review,
                text: text.clone(),
                name: name.clone(),
                sight: sight.clone(),
                visible: vec![1],
                attachments: std::mem::take(&mut attachments),
                folders: std::mem::take(&mut folders),
            },
            &session,
        )?;
        let report;
        (answer, last, report) = hear(&events, &room, &mut session, &mut read)?;
        figures.extend(report.into_iter().flat_map(|own| own.figures));
    }
    let seconds = start.elapsed().as_secs_f64();
    room.close();
    let (bytes, _) = session.to_bytes()?;
    let mut again = Session::from_bytes(&bytes, Fonts::installed()?)?;
    let given = Given {
        seconds,
        answer: if answer.is_empty() { last } else { answer },
        figures: figures
            .iter()
            .map(|own| (own.at.to_string(), own.before.clone(), own.after.clone()))
            .collect(),
        unsaved: unsaved(&mut session, &mut again)?,
        read,
    };
    std::fs::write(to.join(format!("{}.document", own.name)), bytes)?;
    std::fs::write(
        to.join(format!("{}.json", own.name)),
        serde_json::to_string_pretty(&given)?,
    )?;
    Ok(())
}

/// 답을 끝까지 듣고, 고친 것이 있으면 문서에 넣는다. 화면이 답으로 보이는 것과 같다: 마지막으로 도구를 부른 뒤의 말이고, 그 뒤로 말이 없으면 그 앞의 말이다. 고치기를 부르기 전의 말은 고친 뒤의 답이 아니다.
fn hear(
    events: &Receiver<Event>,
    room: &Room,
    session: &mut Session,
    read: &mut Vec<String>,
) -> Result<(String, String, Option<ReviewReport>)> {
    let (mut answer, mut last) = (String::new(), String::new());
    loop {
        match events
            .recv_timeout(Duration::from_secs(240))
            .context("답이 오지 않는다")?
        {
            Event::Text { text, .. } => answer += &text,
            Event::Read { files, .. } => *read = files,
            Event::Aside { .. } => last = std::mem::take(&mut answer),
            Event::Editing { .. } => (answer, last) = (String::new(), String::new()),
            Event::Message { .. } if !answer.is_empty() => answer += "\n\n",
            Event::Finished { has_changes: false, .. } => return Ok((answer, last, None)),
            Event::Finished { .. } => room.fit(session.twin()),
            Event::Fitted { report, .. } => {
                room.take(session)?;
                return Ok((answer, last, report));
            }
            Event::Failed { reason, said, .. } => bail!("{reason:?}: {said}"),
            Event::Clashed { told, .. } => bail!("{told}"),
            _ => {}
        }
    }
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
