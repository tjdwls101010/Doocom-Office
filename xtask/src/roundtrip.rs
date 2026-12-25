//! 한글이 저장한 실제 문서를 읽고 다시 써 본다. 손으로 만든 예에 없는 꼴을 찾는 것이 목적이다.
//!
//! 고치지 않고 저장하면 파일이 원본과 같은가. 조판을 거치는 `Session`으로 저장해도 같은가. 모든 문단의 주소가 그 문단으로 되돌아오고, 그 주소로 안쪽 문단을 고쳐 저장할 수 있는가. 모든 문단을 새로 써도 다시 읽은 뜻과 줄 배치가 같은가. 원본의 이름표를 떼고 모델만으로 새로 써도 표와 개체와 설정까지 같은가. 값 하나를 바꾸면 파일에서는 그 값이 적힌 레코드나 태그만 달라지는가. 모양 표와 문서 정보를 고치고 더해도 그대로 저장되는가. 다른 형식으로 써도 글과 모양과 그림, 표와 개체와 설정이 같은가. 암호를 걸어 저장한 것을 다시 열고 풀어도 같은가. hwp는 문단 하나만 고치면 그 문단의 레코드만 바뀌는지도 본다. 이렇게 저장한 파일마다 구조 규칙(docs/validate.md)에 어긋난 곳이 원본보다 늘었는지도 본다.
//!
//! 모델이 달라졌으면 저장이 그 자리에서 그것을 잃었다고 말했어야 한다. 말없이 달라진 것은 문제로 센다.
//!
//! 한글이 암호를 걸어 저장한 문서(`corpus/password.toml`)는 고치지 않으면 파일이 같고, 고쳐 저장해도 그 암호로 열리는지 본다.

mod model;
mod rules;

use crate::corpus::{Entry, Format, List, Protection, Set, in_parallel, read_checked};
use anyhow::{Result, bail};
use clap::Args;
use doocom_engine::{Address, Password, SaveError, Session};
use doocom_fonts::Fonts;
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::Document,
    information::Timestamp,
    paragraph::{ControlKind, Inline, OBJECT, Paragraph, ShapeRun},
    position::ParagraphPath,
    protection,
    resource::{Resource, ResourceData},
    save::{Inventory, SaveReport, with_contents},
    saved::{self, Compared},
    source_token::SourceToken,
    stored_layout::{SettledLayout, StoredLayout},
    style::{BorderFill, CharShape, Image, Numbering, NumberingLevel, ParaShape},
    validate::Finding,
};
use flate2::read::DeflateDecoder;
use model::Difference;
use rules::{Added, Broken, by_rule, grown};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::BTreeMap,
    hash::{DefaultHasher, Hash, Hasher},
    io::{Cursor, Read},
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    sync::Arc,
};

#[derive(Args)]
pub struct RoundtripArgs {
    #[arg(long, value_enum, default_value = "dev", conflicts_with = "list")]
    set: Set,
    /// --set 대신 쓸 목록 파일
    #[arg(long)]
    list: Option<PathBuf>,
}

pub fn run(args: RoundtripArgs) -> Result<()> {
    let list = List::read(&args.list.unwrap_or_else(|| args.set.file()))?;
    let supported = |entry: &&Entry| entry.format != Format::OutOfScope && entry.protection == Protection::None;
    let mut entries: Vec<&Entry> = list.document.iter().filter(supported).collect();
    // 큰 문서를 먼저 시작해야 끝에 그것 하나를 기다리지 않는다.
    let size = |entry: &&Entry| std::fs::metadata(list.root.join(&entry.path)).map_or(0, |own| own.len());
    entries.sort_by_cached_key(|entry| std::cmp::Reverse(size(entry)));
    let fonts = Fonts::installed()?;
    let mut problems = vec![];
    let outcomes = in_parallel(&entries, |entry| -> Result<_> {
        let bytes = read_checked(&list.root.join(&entry.path), &entry.sha256)?;
        let mut rules = match Rules::new(entry.format, &bytes) {
            Ok(rules) => rules,
            Err(problem) => return Ok((Err(problem), None)),
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            let session = check_untouched_session(&bytes, &fonts)?;
            check_addresses(session, &mut rules)?;
            check_file(entry.format, &bytes, &mut rules)
        }));
        Ok((result.unwrap_or_else(|_| Err("패닉".into())), Some(rules)))
    });
    let mut broken_rules: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    let mut lost: BTreeMap<(&str, String), (usize, usize)> = BTreeMap::new();
    let mut told: BTreeMap<(&str, String), usize> = BTreeMap::new();
    for (entry, outcome) in entries.iter().zip(outcomes) {
        let (result, rules) = outcome?;
        if let Err(problem) = result {
            problems.push(format!("{}: {problem}", entry.path));
        }
        let Some(rules) = rules else { continue };
        for ((stage, rule), example) in &rules.broken {
            *broken_rules.entry((stage, rule)).or_default() += 1;
            problems.push(format!(
                "{}: {stage} 구조 규칙에 어긋났다. {rule}: {example}",
                entry.path
            ));
        }
        for ((stage, what), (count, example)) in rules.silent {
            problems.push(format!(
                "{}: {stage} 말없이 달라졌다. {what} {count}곳: {example}",
                entry.path
            ));
        }
        for (what, count) in rules.told {
            *told.entry(what).or_default() += count;
        }
        for (what, count) in rules.lost {
            let known = lost.entry(what).or_default();
            *known = (known.0 + 1, known.1 + count);
        }
    }
    let locked: LockedList = toml::from_str(&std::fs::read_to_string(LOCKED)?)?;
    for entry in &locked.document {
        let bytes = read_checked(&locked.root.join(&entry.path), &entry.sha256)?;
        if let Err(problem) = check_locked_document(&bytes, &Password::new(&entry.password), &fonts) {
            problems.push(format!("{}: {problem}", entry.path));
        }
    }
    let count = entries.len() + locked.document.len();
    println!("문서 {count}개, 문제 {}개", problems.len());
    for ((stage, what), (documents, count)) in lost {
        println!("{stage} 잃었다고 보고한 것: {what} 문서 {documents}개, {count}개");
    }
    for ((stage, what), count) in told {
        println!("{stage} 달라졌고 보고한 것: {what} {count}곳");
    }
    for ((stage, rule), count) in broken_rules {
        println!("구조 규칙에 새로 어긋난 것: {stage} {rule} 문서 {count}개");
    }
    if !problems.is_empty() {
        bail!("{}", problems.join("\n"));
    }
    Ok(())
}

const MODEL_ONLY: &str = "모델만으로 다시 쓰니";
const CHANGED: &str = "값을 바꾸니";
const LOCKED: &str = "corpus/password.toml";
/// 변경 추적 문서를 고치면 따로 둔 옛 본문을 빼고 이렇게 알린다. 남기면 한글이 그것을 읽어 고친 글이 보이지 않는다.
const REVIEW: &str = "변경 추적에서 지운 글의 기록";

/// 한글이 암호를 걸어 저장한 문서. 정답 PDF가 없어 채점용 목록에는 없다.
#[derive(Deserialize)]
struct LockedList {
    root: PathBuf,
    document: Vec<LockedEntry>,
}

#[derive(Deserialize)]
struct LockedEntry {
    path: String,
    sha256: String,
    password: String,
}

fn check_locked_document(bytes: &[u8], password: &Password, fonts: &Fonts) -> Result<(), String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let path = folder.path().join("암호 문서");
    std::fs::write(&path, bytes).map_err(|error| error.to_string())?;
    let open = || Session::open(&path, Some(password), fonts.clone()).map_err(|error| error.to_string());
    let mut session = open()?;
    if session.to_bytes().map_err(|error| error.to_string())?.0 != bytes {
        return Err("열었다 바로 저장했는데 파일이 다르다".into());
    }
    let paragraphs = session.document().sections[0].paragraphs.len();
    // 표가 든 문단은 아직 고칠 수 없으므로 고쳐지는 첫 문단을 쓴다.
    let edited = (1..=paragraphs).any(|at| {
        let params = json!({ "at": format!("s1/p{at}"), "text": "가" });
        session.run("text.insert", params).is_ok()
    });
    if !edited {
        return Err("고칠 수 있는 문단이 없다".into());
    }
    session.save(false).map_err(|error| error.to_string())?;
    if Session::open(&path, None, fonts.clone()).is_ok() {
        return Err("고쳐 저장하니 암호가 풀렸다".into());
    }
    if meanings(open()?.document()) != meanings(session.document()) {
        return Err("고쳐 저장하니 글이 달라졌다".into());
    }
    Ok(())
}

type Validate = fn(&[u8], Option<&Password>) -> Result<Vec<Finding>, String>;

fn validator(format: Format) -> Validate {
    match format {
        Format::Hwpx => |bytes, password| doocom_hwpx::validate(bytes, password).map_err(|error| error.to_string()),
        _ => |bytes, password| doocom_hwp5::validate(bytes, password).map_err(|error| error.to_string()),
    }
}

/// 저장한 파일들이 구조 규칙을 지켰는지
struct Rules {
    validate: Validate,
    /// 원본이 이미 어긋난 곳
    original: Broken,
    /// 언제 어느 규칙이 새로 어긋났는지와 그 예
    broken: BTreeMap<(&'static str, &'static str), String>,
    /// 언제 무엇을 잃었다고 보고했는지와 그 수
    lost: BTreeMap<(&'static str, String), usize>,
    /// 언제 무엇이 달라졌는지와 그 수. 잃었다고 보고한 것만이다.
    told: BTreeMap<(&'static str, String), usize>,
    /// 언제 무엇이 말없이 달라졌는지와 그 수와 예
    silent: BTreeMap<(&'static str, String), (usize, String)>,
}

impl Rules {
    fn new(format: Format, original: &[u8]) -> Result<Rules, String> {
        let validate = validator(format);
        Ok(Rules {
            validate,
            original: broken(validate, original, None)?,
            broken: BTreeMap::new(),
            lost: BTreeMap::new(),
            told: BTreeMap::new(),
            silent: BTreeMap::new(),
        })
    }

    /// 원본과 같은 형식으로 저장한 파일. 규칙마다 어긋난 곳이 원본보다 늘었는지 본다.
    fn saved(&mut self, stage: &'static str, bytes: &[u8]) -> Result<(), String> {
        self.locked(stage, bytes, None)
    }

    fn locked(&mut self, stage: &'static str, bytes: &[u8], password: Option<&Password>) -> Result<(), String> {
        let saved = broken(self.validate, bytes, password)?;
        self.add(stage, grown(&self.original, &saved, false));
        Ok(())
    }

    /// 문단 하나를 둘로 나눠 저장한 파일
    fn split(&mut self, stage: &'static str, bytes: &[u8]) -> Result<(), String> {
        let saved = broken(self.validate, bytes, None)?;
        self.add(stage, grown(&self.original, &saved, true));
        Ok(())
    }

    /// 다른 형식으로 바꾼 파일. 원본이 어긴 내용의 규칙에 해당하는 것만 뺀다.
    fn converted(&mut self, stage: &'static str, format: Format, bytes: &[u8]) -> Result<(), String> {
        let saved = broken(validator(format), bytes, None)?;
        self.add(stage, rules::converted(&self.original, &saved));
        Ok(())
    }

    /// 저장하고 다시 읽으니 달라진 것들과, 저장이 잃었다고 말한 것들
    fn compared(&mut self, stage: &'static str, found: Vec<Difference>, lost: &[String]) {
        let reasons = model::explain(&found, lost);
        for (own, reason) in found.into_iter().zip(reasons) {
            if let Some(reason) = reason {
                *self
                    .told
                    .entry((stage, format!("{} ({reason})", own.what)))
                    .or_default() += 1;
            } else {
                let known = self.silent.entry((stage, own.what));
                let known = known.or_insert_with(|| (0, format!("{}. {}", own.place, own.example)));
                known.0 += 1;
            }
        }
        // "구역 1 문단 2: 무엇 3개"에서 무엇만 모은다.
        for item in lost {
            let what = item.split_once(": ").map_or(item.as_str(), |(_, what)| what);
            let counted = what
                .rsplit_once(' ')
                .and_then(|(what, count)| Some((what, count.strip_suffix('개')?.parse().ok()?)));
            let (what, count) = counted.unwrap_or((what, 1));
            *self.lost.entry((stage, what.to_owned())).or_default() += count;
        }
    }

    fn add(&mut self, stage: &'static str, added: Added) {
        for (rule, example) in added {
            self.broken.entry((stage, rule)).or_insert(example);
        }
    }
}

fn broken(validate: Validate, bytes: &[u8], password: Option<&Password>) -> Result<Broken, String> {
    let findings = validate(bytes, password).map_err(|error| format!("구조를 보지 못했다: {error}"))?;
    Ok(by_rule(findings))
}

/// 두 형식 crate가 똑같이 내놓는 것
struct Opened<S> {
    document: Document,
    stored_layout: StoredLayout,
    source: S,
    inventory: Inventory,
}

type Written = Result<(Vec<u8>, SaveReport), String>;

/// 형식 하나를 읽고 쓰고 견주는 방법
struct Codec<S> {
    read: fn(&[u8]) -> Result<Opened<S>, String>,
    write: fn(&Document, &SettledLayout, &Opened<S>) -> Written,
    unlock: fn(&[u8], &Password) -> Result<Opened<S>, String>,
    /// 고치지 않고 저장한 결과에서 달라진 것
    difference: fn(&[u8], &[u8]) -> Result<(), String>,
    /// 값만 바꿔 저장한 결과에서 달라진 레코드나 태그의 수. 다른 것이 달라졌으면 오류다.
    changed: fn(&[u8], &[u8]) -> Result<usize, String>,
    resource: fn(&S, SourceToken) -> Option<Vec<u8>>,
}

macro_rules! codec {
    (@open $opened:expr) => {{
        let opened = $opened.map_err(|error| format!("읽기 실패: {error}"))?;
        Ok(Opened {
            document: opened.document,
            stored_layout: opened.stored_layout,
            source: opened.source,
            inventory: opened.inventory,
        })
    }};
    ($format:ident, $difference:expr, $changed:expr) => {
        Codec {
            read: |bytes| codec!(@open $format::read(bytes)),
            unlock: |bytes, password| codec!(@open $format::read_with(bytes, Some(password))),
            write: |document, settled, opened| {
                $format::write(document, settled, Some(&opened.source), Some(&opened.inventory))
                    .map_err(|error| format!("쓰기 실패: {error}"))
            },
            difference: $difference,
            changed: $changed,
            resource: |source, token| source.resource(token),
        }
    };
}

fn check_untouched_session(bytes: &[u8], fonts: &Fonts) -> Result<Session, String> {
    let mut session = Session::from_bytes(bytes, fonts.clone()).map_err(|error| error.to_string())?;
    let (saved, report) = session.to_bytes().map_err(|error| error.to_string())?;
    if saved == bytes {
        return Ok(session);
    }
    let first = report.rewritten.first().map_or("", String::as_str);
    Err(format!(
        "열었다 바로 저장했는데 파일이 다르다. 다시 쓴 것 {}개: {first} …",
        report.rewritten.len()
    ))
}

/// 모든 문단의 주소가 그 문단으로 되돌아온다. 그 주소로 안쪽 문단 하나를 고쳐 저장하면, 저장 보호가 다시 읽어 견준 결과도 같다.
fn check_addresses(mut session: Session, rules: &mut Rules) -> Result<(), String> {
    let document = session.document();
    let mut inside = vec![];
    for (path, _) in document.every_paragraph() {
        let text = Address::of(document, &path).to_string();
        let address: Address = text.parse().map_err(|error| format!("{error}"))?;
        if address.resolve(document).as_ref() != Ok(&path) {
            return Err(format!("주소 {text}가 다른 문단을 가리킨다"));
        }
        if !path.is_body() {
            inside.push(address);
        }
    }
    let Some(address) = inside.get(inside.len() / 2) else {
        return Ok(());
    };
    let params = json!({ "at": address, "text": "가\n나" });
    let failed = |error: String| format!("{address}에 글을 넣다가: {error}");
    session
        .run("text.insert", params)
        .map_err(|error| failed(error.to_string()))?;
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let file = folder.path().join("고친 문서");
    let report = match session.save_as(&file, false, false) {
        Err(SaveError::WouldLose(lost)) if unexplained(&lost).is_empty() => session.save_as(&file, false, true),
        report => report,
    };
    report.map_err(|error| failed(error.to_string()))?;
    let saved = std::fs::read(&file).map_err(|error| failed(error.to_string()))?;
    rules.split("안쪽 문단에 글을 넣으니", &saved)
}

fn check_file(format: Format, bytes: &[u8], rules: &mut Rules) -> Result<(), String> {
    let same = |a: &[u8], b: &[u8]| {
        if a == b {
            Ok(())
        } else {
            Err("파일이 다르다".into())
        }
    };
    let hwpx = codec!(doocom_hwpx, same, changed_tags);
    let hwp = codec!(doocom_hwp5, same_streams, changed_records);
    if format == Format::Hwpx {
        let opened = (hwpx.read)(bytes)?;
        check(&hwpx, bytes, &opened, rules)?;
        check_nested_edit(&hwpx, bytes, &opened, one_xml_paragraph, rules)?;
        return check_converted(
            &hwpx,
            &opened,
            "hwpx를 hwp로 바꾸니",
            rules,
            |document, inventory, rules, stage| {
                let (saved, report) = doocom_hwp5::write(document, &SettledLayout::default(), None, Some(inventory))
                    .map_err(|error| error.to_string())?;
                rules.converted(stage, Format::Hwp, &saved)?;
                Ok((whole(&hwp, &(hwp.read)(&saved)?), report.lost))
            },
        );
    }
    let opened = (hwp.read)(bytes)?;
    check(&hwp, bytes, &opened, rules)?;
    check_one_edit(&hwp, bytes, &opened, rules)?;
    check_nested_edit(&hwp, bytes, &opened, one_record_paragraph, rules)?;
    check_converted(
        &hwp,
        &opened,
        "hwp를 hwpx로 바꾸니",
        rules,
        |document, inventory, rules, stage| {
            let (saved, report) = doocom_hwpx::write(document, &SettledLayout::default(), None, Some(inventory))
                .map_err(|error| error.to_string())?;
            rules.converted(stage, Format::Hwpx, &saved)?;
            Ok((whole(&hwpx, &(hwpx.read)(&saved)?), report.lost))
        },
    )
}

/// 그림의 내용까지 담은 문서
fn whole<S>(codec: &Codec<S>, opened: &Opened<S>) -> Document {
    with_contents(&opened.document, |token| (codec.resource)(&opened.source, token))
}

fn check<S>(codec: &Codec<S>, bytes: &[u8], opened: &Opened<S>, rules: &mut Rules) -> Result<(), String> {
    let settled = stored_as_settled(&opened.document, &opened.stored_layout);
    let (same, report) = (codec.write)(&opened.document, &settled, opened)?;
    (codec.difference)(bytes, &same).map_err(|what| format!("고치지 않고 저장했는데 {what}"))?;
    if !report.lost.is_empty() {
        return Err(format!("고치지 않고 저장했는데 잃었다고 한다: {:?}", report.lost));
    }

    let mut touched = opened.document.clone();
    for section in &mut touched.sections {
        Arc::make_mut(section).paragraphs.iter_mut().for_each(touch);
    }
    let (rewritten, report) = (codec.write)(&touched, &settled, opened)?;
    rules.saved("모든 문단을 새로 쓰니", &rewritten)?;
    let again = (codec.read)(&rewritten)?;
    if meanings(&touched) != meanings(&again.document) {
        return Err("모든 문단을 새로 쓰니 뜻이 달라졌다".into());
    }
    if stored_as_settled(&again.document, &again.stored_layout) != settled {
        return Err("모든 문단을 새로 쓰니 줄 배치가 달라졌다".into());
    }
    rules.compared("모든 문단을 새로 쓰니", vec![], &report.lost);
    check_changed_styles(codec, opened, rules)?;
    let full = whole(codec, opened);
    check_model(codec, opened, &full, rules)?;
    for changed in model::with_other_values(&opened.document) {
        check_changed_values(codec, bytes, (opened, &full), changed, rules)?;
    }
    // 잠그는 데는 한 비트씩 셈해야 해서 큰 문서까지 하면 검사가 세 배 넘게 길어진다.
    if bytes.len() <= 256 << 10 {
        check_locking(codec, opened, rules)?;
    }
    Ok(())
}

/// 암호를 걸어 저장하면 암호 없이는 열리지 않고, 암호로 열거나 다시 풀어도 뜻과 줄 배치가 같다.
fn check_locking<S>(codec: &Codec<S>, opened: &Opened<S>, rules: &mut Rules) -> Result<(), String> {
    let password = Password::new("Doocom 1!");
    let same = |other: &Opened<S>| {
        let lines = |own: &Opened<S>| stored_as_settled(&own.document, &own.stored_layout);
        meanings(&other.document) == meanings(&opened.document)
            && other.document.styles == opened.document.styles
            && lines(other) == lines(opened)
    };
    let protected = |own: &Opened<S>, protection| {
        let document = Document {
            protection,
            ..own.document.clone()
        };
        let settled = stored_as_settled(&own.document, &own.stored_layout);
        (codec.write)(&document, &settled, own)
    };
    let (locked, _) = protected(opened, protection::Protection::Password(password.clone()))?;
    if (codec.read)(&locked).is_ok() {
        return Err("암호를 걸었는데 그냥 열린다".into());
    }
    rules.locked("암호를 거니", &locked, Some(&password))?;
    let own = (codec.unlock)(&locked, &password)?;
    if !same(&own) {
        return Err("암호를 거니 문서가 달라졌다".into());
    }
    let (plain, _) = protected(&own, protection::Protection::None)?;
    rules.saved("암호를 푸니", &plain)?;
    if !same(&(codec.read)(&plain)?) {
        return Err("암호를 풀니 문서가 달라졌다".into());
    }
    Ok(())
}

/// 원본의 이름표를 떼고 저장해도 다시 읽은 모델이 같다. 모델만으로 새로 쓴 것이 원본에서 옮긴 것과 같은 뜻인지 본다.
fn check_model<S>(codec: &Codec<S>, opened: &Opened<S>, full: &Document, rules: &mut Rules) -> Result<(), String> {
    let document = model::without_tokens(&opened.document);
    let settled = stored_as_settled(&opened.document, &opened.stored_layout);
    let (saved, report) = (codec.write)(&document, &settled, opened)?;
    rules.saved(MODEL_ONLY, &saved)?;
    let again = (codec.read)(&saved)?;
    let found = model::differences(full, &whole(codec, &again), false);
    rules.compared(MODEL_ONLY, found, &report.lost);
    Ok(())
}

/// 값들을 바꾸면 그대로 읽히고, 파일에서는 그 값이 적힌 곳만 달라진다.
fn check_changed_values<S>(
    codec: &Codec<S>,
    bytes: &[u8],
    (opened, full): (&Opened<S>, &Document),
    model::Changed { document, places }: model::Changed,
    rules: &mut Rules,
) -> Result<(), String> {
    let settled = stored_as_settled(&document, &opened.stored_layout);
    let (saved, report) = (codec.write)(&document, &settled, opened)?;
    let lost = unexplained(&report.lost);
    if !lost.is_empty() {
        return Err(format!("{CHANGED} 잃었다고 한다: {lost:?}"));
    }
    rules.saved(CHANGED, &saved)?;
    let changed = (codec.changed)(bytes, &saved).map_err(|what| format!("{CHANGED} {what}"))?;
    if changed != places {
        return Err(format!("{CHANGED} {places}곳이 아니라 {changed}곳이 다르다"));
    }
    let again = (codec.read)(&saved)?;
    let expected = Document {
        resources: full.resources.clone(),
        ..document
    };
    let found = model::differences(&expected, &whole(codec, &again), false);
    rules.compared(CHANGED, found, &[]);
    Ok(())
}

/// 두 hwpx의 구역에서 서로 다른 태그의 수. 태그의 수부터 다르면 오류다.
fn changed_tags(before: &[u8], after: &[u8]) -> Result<usize, String> {
    let open = |bytes| zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| error.to_string());
    let (mut before, mut after) = (open(before)?, open(after)?);
    // 고치면 첫 쪽의 그림은 빠지고, 나머지 파트의 차례는 그대로다.
    let parts = |zip: &zip::ZipArchive<_>| -> Vec<usize> {
        let is_kept = |index: &usize| match zip.name_for_index(*index) {
            Some(Ok(name)) => !is_image(&name),
            _ => true,
        };
        (0..zip.len()).filter(is_kept).collect()
    };
    let (olds, news) = (parts(&before), parts(&after));
    if olds.len() != news.len() {
        return Err("파트의 수가 다르다".into());
    }
    let mut count = 0;
    for (old_at, new_at) in olds.into_iter().zip(news) {
        // 압축한 채로 같으면 풀어 볼 것이 없다.
        let packed = |zip: &mut zip::ZipArchive<_>, index: usize| -> Result<(String, Vec<u8>), String> {
            let mut file = zip.by_index_raw(index).map_err(|error| error.to_string())?;
            let mut data = vec![];
            file.read_to_end(&mut data).map_err(|error| error.to_string())?;
            let name = file.name().map_err(|error| error.to_string())?.into_owned();
            Ok((name, data))
        };
        let (old, new) = (packed(&mut before, old_at)?, packed(&mut after, new_at)?);
        if old == new {
            continue;
        }
        let name = old.0;
        if name != new.0 {
            return Err(format!("{name}의 자리에 {}이 있다", new.0));
        }
        let text = |zip: &mut zip::ZipArchive<_>, index: usize| -> Result<String, String> {
            let mut file = zip.by_index(index).map_err(|error| error.to_string())?;
            let mut text = String::new();
            file.read_to_string(&mut text).map_err(|error| error.to_string())?;
            Ok(text)
        };
        let (old, new) = (text(&mut before, old_at)?, text(&mut after, new_at)?);
        if !name.starts_with("Contents/section") && !name.starts_with("Contents/masterpage") && old != new {
            return Err(format!("{name}이 다르다"));
        }
        let (old, new): (Vec<&str>, Vec<&str>) = (old.split('>').collect(), new.split('>').collect());
        if old.len() != new.len() {
            return Err(format!("{name}의 태그가 {}개에서 {}개가 됐다", old.len(), new.len()));
        }
        count += old.iter().zip(&new).filter(|(old, new)| old != new).count();
    }
    Ok(count)
}

/// 두 형식의 첫 쪽 그림. 문서를 고치면 옛것이라 빠진다.
fn is_image(name: &str) -> bool {
    name == "/PrvImage" || name.starts_with("Preview/PrvImage")
}

fn is_preview(name: &str) -> bool {
    is_image(name) || matches!(name, "/PrvText" | "Preview/PrvText.txt")
}

type Converted = Result<(Document, Vec<String>), String>;

/// 다른 형식으로 써도 문단의 글과 모양 번호와 채우기의 그림이 같고, 표와 개체와 설정까지 같다. `convert`는 바꾼 문서와 잃었다고 보고한 것을 준다.
fn check_converted<S>(
    codec: &Codec<S>,
    opened: &Opened<S>,
    stage: &'static str,
    rules: &mut Rules,
    convert: impl FnOnce(&Document, &Inventory, &mut Rules, &'static str) -> Converted,
) -> Result<(), String> {
    let document = whole(codec, opened);
    let (converted, lost) =
        convert(&document, &opened.inventory, rules, stage).map_err(|error| format!("{stage} 실패: {error}"))?;
    rules.compared(stage, model::differences(&document, &converted, true), &lost);
    // 앱이 저장한 뒤에 하는 확인이 멀쩡한 문서를 막지 않는다.
    let report = SaveReport {
        lost,
        ..SaveReport::default()
    };
    saved::compare_rewritten(&compared(&converted), &compared(&document), &report)
        .map_err(|error| format!("{stage} 저장 뒤의 확인이 멈춘다: {error}"))?;
    let texts = |document: &Document| -> Vec<_> {
        let own = document.paragraphs();
        own.map(|(path, p)| (path.section(), p.plain_text(), p.para_shape, p.style))
            .collect()
    };
    let pictures = |document: &Document| {
        let fills = document.styles.border_fills.as_slice().iter();
        let bullets = document.styles.bullets.as_slice().iter();
        let content = |image: Image| match &document.resources.get(image.resource.0)?.data {
            ResourceData::New(bytes) => Some(bytes.clone()),
            _ => None,
        };
        let mut fills: Vec<_> = fills.map(|own| content(own.fill.image?.image)).collect();
        // 바꾼 문서의 끝에는 보이지 않는 테두리가 더 있을 수 있다.
        fills.truncate(fills.iter().rposition(Option::is_some).map_or(0, |last| last + 1));
        (fills, bullets.map(|own| content(own.image?)).collect::<Vec<_>>())
    };
    if pictures(&document) != pictures(&converted) {
        return Err(format!("{stage} 채우기나 글머리표의 그림이 달라졌다"));
    }
    let (before, after) = (texts(&document), texts(&converted));
    if before.len() != after.len() {
        return Err(format!(
            "{stage} 문단이 {}개에서 {}개가 됐다",
            before.len(),
            after.len()
        ));
    }
    match before.iter().zip(&after).position(|(before, after)| before != after) {
        Some(at) => Err(format!(
            "{stage} {at}번째 문단이 달라졌다: {:?} → {:?}",
            before[at], after[at]
        )),
        None => Ok(()),
    }
}

/// 그림의 내용까지 담은 문서를 견줄 수 있게 한 것
fn compared(document: &Document) -> Compared<'_> {
    let content = |own: &Resource| match &own.data {
        ResourceData::New(bytes) => {
            let mut hasher = DefaultHasher::new();
            bytes.hash(&mut hasher);
            Some(hasher.finish().to_string())
        }
        ResourceData::Linked(path) => Some(path.clone()),
        ResourceData::Stored(_) | ResourceData::Missing => None,
    };
    Compared {
        document,
        contents: document.resources.as_slice().iter().map(content).collect(),
    }
}

/// 두 hwp에서 서로 다른 레코드의 수. 스트림이나 레코드의 수부터 다르면 오류다.
fn changed_records(before: &[u8], after: &[u8]) -> Result<usize, String> {
    let (before, after) = edited_streams(before, after)?;
    if !before.keys().eq(after.keys()) {
        return Err("스트림의 목록이 다르다".into());
    }
    let mut count = 0;
    for (name, old) in before.iter().filter(|(name, old)| after[*name] != **old) {
        if !name.starts_with("/BodyText/") {
            return Err(format!("{name}이 다르다"));
        }
        let (old, new) = (records(old)?, records(&after[name])?);
        if old.len() != new.len() {
            return Err(format!("{name}의 레코드가 {}개에서 {}개가 됐다", old.len(), new.len()));
        }
        count += old.iter().zip(&new).filter(|(old, new)| old != new).count();
    }
    Ok(count)
}

/// 문서 정보와 표마다의 항목 하나를 고치거나 더해 저장하고 다시 읽으면 그대로이고, 글은 달라지지 않는다.
fn check_changed_styles<S>(codec: &Codec<S>, opened: &Opened<S>, rules: &mut Rules) -> Result<(), String> {
    let mut document = opened.document.clone();
    let styles = Arc::make_mut(&mut document.styles);
    if let Some(shape) = styles.char_shapes.last_mut() {
        shape.bold = !shape.bold;
    }
    if let Some(shape) = styles.para_shapes.first_mut() {
        shape.margin_left = HwpUnit(777).into();
    }
    if let Some(border) = styles.border_fills.get_mut(1) {
        border.shadow = !border.shadow;
    }
    if let Some(style) = styles.named.first_mut() {
        style.name.push('새');
    }
    // 앱처럼 있는 모양을 바꿔 더한다. 글꼴이나 탭의 표가 빈 문서에는 새 모양이 가리킬 것이 없어 더하지 않는다.
    if let Some(shape) = styles.char_shapes.last().cloned()
        && styles.fonts.0.iter().all(|fonts| !fonts.is_empty())
    {
        styles.char_shapes.push(CharShape {
            italic: !shape.italic,
            ..shape
        });
    }
    if let Some(shape) = styles.para_shapes.last().cloned()
        && !styles.tab_stops.is_empty()
    {
        styles.para_shapes.push(ParaShape {
            margin_right: HwpUnit(888).into(),
            ..shape
        });
    }
    styles.border_fills.push(BorderFill::default());
    styles.numberings.push(Numbering {
        start: 1,
        levels: vec![NumberingLevel::default(); 10],
    });
    let information = Arc::make_mut(&mut document.information);
    information.title.push_str("<새> 제목");
    information.modified = Some(Timestamp(1_798_119_659));
    let (saved, report) = (codec.write)(&document, &SettledLayout::default(), opened)?;
    let lost = unexplained(&report.lost);
    if !lost.is_empty() {
        return Err(format!("모양 표를 고치고 저장했는데 잃었다고 한다: {lost:?}"));
    }
    rules.saved("모양 표를 고치니", &saved)?;
    let again = (codec.read)(&saved)?.document;
    if again.information != document.information {
        return Err("고친 문서 정보가 다르게 저장됐다".into());
    }
    let changed = again.styles.differences(&document.styles);
    if !changed.is_empty() {
        return Err(format!("고친 모양 표가 다르게 저장됐다: {changed:?}"));
    }
    if meanings(&again) != meanings(&opened.document) {
        return Err("모양 표만 고쳤는데 글이 달라졌다".into());
    }
    Ok(())
}

/// 문단 끝에 글자를 넣는다. 끝에 있는 폭 없는 표시는 파일에 위치로만 적히기도 해서, 그 뒤에 넣으면 다시 읽을 때 순서가 달라질 수 있다.
fn touch(paragraph: &mut Arc<Paragraph>) {
    touch_inside(paragraph, &mut |inside| touch(inside));
    touch_only(paragraph);
}

/// 바로 안쪽의 문단마다 `change`를 부른다.
fn touch_inside(paragraph: &mut Arc<Paragraph>, change: &mut dyn FnMut(&mut Arc<Paragraph>)) {
    let paragraph = Arc::make_mut(paragraph);
    let places: Vec<usize> = paragraph.controls().map(|(at, _)| at).collect();
    for at in places {
        let lists = paragraph
            .control_mut(at)
            .into_iter()
            .flat_map(|control| &mut control.lists);
        lists.for_each(|list| list.paragraphs.iter_mut().for_each(&mut *change));
    }
}

/// 안쪽의 문단은 두고 이 문단에만 넣는다.
fn touch_only(paragraph: &mut Arc<Paragraph>) {
    let paragraph = Arc::make_mut(paragraph);
    let is_mark = |inline: &&Inline| matches!(inline, Inline::Control(c) if c.kind == ControlKind::Mark);
    let marks = paragraph.inlines().iter().rev().take_while(is_mark).count();
    let trailing = paragraph
        .units()
        .iter()
        .rev()
        .take_while(|unit| **unit == OBJECT)
        .count();
    paragraph.insert_text(paragraph.len() - marks.min(trailing), "가", None);
}

/// 컨트롤 안의 문단 하나만 고치면, 원본에서 달라지는 곳은 그 문단의 것뿐이다. `within`은 달라진 곳이 문단 하나 안인지 본다.
fn check_nested_edit<S>(
    codec: &Codec<S>,
    bytes: &[u8],
    opened: &Opened<S>,
    within: fn(&[u8], &[u8]) -> Result<(), String>,
    rules: &mut Rules,
) -> Result<(), String> {
    // 안에 또 글을 품은 문단은 새로 적을 때 그 글까지 한 덩어리로 달라 보이므로 뺀다.
    let plain = |p: &Paragraph| p.controls().all(|(_, control)| control.lists.is_empty());
    let nested = opened.document.every_paragraph();
    let nested = nested.filter(|(path, p)| !path.is_body() && plain(p));
    let nested: Vec<ParagraphPath> = nested.map(|(path, _)| path).collect();
    // 가운데와 가장 깊은 것
    let deepest = nested.iter().max_by_key(|path| depth(path));
    let picks = [nested.get(nested.len() / 2), deepest];
    for target in picks.into_iter().flatten() {
        let mut document = opened.document.clone();
        let own = document.list_mut(target).and_then(|list| list.get_mut(target.index()));
        touch_only(own.ok_or("고칠 문단이 없다")?);
        let settled = stored_as_settled(&document, &opened.stored_layout);
        let (saved, report) = (codec.write)(&document, &settled, opened)?;
        let lost = unexplained(&report.lost);
        if !lost.is_empty() {
            return Err(format!("안쪽 문단을 고쳤는데 잃었다고 한다: {lost:?}"));
        }
        rules.saved("안쪽 문단 하나를 고치니", &saved)?;
        within(bytes, &saved).map_err(|what| format!("안쪽 문단 {target:?}만 고쳤는데 {what}"))?;
        if meanings(&(codec.read)(&saved)?.document) != meanings(&document) {
            return Err(format!("안쪽 문단 {target:?}를 고치니 뜻이 달라졌다"));
        }
    }
    Ok(())
}

fn depth(path: &ParagraphPath) -> usize {
    path.owner().map_or(0, |(owner, _)| 1 + depth(&owner.path))
}

/// 두 글에서 앞뒤로 같은 곳을 뺀 자리
fn differing<T: PartialEq>(before: &[T], after: &[T]) -> std::ops::Range<usize> {
    let head = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    let rest = before[head..].iter().rev().zip(after[head..].iter().rev());
    head..before.len() - rest.take_while(|(a, b)| a == b).count()
}

fn one_xml_paragraph(before: &[u8], after: &[u8]) -> Result<(), String> {
    let sections = |bytes: &[u8]| -> Result<Vec<(String, Vec<u8>)>, String> {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
        let mut out = vec![];
        for index in 0..zip.len() {
            let mut file = zip.by_index(index).map_err(|error| error.to_string())?;
            let mut data = vec![];
            file.read_to_end(&mut data).map_err(|error| error.to_string())?;
            // 미리보기 글은 본문을 따라 바뀌고 그림은 빠진다.
            let name = file.name().map_err(|error| error.to_string())?.into_owned();
            if !is_preview(&name) {
                out.push((name, data));
            }
        }
        Ok(out)
    };
    let (before, after) = (sections(before)?, sections(after)?);
    let changed: Vec<_> = before.iter().zip(&after).filter(|(old, new)| old != new).collect();
    let [((_, old), (_, new))] = changed[..] else {
        return Err(format!("파트 {}개가 다르다", changed.len()));
    };
    let range = differing(old, new);
    let start = old[..range.start]
        .windows(3)
        .rposition(|tag| tag == b":p " || tag == b"<p ");
    let touched = String::from_utf8_lossy(&old[range.clone()]).into_owned();
    if start.is_none() || touched.contains(":p ") || touched.contains(":p>") {
        return Err(format!("다른 문단까지 {}바이트가 다르다", range.len()));
    }
    Ok(())
}

fn one_record_paragraph(before: &[u8], after: &[u8]) -> Result<(), String> {
    let (before, after) = edited_streams(before, after)?;
    let changed: Vec<_> = before
        .iter()
        // 미리보기 글은 본문을 따라 바뀌고 그림은 빠진다.
        .filter(|(name, old)| !is_preview(name) && after.get(*name) != Some(old))
        .collect();
    let [(name, old)] = changed[..] else {
        return Err(format!("스트림 {}개가 다르다", changed.len()));
    };
    let (old, new) = (records(old)?, records(&after[name])?);
    let range = differing(&old, &new);
    // 문단 머리와 글, 글자 모양, 줄 배치, 영역 태그의 태그는 66에서 70까지 이어져 있다.
    let tag = |record: &&[u8]| u16::from_le_bytes([record[0], record[1]]) & 0x3FF;
    let own = old[range.clone()].iter().map(tag);
    let (heads, others) = own.fold((0, 0), |(heads, others), tag| match tag {
        66 => (heads + 1, others),
        67..=70 => (heads, others),
        _ => (heads, others + 1),
    });
    if heads > 1 || others > 0 {
        return Err(format!("레코드 {}개가 다르다", range.len()));
    }
    Ok(())
}

/// 머리까지 포함한 레코드들
fn records(data: &[u8]) -> Result<Vec<&[u8]>, String> {
    let mut out = vec![];
    let mut at = 0;
    while at < data.len() {
        let size = |at: usize| {
            let bytes = data.get(at..at + 4).and_then(|bytes| bytes.try_into().ok());
            bytes.map(u32::from_le_bytes).ok_or("레코드 머리가 잘렸다")
        };
        let head = size(at)?;
        let end = at
            + match head >> 20 {
                0xFFF => 8 + size(at + 4)? as usize,
                size => 4 + size as usize,
            };
        out.push(data.get(at..end).ok_or("레코드가 구역 끝을 넘는다")?);
        at = end;
    }
    Ok(out)
}

/// 구역마다 가운데 문단 하나만 고치면 나머지 문단의 레코드는 그대로다.
fn check_one_edit<S>(codec: &Codec<S>, bytes: &[u8], opened: &Opened<S>, rules: &mut Rules) -> Result<(), String> {
    let mut document = opened.document.clone();
    for section in &mut document.sections {
        let paragraphs = &mut Arc::make_mut(section).paragraphs;
        let middle = paragraphs.len() / 2;
        touch_only(&mut paragraphs[middle]);
    }
    let settled = stored_as_settled(&document, &opened.stored_layout);
    let (saved, _) = (codec.write)(&document, &settled, opened)?;
    rules.saved("문단 하나를 고치니", &saved)?;
    let (before, after) = edited_streams(bytes, &saved)?;
    if !before.keys().eq(after.keys()) {
        return Err("문단 하나를 고쳤는데 스트림의 목록이 다르다".into());
    }
    for (name, old) in &before {
        let new = &after[name];
        if !name.starts_with("/BodyText/") {
            if old != new && name != "/PrvText" {
                return Err(format!("문단 하나를 고쳤는데 {name}이 다르다"));
            }
            continue;
        }
        let (old, new) = (split_paragraphs(old)?, split_paragraphs(new)?);
        let differing = old.iter().zip(&new).enumerate().filter(|(_, (old, new))| old != new);
        let differing: Vec<usize> = differing.map(|(index, _)| index).collect();
        if old.len() != new.len() || differing != [old.len() / 2] {
            return Err(format!("{name}에서 문단 하나를 고쳤는데 문단 {differing:?}이 다르다"));
        }
    }
    Ok(())
}

fn same_streams(before: &[u8], after: &[u8]) -> Result<(), String> {
    let (before, after) = (streams(before)?, streams(after)?);
    if !before.keys().eq(after.keys()) {
        return Err("스트림의 목록이 다르다".into());
    }
    match before.iter().find(|(name, bytes)| after[*name] != **bytes) {
        Some((name, _)) => Err(format!("{name}의 내용이 다르다")),
        None => Ok(()),
    }
}

type Streams = BTreeMap<String, Vec<u8>>;

/// hwp 파일의 모든 스트림을 압축을 푼 내용으로. 시험하는 crate의 읽기를 쓰지 않는다.
fn streams(bytes: &[u8]) -> Result<Streams, String> {
    let failed = |error: std::io::Error| format!("복합 파일을 열지 못했다: {error}");
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes)).map_err(failed)?;
    let entries: Vec<_> = file.walk().filter(cfb::Entry::is_stream).collect();
    let mut out = BTreeMap::new();
    for entry in entries {
        let mut data = vec![];
        let mut stream = file.open_stream(entry.path()).map_err(failed)?;
        stream.read_to_end(&mut data).map_err(failed)?;
        out.insert(entry.path().display().to_string(), data);
    }
    let compressed = out
        .get("/FileHeader")
        .and_then(|header| header.get(36))
        .is_some_and(|flags| flags & 1 != 0);
    for (name, data) in &mut out {
        if compressed && (name == "/DocInfo" || name.starts_with("/BodyText/")) {
            let mut plain = vec![];
            let read = DeflateDecoder::new(&data[..]).read_to_end(&mut plain);
            read.map_err(|error| format!("{name}의 압축을 풀지 못했다: {error}"))?;
            *data = plain;
        }
    }
    Ok(out)
}

/// 고치기 전과 고친 뒤의 스트림. 고치면 빠지는 것, 곧 첫 쪽의 그림과 변경 추적 문서가 따로 둔 옛 본문은 뺀다. 그 본문과 함께 꺼지는 파일 머리의 14번 비트도 끈 것으로 본다.
fn edited_streams(before: &[u8], after: &[u8]) -> Result<(Streams, Streams), String> {
    let (mut before, mut after) = (streams(before)?, streams(after)?);
    before.retain(|name, _| !is_image(name));
    after.retain(|name, _| !is_image(name));
    let is_review = |name: &String| name.starts_with("/ViewText/");
    if before.keys().any(is_review) && !after.keys().any(is_review) {
        before.retain(|name, _| !is_review(name));
        if let Some(flags) = before.get_mut("/FileHeader").and_then(|own| own.get_mut(37)) {
            *flags &= !(1 << 6);
        }
    }
    Ok((before, after))
}

/// 잃었다고 한 것 가운데 까닭을 모르는 것. 변경 추적 문서를 고치면 따로 둔 옛 본문은 빠지고, 저장은 그것을 말하고 허락을 받는다.
fn unexplained(lost: &[String]) -> Vec<&String> {
    lost.iter().filter(|own| *own != REVIEW).collect()
}

/// 구역의 레코드를 가장 바깥 문단마다 나눈다.
fn split_paragraphs(data: &[u8]) -> Result<Vec<&[u8]>, String> {
    let word = |at: usize| {
        let bytes = data.get(at..at + 4).and_then(|bytes| bytes.try_into().ok());
        bytes.map(u32::from_le_bytes).ok_or("레코드 머리가 잘렸다")
    };
    let mut starts = vec![];
    let mut at = 0;
    while at < data.len() {
        let head = word(at)?;
        if head >> 10 & 0x3FF == 0 {
            starts.push(at);
        }
        at += match head >> 20 {
            0xFFF => 8 + word(at + 4)? as usize,
            size => 4 + size as usize,
        };
    }
    let ends = starts.iter().skip(1).copied().chain([data.len()]);
    let pieces = starts.iter().zip(ends).map(|(start, end)| data.get(*start..end));
    pieces
        .collect::<Option<_>>()
        .ok_or_else(|| "레코드가 구역 끝을 넘는다".into())
}

/// 파일에 있던 줄 배치를 그대로 다시 적게 한다.
fn stored_as_settled(document: &Document, stored: &StoredLayout) -> SettledLayout {
    let lines = |paragraph: &Paragraph| stored.lines.get(&paragraph.source?).cloned();
    SettledLayout {
        lines: document
            .every_paragraph()
            .filter_map(|(path, p)| Some((path, lines(p)?)))
            .collect(),
    }
}

type Meaning = (Vec<u16>, Vec<ShapeRun>, Vec<String>, String);

/// 원본 이름표를 뺀 문단의 뜻. 이름표는 읽을 때마다 새로 붙는다.
fn meanings(document: &Document) -> Vec<Meaning> {
    let inline = |inline: &Inline| match inline {
        Inline::Tab(tab) => format!("{:?} {} {}", tab.width, tab.leader, tab.kind),
        Inline::Control(control) => format!("{:?}", control.kind),
    };
    let meaning = |p: &Paragraph| {
        let rest = format!("{:?} {:?} {:?}", p.para_shape, p.style, p.breaks);
        (
            p.units().to_vec(),
            p.shapes().to_vec(),
            p.inlines().iter().map(inline).collect(),
            rest,
        )
    };
    document
        .every_paragraph()
        .map(|(_, paragraph)| meaning(paragraph))
        .collect()
}
