//! 파일 하나가 한글이 저장한 문서라면 늘 지키는 규칙을 지키는지 본다. 규칙마다의 근거와 확인한 수는 docs/validate.md에 있다.
//!
//! 읽기 코드가 형식을 잘못 알고 있으면 쓰기도 같이 틀리므로, 꾸러미와 암호를 풀고 XML 나무를 만드는 것만 함께 쓰고 요소의 뜻은 여기서 따로 읽는다.

mod body;
mod header;
mod parts;

use crate::{
    ReadError,
    package::{Package, TEXT_LIMIT},
    xml::{ELEMENT_LIMIT, Element, parse},
};
use doocom_model::{
    protection::Password,
    validate::{Finding, Findings},
};
use quick_xml::{NsReader, events::Event, name::ResolveResult};
use std::collections::{HashMap, HashSet};

/// 본문이 가리킬 수 있는 것
#[derive(Default)]
struct Known {
    /// 모양 표의 항목 이름마다 있는 번호
    ids: HashMap<&'static str, HashSet<u32>>,
    /// 목차의 id와 그 파트
    items: HashMap<String, String>,
    parts: HashSet<String>,
}

impl Known {
    fn has(&self, table: &str, id: Option<u32>) -> bool {
        id.is_some_and(|id| self.ids.get(table).is_some_and(|ids| ids.contains(&id)))
    }
}

/// 어긋난 곳이 없으면 빈 목록이다. 꾸러미나 암호를 풀 수 없거나 XML이 깨진 파일은 오류다.
pub fn validate(bytes: &[u8], password: Option<&Password>) -> Result<Vec<Finding>, ReadError> {
    let package = Package::open(bytes, password)?;
    let mut findings = Findings::default();
    let mut known = Known {
        parts: package.names.iter().cloned().collect(),
        ..Known::default()
    };
    parts::archive(bytes, &package, &mut findings)?;
    let mut texts = Texts {
        package: &package,
        size: TEXT_LIMIT,
        elements: ELEMENT_LIMIT,
    };
    parts::container(&mut texts, &mut findings)?;
    let sections = parts::contents(&mut texts, &mut known, &mut findings)?;
    parts::relations(&mut texts, &sections, &mut findings)?;

    let is_page = |name: &&String| name.starts_with("Contents/masterpage") && name.ends_with(".xml");
    let pages: Vec<&String> = package.names.iter().filter(is_page).collect();
    if let Some(root) = texts.read("Contents/header.xml", "head", &mut findings)? {
        header::check(&root, sections.len(), &mut known, &mut findings);
    }
    let is_other = |name: &&String| name.starts_with("Chart/") && name.ends_with(".xml");
    texts.read("version.xml", "HCFVersion", &mut findings)?;
    texts.read("settings.xml", "HWPApplicationSetting", &mut findings)?;
    for name in package.names.iter().filter(is_other) {
        texts.parse(name)?;
    }
    for name in sections.iter().chain(pages) {
        if let Some(root) = texts.read(name, if is_page(&name) { "masterPage" } else { "sec" }, &mut findings)? {
            body::check(name, &root, &known, &mut findings);
        }
    }
    Ok(findings.0)
}

/// 파트의 XML을 읽는다. 풀 수 있는 크기와 요소의 수는 문서 전체에 건다.
struct Texts<'a> {
    package: &'a Package,
    size: u64,
    elements: usize,
}

impl Texts<'_> {
    /// 파트가 없으면 `None`이다. 없는 것은 필수 파트의 규칙이 말한다.
    fn read(&mut self, name: &str, root: &str, findings: &mut Findings) -> Result<Option<Element>, ReadError> {
        if !self.package.has(name) {
            return Ok(None);
        }
        let (text, own) = self.parse(name)?;
        findings.check(text.starts_with("<?xml"), "XML 선언", name, || {
            format!("{:?}로 시작한다", text.chars().take(5).collect::<String>())
        });
        findings.check(own.name == root, "뿌리 요소", name, || format!("<{}>다", own.name));
        let problem = namespace_problem(&text, root);
        findings.check(problem.is_none(), "이름 공간", name, || problem.unwrap_or_default());
        Ok(Some(own))
    }

    /// 파트의 글과 나무. XML이 깨졌으면 오류다.
    fn parse(&mut self, name: &str) -> Result<(String, Element), ReadError> {
        let text = self.package.read_text(name, &mut self.size)?;
        let root = parse(name, &text, &mut self.elements)?;
        Ok((text, root))
    }
}

/// 선언하지 않은 접두사를 썼거나, 뿌리(`root`)와 문단과 모양 표의 요소가 제 이름 공간에 있지 않으면 그 까닭
fn namespace_problem(text: &str, root: &str) -> Option<String> {
    const PREFIX: &str = "http://www.hancom.co.kr/hwpml/2011/";
    // 다른 뿌리는 아래에서 이름으로 본다. 바탕쪽의 뿌리는 이름 공간에 들지 않는다.
    let mut root_space = match root {
        "masterPage" => Some(String::new()),
        "package" => Some("http://www.idpf.org/2007/opf/".into()),
        "container" => Some("urn:oasis:names:tc:opendocument:xmlns:container".into()),
        "HCFVersion" => Some(format!("{PREFIX}version")),
        "HWPApplicationSetting" => Some(format!("{PREFIX}app")),
        _ => None,
    };
    let mut reader = NsReader::from_str(text);
    let mut in_header = false;
    loop {
        let tag = match reader.read_event() {
            Ok(Event::Start(tag) | Event::Empty(tag)) => tag,
            // 깨진 XML은 `parse`가 이미 오류로 돌려줬다.
            Ok(Event::Eof) | Err(_) => return None,
            Ok(_) => continue,
        };
        let (space, name) = reader.resolver().resolve_element(tag.name());
        let name = name.as_ref();
        in_header |= name == "head";
        let expected = match name {
            "head" => "head",
            "sec" => "section",
            "p" | "run" | "t" | "ctrl" | "secPr" | "tbl" | "tr" | "tc" | "subList" | "linesegarray" | "lineseg" => {
                "paragraph"
            }
            "refList" | "borderFill" | "charPr" | "paraPr" | "tabPr" | "numbering" | "style" if in_header => "head",
            _ => "",
        };
        let own = match space {
            ResolveResult::Unknown(_) => return Some(format!("<{name}>의 접두사를 선언하지 않았다")),
            ResolveResult::Bound(space) => space.0,
            ResolveResult::Unbound => "",
        };
        if root_space.take().is_some_and(|expected| own != expected) {
            return Some(format!("<{name}>의 이름 공간이 {own:?}다"));
        }
        if !expected.is_empty() && own.strip_prefix(PREFIX) != Some(expected) {
            return Some(format!("<{name}>의 이름 공간이 {own:?}다"));
        }
        for attribute in tag.attributes().flatten() {
            if let ResolveResult::Unknown(_) = reader.resolver().resolve_attribute(attribute.key).0 {
                return Some(format!("<{name}>에 접두사를 선언하지 않은 속성이 있다"));
            }
        }
    }
}
