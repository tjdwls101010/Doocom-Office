//! 목차(`content.hpf`)의 문서 정보

use crate::xml::{Element, escape_text};
use doocom_model::information::Information;
use std::ops::Range;

/// `meta` 요소의 이름과 그 값. 제목만 따로 `title` 요소에 있다.
fn texts(own: &Information) -> [(&'static str, String); 8] {
    let time = |time: Option<_>| {
        time.map_or(String::new(), |time: doocom_model::information::Timestamp| {
            time.to_string()
        })
    };
    [
        ("creator", own.author.clone()),
        ("subject", own.subject.clone()),
        ("description", own.comments.clone()),
        ("lastsaveby", own.last_saved_by.clone()),
        ("CreatedDate", time(own.created)),
        ("ModifiedDate", time(own.modified)),
        ("date", own.date.clone()),
        ("keyword", own.keywords.clone()),
    ]
}

fn meta<'a>(metadata: &'a Element, name: &str) -> Option<&'a Element> {
    let mut own = metadata.elements().filter(|e| e.name == "meta");
    own.find(|e| e.attribute("name") == Some(name))
}

pub fn read(content: &Element) -> Information {
    let Some(metadata) = content.child("metadata") else {
        return Information::default();
    };
    let text = |name: &str| meta(metadata, name).map_or(String::new(), |e| e.own_text().replace("\r\n", "\n"));
    Information {
        title: metadata.child("title").map_or(String::new(), Element::own_text),
        subject: text("subject"),
        author: text("creator"),
        date: text("date"),
        keywords: text("keyword"),
        comments: text("description"),
        last_saved_by: text("lastsaveby"),
        created: text("CreatedDate").parse().ok(),
        modified: text("ModifiedDate").parse().ok(),
    }
}

/// 우리가 모르는 `meta`의 이름. 다른 형식으로 옮기지 못한다.
pub fn unknown(content: &Element) -> Vec<String> {
    let known = texts(&Information::default()).map(|(name, _)| name);
    let metas = content.child("metadata").into_iter().flat_map(Element::elements);
    let metas = metas.filter(|e| e.name == "meta" && !e.own_text().trim().is_empty());
    let names = metas.filter_map(|e| e.attribute("name"));
    names.filter(|name| !known.contains(name)).map(str::to_owned).collect()
}

/// 바뀐 것만 새로 적는 자리들. `prefix`는 목차의 이름 공간 접두사다. 정보를 적을 요소가 없으면 `None`이다.
pub fn edits(
    content: &Element,
    old: &Information,
    new: &Information,
    prefix: &str,
) -> Option<Vec<(Range<usize>, String)>> {
    if old == new {
        return Some(vec![]);
    }
    let mut edits = vec![];
    let mut added = String::new();
    let metadata = content.child("metadata");
    let element = |name: &str, attributes: &str, text: &str| {
        let mut own = format!("<{prefix}{name}{attributes}>");
        escape_text(text, &mut own);
        own + &format!("</{prefix}{name}>")
    };
    let mut set = |known: Option<&Element>, own: String| match known {
        Some(known) => edits.push((known.range.clone(), own)),
        None => added.push_str(&own),
    };
    if old.title != new.title {
        set(
            metadata.and_then(|own| own.child("title")),
            element("title", "", &new.title),
        );
    }
    for ((name, old), (_, new)) in texts(old).into_iter().zip(texts(new)) {
        if old != new {
            let attributes = format!(r#" name="{name}" content="text" xml:space="preserve""#);
            set(
                metadata.and_then(|own| meta(own, name)),
                element("meta", &attributes, &new),
            );
        }
    }
    if !added.is_empty() {
        match metadata {
            Some(metadata) => {
                let end = metadata.elements().last()?.range.end;
                edits.push((end..end, added));
            }
            // 다른 프로그램이 만든 목차에는 정보의 자리가 없기도 하다. 파트의 목록 앞에 새로 둔다.
            None => {
                let start = content.child("manifest")?.range.start;
                let own = format!("<{prefix}metadata>{added}</{prefix}metadata>");
                edits.push((start..start, own));
            }
        }
    }
    Some(edits)
}
