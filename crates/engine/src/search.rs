//! 찾기. 표의 칸, 글상자, 각주, 머리말 안까지 본다.

use crate::{
    address::Address,
    cell_name::CellName,
    format::{char::CharFormat, json, para::ParaFormat},
    queries::page_of,
    registry::CommandError,
    session::{Session, hidden},
};
use doocom_model::{
    document::Document,
    paragraph::{LINE_BREAK, OBJECT, Paragraph},
    position::{ParagraphPath, Position},
    shown::{Shown, shown},
    style::{CharShapeId, ParaShapeId},
};
use regex::{Regex, RegexBuilder};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, ops::Range};

/// 찾은 글의 앞뒤로 보여 줄 글자 수
const AROUND: usize = 20;

/// 찾을 것. 글과 모양 조건을 함께 적으면 둘 다 맞는 곳을 찾는다.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Query {
    /// 찾을 글. 문단을 넘는 글은 찾지 못한다. 비우면 모양 조건이 맞는 글을 모두 찾는다.
    #[serde(default)]
    pub text: String,
    /// `text`를 정규식으로 본다. `^`와 `$`는 문단의 처음과 끝이다.
    #[serde(default)]
    pub regex: bool,
    /// 대소문자를 가린다.
    #[serde(default)]
    pub match_case: bool,
    /// 온전한 낱말만 찾는다. 앞뒤가 글자나 숫자에 붙어 있으면 지나간다.
    #[serde(default)]
    pub whole_word: bool,
    /// 글자 모양 조건. 적은 것이 모두 같은 글만 찾는다.
    pub char: Option<CharFormat>,
    /// 문단 모양 조건
    pub para: Option<ParaFormat>,
    /// 스타일 조건. 스타일의 이름이다.
    pub style: Option<String>,
}

/// 찾은 곳 하나
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Found {
    pub from: Address,
    pub to: Address,
    /// 찾은 글. 표나 그림은 U+FFFC로 적는다.
    pub text: String,
    /// 1부터 센 쪽. 표의 칸이나 글상자 안이면 그것이 시작하는 쪽이고, 배치에 없으면 `None`이다.
    pub page: Option<usize>,
    /// 같은 문단에서 앞뒤로 이어지는 글(스무 글자까지)
    pub before: String,
    pub after: String,
    /// 표의 칸이면 몇 행 몇 열이고 그 줄과 칸의 이름이 무엇인지
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell: Option<CellName>,
}

/// 찾은 것들. `find`와 달리 모두 자세히 적지는 않는다.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Matches {
    pub total: usize,
    /// 지금 고른 글이 찾은 것 가운데 몇 번째인가. 0부터 센다.
    pub here: Option<usize>,
    pub found: Vec<Found>,
}

/// 문단 하나에서 찾은 범위와, 정규식의 묶음을 채운 바꿀 글
pub struct Hit {
    pub path: ParagraphPath,
    pub range: Range<usize>,
    /// 범위에서 실제로 찾은 글자들. 그 사이에 낀 보이지 않는 표시와 안내문과 지운 글은 찾은 것이 아니다.
    pub parts: Vec<Range<usize>>,
    pub text: String,
    pub replacement: Option<String>,
}

/// 풀어 둔 찾기 조건. 모양 번호마다 맞는지는 한 번만 본다.
pub struct Finder<'a> {
    document: &'a Document,
    pattern: Option<Regex>,
    regex: bool,
    whole_word: bool,
    char: Option<Value>,
    para: Option<Value>,
    style: Option<u32>,
    chars: HashMap<CharShapeId, bool>,
    paras: HashMap<ParaShapeId, bool>,
}

impl<'a> Finder<'a> {
    pub fn new(document: &'a Document, query: &Query) -> Result<Self, CommandError> {
        if query.text.is_empty() && query.char.is_none() && query.para.is_none() && query.style.is_none() {
            return Err(CommandError::BadParams(
                "찾을 것이 없다. `text`, `char`, `para`, `style` 가운데 하나는 적는다".into(),
            ));
        }
        let pattern = (!query.text.is_empty()).then(|| {
            let text = if query.regex {
                query.text.clone()
            } else {
                regex::escape(&query.text)
            };
            let mut builder = RegexBuilder::new(&text);
            builder.case_insensitive(!query.match_case).size_limit(1 << 20);
            builder
                .build()
                .map_err(|error| CommandError::BadParams(format!("정규식을 읽지 못했다: {error}")))
        });
        let style = query
            .style
            .as_ref()
            .map(|name| crate::cmd::style::find(&document.styles, name));
        Ok(Finder {
            document,
            pattern: pattern.transpose()?,
            regex: query.regex,
            whole_word: query.whole_word,
            char: query.char.as_ref().map(json),
            para: query.para.as_ref().map(json),
            style: style.transpose()?.map(|id| id.0),
            chars: HashMap::new(),
            paras: HashMap::new(),
        })
    }

    /// 문단의 `within`(글자 자리)에 온전히 든 것들. 앞에서부터이고 서로 겹치지 않는다.
    pub fn hits(
        &mut self,
        path: &ParagraphPath,
        own: &Paragraph,
        within: Range<usize>,
        replace: Option<&str>,
    ) -> Vec<Hit> {
        if self.style.is_some_and(|id| id != own.style.0) || !self.para_fits(own.para_shape) {
            return vec![];
        }
        let hidden = unsearchable(own);
        let hit = |range: Range<usize>, text: &str, replacement| Hit {
            path: path.clone(),
            parts: range
                .clone()
                .collect::<Vec<_>>()
                .chunk_by(|a, b| hidden(*a) == hidden(*b))
                .filter(|own| !hidden(own[0]))
                .map(|own| own[0]..own[0] + own.len())
                .collect(),
            range,
            text: text.to_owned(),
            replacement,
        };
        let Some(pattern) = self.pattern.clone() else {
            // 모양만 찾으면 그 모양이 이어진 글이 하나다.
            let mut runs: Vec<Range<usize>> = vec![];
            for (range, id) in own.shapes_in(within) {
                if !self.char_fits(id) {
                    continue;
                }
                match runs.last_mut().filter(|last| last.end == range.start) {
                    Some(last) => last.end = range.end,
                    None => runs.push(range),
                }
            }
            let found = runs.into_iter().filter_map(|mut range| {
                while range.start < range.end && hidden(range.start) {
                    range.start += 1;
                }
                while range.end > range.start && hidden(range.end - 1) {
                    range.end -= 1;
                }
                (!range.is_empty()).then(|| {
                    let units = range.clone().filter(|at| !hidden(*at)).map(|at| own.units()[at]);
                    let text = String::from_utf16_lossy(&units.collect::<Vec<u16>>());
                    hit(range, &text, replace.map(str::to_owned))
                })
            });
            return found.collect();
        };
        let (text, starts, ends) = searchable(own);
        // 범위의 처음에서 찾기 시작하고 끝을 넘지 않는다. 앞의 글은 정규식이 낱말의 경계를 아는 데 쓰게 둔다.
        let inside = |places: &HashMap<usize, usize>, fits: &dyn Fn(usize) -> bool| -> Vec<usize> {
            let own = places.iter().filter(|(_, at)| fits(**at));
            own.map(|(byte, _)| *byte).collect()
        };
        let first = inside(&starts, &|at| at >= within.start).into_iter().min();
        let last = inside(&ends, &|at| at <= within.end).into_iter().max();
        let (Some(mut from), Some(until)) = (first, last) else {
            return vec![];
        };
        let mut out = vec![];
        while from < until {
            let Some(captures) = pattern.captures_at(&text[..until], from) else {
                break;
            };
            let Some(whole) = captures.get(0) else { break };
            if whole.is_empty() {
                let next = text[whole.end()..].chars().next().map_or(1, char::len_utf8);
                from = whole.end() + next;
                continue;
            }
            from = whole.end();
            if self.whole_word && !is_whole_word(&text, whole.range()) {
                continue;
            }
            let range = starts[&whole.start()]..ends[&whole.end()];
            if !own.shapes_in(range.clone()).all(|(_, id)| self.char_fits(id)) {
                continue;
            }
            let replacement = replace.map(|given| match self.regex {
                true => {
                    let mut out = String::new();
                    captures.expand(given, &mut out);
                    out
                }
                false => given.to_owned(),
            });
            out.push(hit(range, whole.as_str(), replacement));
        }
        out
    }

    fn char_fits(&mut self, id: CharShapeId) -> bool {
        let Some(wanted) = &self.char else { return true };
        let styles = &self.document.styles;
        *self.chars.entry(id).or_insert_with(|| {
            let own = styles.char_shape(id).cloned().unwrap_or_default();
            fits(wanted, &json(&CharFormat::of(&own, styles)))
        })
    }

    fn para_fits(&mut self, id: ParaShapeId) -> bool {
        let Some(wanted) = &self.para else { return true };
        let styles = &self.document.styles;
        *self.paras.entry(id).or_insert_with(|| {
            let own = styles.para_shape(id).cloned().unwrap_or_default();
            fits(wanted, &json(&ParaFormat::of(&own, styles)))
        })
    }
}

/// 적은 것이 모두 같은가. 언어 칸마다 있는 값에 하나만 적었으면 모든 칸이 그 값이어야 한다.
fn fits(wanted: &Value, own: &Value) -> bool {
    match (wanted, own) {
        (Value::Object(wanted), Value::Object(own)) => {
            let same = |(key, wanted): (&String, &Value)| own.get(key).is_some_and(|own| fits(wanted, own));
            wanted.iter().all(same)
        }
        (Value::String(none), Value::Object(_)) if none == "none" => false,
        (wanted, Value::Object(own)) => !own.is_empty() && own.values().all(|own| fits(wanted, own)),
        (wanted, own) => wanted == own,
    }
}

/// 찾을 수 없는 자리인가: 보이지 않는 컨트롤, 누름틀의 안내문, 변경 추적으로 지운 글. 뒤의 둘은 문서의 내용이 아니고, 일부만 바꾸면 남은 글이 내용이 된다.
fn unsearchable(own: &Paragraph) -> impl Fn(usize) -> bool {
    let shown = shown(own, false);
    let hidden = hidden(own);
    move |at| hidden(at) || matches!(shown.get(at), Some(Shown::Guide | Shown::Deleted))
}

/// 찾을 글과, 각 바이트 자리의 시작·끝 글자 자리. 앞뒤의 보이지 않는 컨트롤은 어느 쪽에도 넣지 않는다.
fn searchable(own: &Paragraph) -> (String, HashMap<usize, usize>, HashMap<usize, usize>) {
    let mut text = String::with_capacity(own.len() * 3);
    let mut starts = HashMap::with_capacity(own.len() + 1);
    let mut ends = HashMap::with_capacity(own.len() + 1);
    let is_hidden = unsearchable(own);
    let mut at = 0;
    for character in char::decode_utf16(own.units().iter().copied()) {
        let character = character.unwrap_or(char::REPLACEMENT_CHARACTER);
        let unit = own.units()[at];
        let hidden = is_hidden(at);
        if !hidden {
            starts.insert(text.len(), at);
            text.push(if unit == LINE_BREAK { '\n' } else { character });
        }
        at += character.len_utf16();
        if !hidden {
            ends.insert(text.len(), at);
        }
    }
    (text, starts, ends)
}

fn is_whole_word(text: &str, range: Range<usize>) -> bool {
    let joins = |own: Option<char>| own.is_some_and(char::is_alphanumeric);
    !joins(text[..range.start].chars().next_back()) && !joins(text[range.end..].chars().next())
}

/// 문서에서 찾은 모든 것. 문서에 나오는 차례다. `within`을 주면 그 가운데 하나에 온전히 든 것만이다. 범위는 문서의 차례로 적고, 저마다 두 끝이 한 목록 안에 있다.
pub fn every(
    document: &Document,
    query: &Query,
    replace: Option<&str>,
    within: Option<&[Range<Position>]>,
) -> Result<Vec<Hit>, CommandError> {
    let mut finder = Finder::new(document, query)?;
    let mut out = vec![];
    for (path, own) in document.every_paragraph() {
        let mut inside = own.text_start()..own.len();
        if let Some(within) = within {
            // 이 문단까지 시작한 마지막 범위만 이 문단에 걸칠 수 있다.
            let before = within.partition_point(|own| own.start.path <= path);
            let Some(Range { start, end }) = before.checked_sub(1).map(|own| &within[own]) else {
                continue;
            };
            if path == start.path {
                inside.start = inside.start.max(start.offset);
            }
            if path == end.path {
                inside.end = inside.end.min(end.offset);
            }
        }
        out.extend(finder.hits(&path, own, inside, replace));
    }
    if let Some(within) = within {
        // 표의 칸은 표가 놓인 글자와 함께 범위에 든다.
        out.retain(|own| {
            let (from, to) = (start(own), end(own));
            let before = within.partition_point(|own| own.start <= from);
            before.checked_sub(1).is_some_and(|own| to <= within[own].end)
        });
    }
    out.sort_by_key(start);
    Ok(out)
}

pub fn start(own: &Hit) -> Position {
    Position {
        path: own.path.clone(),
        offset: own.range.start,
    }
}

pub fn end(own: &Hit) -> Position {
    Position {
        path: own.path.clone(),
        offset: own.range.end,
    }
}

impl Session {
    /// 문서에서 `query`에 맞는 곳. 문서에 나오는 차례로 `limit`개까지다.
    pub fn find(&mut self, query: &Query, limit: usize) -> Result<Vec<Found>, CommandError> {
        let hits = every(self.document(), query, None, None)?;
        Ok(self.described(hits, limit))
    }

    /// 화면의 찾기가 한 번에 묻는 것. 흔한 글자 하나는 수만 곳에 있으므로 앞의 `limit`개만 자세히 답하고, 모두 몇 곳이고 지금 고른 것이 몇 번째인지는 센다.
    pub fn matches(&mut self, query: &Query, limit: usize) -> Result<Matches, CommandError> {
        let hits = every(self.document(), query, None, None)?;
        let here = self.selection().and_then(|own| {
            hits.iter()
                .position(|hit| start(hit) == own.start && end(hit) == own.end)
        });
        Ok(Matches {
            total: hits.len(),
            here,
            found: self.described(hits, limit),
        })
    }

    fn described(&mut self, hits: Vec<Hit>, limit: usize) -> Vec<Found> {
        let starts = if hits.is_empty() || limit == 0 {
            HashMap::new()
        } else {
            self.page_starts()
        };
        let document = self.document();
        let found = hits.into_iter().take(limit).map(|own| {
            let around = |range: Range<usize>| {
                let Some(own) = document.paragraph(&own.path) else {
                    return vec![];
                };
                let hidden = unsearchable(own);
                let units = range.filter(|at| !hidden(*at)).map(|at| own.units()[at]);
                units.filter(|unit| *unit != OBJECT).collect::<Vec<u16>>()
            };
            let length = document.paragraph(&own.path).map_or(0, |own| own.len());
            let before = String::from_utf16_lossy(&around(0..own.range.start));
            let after = String::from_utf16_lossy(&around(own.range.end..length));
            let skipped = before.chars().count().saturating_sub(AROUND);
            Found {
                from: Address::at(document, &start(&own)),
                to: Address::at(document, &end(&own)),
                page: page_of(&starts, &own.path, own.range.start),
                before: before.chars().skip(skipped).collect(),
                after: after.chars().take(AROUND).collect(),
                cell: CellName::of(document, &own.path),
                text: own.text,
            }
        });
        found.collect()
    }

    /// 커서 다음(`backward`면 앞)에서 처음 맞는 곳을 고른다. 끝까지 없으면 처음부터 다시 찾는다. 하나도 없으면 고른 것은 그대로고 거짓을 돌려준다.
    pub fn find_next(&mut self, query: &Query, backward: bool) -> Result<bool, CommandError> {
        self.commit_composing();
        let hits = every(self.document(), query, None, None)?;
        let (from, to) = self
            .selection()
            .map_or((self.caret().clone(), self.caret().clone()), |own| (own.start, own.end));
        let next = match backward {
            true => hits.iter().rfind(|own| end(own) <= from).or(hits.last()),
            false => hits.iter().find(|own| start(own) >= to).or(hits.first()),
        };
        let Some(next) = next else { return Ok(false) };
        let (start, end) = (start(next), end(next));
        self.select(start, end);
        Ok(true)
    }
}
