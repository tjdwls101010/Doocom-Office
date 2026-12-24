//! 엔진이 그린 쪽과 정답 PDF의 비교. 양쪽 글리프에 똑같은 처리를 해서 같은 자로 잰다.
//!
//! 여기의 상수를 바꾸면 지난 수치와 비교할 수 없다. 이유와 전후 수치를 docs/fidelity.md에 남긴다.

use super::engine::Layout;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, hash::Hash};
use unicode_normalization::UnicodeNormalization;

/// 왼쪽 x, 기준선 y(아래로 증가), 글자 크기, 글자, 그리고 그림이나 차트 안의 글자면 `true`(생략하면 아니다). 단위는 쪽 안에서만 같으면 된다.
#[derive(Clone, Deserialize)]
#[serde(from = "Written")]
pub struct Glyph {
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub text: String,
    pub in_picture: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Written {
    Text(f64, f64, f64, String),
    Marked(f64, f64, f64, String, bool),
}

impl From<Written> for Glyph {
    fn from(own: Written) -> Self {
        let (x, y, size, text, in_picture) = match own {
            Written::Text(x, y, size, text) => (x, y, size, text, false),
            Written::Marked(x, y, size, text, in_picture) => (x, y, size, text, in_picture),
        };
        Glyph {
            x,
            y,
            size,
            text,
            in_picture,
        }
    }
}

pub type Page = Vec<Glyph>;

/// 쪽 하나에서 비교에 쓰는 것
#[derive(Serialize, Deserialize)]
pub struct Digest {
    letters: HashMap<char, usize>,
    line_ends: Vec<String>,
}

impl Digest {
    pub fn of(page: &Page) -> Self {
        let letters = visible(page).into_iter();
        Digest {
            letters: count(letters.flat_map(|(_, text)| text.chars().collect::<Vec<_>>())),
            line_ends: line_ends(page),
        }
    }
}

/// 정답 PDF의 쪽들
#[derive(Serialize, Deserialize)]
pub struct Truth {
    pub pages: Vec<Digest>,
    /// 글자를 읽지 못한 이유. 이때도 쪽수는 맞지만 쪽은 비어 있다.
    pub unreadable: Option<String>,
}

impl Truth {
    /// 글자를 비교할 쪽인가. 한글은 차트나 그림이 든 쪽을 통째로 이미지로 뽑기도 해서, 그런 쪽에는 비교할 글자가 없다.
    /// 우리가 읽지 못한 PDF와 정답에 없는 쪽은 봐주지 않고 비교해서 틀리게 둔다.
    fn has_text_to_compare(&self, page: usize) -> bool {
        self.unreadable.is_some() || self.pages.get(page).is_none_or(|page| !page.letters.is_empty())
    }

    pub fn text_page_count(&self) -> usize {
        (0..self.pages.len())
            .filter(|page| self.has_text_to_compare(*page))
            .count()
    }

    pub fn line_count(&self) -> usize {
        self.pages.iter().map(|page| page.line_ends.len()).sum()
    }
}

/// 쪽의 글자가 이만큼 겹치면 맞은 쪽이다. 1,500자 쪽에서 7자까지 봐준다. 98%로는 한 줄이 통째로 넘어가도 통과한다.
const PAGE_TEXT_THRESHOLD: f64 = 0.995;
/// 같은 글자가 글자 크기의 이 비율보다 가까이 다시 찍히면 그림자·굵게 효과다.
const OVERPRINT: f64 = 0.15;
/// 기준선이 글자 크기의 이 비율 안이면 같은 줄이다.
const SAME_LINE: f64 = 0.3;
/// 이웃한 두 글자의 왼쪽 끝이 글자 크기의 이 배수보다 멀면 다른 칸이나 단이다.
const COLUMN_GAP: f64 = 2.5;
/// 줄 끝을 알아보는 글자 수
const LINE_END: usize = 4;

#[derive(Serialize)]
pub struct Score {
    pub pages: usize,
    pub pages_equal: bool,
    pub text_pages_right: usize,
    /// 글자를 비교한 쪽수. 정답에 없는 쪽을 만들면 그만큼 늘어난다.
    pub text_pages_total: usize,
    pub lines_right: usize,
    pub lines_pdf: usize,
    pub lines_engine: usize,
    pub open_ms: f64,
}

pub fn score(truth: &Truth, layout: &Layout) -> Score {
    let pages = layout.pages.iter().enumerate();
    let ours: Vec<Digest> = pages
        .map(|(index, page)| closest(page, truth.pages.get(index)))
        .collect();
    let compared: Vec<usize> = (0..truth.pages.len().max(ours.len()))
        .filter(|page| truth.has_text_to_compare(*page))
        .collect();
    let page_right = |page: &&usize| match (truth.pages.get(**page), ours.get(**page)) {
        (Some(truth_page), Some(our_page)) => truth.unreadable.is_none() && similar(truth_page, our_page),
        _ => false,
    };
    // 읽지 못한 정답은 줄이 몇 개인지 모른다. 엔진이 낸 줄 수를 분모로 삼으면 분모가 엔진마다 달라진다.
    let readable: &[usize] = if truth.unreadable.is_none() { &compared } else { &[] };
    let ends = |pages: &'_ [Digest]| -> HashMap<String, usize> {
        let pages = readable.iter().filter_map(|page| pages.get(*page));
        count(pages.flat_map(|page| page.line_ends.iter().cloned()))
    };
    let (truth_ends, our_ends) = (ends(&truth.pages), ends(&ours));
    Score {
        pages: ours.len(),
        pages_equal: ours.len() == truth.pages.len(),
        text_pages_right: compared.iter().filter(page_right).count(),
        text_pages_total: compared.len(),
        lines_right: overlap(&truth_ends, &our_ends),
        lines_pdf: truth_ends.values().sum(),
        lines_engine: our_ends.values().sum(),
        open_ms: layout.open_ms,
    }
}

/// 한글의 PDF는 옛 그림과 차트의 글자를 글자로 두기도 하고 그림으로 굳히기도 한다. 그 글자를 넣은 것이 정답과 같으면 넣고, 아니면 뺀다.
fn closest(page: &Page, truth: Option<&Digest>) -> Digest {
    let plain = |page: &Page| Digest::of(&page.iter().filter(|glyph| !glyph.in_picture).cloned().collect());
    if !page.iter().any(|glyph| glyph.in_picture) {
        return Digest::of(page);
    }
    let whole = Digest::of(page);
    match truth {
        Some(truth) if similar(truth, &whole) => whole,
        _ => plain(page),
    }
}

fn similar(a: &Digest, b: &Digest) -> bool {
    let (a, b) = (&a.letters, &b.letters);
    let size = a.values().sum::<usize>() + b.values().sum::<usize>();
    size == 0 || 2.0 * overlap(a, b) as f64 >= PAGE_TEXT_THRESHOLD * size as f64
}

fn count<T: Eq + Hash>(items: impl Iterator<Item = T>) -> HashMap<T, usize> {
    let mut out = HashMap::new();
    for item in items {
        *out.entry(item).or_default() += 1;
    }
    out
}

fn overlap<T: Eq + Hash>(a: &HashMap<T, usize>, b: &HashMap<T, usize>) -> usize {
    a.iter().map(|(key, n)| *n.min(b.get(key).unwrap_or(&0))).sum()
}

/// 겹쳐 찍힌 것과 보이지 않는 것을 뺀 글리프와 비교용 글자
fn visible(page: &Page) -> Vec<(&Glyph, String)> {
    let mut placed: HashMap<String, Vec<(f64, f64)>> = HashMap::new();
    let mut out = vec![];
    for glyph in page {
        let text = comparable(&glyph.text);
        if text.is_empty() {
            continue;
        }
        let near = OVERPRINT * glyph.size.abs();
        let spots = placed.entry(text.clone()).or_default();
        if spots
            .iter()
            .any(|(x, y)| (x - glyph.x).abs() <= near && (y - glyph.y).abs() <= near)
        {
            continue;
        }
        spots.push((glyph.x, glyph.y));
        out.push((glyph, text));
    }
    out
}

/// 전각·호환 문자를 하나로 모으고, 공백·제어 문자와 뜻을 알 수 없는 사용자 영역 문자를 뺀다.
/// 기호 글꼴의 글자(U+F020~F0FF)는 PDF에 그 바이트의 라틴 문자로 적혀 있어 같은 문자로 모은다. 역슬래시는 한글 글꼴에서 원화 표시와 모양이 같다. 수식의 세모(△)를 한글은 PDF에 증분 기호(∆)로 적는다. 옛한글 낱자는 한글이 PDF에 뜻을 적지 않는다.
/// 엔진에 따라 글자로도 선이나 도형으로도 그리는 차례의 점선(`·`), 괘선 문자(`─`), 양식 개체의 체크 칸(`☐☑☒`)도 뺀다.
fn comparable(text: &str) -> String {
    let hidden = |c: char| {
        c.is_whitespace()
            || c.is_control()
            || matches!(
                c,
                '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{fffd}' | '\u{ad}'
            )
            || matches!(c, '·' | '\u{2500}'..='\u{257f}' | '\u{2610}'..='\u{2612}')
            || matches!(c, '\u{1100}'..='\u{11ff}' | '\u{a960}'..='\u{a97f}' | '\u{d7b0}'..='\u{d7ff}')
            || matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{10ffff}')
    };
    let own: String = text.chars().map(symbol).collect();
    own.nfkc()
        .map(|c| match c {
            '\\' => '₩',
            '∆' => '△',
            c => c,
        })
        .filter(|c| !hidden(*c))
        .collect()
}

/// 기호 글꼴의 글자를 그 바이트가 Windows-1252에서 뜻하는 문자로
fn symbol(c: char) -> char {
    let Some(byte) = (c as u32)
        .checked_sub(0xf000)
        .filter(|byte| (0x20..=0xff).contains(byte))
    else {
        return c;
    };
    const FROM_80: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    let early = byte.checked_sub(0x80).and_then(|index| FROM_80.get(index as usize));
    early.copied().or(char::from_u32(byte)).unwrap_or(c)
}

/// 쪽의 줄마다 마지막 글자들
fn line_ends(page: &Page) -> Vec<String> {
    let mut glyphs = visible(page);
    glyphs.sort_by(|(a, _), (b, _)| a.y.total_cmp(&b.y));
    let mut lines: Vec<Vec<(&Glyph, String)>> = vec![];
    for (glyph, text) in glyphs {
        match lines.last_mut() {
            Some(line) if glyph.y - line[0].0.y <= SAME_LINE * line[0].0.size.max(glyph.size) => {
                line.push((glyph, text))
            }
            _ => lines.push(vec![(glyph, text)]),
        }
    }
    let mut ends = vec![];
    for mut line in lines {
        line.sort_by(|(a, _), (b, _)| a.x.total_cmp(&b.x));
        for segment in line.chunk_by(|(a, _), (b, _)| b.x - a.x <= COLUMN_GAP * a.size.max(b.size)) {
            let text: Vec<char> = segment.iter().flat_map(|(_, text)| text.chars()).collect();
            ends.push(text[text.len().saturating_sub(LINE_END)..].iter().collect());
        }
    }
    ends
}
