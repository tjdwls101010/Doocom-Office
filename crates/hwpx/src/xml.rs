//! 원본에서의 자리를 아는 XML 나무. 고친 문단에도 모르는 요소를 원본 글자 그대로 옮기려면 자리가 필요하다.

use crate::ReadError;
use quick_xml::{
    Reader,
    escape::unescape,
    events::{BytesStart, Event},
};
use std::ops::Range;

/// 깊은 중첩이 스택을 넘치게 하지 못하도록 막는다. 한글 문서의 표 중첩은 요소로 세어도 수십 단계다.
const DEPTH_LIMIT: usize = 512;

/// 문서 하나에서 읽을 요소의 수. 작은 압축 파일이 메모리를 다 쓰게 만드는 것을 막는다. 개발용 문서에서 가장 큰 구역이 약 12만 개다.
pub const ELEMENT_LIMIT: usize = 1 << 22;

#[derive(Debug, Clone)]
pub struct Element {
    /// 접두사를 뺀 이름
    pub name: String,
    /// 여는 태그의 자리. 자식이 없는 `<a/>`는 전체와 같다.
    pub open: Range<usize>,
    /// 닫는 태그까지의 자리
    pub range: Range<usize>,
    /// 접두사를 뺀 이름과 풀린 값
    pub attributes: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone)]
pub enum Node {
    Element(Element),
    Text(String),
}

impl Element {
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// 없거나 읽을 수 없으면 기본값
    pub fn number<T: std::str::FromStr + Default>(&self, name: &str) -> T {
        self.attribute(name)
            .and_then(|value| value.parse().ok())
            .unwrap_or_default()
    }

    pub fn flag(&self, name: &str) -> bool {
        matches!(self.attribute(name), Some("1" | "true"))
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|child| match child {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|element| element.name == name)
    }

    /// 자신을 뺀 모든 후손을 문서 순서로
    pub fn descendants(&self) -> impl Iterator<Item = &Element> {
        let mut pending: Vec<&Element> = self.elements().collect();
        pending.reverse();
        std::iter::from_fn(move || {
            let next = pending.pop()?;
            let at = pending.len();
            pending.extend(next.elements());
            pending[at..].reverse();
            Some(next)
        })
    }
}

/// 문서의 뿌리 요소. `limit`은 앞으로 더 읽어도 되는 요소의 수이고, 읽은 만큼 줄어든다.
pub fn parse(part: &str, text: &str, limit: &mut usize) -> Result<Element, ReadError> {
    let damaged = |reason: String| ReadError::Damaged(format!("{part}: {reason}"));
    // reader는 바이트 순서 표시를 건너뛰고 그 뒤부터 자리를 센다.
    let skipped = text.len() - text.trim_start_matches('\u{feff}').len();
    let mut reader = Reader::from_str(&text[skipped..]);
    let mut open: Vec<Element> = vec![];
    let mut root = None;
    loop {
        let start = skipped + reader.buffer_position() as usize;
        let event = reader.read_event().map_err(|error| damaged(error.to_string()))?;
        let range = start..skipped + reader.buffer_position() as usize;
        if matches!(event, Event::Start(_) | Event::Empty(_)) {
            *limit = limit.checked_sub(1).ok_or_else(|| damaged("요소가 너무 많다".into()))?;
        }
        let finished = match event {
            Event::Start(tag) => {
                if open.len() >= DEPTH_LIMIT {
                    return Err(damaged("요소가 너무 깊이 중첩됐다".into()));
                }
                open.push(element(&tag, range).map_err(damaged)?);
                continue;
            }
            Event::Empty(tag) => element(&tag, range).map_err(damaged)?,
            Event::End(_) => {
                // 짝이 맞지 않는 닫는 태그는 reader가 오류로 막는다.
                let Some(mut element) = open.pop() else { continue };
                element.range.end = range.end;
                element
            }
            Event::Text(_) | Event::CData(_) | Event::GeneralRef(_) => {
                let Some(parent) = open.last_mut() else { continue };
                let piece = match event {
                    Event::CData(data) => data.into_inner().into_owned(),
                    _ => unescape(&text[range])
                        .map_err(|error| damaged(error.to_string()))?
                        .into_owned(),
                };
                match parent.children.last_mut() {
                    Some(Node::Text(before)) => before.push_str(&piece),
                    _ => parent.children.push(Node::Text(piece)),
                }
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        match open.last_mut() {
            Some(parent) => parent.children.push(Node::Element(finished)),
            None if root.is_none() => root = Some(finished),
            None => return Err(damaged("뿌리 요소가 둘이다".into())),
        }
    }
    if let Some(unclosed) = open.last() {
        return Err(damaged(format!("<{}>가 닫히지 않았다", unclosed.name)));
    }
    root.ok_or_else(|| damaged("내용이 없다".into()))
}

fn element(tag: &BytesStart<'_>, range: Range<usize>) -> Result<Element, String> {
    let mut attributes = vec![];
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        let value = unescape(&attribute.value).map_err(|error| error.to_string())?;
        attributes.push((attribute.key.local_name().as_ref().to_owned(), value.into_owned()));
    }
    Ok(Element {
        name: tag.local_name().as_ref().to_owned(),
        open: range.clone(),
        range,
        attributes,
        children: vec![],
    })
}

/// 요소의 글로 쓸 수 있게 바꾼다.
pub fn escape_text(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
}

/// 여는 태그의 글에서 속성 값 하나만 바꾼다. 나머지 글자는 빈칸과 따옴표까지 그대로다. 그 속성이 없으면 태그 이름 바로 뒤에 넣는다.
pub fn with_attribute(tag: &str, name: &str, value: &str) -> String {
    let bytes = tag.as_bytes();
    let name_end = tag
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(tag.len());
    let mut at = name_end;
    while at < bytes.len() {
        let Some(equals) = tag[at..].find('=').map(|i| at + i) else {
            break;
        };
        let key = tag[at..equals].trim();
        let Some(quote_at) = tag[equals..].find(['"', '\'']).map(|i| equals + i) else {
            break;
        };
        let quote = bytes[quote_at] as char;
        let Some(close) = tag[quote_at + 1..].find(quote).map(|i| quote_at + 1 + i) else {
            break;
        };
        if key == name {
            return format!("{}{value}{}", &tag[..=quote_at], &tag[close..]);
        }
        at = close + 1;
    }
    format!("{} {name}=\"{value}\"{}", &tag[..name_end], &tag[name_end..])
}
