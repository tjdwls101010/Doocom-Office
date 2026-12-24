//! 글꼴 폭의 표. 한글의 글꼴이 없는 Mac에서도 줄이 한글과 같은 자리에서 나뉘게 한다.
//!
//! 수치는 한글이 만든 PDF에 든 글꼴에서 뽑았다. 글자의 모양은 들어 있지 않다.

use std::{collections::HashMap, ops::Range};

/// 표에서 모르는 글자
const UNKNOWN: u16 = u16::MAX;

#[derive(Debug, Default)]
pub struct Table {
    faces: Vec<Face>,
    /// 다듬은 이름과 HFT인지
    names: HashMap<(String, bool), usize>,
}

#[derive(Debug, Default)]
pub struct Face {
    pub hancom: bool,
    pub name: String,
    /// 이 글꼴에 없는 글자를 재는 글꼴들의 이름. 앞의 것이 먼저다.
    fallbacks: Vec<String>,
    units: f64,
    /// 시작하는 글자의 차례로 놓인다.
    spans: Vec<Span>,
    guesses: Vec<(Class, u16)>,
}

#[derive(Debug)]
struct Span {
    range: Range<u32>,
    widths: Widths,
}

#[derive(Debug)]
enum Widths {
    Same(u16),
    Each(Box<[u16]>),
}

/// 모르는 글자의 폭을 짐작하는 갈래
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Hangul,
    Latin,
    Digit,
    Punctuation,
    Symbol,
    Hanja,
    Kana,
    Other,
}

const CLASSES: [(&str, Class); 8] = [
    ("hangul", Class::Hangul),
    ("latin", Class::Latin),
    ("digit", Class::Digit),
    ("punct", Class::Punctuation),
    ("symbol", Class::Symbol),
    ("hanja", Class::Hanja),
    ("kana", Class::Kana),
    ("other", Class::Other),
];

impl Class {
    fn of(c: char) -> Class {
        match c {
            '0'..='9' => Class::Digit,
            'a'..='z' | 'A'..='Z' => Class::Latin,
            '!'..='~' | '\u{2010}'..='\u{201f}' => Class::Punctuation,
            '×' | '÷' => Class::Symbol,
            '\u{c0}'..='\u{24f}' => Class::Latin,
            '가'..='힣' | '\u{3130}'..='\u{318f}' => Class::Hangul,
            _ if is_old_hangul(c) => Class::Hangul,
            '\u{3040}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}' => Class::Kana,
            '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' => Class::Hanja,
            '\u{a0}'..='\u{bf}'
            | '\u{2000}'..='\u{2bff}'
            | '\u{3000}'..='\u{303f}'
            | '\u{3200}'..='\u{33ff}'
            | '\u{fe00}'..='\u{ffef}' => Class::Symbol,
            _ => Class::Other,
        }
    }
}

/// 첫소리·가운뎃소리·끝소리로 나눠 적는 글자
fn is_old_hangul(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{11ff}' | '\u{a960}'..='\u{a97f}' | '\u{d7b0}'..='\u{d7ff}')
}

/// 이름을 견줄 때의 꼴. 세로쓰기용 이름(`@바탕`)은 폭이 같다.
pub fn normalized(name: &str) -> String {
    name.trim().trim_start_matches('@').to_lowercase()
}

impl Table {
    pub fn parse(text: &str) -> Result<Table, String> {
        let mut table = Table::default();
        let mut names: Vec<String> = vec![];
        for (at, line) in text.lines().enumerate() {
            let failed = |what: &str| format!("{}번째 줄: {what}", at + 1);
            let Some((key, value)) = line.split_once(' ').filter(|_| !line.starts_with('#')) else {
                continue;
            };
            if key == "face" {
                table.index(&names);
                names = vec![value.to_owned()];
                table.faces.push(Face {
                    name: value.to_owned(),
                    units: 1000.0,
                    ..Face::default()
                });
                continue;
            }
            let face = table
                .faces
                .last_mut()
                .ok_or_else(|| failed("글꼴의 이름이 먼저 와야 한다"))?;
            match key {
                "names" => names.extend(value.split(';').map(str::to_owned)),
                "kind" => face.hancom = value == "hft",
                "fallback" => face.fallbacks.push(value.to_owned()),
                "units" => face.units = value.parse().map_err(|_| failed("단위가 수가 아니다"))?,
                "at" => face.read_widths(value).ok_or_else(|| failed("폭을 읽지 못했다"))?,
                "guess" => {
                    let (class, width) = value.split_once(' ').ok_or_else(|| failed("대표 폭이 없다"))?;
                    let class = CLASSES.iter().find(|(name, _)| *name == class);
                    let (_, class) = class.ok_or_else(|| failed("모르는 갈래다"))?;
                    let width = width.parse().map_err(|_| failed("대표 폭이 수가 아니다"))?;
                    face.guesses.push((*class, width));
                }
                _ => return Err(failed("모르는 항목이다")),
            }
        }
        table.index(&names);
        for face in &mut table.faces {
            face.spans.sort_by_key(|span| span.range.start);
        }
        Ok(table)
    }

    fn index(&mut self, names: &[String]) {
        let Some(at) = self.faces.len().checked_sub(1) else {
            return;
        };
        let hancom = self.faces[at].hancom;
        for name in names {
            self.names.entry((normalized(name), hancom)).or_insert(at);
        }
    }

    pub fn find(&self, name: &str, hancom: bool) -> Option<&Face> {
        let at = self.names.get(&(normalized(name), hancom))?;
        self.faces.get(*at)
    }

    /// 이름이 같은 것이면 종류가 달라도 된다. 바라는 종류가 먼저다.
    pub fn find_any(&self, name: &str, hancom: bool) -> Option<&Face> {
        self.find(name, hancom).or_else(|| self.find(name, !hancom))
    }

    /// 규칙 "없는 글꼴": 문서에 적힌 대체 글꼴, 이름과 종류가 같은 글꼴, 이름만 같은 글꼴의 차례로 고른다. 한글은 저장할 때 그 글꼴이 없었던 문서에 대체 글꼴을 적는다.
    pub fn choose(&self, name: &str, hancom: bool, substitute: Option<(&str, bool)>) -> Option<&Face> {
        // 한글은 한글 글꼴을 영문 이름으로 찾지 못한다. `Batang`이나 `HCR Batang`이 적힌 문서의 줄은 모두 원래 글꼴의 폭이다.
        let substitute = substitute.and_then(|(name, hancom)| {
            let found = self.find_any(name, hancom)?;
            (normalized(&found.name) == normalized(name)).then_some(found)
        });
        substitute.or_else(|| self.find_any(name, hancom))
    }

    /// 글자의 폭과 그것을 준 글꼴. 규칙 "글꼴에 없는 글자": 옛한글은 함초롬바탕, 나머지는 `fallback`을 이어서 찾는다.
    pub fn width<'a>(&'a self, face: &'a Face, c: char) -> Option<(f64, &'a Face)> {
        const OLD_HANGUL: &str = "함초롬바탕";
        if let Some(width) = face.width(c) {
            return Some((width, face));
        }
        let old = self.find(OLD_HANGUL, false).filter(|_| is_old_hangul(c));
        if let Some((width, face)) = old.and_then(|old| Some((old.width(c)?, old))) {
            return Some((width, face));
        }
        // 서로를 가리키는 글꼴이 있어 한 번 본 것은 다시 보지 않는다.
        let mut seen: Vec<&Face> = vec![face];
        let mut at = 0;
        while let Some(own) = seen.get(at).copied() {
            if let Some(width) = own.width(c) {
                return Some((width, own));
            }
            for name in &own.fallbacks {
                let next = self.find_any(name, face.hancom);
                if let Some(next) = next.filter(|next| !seen.iter().any(|known| std::ptr::eq(*known, *next))) {
                    seen.push(next);
                }
            }
            at += 1;
        }
        None
    }
}

impl Face {
    fn read_widths(&mut self, text: &str) -> Option<()> {
        let mut words = text.split(' ');
        let mut start = u32::from_str_radix(words.next()?, 16).ok()?;
        let mut each = vec![];
        // 길게 되풀이하는 폭(한글 11,172자)은 하나만 갖는다.
        const LONG: u32 = 64;
        for word in words {
            let (count, width) = word.split_once('*').unwrap_or(("1", word));
            let count: u32 = count.parse().ok().filter(|count| *count <= 0x11_0000)?;
            let width = if width == "-" { UNKNOWN } else { width.parse().ok()? };
            if count < LONG {
                each.extend((0..count).map(|_| width));
                continue;
            }
            start = self.push_each(start, &mut each);
            self.spans.push(Span {
                range: start..start + count,
                widths: Widths::Same(width),
            });
            start += count;
        }
        self.push_each(start, &mut each);
        Some(())
    }

    /// 모아 둔 폭을 담고 다음 글자의 자리를 준다.
    fn push_each(&mut self, start: u32, each: &mut Vec<u16>) -> u32 {
        let end = start + each.len() as u32;
        if !each.is_empty() {
            self.spans.push(Span {
                range: start..end,
                widths: Widths::Each(std::mem::take(each).into()),
            });
        }
        end
    }

    /// 글자의 폭(em에 대한 비율)
    pub fn width(&self, c: char) -> Option<f64> {
        let c = u32::from(c);
        let after = self.spans.partition_point(|span| span.range.start <= c);
        let span = self
            .spans
            .get(after.checked_sub(1)?)
            .filter(|span| span.range.contains(&c))?;
        let width = match &span.widths {
            Widths::Same(width) => *width,
            Widths::Each(widths) => *widths.get((c - span.range.start) as usize)?,
        };
        (width != UNKNOWN).then(|| f64::from(width) / self.units)
    }

    /// 표에 없는 글자의 폭을 같은 갈래의 글자로 짐작한다.
    pub fn guess(&self, c: char) -> Option<f64> {
        let class = Class::of(c);
        let (_, width) = self.guesses.iter().find(|(own, _)| *own == class)?;
        Some(f64::from(*width) / self.units)
    }
}
