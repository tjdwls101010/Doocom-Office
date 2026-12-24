//! 차트 XML을 이름공간을 뗀 작은 나무로 읽는다. 차트 하나는 작으므로 통째로 올린다.

use crate::ChartError;
use quick_xml::events::{BytesStart, Event};

const MAX_BYTES: usize = 16 << 20;
const MAX_NODES: usize = 1_000_000;
const MAX_DEPTH: usize = 64;

#[derive(Debug, Default)]
pub struct Node {
    pub name: String,
    attributes: Vec<(String, String)>,
    pub children: Vec<Node>,
    pub text: String,
}

impl Node {
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |child| child.name == name)
    }

    pub fn path(&self, names: &[&str]) -> Option<&Node> {
        names.iter().try_fold(self, |node, name| node.child(name))
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// `<c:이름 val="…"/>`의 값
    pub fn value(&self, name: &str) -> Option<&str> {
        self.child(name)?.attribute("val")
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        self.value(name)?
            .trim()
            .trim_end_matches('%')
            .parse()
            .ok()
            .filter(|v: &f64| v.abs() <= crate::number::LARGEST)
    }

    /// 켜고 끄는 요소. `val`을 적지 않으면 켠 것이다(ECMA-376 21.2의 CT_Boolean).
    pub fn flag(&self, name: &str) -> Option<bool> {
        let node = self.child(name)?;
        Some(!matches!(node.attribute("val"), Some("0" | "false")))
    }
}

pub fn parse(bytes: &[u8]) -> Result<Node, ChartError> {
    if bytes.len() > MAX_BYTES {
        return Err(ChartError::TooLarge("XML의 크기"));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ChartError::Malformed("UTF-8이 아닌 XML".into()))?;
    let mut reader = quick_xml::Reader::from_str(text.trim_start_matches('\u{feff}'));
    let mut stack = vec![Node::default()];
    let mut count = 0usize;
    loop {
        let event = reader
            .read_event()
            .map_err(|error| ChartError::Malformed(error.to_string()))?;
        match event {
            Event::Start(start) => {
                count += 1;
                if stack.len() > MAX_DEPTH {
                    return Err(ChartError::TooLarge("XML의 깊이"));
                }
                stack.push(open(&start)?);
            }
            Event::Empty(start) => {
                count += 1;
                attach(&mut stack, open(&start)?);
            }
            Event::End(_) => {
                if let Some(node) = stack.pop() {
                    attach(&mut stack, node);
                }
            }
            Event::Text(part) => {
                if let Some(node) = stack.last_mut() {
                    node.text.push_str(&unescape(part.as_ref()));
                }
            }
            Event::CData(part) => {
                if let Some(node) = stack.last_mut() {
                    node.text.push_str(part.as_ref());
                }
            }
            Event::GeneralRef(name) => {
                if let Some(node) = stack.last_mut() {
                    node.text.push_str(&unescape(&format!("&{};", name.as_ref())));
                }
            }
            Event::Eof => break,
            _ => {}
        }
        if count > MAX_NODES {
            return Err(ChartError::TooLarge("XML 요소의 수"));
        }
    }
    if stack.len() != 1 {
        return Err(ChartError::Malformed("XML이 중간에서 끊겼다".into()));
    }
    stack
        .pop()
        .and_then(|mut root| root.children.pop())
        .ok_or_else(|| ChartError::Malformed("XML에 요소가 없다".into()))
}

fn attach(stack: &mut [Node], node: Node) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    }
}

fn open(start: &BytesStart) -> Result<Node, ChartError> {
    let mut attributes = Vec::new();
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|error| ChartError::Malformed(error.to_string()))?;
        let name = attribute.key.local_name().as_ref().to_owned();
        attributes.push((name, unescape(&attribute.value)));
    }
    Ok(Node {
        name: start.local_name().as_ref().to_owned(),
        attributes,
        ..Node::default()
    })
}

fn unescape(raw: &str) -> String {
    quick_xml::escape::unescape(raw).map_or_else(|_| raw.to_owned(), |text| text.into_owned())
}
