//! 두컴 AI에게 진짜 요청을 시켜 보고 기대값을 센다. 요청과 기대값은 `corpus/requests.toml`에 있다.
//!
//! 판정은 AI의 말이 아니라 고친 문서로 한다. 바뀌어도 되는 곳 밖의 문단이 하나라도 달라졌는지, 숫자가 말없이 바뀌었는지, 저장한 것을 다시 열면 같은지, 적어 둔 글과 모양이 그 자리에 있는지 본다. 사람에게 보이는 확인할 곳(`review`)과는 다른 길로 세어, 그것이 놓친 것도 잡는다.

use anyhow::{Context, Result, bail};
use clap::Args;
use doocom_assist::{Ask, Choice, Desk, Event, Kind, Mode, Room, Setup, Sight, find, shell_path};
use doocom_engine::{Address, ObjectAddress, Operation, Part, Session, View};
use doocom_fonts::Fonts;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, mpsc::channel},
    time::{Duration, Instant},
};

const LIST: &str = "corpus/requests.toml";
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    root: PathBuf,
    documents: HashMap<String, Source>,
    request: Vec<Request>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    path: Option<PathBuf>,
    #[serde(default)]
    ops: Vec<Value>,
    /// 앞의 것이 만든 문단들에 이어서 할 것
    #[serde(default)]
    more: Vec<Value>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    name: String,
    document: String,
    text: String,
    /// 고른 문단들
    select: Option<Vec<String>>,
    /// 바뀌어도 되는 곳. 묻기만 하는 요청에는 없다.
    only: Option<Vec<String>>,
    #[serde(default)]
    adds: usize,
    #[serde(default)]
    figures: Vec<String>,
    #[serde(default)]
    expect: Vec<Expect>,
    #[serde(default)]
    somewhere: Vec<String>,
    #[serde(default)]
    keeps: Vec<String>,
    #[serde(default)]
    answer: Vec<String>,
    /// 답에 있으면 틀린 말. 맞는 값을 적고도 아니라고 할 수 있다.
    #[serde(default)]
    denies: Vec<String>,
    /// 모양만 바꾸는 요청이라 모든 문단의 글이 그대로여야 하는가
    #[serde(default)]
    same_text: bool,
    /// 벌어져야 하는 사이
    gap: Option<Gap>,
}

/// 표의 아래 끝에서 그 글로 시작하는 줄의 위 끝까지. 어떻게 벌리든 배치한 결과로 잰다.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Gap {
    table: ObjectAddress,
    text: String,
    /// 원래보다 얼마나 벌어져야 하는가: 적어도, 많아도(mm)
    grows: [f64; 2],
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Expect {
    at: String,
    #[serde(default)]
    has: Vec<String>,
    #[serde(default)]
    any: Vec<String>,
    #[serde(default)]
    lacks: Vec<String>,
    shorter: Option<f64>,
    #[serde(rename = "char", default)]
    chars: Map<String, Value>,
    #[serde(default)]
    para: Map<String, Value>,
}

/// 한 요청의 결과
struct Outcome {
    name: String,
    asks: bool,
    seconds: f64,
    /// 기대에 어긋난 것들
    misses: Vec<String>,
    /// 요청하지 않은 변화
    strays: Vec<String>,
    /// 말없이 바뀐 숫자
    figures: Vec<String>,
    answer: String,
}

impl Outcome {
    fn passes(&self) -> bool {
        self.misses.is_empty() && self.strays.is_empty() && self.figures.is_empty()
    }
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
        println!("\n== {} ({:?} {:?})", kind.program(), choice.model, choice.effort);
        let queue = Mutex::new(chosen.iter());
        let done = Mutex::new(vec![]);
        std::thread::scope(|scope| {
            for _ in 0..args.jobs.max(1) {
                scope.spawn(|| {
                    while let Some(own) = queue.lock().ok().and_then(|mut own| own.next()) {
                        let outcome = try_one(&list, own, &choice).unwrap_or_else(|error| Outcome {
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

fn try_one(list: &List, own: &Request, choice: &Choice) -> Result<Outcome> {
    let mut session = open(list, &own.document)?;
    let before = paragraphs(&mut session)?;
    let gap_before = own.gap.as_ref().map(|own| own.measure(&mut session)).transpose()?;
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
    let (mut answer, mut report) = (String::new(), None);
    loop {
        match events
            .recv_timeout(Duration::from_secs(240))
            .context("답이 오지 않는다")?
        {
            Event::Text { text, .. } => answer += &text,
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
    let after = paragraphs(&mut session)?;
    let mut misses = vec![];
    for expect in &own.expect {
        check(expect, &before, &after, &mut misses);
    }
    let whole: Vec<&str> = after.iter().map(|own| &own.text[..]).collect();
    for text in &own.somewhere {
        if !whole.iter().any(|own| own.contains(&text[..])) {
            misses.push(format!("`{text}`가 어디에도 없다"));
        }
    }
    for text in &own.answer {
        if !text.split('|').any(|own| answer.contains(own)) {
            misses.push(format!("답에 `{text}`가 없다: {}", short(&answer)));
        }
    }
    for text in own.denies.iter().filter(|text| answer.contains(&text[..])) {
        misses.push(format!("답에 `{text}`가 있다: {}", short(&answer)));
    }
    if own.same_text && !before.iter().map(|own| &own.text).eq(after.iter().map(|own| &own.text)) {
        misses.push("모양만 바꾸라고 했는데 글이 달라졌다".into());
    }
    for key in &own.keeps {
        let changed =
            |(a, b): &(&Seen, &Seen)| !a.text.trim().is_empty() && of_letters(&a.look, key) != of_letters(&b.look, key);
        for (a, b) in before.iter().zip(&after).filter(changed).take(3) {
            misses.push(format!(
                "{}의 {key}가 달라졌다: {:?} → {:?}",
                a.at,
                of_letters(&a.look, key),
                of_letters(&b.look, key)
            ));
        }
    }
    if let (Some(gap), Some(was)) = (&own.gap, gap_before) {
        let grown = gap.measure(&mut session)? - was;
        if !(gap.grows[0]..=gap.grows[1]).contains(&grown) {
            misses.push(format!("{}과 `{}` 사이가 {grown:.1}mm 벌어졌다", gap.table, gap.text));
        }
    }
    let strays = strays(&before, &after, own.only.as_deref().unwrap_or(&[]), own.adds);
    let figures = report.iter().flat_map(|report| &report.figures);
    let figures = figures.filter(|change| {
        !own.figures
            .iter()
            .any(|known| change.before.contains(&known[..]) || known.contains(&change.before))
    });
    let mut figures: Vec<String> = figures
        .map(|own| format!("{}: {} → {:?}", own.at, own.before, own.after))
        .collect();
    // 앱이 센 것이 놓친 것도 있을 수 있다. 숫자만 따로 뽑아, 있던 것이 줄었는지 센다.
    let now = digits(&after);
    for (own_digits, count) in digits(&before) {
        let is_known = own
            .figures
            .iter()
            .any(|known| known.contains(&own_digits) || own_digits.contains(&known[..]));
        if now.get(&own_digits).copied().unwrap_or(0) < count && !is_known {
            figures.push(format!("{own_digits}: 있던 숫자가 줄었다"));
        }
    }
    // 저장한 것을 다시 열면 같아야 한다.
    let (bytes, _) = session.to_bytes()?;
    let mut again = Session::from_bytes(&bytes, Fonts::installed()?)?;
    let saved = paragraphs(&mut again)?;
    if let Some((a, _)) = after
        .iter()
        .zip(&saved)
        .find(|(a, b)| a.text != b.text || a.look != b.look)
    {
        misses.push(format!("저장하고 다시 여니 {}가 다르다", a.at));
    }
    if after.len() != saved.len() {
        misses.push("저장하고 다시 여니 문단의 수가 다르다".into());
    }
    Ok(Outcome {
        name: own.name.clone(),
        asks: own.only.is_none(),
        seconds,
        misses,
        strays,
        figures,
        answer,
    })
}

impl Gap {
    /// 지금의 사이(mm). 둘이 같은 쪽에 있어야 한다.
    fn measure(&self, session: &mut Session) -> Result<f64> {
        let owner = self.table.resolve(session.document()).map_err(anyhow::Error::msg)?;
        let pages = session.pages().clone();
        let found = pages.iter().find_map(|page| {
            let table = page.objects().iter().find(|own| own.owner == owner)?;
            let line = page
                .lines()
                .iter()
                .find(|own| own.first && own.paragraph.plain_text().starts_with(&self.text))?;
            let top = page.frames()[line.frame].top.0 + line.line.top.0;
            Some(f64::from(top - table.area.top.0 - table.area.height.0) / 283.465)
        });
        found.with_context(|| format!("{}과 `{}`가 한 쪽에 없다", self.table, self.text))
    }
}

/// 문서에 든 숫자와 그 수
fn digits(all: &[Seen]) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    for own in all {
        let parts = own
            .text
            .split(|own: char| !own.is_ascii_digit() && own != ',' && own != '.');
        let parts = parts
            .map(|own| own.trim_matches([',', '.']))
            .filter(|own| !own.is_empty());
        for own in parts {
            *out.entry(own.to_owned()).or_insert(0) += 1;
        }
    }
    out
}

/// 문단 하나의 글과 모양
struct Seen {
    at: String,
    text: String,
    look: Value,
}

fn paragraphs(session: &mut Session) -> Result<Vec<Seen>> {
    let mut out = vec![];
    let mut cursor = None;
    loop {
        let view = View {
            limit: Some(5000),
            cursor: cursor.take(),
            ..View::default()
        };
        let mut own = session.inspect(Part::Formats, &view, Path::new(""))?;
        let next = own["next"].as_str().map(str::to_owned);
        let rows = own
            .as_object_mut()
            .and_then(|own| own.values_mut().find_map(Value::as_array_mut));
        for row in rows.into_iter().flatten() {
            let mut row = row.take();
            let at = row["at"].as_str().unwrap_or("").to_owned();
            if let Some(row) = row.as_object_mut() {
                row.remove("at");
                // 주소가 든 것은 앞에 문단이 끼면 달라진다.
                strip(row);
            }
            let document = session.document();
            let path = at.parse::<Address>().map_err(anyhow::Error::msg)?.resolve(document);
            let text = path.ok().and_then(|own| Some(document.paragraph(&own)?.plain_text()));
            out.push(Seen {
                at,
                text: text.unwrap_or_default(),
                look: row,
            });
        }
        cursor = next;
        if cursor.is_none() {
            return Ok(out);
        }
    }
}

/// 글자마다의 이 값. 글꼴이 같아지면 구간이 합쳐지므로 구간이 아니라 글자로 견주고, 이어서 같은 것은 하나로 적는다.
fn of_letters(look: &Value, key: &str) -> Vec<(u64, Value)> {
    let whole = look["char"][key].clone();
    let mut out: Vec<(u64, Value)> = vec![];
    for own in look["runs"].as_array().into_iter().flatten() {
        let value = own["char"].get(key).cloned().unwrap_or(whole.clone());
        if out.last().is_none_or(|(_, last)| *last != value) {
            let from = own["from"].as_u64();
            out.push((from.unwrap_or(0), value));
        }
    }
    if out.is_empty() { vec![(0, whole)] } else { out }
}

/// 글자 모양이 여럿인 문단에서 구간마다의 이 값
fn runs(look: &Value, key: &str) -> Vec<Value> {
    let runs = look["runs"].as_array().into_iter().flatten();
    runs.filter_map(|own| own["char"].get(key).cloned()).collect()
}

/// 주소를 뺀다. 구간의 처음과 끝은 문단 안의 자리만 남긴다.
fn strip(own: &mut Map<String, Value>) {
    for key in ["from", "to"] {
        if let Some(value) = own.get_mut(key) {
            let offset = value
                .as_str()
                .and_then(|own| own.rsplit_once('@')?.1.parse::<u64>().ok());
            *value = json!(offset);
        }
    }
    let is_address = |own: &Value| {
        own.as_str().is_some_and(|own| {
            own.strip_prefix('s')
                .is_some_and(|rest| rest.starts_with(|own: char| own.is_ascii_digit()))
        })
    };
    own.retain(|_, value| !is_address(value));
    for value in own.values_mut() {
        match value {
            Value::Object(own) => strip(own),
            Value::Array(all) => all.iter_mut().filter_map(Value::as_object_mut).for_each(strip),
            _ => {}
        }
    }
}

fn is_under(at: &str, places: &[String]) -> bool {
    places.iter().any(|own| {
        at == own
            || at
                .strip_prefix(&own[..])
                .is_some_and(|rest| rest.starts_with(['/', 'c']) || own.ends_with("s1"))
    })
}

/// 바뀌어도 되는 곳 밖에서 달라지거나, 없어지거나, 새로 생긴 문단. 문단이 늘거나 줄면 주소가 달라지므로, 글과 모양이 같은 것끼리 차례를 지켜 가장 많이 짝짓는다.
fn strays(before: &[Seen], after: &[Seen], only: &[String], adds: usize) -> Vec<String> {
    let same = |a: &Seen, b: &Seen| a.text == b.text && a.look == b.look;
    // longest[i][j]: before의 i부터와 after의 j부터에서 짝지을 수 있는 수
    let mut longest = vec![vec![0_u32; after.len() + 1]; before.len() + 1];
    for i in (0..before.len()).rev() {
        for j in (0..after.len()).rev() {
            longest[i][j] = match same(&before[i], &after[j]) {
                true => longest[i + 1][j + 1] + 1,
                false => longest[i + 1][j].max(longest[i][j + 1]),
            };
        }
    }
    let (mut i, mut j, mut gone, mut new) = (0, 0, vec![], vec![]);
    while i < before.len() || j < after.len() {
        if i < before.len() && j < after.len() && same(&before[i], &after[j]) {
            (i, j) = (i + 1, j + 1);
        } else if j == after.len() || i < before.len() && longest[i + 1][j] >= longest[i][j + 1] {
            gone.push(&before[i]);
            i += 1;
        } else {
            new.push(&after[j]);
            j += 1;
        }
    }
    gone.retain(|own| !is_under(&own.at, only));
    new.retain(|own| !is_under(&own.at, only));
    // 새로 생겨도 되는 만큼은 뺀다. 없어진 것이 있으면 그것이 바뀐 것이다.
    let more = new.len().saturating_sub(gone.len());
    let mut out: Vec<String> = gone
        .iter()
        .map(|own| format!("{}: {}", own.at, short(&own.text)))
        .collect();
    if more > adds {
        out.extend(
            new.iter()
                .map(|own| format!("새로 생김 {}: {}", own.at, short(&own.text))),
        );
    }
    out
}

fn check(own: &Expect, before: &[Seen], after: &[Seen], misses: &mut Vec<String>) {
    // 칸까지만 적었으면 그 칸의 모든 문단이다.
    let within = |all: &[Seen]| -> Vec<usize> {
        let under = |seen: &Seen| {
            seen.at == own.at
                || seen
                    .at
                    .strip_prefix(&own.at[..])
                    .is_some_and(|rest| rest.starts_with("/p"))
        };
        (0..all.len()).filter(|index| under(&all[*index])).collect()
    };
    let places = within(after);
    if places.is_empty() {
        return misses.push(format!("{}가 없다", own.at));
    }
    let text = |all: &[Seen], places: &[usize]| {
        places
            .iter()
            .map(|own| &all[*own].text[..])
            .collect::<Vec<_>>()
            .join("\n")
    };
    let now = text(after, &places);
    let was = text(before, &within(before));
    let mut miss = |told: String| misses.push(format!("{}: {told}. 지금 글: {}", own.at, short(&now)));
    own.has
        .iter()
        .filter(|own| !now.contains(&own[..]))
        .for_each(|own| miss(format!("`{own}`가 없다")));
    own.lacks
        .iter()
        .filter(|own| now.contains(&own[..]))
        .for_each(|own| miss(format!("`{own}`가 남아 있다")));
    if !own.any.is_empty() && !own.any.iter().any(|own| now.contains(&own[..])) {
        miss(format!("{:?} 가운데 아무것도 없다", own.any));
    }
    if let Some(ratio) = own.shorter
        && now.chars().count() as f64 > was.chars().count() as f64 * ratio
    {
        miss("짧아지지 않았다".into());
    }
    let look = &after[places[0]].look;
    for (kind, wanted) in [("char", &own.chars), ("para", &own.para)] {
        for (key, value) in wanted {
            let mut seen = vec![look[kind][key].clone()];
            seen.extend(runs(look, key).into_iter().filter(|_| kind == "char"));
            if seen.iter().any(|own| !own.is_null() && own != value) || seen.iter().all(Value::is_null) {
                miss(format!("{key}가 {value}가 아니라 {seen:?}다"));
            }
        }
    }
}

fn short(text: &str) -> String {
    let text = text.replace('\n', " / ");
    match text.char_indices().nth(90) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text,
    }
}
