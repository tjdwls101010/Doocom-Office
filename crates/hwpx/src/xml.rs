//! 원본에서의 자리를 아는 XML 나무. 고친 문단에도 모르는 요소를 원본 글자 그대로 옮기려면 자리가 필요하다.

use crate::ReadError;
use doocom_geom::unit::HwpUnit;
use quick_xml::{
    NsReader, Reader,
    escape::unescape,
    events::{BytesStart, Event},
    name::ResolveResult,
};
use std::{fmt::Display, ops::Range};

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

    /// 부호 있는 길이. 한글은 음수를 부호 없는 32비트 수로 적기도 한다.
    pub fn length(&self, name: &str) -> HwpUnit {
        let value: i64 = self.number(name);
        let wrapped = u32::try_from(value).map(u32::cast_signed);
        HwpUnit(wrapped.or_else(|_| i32::try_from(value)).unwrap_or(0))
    }

    pub fn flag(&self, name: &str) -> bool {
        matches!(self.attribute(name), Some("1" | "true"))
    }

    /// 자식 요소의 글을 뺀, 이 요소에 바로 적힌 글
    pub fn own_text(&self) -> String {
        let texts = self.children.iter().filter_map(|child| match child {
            Node::Text(text) => Some(text.as_str()),
            Node::Element(_) => None,
        });
        texts.collect()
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

/// 속성 값으로 쓸 수 있게 바꾼다. 그냥 적은 줄바꿈과 탭은 읽는 쪽이 빈칸으로 바꾸므로 번호로 적고, XML이 담을 수 없는 제어 글자는 뺀다. 요소의 글로도 쓸 수 있다.
pub fn escape_attribute(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            c => out.push(c),
        }
    }
}

/// 한글이 음수를 부호 없는 32비트 수로 적는 자리에 적는 값. `Element::length`가 거꾸로 읽는다.
pub fn wrapped(length: HwpUnit) -> u32 {
    length.0.cast_unsigned()
}

/// 요소를 차례로 적어 새 XML을 만든다.
pub struct Writer {
    pub out: String,
}

pub type Attributes<'a> = &'a [(&'a str, &'a dyn Display)];

impl Writer {
    /// 자식이 없는 요소
    pub fn leaf(&mut self, name: &str, attributes: Attributes<'_>) {
        self.tag(name, attributes, "/>");
    }

    /// `content`가 적는 것을 자식으로 갖는 요소
    pub fn element(&mut self, name: &str, attributes: Attributes<'_>, content: impl FnOnce(&mut Writer)) {
        self.open(name, attributes);
        content(self);
        self.close(name);
    }

    /// 여는 태그. 자식을 적은 뒤 같은 이름으로 `close`를 부른다.
    pub fn open(&mut self, name: &str, attributes: Attributes<'_>) {
        self.tag(name, attributes, ">");
    }

    pub fn close(&mut self, name: &str) {
        self.out.push_str("</");
        self.out.push_str(name);
        self.out.push('>');
    }

    pub fn text(&mut self, text: &str) {
        escape_attribute(text, &mut self.out);
    }

    fn tag(&mut self, name: &str, attributes: Attributes<'_>, end: &str) {
        self.out.push('<');
        self.out.push_str(name);
        for (key, value) in attributes {
            self.out.push(' ');
            self.out.push_str(key);
            self.out.push_str("=\"");
            escape_attribute(&value.to_string(), &mut self.out);
            self.out.push('"');
        }
        self.out.push_str(end);
    }
}

/// 여는 태그에 적힌 속성 하나
struct RawAttribute<'a> {
    name: &'a str,
    /// 앞의 빈칸까지, 적힌 그대로
    whole: &'a str,
    value: Range<usize>,
}

fn raw_attributes(tag: &str) -> impl Iterator<Item = RawAttribute<'_>> {
    let mut at = name_end(tag);
    std::iter::from_fn(move || {
        let equals = at + tag[at..].find('=')?;
        let quote_at = equals + tag[equals..].find(['"', '\''])?;
        let start = quote_at + 1;
        let end = start + tag[start..].find(&tag[quote_at..start])?;
        let whole = &tag[at..=end];
        at = end + 1;
        Some(RawAttribute {
            name: whole[..equals - (end + 1 - whole.len())].trim(),
            whole,
            value: start..end,
        })
    })
}

fn name_end(tag: &str) -> usize {
    let ends = |c: char| c.is_whitespace() || c == '>' || c == '/';
    tag.find(ends).unwrap_or(tag.len())
}

/// 여는 태그의 이름. 접두사까지다.
pub fn name_of(tag: &str) -> &str {
    let name = tag.trim_start_matches('<');
    let end = name.find(|c: char| c.is_whitespace() || c == '/' || c == '>');
    &name[..end.unwrap_or(name.len())]
}

/// 여는 태그에서 `known`이 아닌 속성들의 이름과, 적힌 그대로의 글
pub fn other_attributes(tag: &str, known: &str) -> (Vec<String>, String) {
    let others = raw_attributes(tag).filter(|attribute| attribute.name != known);
    others
        .map(|attribute| (attribute.name.to_owned(), attribute.whole))
        .unzip()
}

/// 여는 태그의 글에서 속성 값 하나만 바꾼다. 나머지 글자는 빈칸과 따옴표까지 그대로다. 그 속성이 없으면 태그 이름 바로 뒤에 넣는다.
pub fn with_attribute(tag: &str, name: &str, value: &str) -> String {
    if let Some(old) = raw_attributes(tag).find(|attribute| attribute.name == name) {
        return format!("{}{value}{}", &tag[..old.value.start], &tag[old.value.end..]);
    }
    let (before, after) = tag.split_at(name_end(tag));
    format!("{before} {name}=\"{value}\"{after}")
}

/// 여는 태그의 글에서 속성 하나를 뺀다. 없으면 그대로다.
pub fn without_attribute(tag: &str, name: &str) -> String {
    match raw_attributes(tag).find(|attribute| attribute.name == name) {
        Some(old) => tag.replacen(old.whole, "", 1),
        None => tag.to_owned(),
    }
}

/// 여는 태그에 적힌 이름 공간의 선언들. 앞의 빈칸까지, 적힌 그대로다.
pub fn declarations(tag: &str) -> String {
    let own = raw_attributes(tag).filter(|own| own.name.starts_with("xmlns"));
    own.map(|own| own.whole).collect()
}

/// 여는 태그에서 이 이름 공간을 부르는 접두사. `hp:`처럼 쌍점까지이고, 접두사 없이 쓰는 이름 공간이면 빈 글이다. 선언이 없으면 `None`이다.
pub fn prefix_of(tag: &str, namespace: &str) -> Option<String> {
    let declared = raw_attributes(tag).filter(|own| &tag[own.value.clone()] == namespace);
    declared
        .into_iter()
        .find_map(|own| match own.name.strip_prefix("xmlns")? {
            "" => Some(String::new()),
            prefix => Some(format!("{}:", prefix.strip_prefix(':')?)),
        })
}

/// 선언하지 않은 이름 공간 접두사를 쓴 요소나 속성이 있는가. 그런 XML은 한글이 열지 못한다.
pub fn has_undeclared_prefix(text: &str) -> bool {
    let mut reader = NsReader::from_str(text);
    let unknown = |result: &ResolveResult| matches!(result, ResolveResult::Unknown(_));
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag) | Event::Empty(tag)) => {
                let mut names = tag.attributes().flatten().map(|attribute| attribute.key);
                if unknown(&reader.resolver().resolve_element(tag.name()).0)
                    || names.any(|name| unknown(&reader.resolver().resolve_attribute(name).0))
                {
                    return true;
                }
            }
            Ok(Event::Eof) | Err(_) => return false,
            Ok(_) => {}
        }
    }
}
