//! 같은 기호로 시작하는 문단들을 모양으로 나눈다. 같은 단계의 글이 서로 다른 모양이면 여기서 드러나고, `format.match`가 고른 것들을 맞춘다.
//!
//! 자리를 먼저 가른다. 목차의 "1."과 본문의 "1."은 같은 단계가 아니다. 머리말과 각주의 글은 본문의 단계가 아니라 뺀다.

use crate::{
    address::Address,
    format::{char::CharFormat, json, para::ParaFormat},
    heads::Heads,
    inspect::brief,
    marked::{Marks, compared, is_space, shape},
    queries::page_of,
    session::Session,
};
use doocom_model::{
    document::Document,
    paragraph::{ControlKind, Inline, Paragraph, TAB},
    position::ParagraphPath,
    style::{CharShapeId, ParaShapeId},
};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    hash::{Hash, Hasher},
    sync::Arc,
};

/// 문단이 놓인 자리
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    Body,
    /// 목차. 끝에 쪽 번호가 붙은 줄이 이어진 곳이다.
    Contents,
    /// 붙임, 별지, 별표부터 끝까지
    Appendix,
    Table,
    Box,
}

impl Zone {
    pub fn name(self) -> &'static str {
        match self {
            Zone::Body => "본문",
            Zone::Contents => "목차",
            Zone::Appendix => "붙임",
            Zone::Table => "표 안",
            Zone::Box => "글상자",
        }
    }
}

/// 자리와 기호가 같은 문단들
#[derive(Clone, Debug, Serialize)]
pub struct Alike {
    pub zone: Zone,
    /// `1.`, `가.`, `□`, `ㅇ`처럼 갈래를 대표하는 기호. 기호 없이 시작하면 없다.
    pub mark: Option<String>,
    /// 많은 것부터다.
    pub looks: Vec<AlikeLook>,
}

/// 같은 모양인 문단들
#[derive(Clone, Debug, Serialize)]
pub struct AlikeLook {
    /// `char.format`의 `set`과 같은 꼴. 자간과 장평은 줄을 맞추려고 낱말마다 다르기도 해 뺀다.
    pub char: Value,
    /// 간격까지 견줄 때만: `para.format`의 `line_spacing`, `space_before`, `space_after`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub para: Option<Value>,
    /// 문서의 차례다.
    pub paragraphs: Vec<AlikeParagraph>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AlikeParagraph {
    pub at: Address,
    pub page: Option<usize>,
    /// 저절로 매긴 번호까지. 길면 앞부분이다.
    pub text: String,
    /// 글을 줄였으면 온전한 글의 지문. 앞부분만 같은 문단을 가린다.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whole: Option<String>,
}

/// 보여 줄 글의 길이
const SHOWN: usize = 60;
/// 이만큼은 이어져야 목차다. 한두 줄은 끝에 수가 온 보통 글일 수 있다.
const CONTENTS: usize = 3;
/// 쪽 번호가 붙은 줄이 이만큼 안에 또 있으면 이어진 것이다.
const APART: usize = 3;
/// 앞의 빈칸까지 넣은 머리 기호의 길이
const HEAD_LONG: usize = 12;
/// 붙임 앞에 있어야 하는 본문의 문단 수
const BODY: usize = 2;

/// 글이 시작하는 기호의 갈래. 뒤에 글이 있어야 기호다.
fn mark(text: &str, in_table: bool) -> Option<String> {
    let all: Vec<char> = text.trim_start().chars().collect();
    let first = *all.first()?;
    let rest = |count: usize| all.get(count..).unwrap_or(&[]);
    let has_words = |count: usize| rest(count).iter().any(|own| own.is_alphanumeric());
    let after = |count: usize| all.get(count).copied();
    let run = |test: fn(&char) -> bool, from: usize| all.iter().skip(from).take_while(|own| test(own)).count();
    // 제1장, 제2절
    let digits = run(char::is_ascii_digit, 1);
    if first == '제' && (1..=3).contains(&digits) {
        let unit = after(1 + digits).filter(|own| "장절관조항편".contains(*own));
        return unit.map(|own| format!("제1{own}"));
    }
    // 로마 숫자
    if ('Ⅰ'..='ⅿ').contains(&first) {
        let count = run(|own| ('Ⅰ'..='ⅿ').contains(own), 0);
        return has_words(count).then(|| "Ⅰ.".into());
    }
    // 로마 숫자를 영문자로 적은 것
    let count = run(|own| "IVX".contains(*own), 0);
    if (1..=4).contains(&count) && after(count) == Some('.') && has_words(count + 1) {
        return Some("Ⅰ.".into());
    }
    // ①, ❶, ㉮
    for (from, to, name) in [
        ('①', '⑳', "①"),
        ('❶', '❿', "❶"),
        ('⓫', '⓴', "❶"),
        ('➊', '➓', "➊"),
        ('➀', '➉', "➀"),
        // 한글에만 있는 네모 숫자
        ('\u{F02B1}', '\u{F02BA}', "\u{F02B1}"),
        ('㉮', '㉻', "㉮"),
        ('㉠', '㉭', "㉠"),
    ] {
        if (from..=to).contains(&first) {
            return has_words(1).then(|| name.into());
        }
    }
    const LETTERS: &str = "가나다라마바사아자차카타파하";
    let number = run(char::is_ascii_digit, 0);
    // (1), (가). 표 안의 "(53)"은 순번이 아니라 값일 때가 많다.
    if first == '(' {
        let digits = run(char::is_ascii_digit, 1);
        let is_number = (1..=2).contains(&digits) && after(1 + digits) == Some(')') && !in_table;
        let is_letter = after(1).is_some_and(|own| LETTERS.contains(own)) && after(2) == Some(')');
        return match (is_number && has_words(digits + 2), is_letter && has_words(3)) {
            (true, _) => Some("(1)".into()),
            (_, true) => Some("(가)".into()),
            _ => None,
        };
    }
    if (1..=2).contains(&number) {
        // 1.1, 1.1.1은 단계마다 다른 갈래다.
        let mut at = number;
        let mut depth = 1;
        while after(at) == Some('.') && run(char::is_ascii_digit, at + 1) > 0 && run(char::is_ascii_digit, at + 1) <= 2
        {
            at += 1 + run(char::is_ascii_digit, at + 1);
            depth += 1;
        }
        let deep = || vec!["1"; depth].join(".");
        return match after(at) {
            // "12. 5."은 날짜다.
            Some('.')
                if depth == 1
                    && rest(at + 1)
                        .iter()
                        .find(|own| !own.is_whitespace())
                        .is_some_and(char::is_ascii_digit) =>
            {
                None
            }
            Some('.') if has_words(at + 1) => Some(deep() + "."),
            Some(')') if depth == 1 && has_words(at + 1) => Some("1)".into()),
            // "1.1 배경"과 "1.5 배"는 이 줄만 보고 가를 수 없어 `two_steps`가 본다. "3 개"는 값이다.
            Some(' ') if depth > 2 && has_words(at + 1) => Some(deep()),
            _ => None,
        };
    }
    if LETTERS.contains(first) && matches!(after(1), Some('.' | ')')) {
        return has_words(2).then(|| format!("가{}", all[1]));
    }
    let same = match first {
        // 화살표, 도형, 딩벳, 그리고 한글의 기호 글꼴이 쓰는 사용자 영역
        '\u{2190}'..='\u{21FF}'
        | '\u{25A0}'..='\u{27BF}'
        | '\u{E000}'..='\u{F8FF}'
        | '\u{F0000}'..='\u{10FFFF}'
        | '￭' => first,
        'ㅇ' | 'o' if after(1) == Some(' ') => 'ㅇ',
        '*' | '※' => '*',
        '·' | '•' | '∙' | '・' | 'ㆍ' => '·',
        '-' | '–' | '―' | '‑' => '-',
        _ => return None,
    };
    // "○○○"은 이름을 비운 것이고 "-5%"는 값이다.
    let is_repeated = after(1) == Some(first) && !matches!(first, '*');
    let is_value = matches!(same, '-' | '△' | '▲' | '▽' | '▼') && is_amount(rest(1), same == '-');
    (!is_repeated && !is_value && has_words(1)).then(|| same.to_string())
}

/// 부호 뒤가 값인가. "-5%"와 "△14.4억원"처럼 바로 붙었거나, "▼ 3.5%p"처럼 수와 백분율뿐이면 값이다. "- 3일"과 "△ 2단계"는 띄어 쓴 항목이다.
fn is_amount(after: &[char], is_dash: bool) -> bool {
    let is_tight = after.first().is_some_and(char::is_ascii_digit);
    let words: Vec<&char> = after.iter().skip_while(|own| own.is_whitespace()).collect();
    let number = words
        .iter()
        .take_while(|own| own.is_ascii_digit() || matches!(own, '.' | ','))
        .count();
    let unit: String = words[number..].iter().copied().collect();
    let is_unit = unit.chars().count() <= 4 && !unit.contains(char::is_whitespace);
    is_tight && (is_dash || is_unit)
        || number > 0 && (!unit.contains(char::is_alphabetic) || ["%p", "%P"].contains(&&unit[..]))
}

/// "1.1 목적"처럼 끝에 점이 없는 두 단계 번호
fn two_steps(text: &str) -> Option<(u32, u32)> {
    let (number, rest) = text.trim_start().split_once(char::is_whitespace)?;
    let (chapter, step) = number.split_once('.')?;
    let is_number = |own: &str| (1..=2).contains(&own.len()) && own.bytes().all(|own| own.is_ascii_digit());
    let is_heading = is_number(chapter) && is_number(step) && rest.chars().any(char::is_alphanumeric);
    is_heading.then_some((chapter.parse().ok()?, step.parse().ok()?))
}

/// 끝에 쪽 번호가 붙은 줄인가: 탭이나 점선이나 넓은 빈칸 뒤의 수
fn has_page_number(text: &str) -> bool {
    let text = text.trim_end();
    let head = text.trim_end_matches(|own: char| own.is_ascii_digit());
    let digits = text.len() - head.len();
    let spaces = head.len() - head.trim_end_matches(' ').len();
    let head = head.trim_end_matches(' ');
    let leader = head
        .chars()
        .rev()
        .take_while(|own| "\t.·…‥ㆍ-∙ ".contains(*own))
        .count();
    let has_words = head.chars().any(char::is_alphanumeric);
    (1..=4).contains(&digits) && has_words && (head.ends_with('\t') || leader >= 3 || spaces >= 3)
}

/// 붙임, 별지, 별표를 시작하는 제목인가. 공문의 "붙임  계획서 1부."는 제목이 아니다.
fn begins_appendix(text: &str) -> bool {
    let text = text.trim();
    let bare = text.trim_start_matches(['[', '<', '【', '(', '〔', '「']);
    ["붙임", "별지", "별표", "별첨"].iter().any(|own| bare.starts_with(own))
        && text.chars().count() <= 40
        && !text.contains("부.")
        && !text.ends_with("끝.")
}

/// 붙임의 머리를 한 줄짜리 표로 꾸민 문단인가: [붙임 1 | 제목]. 첫 칸이 이름과 번호뿐일 때만이다. "붙임 자료를 참고하시기 바랍니다"는 안내이고, 본문 사이의 "[별지 제5호서식]"은 서식의 보기다.
fn holds_appendix_title(own: &Paragraph) -> bool {
    own.controls().any(|(_, control)| {
        let is_strip = control.table.as_ref().is_some_and(|own| own.rows == 1);
        let text =
            |own: &doocom_model::paragraph::List| own.paragraphs.iter().map(|own| own.plain_text()).collect::<String>();
        let first = control.lists.iter().map(text).find(|own| !own.trim().is_empty());
        let is_name = |own: String| {
            let own = own.trim_matches(|own: char| own.is_whitespace() || "[]<>【】()〔〕".contains(own));
            let number = ["붙임", "별첨", "별지", "별표"]
                .iter()
                .find_map(|name| own.strip_prefix(name));
            number.is_some_and(|own| own.chars().all(|own| own.is_ascii_digit() || " -.".contains(own)))
        };
        is_strip && first.is_some_and(is_name)
    })
}

/// 장의 차례: "제3장"과 "Ⅲ."
fn chapter(text: &str) -> Option<(char, u32)> {
    let mut own = text.trim_start().chars();
    let first = own.next()?;
    if ('Ⅰ'..='Ⅻ').contains(&first) {
        return Some(('Ⅰ', u32::from(first) - u32::from('Ⅰ') + 1));
    }
    let (number, _) = own.as_str().split_once('장').filter(|_| first == '제')?;
    Some(('장', number.trim().parse().ok()?))
}

/// 문단을 품은 것이 말하는 자리. 머리말, 꼬리말, 각주의 글은 없다.
fn zone_inside(document: &Document, path: &ParagraphPath) -> Option<Zone> {
    let mut zone = None;
    let mut own = path.owner();
    while let Some((owner, _)) = own {
        let paragraph = document.paragraph(&owner.path)?;
        let (_, control) = paragraph.controls().find(|(at, _)| *at == owner.offset)?;
        let here = match control.kind {
            ControlKind::Table => Zone::Table,
            ControlKind::Shape => Zone::Box,
            _ => return None,
        };
        zone.get_or_insert(here);
        own = owner.path.owner();
    }
    zone
}

/// 한 목록에서 목차인 줄들. 쪽 번호가 붙은 줄들이 가까이 이어진 곳이고, 사이의 장 제목에는 쪽 번호가 없기도 하다.
fn contents(lines: &[&(ParagraphPath, String)]) -> Vec<ParagraphPath> {
    let mut runs: Vec<(usize, usize, usize)> = vec![];
    for at in (0..lines.len()).filter(|at| has_page_number(&lines[*at].1)) {
        match runs.last_mut().filter(|(_, last, _)| at - *last <= APART) {
            Some((_, last, count)) => (*last, *count) = (at, *count + 1),
            None => runs.push((at, at, 1)),
        }
    }
    let long = runs.into_iter().filter(|(.., count)| *count >= CONTENTS);
    long.flat_map(|(first, last, _)| {
        // 첫 줄 바로 앞의 장 제목도 목차의 것이다.
        let is_title = |at: &usize| mark(&lines[*at].1, false).is_some();
        let first = first.checked_sub(1).filter(is_title).unwrap_or(first);
        lines[first..=last].iter().map(|(path, _)| path.clone())
    })
    .collect()
}

/// 본문 문단마다의 자리와, 표나 글상자 안의 목차
fn known_zones(document: &Document) -> HashMap<ParagraphPath, Zone> {
    let body: Vec<(ParagraphPath, String)> = document
        .paragraphs()
        .map(|(path, own)| (path, own.plain_text()))
        .collect();
    let mut out: HashMap<ParagraphPath, Zone> = body.iter().map(|(path, _)| (path.clone(), Zone::Body)).collect();
    let lines: Vec<&(ParagraphPath, String)> = body.iter().filter(|(_, text)| !text.trim().is_empty()).collect();
    out.extend(contents(&lines).into_iter().map(|own| (own, Zone::Contents)));
    // 목차 안의 "붙임"도, 목차 바로 뒤에 늘어놓은 별표의 목록도 붙임이 시작하는 곳이 아니다. 본문이 먼저 있어야 한다.
    let after = body
        .iter()
        .rposition(|(path, _)| out.get(path) == Some(&Zone::Contents));
    let mut before = 0;
    let mut last_chapter = None;
    // 붙임이 시작한 구역. 글로 적은 머리에서 시작했으면 끝까지라 구역이 없다.
    let mut appendix: Option<Option<usize>> = None;
    for (path, text) in body.iter().skip(after.map_or(0, |own| own + 1)) {
        // 표로 꾸민 머리는 장마다의 끝에도 있다. 구역이 바뀌거나 본문의 다음 장이 오면 본문으로 돌아온 것이다.
        let own = chapter(text);
        let is_next =
            own.is_some_and(|(kind, nth)| nth.checked_sub(1).is_some_and(|nth| last_chapter == Some((kind, nth))));
        if appendix
            .flatten()
            .is_some_and(|section| section != path.section() || is_next)
        {
            appendix = None;
        }
        if before >= BODY && appendix != Some(None) {
            if begins_appendix(text) {
                appendix = Some(None);
            } else if document.paragraph(path).is_some_and(|own| holds_appendix_title(own)) {
                appendix = Some(Some(path.section()));
            }
        }
        if appendix.is_some() {
            out.insert(path.clone(), Zone::Appendix);
        } else {
            before += usize::from(!text.trim().is_empty());
            last_chapter = own.or(last_chapter);
        }
    }
    // 목차를 표나 글상자로 꾸민 것. 칸 하나, 상자 하나 안에서 이어져야 한다.
    let inner: Vec<(ParagraphPath, String)> = document
        .every_paragraph()
        .filter(|(path, own)| !path.is_body() && has_page_number(&own.plain_text()))
        .map(|(path, _)| (path.with_index(0), String::new()))
        .collect();
    for list in inner.chunk_by(|a, b| a.0 == b.0).filter(|own| own.len() >= CONTENTS) {
        let first = &list[0].0;
        let lines = (0..).map_while(|at| {
            Some((
                first.with_index(at),
                document.paragraph(&first.with_index(at))?.plain_text(),
            ))
        });
        let lines: Vec<(ParagraphPath, String)> = lines.filter(|(_, text)| !text.trim().is_empty()).collect();
        if zone_inside(document, first).is_some() {
            out.extend(
                contents(&lines.iter().collect::<Vec<_>>())
                    .into_iter()
                    .map(|own| (own, Zone::Contents)),
            );
        }
    }
    out
}

/// 문단에서 가장 많은 글자가 가진 모양. 굵은 글이 가장 많아도, 굵기만 다른 보통 글이 그 4분의 1을 넘으면 보통 글이다: 보도자료는 문단마다 반쯤을 굵게 강조하고, 어느 쪽이 많은지는 문단마다 다르다. 머리 기호와 빈칸은 세지 않는다. 기호만 보통이고 글은 굵은 제목이 짧으면 보통 글이 된다.
pub(crate) fn main_shape(document: &Document, path: &ParagraphPath, own: &Paragraph) -> CharShapeId {
    let marks = Marks::of(document, path, own);
    let look = |id: CharShapeId| compared(&document.styles, id);
    let main = look(marks.looks[0]);
    if main.bold != Some(true) {
        return marks.looks[0];
    }
    let units = own.units();
    let start = own.text_start();
    // 앞의 빈칸과 기호 하나("□", "ㅇ", "1.", "➊")까지가 머리다.
    let is_blank = |at: &usize| is_space(units[*at]);
    let head = (start..own.len()).skip_while(is_blank).find(|at| is_blank(at));
    let head = head
        .filter(|at| mark(&own.plain_text(), false).is_some() && at - start <= HEAD_LONG)
        .unwrap_or(start);
    let letters: Vec<CharFormat> = marks
        .letters()
        .filter(|(at, _)| *at >= head && !is_blank(at))
        .map(|(_, id)| look(id))
        .collect();
    let count = |wanted: &CharFormat| letters.iter().filter(|own| *own == wanted).count();
    let plain = CharFormat {
        bold: Some(false),
        ..main.clone()
    };
    let plain = marks
        .looks
        .iter()
        .find(|id| look(**id) == plain)
        .filter(|_| count(&plain) * 4 > count(&main));
    *plain.unwrap_or(&marks.looks[0])
}

/// 간격의 값들: 줄 간격, 문단 위, 문단 아래
const GAPS: [&str; 3] = ["line_spacing", "space_before", "space_after"];

/// 적으면 같은 모양은 번호가 달라도 하나로 센다.
#[derive(Default)]
struct Known {
    chars: Vec<(CharFormat, Value)>,
    char_of: HashMap<CharShapeId, usize>,
    paras: Vec<Value>,
    para_of: HashMap<ParaShapeId, usize>,
}

impl Known {
    fn char(&mut self, document: &Document, id: CharShapeId) -> usize {
        *self.char_of.entry(id).or_insert_with(|| {
            let own = compared(&document.styles, id);
            let known = self.chars.iter().position(|(other, _)| *other == own);
            known.unwrap_or_else(|| {
                let mut told = brief(json(&CharFormat::of(&shape(&document.styles, id), &document.styles)));
                if let Some(told) = told.as_object_mut() {
                    told.retain(|name, _| !["spacing", "ratio"].contains(&&name[..]));
                }
                self.chars.push((own, told));
                self.chars.len() - 1
            })
        })
    }

    fn para(&mut self, document: &Document, id: ParaShapeId) -> usize {
        *self.para_of.entry(id).or_insert_with(|| {
            let own = document.styles.para_shape(id).cloned().unwrap_or_default();
            let mut told = json(&ParaFormat::of(&own, &document.styles));
            if let Some(told) = told.as_object_mut() {
                told.retain(|name, _| GAPS.contains(&&name[..]));
            }
            let known = self.paras.iter().position(|other| *other == told);
            known.unwrap_or_else(|| {
                self.paras.push(told);
                self.paras.len() - 1
            })
        })
    }
}

/// 묶음에 든 문단 하나
type Member = (ParagraphPath, String);

/// 묶음 하나: 자리와 기호, 그리고 모양(글자, 간격)마다의 문단들
struct Kin {
    zone: Zone,
    mark: Option<String>,
    looks: Vec<((usize, usize), Vec<Member>)>,
}

/// 문서에 처음 나온 차례다.
fn gather(document: &Document, gaps: bool, known: &mut Known) -> Vec<Kin> {
    let heads = Heads::of(document);
    let zones = known_zones(document);
    // 같은 장에서 "1.1"과 "1.2"가 이어지면 두 단계 번호다. 혼자인 "1.5 배"는 값이다.
    let steps: HashSet<(u32, u32)> = zones
        .keys()
        .filter_map(|own| two_steps(&document.paragraph(own)?.plain_text()))
        .collect();
    let is_step = |own: &(u32, u32)| steps.contains(&(own.0, 1)) && steps.contains(&(own.0, 2));
    let mut out: Vec<Kin> = vec![];
    let mut places: HashMap<(Zone, Option<String>), usize> = HashMap::new();
    for (path, own) in document.every_paragraph() {
        let text = own.plain_text();
        if text.trim().is_empty() {
            continue;
        }
        let zone = zones.get(&path).copied().or_else(|| zone_inside(document, &path));
        let Some(zone) = zone else { continue };
        let head = heads.of_paragraph(own);
        let text = head.map_or(text.trim().to_owned(), |own| format!("{own} {}", text.trim()));
        let is_outside = zones.contains_key(&path);
        let mark = mark(&text, zone == Zone::Table).or_else(|| {
            two_steps(&text)
                .filter(|own| is_outside && is_step(own))
                .map(|_| "1.1".into())
        });
        let look = (
            known.char(document, main_shape(document, &path, own)),
            if gaps { known.para(document, own.para_shape) } else { 0 },
        );
        let at = *places.entry((zone, mark.clone())).or_insert_with(|| {
            out.push(Kin {
                zone,
                mark,
                looks: vec![],
            });
            out.len() - 1
        });
        let looks = &mut out[at].looks;
        match looks.iter_mut().find(|(own, _)| *own == look) {
            Some((_, all)) => all.push((path, text)),
            None => looks.push((look, vec![(path, text)])),
        }
    }
    for kin in &mut out {
        kin.looks.sort_by_key(|(_, own)| std::cmp::Reverse(own.len()));
    }
    out
}

impl Session {
    /// 같은 자리에서 같은 기호로 시작하는 문단들과, 그 모양들. `gaps`면 줄 간격과 문단 위아래 간격까지 견준다.
    ///
    /// 문단의 모양은 가장 많은 글자의 것이다. 문장 속의 굵은 말이나 색은 강조라 보지 않는다.
    pub fn alike(&mut self, gaps: bool) -> Vec<Alike> {
        let starts = self.page_starts();
        let document = self.document().clone();
        let mut known = Known::default();
        let all = gather(&document, gaps, &mut known);
        let paragraph = |(path, text): Member| AlikeParagraph {
            page: page_of(&starts, &path, 0),
            at: Address::of(&document, &path),
            whole: (text.chars().count() > SHOWN).then(|| {
                let mut own = std::hash::DefaultHasher::new();
                text.hash(&mut own);
                format!("{:x}", own.finish())
            }),
            text: match text.char_indices().nth(SHOWN) {
                Some((at, _)) => format!("{}…", &text[..at]),
                None => text,
            },
        };
        let own = all.into_iter().map(|Kin { zone, mark, looks }| Alike {
            zone,
            mark,
            looks: looks
                .into_iter()
                .map(|((char, para), own)| AlikeLook {
                    char: known.chars[char].1.clone(),
                    para: gaps.then(|| known.paras[para].clone()),
                    paragraphs: own.into_iter().map(paragraph).collect(),
                })
                .collect(),
        });
        own.collect()
    }
}

/// `inspect --part looks`에 함께 적는 것: 모양이 갈린 묶음마다 한 줄. 기호가 없는 글은 제목과 본문이 섞여 있어 갈리는 것이 보통이라 뺀다.
pub(crate) fn told(
    document: &Document,
    shows: impl Fn(&ParagraphPath) -> bool,
    places: impl Fn(&[ParagraphPath]) -> String,
) -> Vec<String> {
    let mut known = Known::default();
    let all = gather(document, false, &mut known);
    let split = all.into_iter().filter_map(|Kin { zone, mark, looks }| {
        let looks: Vec<(usize, Vec<ParagraphPath>)> = looks
            .into_iter()
            .map(|((char, _), own)| {
                (
                    char,
                    own.into_iter().map(|(path, _)| path).filter(|own| shows(own)).collect(),
                )
            })
            .filter(|(_, own): &(usize, Vec<ParagraphPath>)| !own.is_empty())
            .collect();
        let mark = mark.filter(|_| looks.len() > 1)?;
        let first = &known.chars[looks[0].0].1;
        let looks = looks.iter().map(|(char, own)| {
            let char = &known.chars[*char].1;
            let char = if std::ptr::eq(char, first) {
                only_plain(char)
            } else {
                crate::inspect::differing(first, char)
            };
            format!("{}문단({}) {char}", own.len(), places(own))
        });
        Some(format!(
            "{} {mark}: {}",
            zone.name(),
            looks.collect::<Vec<_>>().join(" / ")
        ))
    });
    split.collect()
}

/// 많은 쪽의 모양은 알아볼 만큼만 적는다.
fn only_plain(char: &Value) -> Value {
    let mut out = char.clone();
    if let Some(out) = out.as_object_mut() {
        out.retain(|name, _| ["font", "size", "bold", "color"].contains(&&name[..]));
    }
    out
}

/// 맞출 범위들
pub(crate) struct Runs {
    /// 가장 많은 글자의 모양인 곳
    pub main: Vec<std::ops::Range<usize>>,
    /// 다르게 강조한 글
    pub others: Vec<std::ops::Range<usize>>,
    /// 글자는 쓰지 않는 모양의 빈칸. 기호 뒤의 빈칸만 크면 글을 맞춘 뒤에도 줄이 옛 크기로 높다.
    pub spaces: Vec<std::ops::Range<usize>>,
    /// 글과 모양이 같은, 앞에 들여 쓴 빈칸
    pub indent: Vec<std::ops::Range<usize>>,
}

/// 범위마다 같은 모양의 문단이 여럿이라, 문단을 들고 있는 동안만 쓴다.
pub(crate) fn runs(document: &Document, path: &ParagraphPath, own: &Arc<Paragraph>) -> Runs {
    let mut looks: HashMap<CharShapeId, CharFormat> = HashMap::new();
    let mut look = |id: CharShapeId| {
        looks
            .entry(id)
            .or_insert_with(|| compared(&document.styles, id))
            .clone()
    };
    let main = look(main_shape(document, path, own));
    // 채움선이 있는 탭은 빈칸이 아니라 보이는 선이다.
    let has_leader = own
        .inlines()
        .iter()
        .any(|own| matches!(own, Inline::Tab(own) if own.leader != 0));
    let is_space = |range: &std::ops::Range<usize>| {
        let mut units = own.units()[range.clone()].iter();
        units.all(|own| is_space(*own) && !(has_leader && *own == TAB))
    };
    let all: Vec<_> = own
        .shapes_in(own.text_start()..own.len())
        .filter(|(range, _)| !range.is_empty())
        .collect();
    // 들여 쓴 빈칸은 글과 모양이 같아도 빈칸이다. 밑줄 있는 문단에 맞추면 선이 앞으로 튀어나온다.
    let words = (own.text_start()..own.len()).find(|at| !is_space(&(*at..at + 1)));
    let words = words.unwrap_or(own.text_start());
    let all: Vec<_> = all
        .into_iter()
        .flat_map(|(range, id)| {
            let cut = words.clamp(range.start, range.end);
            [(range.start..cut, id), (cut..range.end, id)]
        })
        .filter(|(range, _)| !range.is_empty())
        .collect();
    let mut worded: Vec<CharFormat> = vec![];
    for (_, id) in all.iter().filter(|(range, _)| !is_space(range)) {
        let own = look(*id);
        if !worded.contains(&own) {
            worded.push(own);
        }
    }
    let mut out = Runs {
        main: vec![],
        others: vec![],
        spaces: vec![],
        indent: vec![],
    };
    for (range, id) in all {
        let own = look(id);
        let runs = if range.end <= words && own == main {
            &mut out.indent
        } else if range.end <= words {
            &mut out.spaces
        } else if own == main {
            &mut out.main
        } else if is_space(&range) && !worded.contains(&own) {
            &mut out.spaces
        } else {
            &mut out.others
        };
        match runs.last_mut().filter(|last| last.end == range.start) {
            Some(last) => last.end = range.end,
            None => runs.push(range),
        }
    }
    out
}
