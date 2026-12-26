//! 앱에 든 템플릿. 문서 파일 그대로를 엔진에 넣어, 앱과 두컴 AI와 CLI가 같은 것을 쓴다.
//!
//! 템플릿의 글은 무엇을 어떻게 적는지 말하는 글이다. 채울 자리는 이름 있는 누름틀, "…적는다"로 끝나는 안내 문장, 자리를 비운 글("○○과", "과제 이름"), 보기로 넣은 표와 차트 가운데 하나다. 그래서 무엇이 남았는지 기억해 두지 않고, 문서를 템플릿과 견줘 안다. 되돌리거나, 저장하고 다시 열거나, 다른 프로그램이 이어서 채워도 답이 같다.
//!
//! 문서 파일은 견본(`Agentic Hancom` 저장소의 `sample.hwpx`, MIT)에서 떼어 내 `doocom`으로 저장한 것이다. 고칠 때도 끝에는 `doocom`으로 저장한다. 한글이 줄을 저장한 파일을 넣으면 바로 연 것과 명령으로 깐 것의 줄이 달라질 수 있다.

use crate::{
    address::{Address, ObjectAddress},
    edit::is_visible,
    fields,
    files::{self, FileFormat, Origin},
    new_document,
    queries::kind_of,
    session::Session,
};
use doocom_fonts::Fonts;
use doocom_geom::color::Color;
use doocom_model::{
    document::Document,
    paragraph::{Control, ControlKind, Paragraph},
    position::{ParagraphPath, Position},
    save,
    style::Styles,
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, OnceLock},
};

/// 고를 수 있는 템플릿 하나
#[derive(Debug, Serialize)]
pub struct Template {
    /// 명령과 화면이 부르는 이름
    pub key: &'static str,
    pub name: &'static str,
    /// 언제 쓰는지 한 줄. 갤러리의 이름 아래에 보인다.
    pub about: &'static str,
    /// 무엇이 들어 있는지. 그림을 보지 못하는 쪽(두컴 AI와 CLI)이 고를 때 쓴다.
    pub parts: &'static str,
    /// 갤러리에서 함께 놓는 묶음
    pub group: &'static str,
    #[serde(skip)]
    bytes: &'static [u8],
    /// 안내 문장처럼 길지만 안내가 아닌 글: 그대로 쓰는 말과 표의 보기
    #[serde(skip)]
    fixed: &'static [&'static str],
    /// 바꿔 쓰라고 적어 둔 말. 문장에 하나라도 남아 있으면 아직 채우지 않은 곳이다. "(이유)", "(현황)"은 그대로 써도 되는 말이라 아니다.
    #[serde(skip)]
    stubs: &'static [&'static str],
}

const REPORTS: &str = "보고서와 계획서";
const LETTERS: &str = "공문과 회의";

/// 월별 일정표에 든 것. 보기 과제는 표째 센다.
const SCHEDULE: &[&str] = &[
    "(옅은 칸: 준비, 짙은 칸: 시행)",
    "기본계획·조직 구성",
    "입법예고·제도 정비",
];

/// 갤러리에 놓이는 차례다.
static TEMPLATES: [Template; 5] = [
    Template {
        key: "short-report",
        name: "짧은 보고서",
        about: "결론부터 담는 한 쪽",
        parts: "요약 상자, 배경, 주요 내용, 할 일 표",
        group: REPORTS,
        bytes: include_bytes!("../templates/short-report.hwpx"),
        fixed: &[],
        stubs: &["(핵심어)"],
    },
    Template {
        key: "plan",
        name: "추진 계획서",
        about: "일정과 예산까지 두 쪽",
        parts: "요약 상자, 추진 배경, 목표, 추진 내용, 월별 일정표, 예산표, 기대 효과",
        group: REPORTS,
        bytes: include_bytes!("../templates/plan.hwpx"),
        fixed: SCHEDULE,
        stubs: &["(첫째 과제)", "(둘째 과제)"],
    },
    Template {
        key: "work-report",
        name: "업무보고",
        about: "표지와 차트까지 열여섯 쪽",
        parts: "표지, 순서, 조직도, 인원·예산표, 차트, 상자, 흐름표, 비전 체계도, 대안 비교, 일정표. 요소마다 언제 쓰는지 적혀 있어, 쓸 것만 남기고 지운다",
        group: REPORTS,
        bytes: include_bytes!("../templates/work-report.hwpx"),
        fixed: SCHEDULE,
        stubs: &[],
    },
    Template {
        key: "official-letter",
        name: "공문",
        about: "다른 기관에 보내는 문서",
        parts: "기관명, 수신·경유·제목, 항목으로 나눈 본문, 붙임, 발신 명의, 결재와 시행 칸",
        group: LETTERS,
        bytes: include_bytes!("../templates/official-letter.hwpx"),
        fixed: &[],
        stubs: &[],
    },
    Template {
        key: "minutes",
        name: "회의록",
        about: "논의와 결정, 할 일",
        parts: "회의 정보 표, 논의한 내용, 결정한 것, 담당과 기한이 있는 할 일 표, 다음 회의",
        group: LETTERS,
        bytes: include_bytes!("../templates/minutes.hwpx"),
        // 칸의 이름이다. 채우는 칸은 그 옆의 누름틀이다.
        fixed: &["회의 이름"],
        stubs: &[],
    },
];

pub fn templates() -> &'static [Template] {
    &TEMPLATES
}

/// 아직 템플릿 그대로인 곳들
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Unfilled {
    /// 어느 템플릿에서 온 문서인가
    pub template: &'static str,
    /// `places`의 수. `brief`로 줄여도 모두의 수다.
    pub count: usize,
    /// 안내하는 글이 남은 문단과, 비어 있는 템플릿의 누름틀. 문서의 차례다.
    pub places: Vec<Address>,
    /// 보기로 넣은 줄이 남은 표와, 보기로 넣은 차트
    pub samples: Vec<ObjectAddress>,
}

/// 문서를 견줄 때 쓰는, 템플릿에 든 것들
#[derive(Default)]
struct Contents {
    /// 안내 문장들. 앞머리의 기호와 앞뒤의 괄호 말은 뺐다. 문단에 하나라도 들어 있으면 그 문단은 아직 채우지 않은 곳이다.
    guides: Vec<String>,
    /// 자리를 비운 글("○○부 업무보고", "(부서 이름)")과 보기로 적은 긴 글("바로 시행할 수 있음"). 사람도 쓸 만한 말이라 문단 전체가 같을 때만 본다.
    wholes: HashSet<String>,
    /// 바꿔 쓰라고 적어 둔 말
    stubs: &'static [&'static str],
    /// 누름틀의 (이름, 안내문)
    fields: HashSet<(String, String)>,
    /// 보기로 넣은 표의 줄들. 글이 있는 칸만이다. 칸을 더하거나 지워도 알아본다.
    rows: Vec<HashSet<String>>,
    /// 보기 표에서 세로줄마다의 수들. 줄마다 한 칸씩만 고친 표의 나머지 세로줄은 여전히 보기다.
    columns: Vec<Column>,
    /// 보기 일정표의 줄마다 칠한 칸들
    bars: HashSet<Bar>,
    /// 보기 표에서 자리를 비운 칸의 글. 그 줄의 다른 칸을 고쳤어도 남은 것이다.
    holes: HashSet<String>,
    /// 보기로 넣은 차트가 있는가. 앱에서 값을 고칠 수 없으므로 문서에 있으면 보기다.
    has_charts: bool,
    /// 채우고 남는 글(제목, 표의 머리)과 누름틀. 어느 템플릿에서 왔는지 가릴 때 쓴다.
    traces: HashSet<String>,
    /// 누름틀 모두의 흔적. 다른 템플릿에도 있는 것까지다.
    marks: HashSet<String>,
    /// 순서의 줄들: 쪽 번호까지의 글과, 그것이 가리키는 제목
    entries: HashMap<String, String>,
    /// 표나 글상자 밖의 문단들의 글
    bodies: HashSet<String>,
    /// 문단마다의 글 모두와, 빈 누름틀이 든 문단의 글, 표마다의 줄 모두. 사람이 손대지 않은 것인지 견줄 때 쓴다.
    texts: HashSet<String>,
    blanks: HashSet<String>,
    lines: HashSet<Vec<String>>,
    /// 템플릿에 있는 개체의 종류. 없는 것은 사람이 넣은 것이다.
    kinds: HashSet<&'static str>,
}

/// 남은 곳들
struct Left {
    /// 자리와, 비어 있는 누름틀인가. 누름틀의 자리는 그 시작이다.
    places: Vec<(Position, bool)>,
    samples: Vec<Position>,
}

fn is_syllable(own: char) -> bool {
    ('가'..='힣').contains(&own)
}

fn syllables(text: &str) -> usize {
    text.chars().filter(|own| is_syllable(*own)).count()
}

/// 안내 문장으로 보는 한글의 수. 짧은 글("합계", "담당 부서")은 사람이 쓴 문서에도 흔하다.
const GUIDE: usize = 8;

fn is_long(text: &str) -> bool {
    syllables(text) >= GUIDE
}

/// 글에서 안내 문장들만: "…적는다"처럼 끝나는 긴 문장. "ㅇ (이유) 왜 이 보고를 하는지…"에서 괄호 말만 바꾸거나, 두 문장 가운데 하나만 바꿔도 남은 안내를 알아본다.
fn sentences(text: &str) -> impl Iterator<Item = &str> {
    let mut body = text.trim_start_matches(|own: char| !is_syllable(own) && !own.is_ascii_alphanumeric() && own != '(');
    // "가. ", "1. "
    if let Some((head, rest)) = body.split_once(". ")
        && head.chars().count() == 1
    {
        body = rest;
    }
    if let Some((_, rest)) = body.strip_prefix('(').and_then(|own| own.split_once(')')) {
        body = rest;
    }
    let own = body.split(". ").map(|own| {
        let own = own.trim().trim_end_matches('.');
        let cut = own.strip_suffix(')').and_then(|own| own.rsplit_once('('));
        cut.map_or(own, |(own, _)| own.trim_end())
    });
    own.filter(|own| is_long(own) && own.ends_with('다'))
}

/// 이름이나 수를 넣으라고 비운 짧은 글인가: "○○과", "과제 이름", "0억 원"
fn is_hole(text: &str) -> bool {
    // "유형 가", "(사업 나)"
    let bare = text.trim_matches(['(', ')']);
    if bare
        .rsplit_once(' ')
        .is_some_and(|(_, last)| ["가", "나", "다"].contains(&last))
    {
        return true;
    }
    let mut numbers = text.split(|own: char| !own.is_ascii_digit() && own != '.' && own != ',');
    text.contains('○')
        || text.contains("이름")
        || numbers.any(|own| !own.is_empty() && own.chars().all(|own| own == '0'))
}

fn words(own: &Paragraph) -> String {
    own.plain_text().trim().to_owned()
}

/// 표의 줄마다, 칸마다의 글
fn rows(own: &Control) -> Vec<Vec<String>> {
    let Some(table) = &own.table else { return vec![] };
    let mut rows = vec![vec![]; usize::from(table.rows)];
    for (cell, list) in table.cells.iter().zip(&own.lists) {
        let texts: Vec<String> = list.paragraphs.iter().map(|own| words(own)).collect();
        if let Some(row) = rows.get_mut(usize::from(cell.row)) {
            row.push(texts.join("\n"));
        }
    }
    rows
}

/// 세로줄의 머리와, 그 아래의 수들. "70"과 "30"은 사람의 표에도 흔해, 머리까지 같아야 보기의 세로줄이다.
type Column = (String, HashSet<String>);

/// 서로 다른 수가 둘은 있는 세로줄들
fn columns(own: &Control) -> Vec<Column> {
    let Some(table) = &own.table else { return vec![] };
    let mut columns: Vec<Column> = vec![Column::default(); usize::from(table.columns)];
    for (cell, list) in table
        .cells
        .iter()
        .zip(&own.lists)
        .filter(|(own, _)| own.column_span == 1)
    {
        let text: Vec<String> = list.paragraphs.iter().map(|own| words(own)).collect();
        let text = text.join("\n");
        let is_number = text.contains(|own: char| own.is_ascii_digit()) && syllables(&text) <= 1;
        match columns.get_mut(usize::from(cell.column)) {
            Some(column) if cell.row == 0 => column.0 = text,
            Some(column) if is_number => _ = column.1.insert(text),
            _ => {}
        }
    }
    columns.retain(|(head, own)| !head.is_empty() && own.len() > 1);
    columns
}

/// 일정표의 줄 하나에서 글 없이 칠한 칸들: 몇 번째 칸이 무슨 색인가
type Bar = Vec<(u16, Color)>;

fn bars(own: &Control, styles: &Styles) -> Vec<Bar> {
    let Some(table) = &own.table else { return vec![] };
    let mut rows = vec![vec![]; usize::from(table.rows)];
    for (cell, list) in table.cells.iter().zip(&own.lists) {
        let fill = cell.border_fill.and_then(|own| styles.border_fills.get(own.0));
        let color = fill.and_then(|own| own.fill.solid?.color);
        let is_empty = list.paragraphs.iter().all(|own| words(own).is_empty());
        if let (Some(color), true, Some(row)) = (color, is_empty, rows.get_mut(usize::from(cell.row))) {
            row.push((cell.column, color));
        }
    }
    rows.retain(|own| !own.is_empty());
    rows
}

/// "3. 짧은 문서 머리⇥7"처럼 쪽 번호가 붙은 순서의 줄이면 그 제목
fn entry(text: &str) -> Option<&str> {
    let (title, page) = text.rsplit_once('\t')?;
    (!page.is_empty() && page.bytes().all(|own| own.is_ascii_digit())).then(|| title.trim())
}

/// 줄에서 글이 있는 칸들
fn told(row: Vec<String>) -> HashSet<String> {
    row.into_iter()
        .filter(|own| own.contains(char::is_alphanumeric))
        .collect()
}

fn controls(document: &Document) -> impl Iterator<Item = (Position, &Arc<Control>)> {
    document.every_paragraph().flat_map(|(path, own)| {
        own.controls().map(move |(offset, own)| {
            let path = path.clone();
            (Position { path, offset }, own)
        })
    })
}

fn tables(document: &Document) -> impl Iterator<Item = (Position, &Arc<Control>)> {
    controls(document).filter(|(_, own)| own.kind == ControlKind::Table)
}

/// 차트는 OLE 개체다. 템플릿에 다른 OLE는 없다.
fn is_chart(own: &Control) -> bool {
    kind_of(own) == "embedded"
}

/// 비어 있는 누름틀의 자리와 (이름, 안내문)
type Blank = (Position, (String, String));

/// 비어 있는 누름틀들과, 채운 것까지 모든 누름틀의 흔적
fn fields_of(document: &Document) -> (Vec<Blank>, Vec<String>) {
    let (mut blanks, mut traces) = (vec![], vec![]);
    for own in fields::every(document) {
        let entry = own.entry(document);
        let Some(guide) = entry.guide.filter(|_| !entry.name.is_empty()) else {
            continue;
        };
        traces.push(format!("{}\0{guide}", entry.name));
        if entry.filled == Some(false) {
            blanks.push((own.place.start(), (entry.name, guide)));
        }
    }
    (blanks, traces)
}

/// 글이 있는 문단들. 빈 누름틀이 든 문단의 글은 누름틀의 안내문이라 뺀다.
fn written<'d>(document: &'d Document, blanks: &[Blank]) -> impl Iterator<Item = (ParagraphPath, String)> + 'd {
    let filled_later: HashSet<ParagraphPath> = blanks.iter().map(|(at, _)| at.path.clone()).collect();
    document
        .every_paragraph()
        .filter(move |(path, _)| !filled_later.contains(path))
        .map(|(path, own)| (path, words(own)))
        .filter(|(_, own)| !own.is_empty())
}

fn beginning(path: &ParagraphPath) -> Position {
    Position {
        path: path.clone(),
        offset: 0,
    }
}

/// 이 문단을 품은 표들과 글상자들
fn owners(path: &ParagraphPath) -> impl Iterator<Item = Position> {
    std::iter::successors(path.owner(), |(own, _)| own.path.owner()).map(|(own, _)| own)
}

impl Template {
    pub(crate) fn find(key: &str) -> Option<&'static Template> {
        TEMPLATES.iter().find(|own| own.key == key)
    }

    fn load(&self) -> Result<files::Loaded, String> {
        files::load(self.bytes, None).map_err(|error| format!("앱에 든 템플릿을 열지 못했다: {error}"))
    }

    /// 새 문서에 깔 내용. 어느 파일에서 왔는지를 모두 지워, 새 문서처럼 처음부터 써서 저장한다. 되돌리기 기록은 문서만 들고 원본은 들지 않으므로, 원본에 기대는 것이 남으면 되돌리거나 AI의 결과를 넣을 때 그림이 사라진다.
    pub(crate) fn document(&self) -> Result<Document, String> {
        let loaded = self.load()?;
        let mut document = save::with_contents(&loaded.document, |token| loaded.origin.resource(token));
        for section in &mut document.sections {
            let section = Arc::make_mut(section);
            section.source = None;
            for own in &mut section.paragraphs {
                *own = Arc::new(unsourced(own));
            }
        }
        Ok(document)
    }
}

/// 안내 문장을 찾을 때 먼저 맞춰 보는 첫 글자의 수. 긴 문서의 문단마다 안내 문장 수백 개를 다 찾아보면 1초가 넘는다.
const HEAD: usize = 4;

struct Known {
    /// `TEMPLATES`와 같은 차례다.
    contents: Vec<Contents>,
    /// 첫 글자들에서, 그렇게 시작하는 (템플릿, 안내 문장)으로
    heads: HashMap<[char; HEAD], Vec<(usize, usize)>>,
}

fn head(own: &[char]) -> Option<[char; HEAD]> {
    own.get(..HEAD)?.try_into().ok()
}

fn known() -> &'static Known {
    static KNOWN: OnceLock<Known> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let own = TEMPLATES.iter().map(|own| {
            let loaded = own.load();
            loaded.map_or_else(|_| Contents::default(), |loaded| Contents::of(&loaded.document, own))
        });
        let mut contents: Vec<Contents> = own.collect();
        // 여러 템플릿에 있는 글은 어느 것에서 왔는지 말해 주지 않는다.
        let mut seen: HashMap<String, usize> = HashMap::new();
        for own in contents.iter().flat_map(|own| &own.traces) {
            *seen.entry(own.clone()).or_default() += 1;
        }
        for own in &mut contents {
            own.traces.retain(|own| seen.get(own) == Some(&1));
        }
        let mut heads: HashMap<_, Vec<_>> = HashMap::new();
        for (template, own) in contents.iter().enumerate() {
            for (guide, text) in own.guides.iter().enumerate() {
                let text: Vec<char> = text.chars().take(HEAD).collect();
                if let Some(head) = head(&text) {
                    heads.entry(head).or_default().push((template, guide));
                }
            }
        }
        Known { contents, heads }
    })
}

impl Known {
    /// 안내 문장이 든 템플릿들
    fn guiding(&self, text: &str) -> HashSet<usize> {
        if !is_long(text) {
            return HashSet::new();
        }
        let all: Vec<char> = text.chars().collect();
        let near = all
            .windows(HEAD)
            .filter_map(head)
            .filter_map(|own| self.heads.get(&own));
        near.flatten()
            .filter(|(template, guide)| text.contains(&self.contents[*template].guides[*guide][..]))
            .map(|(template, _)| *template)
            .collect()
    }
}

/// 문서에서 템플릿과 견줄 것들. 템플릿마다 다시 모으지 않는다.
struct Seen<'d> {
    written: Vec<(ParagraphPath, String, HashSet<usize>)>,
    blanks: Vec<Blank>,
    traces: HashSet<String>,
    controls: Vec<(Position, &'d Arc<Control>)>,
    styles: &'d Styles,
}

impl Seen<'_> {
    fn of(document: &Document) -> Seen<'_> {
        let known = known();
        let (blanks, fields) = fields_of(document);
        let written: Vec<_> = written(document, &blanks)
            .map(|(path, own)| {
                let guiding = known.guiding(&own);
                (path, own, guiding)
            })
            .collect();
        Seen {
            traces: written.iter().map(|(_, own, _)| own.clone()).chain(fields).collect(),
            controls: controls(document)
                .filter(|(_, own)| own.kind == ControlKind::Table || is_chart(own))
                .collect(),
            blanks,
            written,
            styles: &document.styles,
        }
    }
}

impl Contents {
    fn of(document: &Document, template: &Template) -> Contents {
        let (blanks, fields) = fields_of(document);
        let written: Vec<(ParagraphPath, String)> = written(document, &blanks)
            .filter(|(_, own)| !template.fixed.contains(&&own[..]))
            .collect();
        let guides: HashSet<&str> = written.iter().flat_map(|(_, own)| sentences(own)).collect();
        let text_at = |own: &Blank| document.paragraph(&own.0.path).map(|own| words(own));
        let mut own = Contents {
            stubs: template.stubs,
            guides: guides.into_iter().map(str::to_owned).collect(),
            texts: document.every_paragraph().map(|(_, own)| words(own)).collect(),
            bodies: document.paragraphs().map(|(_, own)| words(own)).collect(),
            blanks: blanks.iter().filter_map(text_at).collect(),
            lines: tables(document).flat_map(|(_, own)| rows(own)).collect(),
            kinds: controls(document)
                .filter(|(_, own)| is_visible(own))
                .map(|(_, own)| kind_of(own))
                .collect(),
            has_charts: controls(document).any(|(_, own)| is_chart(own)),
            ..Contents::default()
        };
        let holds = |table: &Position| {
            let blanks = blanks.iter().map(|(at, _)| &at.path);
            let guides = written
                .iter()
                .filter(|(_, text)| own.guides_in(text))
                .map(|(path, _)| path);
            blanks.chain(guides).any(|path| owners(path).any(|own| own == *table))
        };
        // 안내 문장도 누름틀도 없는 표가 보기다. 칸이 한 줄로만 있는 것은 표가 아니라 표지나 제목의 띠, 상자다.
        let is_table = |own: &Control| own.table.as_ref().is_some_and(|own| own.columns > 1);
        let samples: Vec<(Position, &Arc<Control>)> = tables(document)
            .filter(|(at, control)| is_table(control) && !holds(at))
            .collect();
        for (_, table) in &samples {
            let rows = rows(table);
            let count = rows.len();
            own.holes
                .extend(rows.iter().flatten().filter(|own| own.contains('○')).cloned());
            // 첫 줄은 대개 머리라 채운 뒤에도 남는다.
            let samples = rows.into_iter().skip(usize::from(count > 1)).map(told);
            own.rows.extend(samples.filter(|own| !own.is_empty()));
            own.columns.extend(columns(table));
            own.bars.extend(bars(table, &document.styles));
        }
        let in_sample = |path: &ParagraphPath| owners(path).any(|at| samples.iter().any(|(own, _)| *own == at));
        for (path, text) in written {
            if own.guides_in(&text) {
                continue;
            }
            if !in_sample(&path) && (is_long(&text) || is_hole(&text)) {
                own.wholes.insert(text);
            } else {
                own.traces.insert(text);
            }
        }
        let entries = own
            .traces
            .iter()
            .filter_map(|own| Some((own.clone(), entry(own)?.to_owned())));
        own.entries = entries.collect();
        own.marks = fields.iter().cloned().collect();
        own.traces.extend(fields);
        own.fields = blanks.into_iter().map(|(_, own)| own).collect();
        own
    }

    fn has_stub(&self, text: &str) -> bool {
        self.stubs.iter().any(|own| text.contains(own))
    }

    fn guides_in(&self, text: &str) -> bool {
        is_long(text) && self.guides.iter().any(|own| text.contains(&own[..]))
    }

    /// 보기로 넣은 줄이 남은 표인가. 칸을 더하거나 지웠으면 나머지 칸으로 본다.
    fn is_sample(&self, own: &Control, styles: &Styles) -> bool {
        let is_kept = |(head, own): &Column| {
            let mut samples = self.columns.iter().filter(|(name, _)| name == head);
            samples.any(|(_, sample)| own.is_subset(sample))
        };
        // 기간이 보기와 우연히 같은 과제도 있다. 칠한 줄이 모두 보기와 같을 때만이다.
        let bars = bars(own, styles);
        if columns(own).iter().any(is_kept) || bars.len() > 1 && bars.iter().all(|own| self.bars.contains(own)) {
            return true;
        }
        rows(own).into_iter().any(|row| {
            if row.iter().any(|own| self.holes.contains(own)) {
                return true;
            }
            let row = told(row);
            self.rows.iter().any(|sample| {
                let common = row.intersection(sample).count();
                common * 2 >= sample.len() && common > 0 && (common == row.len() || common == sample.len())
            })
        })
    }

    /// 이 템플릿(`nth`번째)에서 왔다면 남은 곳들과, 거기서 왔다는 흔적의 수. 왔다고 볼 근거가 없으면 없다.
    fn left(&self, nth: usize, seen: &Seen<'_>) -> Option<(usize, Left)> {
        let traces: Vec<&String> = seen.traces.iter().filter(|own| self.traces.contains(*own)).collect();
        // 안내 문장은 다른 문서에 있을 수 없다. 나머지는 우연히 있을 수 있어("제목"이라는 누름틀, "○○과"), 채우고 남는 것들이 함께 있어야 이 템플릿의 것이다.
        const SURE: usize = 3;
        let is_strong = |own: &&&String| own.contains('\0') || syllables(own) >= 4;
        let is_guided = seen.written.iter().any(|(_, _, own)| own.contains(&nth));
        // 이름과 안내문이 함께 같은 누름틀은 둘이면 된다. "20○○. ○○. ○○."처럼 우리만 쓰는 안내문이 하나는 있어야 한다: "문서 제목"은 남의 양식에도 있다.
        let marks: Vec<&String> = seen.traces.iter().filter(|own| self.marks.contains(*own)).collect();
        let is_marked = marks.len() > 1 && marks.iter().any(|own| own.contains('○'));
        if !is_guided && !is_marked && traces.iter().filter(is_strong).count() < SURE {
            return None;
        }
        // 순서의 줄이 템플릿 그대로인데 그 제목이 본문에 없으면 고치지 않은 순서다.
        let is_dangling = |own: &String| self.entries.get(own).is_some_and(|title| !seen.traces.contains(title));
        let written = seen.written.iter().filter(|(_, own, guiding)| {
            guiding.contains(&nth) || self.wholes.contains(own) || self.has_stub(own) || is_dangling(own)
        });
        let fields = seen.blanks.iter().filter(|(_, own)| self.fields.contains(own));
        let mut places: Vec<(Position, bool)> = written
            .map(|(path, ..)| (beginning(path), false))
            .chain(fields.map(|(at, _)| (at.clone(), true)))
            .collect();
        places.sort_by(|(a, _), (b, _)| (&a.path, a.offset).cmp(&(&b.path, b.offset)));
        let samples = seen.controls.iter().filter(|(_, own)| match own.kind {
            ControlKind::Table => self.is_sample(own, seen.styles),
            _ => self.has_charts,
        });
        let samples = samples.map(|(at, _)| at.clone()).collect();
        Some((traces.len(), Left { places, samples }))
    }
}

pub(crate) fn unfilled(document: &Document) -> Option<Unfilled> {
    let (nth, left) = left_of(document)?;
    let address = |(own, is_field): &(Position, bool)| match is_field {
        true => Address::at(document, own),
        false => Address::of(document, &own.path),
    };
    Some(Unfilled {
        template: TEMPLATES[nth].key,
        count: left.places.len(),
        places: left.places.iter().map(address).collect(),
        samples: left
            .samples
            .iter()
            .filter_map(|at| ObjectAddress::of(document, at))
            .collect(),
    })
}

/// 몇 번째 템플릿에서 왔고 무엇이 남았는가. 남은 것이 없으면 없다.
fn left_of(document: &Document) -> Option<(usize, Left)> {
    let seen = Seen::of(document);
    let left = known().contents.iter().enumerate();
    // 같은 안내가 여러 템플릿에 있다. 채우고 남는 글이 가장 많이 맞는 것이 이 문서의 템플릿이다.
    let (own, (_, left)) = left
        .filter_map(|(nth, own)| Some((nth, own.left(nth, &seen)?)))
        .max_by_key(|(_, (traces, left))| (*traces, left.places.len()))?;
    (!left.places.is_empty() || !left.samples.is_empty()).then_some((own, left))
}

/// 아직 채우는 중인 문서의 템플릿. AI가 고친 곳 가운데 템플릿을 채운 것과 사람의 글을 고친 것을 가른다.
#[derive(Clone, Copy)]
pub(crate) struct Filling(&'static Contents);

impl std::fmt::Debug for Filling {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Filling")
    }
}

impl Filling {
    pub(crate) fn of(document: &Document) -> Option<Filling> {
        let (nth, _) = left_of(document)?;
        known().contents.get(nth).map(Filling)
    }

    /// 사람이 손대지 않은 템플릿의 문단인가. 안에 든 표와 글상자까지 본다.
    pub(crate) fn holds(self, own: &Paragraph) -> bool {
        let text = words(own);
        (text.is_empty() || self.0.texts.contains(&text)) && own.controls().all(|(_, own)| self.holds_inside(own))
    }

    fn holds_inside(self, own: &Control) -> bool {
        if is_visible(own) && !self.0.kinds.contains(kind_of(own))
            || !rows(own).iter().all(|own| self.0.lines.contains(own))
        {
            return false;
        }
        own.lists
            .iter()
            .flat_map(|own| &own.paragraphs)
            .all(|own| self.holds(own))
    }

    /// 채우라고 둔 자리였는가. 표의 다른 칸을 사람이 고쳤어도 그렇다.
    pub(crate) fn is_place(self, own: &Paragraph) -> bool {
        let text = words(own);
        text.is_empty() || self.0.blanks.contains(&text) || self.0.wholes.contains(&text) || self.0.guides_in(&text)
    }

    /// 템플릿의 표 밖에 있는 글인가
    pub(crate) fn has_body(self, own: &Paragraph) -> bool {
        self.0.bodies.contains(&words(own))
    }

    /// 이 문단을 품은 표들이 모두 템플릿 그대로인가. 표 밖의 문단이면 템플릿에서도 표 밖에 있는 글이어야 한다: 사람이 본문에 친 "70"은 보기 예산표의 70이 아니다.
    pub(crate) fn holds_around(self, document: &Document, path: &ParagraphPath) -> bool {
        if path.is_body() {
            return document.paragraph(path).is_some_and(|own| self.has_body(own));
        }
        owners(path).all(|at| {
            let own = document.paragraph(&at.path);
            let own = own.and_then(|own| own.controls().find(|(offset, _)| *offset == at.offset));
            own.is_some_and(|(_, own)| self.holds_inside(own))
        })
    }
}

/// 글도 보이는 것도 없는 문서인가. 용지만 바꾼 것도 그렇다.
pub(crate) fn is_blank(document: &Document) -> bool {
    document.sections.len() == 1
        && document.every_paragraph().all(|(_, own)| {
            words(own).is_empty()
                && own
                    .controls()
                    .all(|(_, own)| matches!(own.kind, ControlKind::SectionStart | ControlKind::Columns))
        })
}

/// 원본의 이름표를 지운 문단. 짝을 잇는 `pair`는 두 끝을 잇는 것이라 남긴다.
fn unsourced(own: &Paragraph) -> Paragraph {
    let mut own = own.clone();
    own.source = None;
    let places: Vec<usize> = own.controls().map(|(at, _)| at).collect();
    for at in places {
        let Some(control) = own.control_mut(at) else { continue };
        control.source = None;
        for list in &mut control.lists {
            for inside in &mut list.paragraphs {
                *inside = Arc::new(unsourced(inside));
            }
        }
    }
    own
}

/// 방금 만든 빈 문서인가. 글이 없어도 용지나 머리말을 바꿨으면 사람이 만들던 문서다.
pub(crate) fn is_untouched(document: &Document) -> bool {
    static BLANK: OnceLock<Document> = OnceLock::new();
    BLANK.get_or_init(new_document::document) == document
}

impl Unfilled {
    /// 앞의 곳들만. 큰 템플릿을 막 깔았을 때는 거의 모든 문단이다.
    pub fn brief(mut self) -> Unfilled {
        const MOST: usize = 40;
        self.places.truncate(MOST);
        self.samples.truncate(MOST);
        self
    }
}

impl Session {
    /// 방금 만든 빈 문서인가. 템플릿은 여기에만 깐다.
    pub fn is_new(&self) -> bool {
        is_untouched(self.document())
    }

    /// 템플릿으로 시작한 문서. 파일을 연 것과 같되 경로가 없고, 고친 것도 없다. 처음 저장할 때 `format`으로 쓴다.
    pub fn from_template(key: &str, format: FileFormat, fonts: Fonts) -> Result<Session, String> {
        let template = Template::find(key).ok_or_else(|| format!("`{key}`라는 템플릿은 없다"))?;
        let mut loaded = template.load()?;
        Origin::convert(&mut loaded.origin, format);
        Ok(Session::with(loaded, String::new(), fonts))
    }

    /// 템플릿에서 온 문서면, 아직 채우지 않은 곳들. 다 채웠거나 템플릿에서 오지 않았으면 없다.
    pub fn unfilled(&self) -> Option<Unfilled> {
        unfilled(self.document())
    }

    /// 첫 채울 자리로 커서를 옮긴다. 누름틀이면 그 안이고, `selecting`이면 안내하는 글을 골라 바로 친 글이 그것을 대신한다. 채울 곳이 없으면 거짓이다.
    pub fn go_to_first_unfilled(&mut self, selecting: bool) -> bool {
        let first = left_of(self.document()).and_then(|(_, own)| own.places.into_iter().next());
        let Some((mut from, is_field)) = first else {
            return false;
        };
        if is_field {
            // 누름틀의 시작 다음이 그 안이다.
            from.offset += 1;
            self.select(from.clone(), from);
            return true;
        }
        let Some(own) = self.document().paragraph(&from.path) else {
            return false;
        };
        from.offset = own.text_start();
        let to = Position {
            path: from.path.clone(),
            offset: if selecting { own.len() } else { from.offset },
        };
        self.select(from, to);
        true
    }
}
