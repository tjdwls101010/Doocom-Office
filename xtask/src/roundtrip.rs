//! 한글이 저장한 실제 문서를 읽고 다시 써 본다. 손으로 만든 예에 없는 꼴을 찾는 것이 목적이다.
//!
//! 고치지 않고 저장하면 파일이 원본과 같은가. 조판을 거치는 `Session`으로 저장해도 같은가. 모든 문단의 주소가 그 문단으로 되돌아오고, 그 주소로 안쪽 문단을 고쳐 저장할 수 있는가. 모든 문단을 새로 써도 다시 읽은 뜻과 줄 배치가 같은가. 모양 표와 문서 정보를 고치고 더해도 그대로 저장되는가. 다른 형식으로 써도 글과 모양과 채우기의 그림이 같은가. 암호를 걸어 저장한 것을 다시 열고 풀어도 같은가. hwp는 문단 하나만 고치면 그 문단의 레코드만 바뀌는지도 본다. 이렇게 저장한 파일마다 구조 규칙(docs/validate.md)에 어긋난 곳이 원본보다 늘었는지도 본다.
//!
//! 한글이 암호를 걸어 저장한 문서(`corpus/password.toml`)는 고치지 않으면 파일이 같고, 고쳐 저장해도 그 암호로 열리는지 본다.

mod rules;

use crate::corpus::{Entry, Format, List, Protection, Set, in_parallel, read_checked};
use anyhow::{Result, bail};
use clap::Args;
use doocom_engine::{Address, Password, Session};
use doocom_fonts::Fonts;
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::Document,
    information::Timestamp,
    paragraph::{ControlKind, Inline, OBJECT, Paragraph, ShapeRun},
    position::ParagraphPath,
    protection,
    resource::ResourceData,
    save::{Inventory, SaveReport, with_contents},
    stored_layout::{SettledLayout, StoredLayout},
    style::{BorderFill, CharShape, Numbering, NumberingLevel, ParaShape},
    validate::Finding,
};
use flate2::read::DeflateDecoder;
use rules::{Added, Broken, by_rule, grown};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::BTreeMap,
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
    let entries: Vec<&Entry> = list.document.iter().filter(supported).collect();
    let fonts = Fonts::installed()?;
    let mut problems = vec![];
    let mut lost: BTreeMap<String, usize> = BTreeMap::new();
    let outcomes = in_parallel(&entries, |entry| -> Result<_> {
        let bytes = read_checked(&list.root.join(&entry.path), &entry.sha256)?;
        let mut rules = match Rules::new(entry.format, &bytes) {
            Ok(rules) => rules,
            Err(problem) => return Ok((Err(problem), BTreeMap::new())),
        };
        let report = catch_unwind(AssertUnwindSafe(|| {
            check_untouched_session(&bytes, &fonts)?;
            check_addresses(&bytes, &fonts, &mut rules)?;
            check_file(entry.format, &bytes, &mut rules)
        }));
        Ok((report.unwrap_or_else(|_| Err("패닉".into())), rules.broken))
    });
    let mut broken_rules: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for (entry, outcome) in entries.iter().zip(outcomes) {
        let (report, broken) = outcome?;
        for ((stage, rule), example) in &broken {
            *broken_rules.entry((stage, rule)).or_default() += 1;
            problems.push(format!(
                "{}: {stage} 구조 규칙에 어긋났다. {rule}: {example}",
                entry.path
            ));
        }
        match report {
            Err(problem) => problems.push(format!("{}: {problem}", entry.path)),
            Ok(report) if !report.lost.is_empty() => {
                // "구역 1 문단 2: 무엇"에서 무엇만 모은다. 값은 문서마다 다르므로 뗀다.
                for item in &report.lost {
                    let what = item.split_once(": ").map_or(item.as_str(), |(_, what)| what);
                    *lost
                        .entry(what.split('=').next().unwrap_or(what).to_owned())
                        .or_default() += 1;
                }
            }
            Ok(_) => {}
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
    for (what, count) in lost {
        println!("새로 쓸 때 잃었다고 보고한 것: {what} {count}개");
    }
    for ((stage, rule), count) in broken_rules {
        println!("구조 규칙에 새로 어긋난 것: {stage} {rule} 문서 {count}개");
    }
    if !problems.is_empty() {
        bail!("{}", problems.join("\n"));
    }
    Ok(())
}

const LOCKED: &str = "corpus/password.toml";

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
}

impl Rules {
    fn new(format: Format, original: &[u8]) -> Result<Rules, String> {
        let validate = validator(format);
        Ok(Rules {
            validate,
            original: broken(validate, original, None)?,
            broken: BTreeMap::new(),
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
    fn converted(&mut self, format: Format, bytes: &[u8]) -> Result<(), String> {
        let saved = broken(validator(format), bytes, None)?;
        self.add("형식을 바꾸니", rules::converted(&self.original, &saved));
        Ok(())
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
    ($format:ident, $difference:expr) => {
        Codec {
            read: |bytes| codec!(@open $format::read(bytes)),
            unlock: |bytes, password| codec!(@open $format::read_with(bytes, Some(password))),
            write: |document, settled, opened| {
                $format::write(document, settled, Some(&opened.source), Some(&opened.inventory))
                    .map_err(|error| format!("쓰기 실패: {error}"))
            },
            difference: $difference,
        }
    };
}

fn check_untouched_session(bytes: &[u8], fonts: &Fonts) -> Result<(), String> {
    let mut session = Session::from_bytes(bytes, fonts.clone()).map_err(|error| error.to_string())?;
    let (saved, report) = session.to_bytes().map_err(|error| error.to_string())?;
    if saved == bytes {
        return Ok(());
    }
    let first = report.rewritten.first().map_or("", String::as_str);
    Err(format!(
        "열었다 바로 저장했는데 파일이 다르다. 다시 쓴 것 {}개: {first} …",
        report.rewritten.len()
    ))
}

/// 모든 문단의 주소가 그 문단으로 되돌아온다. 그 주소로 안쪽 문단 하나를 고쳐 저장하면, 저장 보호가 다시 읽어 견준 결과도 같다.
fn check_addresses(bytes: &[u8], fonts: &Fonts, rules: &mut Rules) -> Result<(), String> {
    let mut session = Session::from_bytes(bytes, fonts.clone()).map_err(|error| error.to_string())?;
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
    let report = session.save_as(&file, false, false);
    report.map_err(|error| failed(error.to_string()))?;
    let saved = std::fs::read(&file).map_err(|error| failed(error.to_string()))?;
    rules.split("안쪽 문단에 글을 넣으니", &saved)
}

fn check_file(format: Format, bytes: &[u8], rules: &mut Rules) -> Result<SaveReport, String> {
    if format == Format::Hwpx {
        let same = |a: &[u8], b: &[u8]| {
            if a == b {
                Ok(())
            } else {
                Err("파일이 다르다".into())
            }
        };
        let hwpx = codec!(doocom_hwpx, same);
        let report = check(&hwpx, bytes, rules)?;
        check_nested_edit(&hwpx, bytes, one_xml_paragraph, rules)?;
        let mut opened = (hwpx.read)(bytes)?;
        opened.document = with_contents(&opened.document, |token| opened.source.resource(token));
        check_converted(&opened, |document, inventory| {
            let (saved, _) = doocom_hwp5::write(document, &SettledLayout::default(), None, Some(inventory))
                .map_err(|error| error.to_string())?;
            rules.converted(Format::Hwp, &saved)?;
            let again = doocom_hwp5::read(&saved).map_err(|error| error.to_string())?;
            Ok(with_contents(&again.document, |token| again.source.resource(token)))
        })?;
        return Ok(report);
    }
    let hwp = codec!(doocom_hwp5, same_streams);
    let mut opened = (hwp.read)(bytes)?;
    opened.document = with_contents(&opened.document, |token| opened.source.resource(token));
    check_converted(&opened, |document, inventory| {
        let (saved, _) = doocom_hwpx::write(document, &SettledLayout::default(), None, Some(inventory))
            .map_err(|error| error.to_string())?;
        rules.converted(Format::Hwpx, &saved)?;
        let again = doocom_hwpx::read(&saved).map_err(|error| error.to_string())?;
        Ok(with_contents(&again.document, |token| again.source.resource(token)))
    })?;
    let report = check(&hwp, bytes, rules)?;
    check_one_edit(&hwp, bytes, rules)?;
    check_nested_edit(&hwp, bytes, one_record_paragraph, rules)?;
    Ok(report)
}

fn check<S>(codec: &Codec<S>, bytes: &[u8], rules: &mut Rules) -> Result<SaveReport, String> {
    let opened = (codec.read)(bytes)?;
    let settled = stored_as_settled(&opened.document, &opened.stored_layout);
    let (same, report) = (codec.write)(&opened.document, &settled, &opened)?;
    (codec.difference)(bytes, &same).map_err(|what| format!("고치지 않고 저장했는데 {what}"))?;
    if !report.lost.is_empty() {
        return Err(format!("고치지 않고 저장했는데 잃었다고 한다: {:?}", report.lost));
    }

    let mut touched = opened.document.clone();
    for section in &mut touched.sections {
        Arc::make_mut(section).paragraphs.iter_mut().for_each(touch);
    }
    let (rewritten, report) = (codec.write)(&touched, &settled, &opened)?;
    rules.saved("모든 문단을 새로 쓰니", &rewritten)?;
    let again = (codec.read)(&rewritten)?;
    if meanings(&touched) != meanings(&again.document) {
        return Err("모든 문단을 새로 쓰니 뜻이 달라졌다".into());
    }
    if stored_as_settled(&again.document, &again.stored_layout) != settled {
        return Err("모든 문단을 새로 쓰니 줄 배치가 달라졌다".into());
    }
    check_changed_styles(codec, &opened, rules)?;
    // 잠그는 데는 한 비트씩 셈해야 해서 큰 문서까지 하면 검사가 세 배 넘게 길어진다.
    if bytes.len() <= 256 << 10 {
        check_locking(codec, &opened, rules)?;
    }
    Ok(report)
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

/// 다른 형식으로 써도 문단의 글과 모양 번호와 채우기의 그림이 같다. 컨트롤은 아직 옮기지 못하므로 뺀다.
fn check_converted<S>(
    opened: &Opened<S>,
    convert: impl FnOnce(&Document, &Inventory) -> Result<Document, String>,
) -> Result<(), String> {
    let converted =
        convert(&opened.document, &opened.inventory).map_err(|error| format!("형식 바꾸기 실패: {error}"))?;
    let texts = |document: &Document| -> Vec<_> {
        let own = document.paragraphs();
        own.map(|(path, p)| (path.section(), p.plain_text(), p.para_shape, p.style))
            .collect()
    };
    let pictures = |document: &Document| -> Vec<_> {
        let fills = document.styles.border_fills.as_slice().iter();
        let own = |fill: &BorderFill| match &document.resources.get(fill.fill.image?.image.resource.0)?.data {
            ResourceData::New(bytes) => Some(bytes.clone()),
            _ => None,
        };
        let mut all: Vec<_> = fills.map(own).collect();
        // 바꾼 문서의 끝에는 보이지 않는 테두리가 더 있을 수 있다.
        all.truncate(all.iter().rposition(Option::is_some).map_or(0, |last| last + 1));
        all
    };
    if pictures(&opened.document) != pictures(&converted) {
        return Err("형식을 바꾸니 채우기의 그림이 달라졌다".into());
    }
    let (before, after) = (texts(&opened.document), texts(&converted));
    if before.len() != after.len() {
        return Err(format!(
            "형식을 바꾸니 문단이 {}개에서 {}개가 됐다",
            before.len(),
            after.len()
        ));
    }
    match before.iter().zip(&after).position(|(before, after)| before != after) {
        Some(at) => Err(format!(
            "형식을 바꾸니 {at}번째 문단이 달라졌다: {:?} → {:?}",
            before[at], after[at]
        )),
        None => Ok(()),
    }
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
    if !report.lost.is_empty() {
        return Err(format!("모양 표를 고치고 저장했는데 잃었다고 한다: {:?}", report.lost));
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
    within: fn(&[u8], &[u8]) -> Result<(), String>,
    rules: &mut Rules,
) -> Result<(), String> {
    let opened = (codec.read)(bytes)?;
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
        let (saved, report) = (codec.write)(&document, &settled, &opened)?;
        if !report.lost.is_empty() {
            return Err(format!("안쪽 문단을 고쳤는데 잃었다고 한다: {:?}", report.lost));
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
            // 미리보기 글은 본문을 따라 바뀐다.
            if file.name().is_ok_and(|name| name != "Preview/PrvText.txt") {
                out.push((format!("{index}"), data));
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
    let (before, after) = (streams(before)?, streams(after)?);
    let changed: Vec<_> = before
        .iter()
        // 미리보기 글은 본문을 따라 바뀐다.
        .filter(|(name, old)| *name != "/PrvText" && after.get(*name) != Some(old))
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
fn check_one_edit<S>(codec: &Codec<S>, bytes: &[u8], rules: &mut Rules) -> Result<(), String> {
    let opened = (codec.read)(bytes)?;
    let mut document = opened.document.clone();
    for section in &mut document.sections {
        let paragraphs = &mut Arc::make_mut(section).paragraphs;
        let middle = paragraphs.len() / 2;
        touch_only(&mut paragraphs[middle]);
    }
    let settled = stored_as_settled(&document, &opened.stored_layout);
    let (saved, _) = (codec.write)(&document, &settled, &opened)?;
    rules.saved("문단 하나를 고치니", &saved)?;
    let (before, after) = (streams(bytes)?, streams(&saved)?);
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

/// hwp 파일의 모든 스트림을 압축을 푼 내용으로. 시험하는 crate의 읽기를 쓰지 않는다.
fn streams(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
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
