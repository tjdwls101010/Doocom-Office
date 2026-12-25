//! 목차(`content.hpf`): 꾸러미에 든 파트들과 읽는 차례. 그림과 바탕쪽은 여기 적힌 이름으로 가리킨다.

use crate::{
    ReadError, WriteError,
    header::ResourceNames,
    information,
    package::Package,
    write::splice,
    xml::{Element, Writer},
};
use doocom_model::{
    information::Information,
    resource::{Resource, ResourceData},
    save::{self, SaveReport},
    source_token::{SourceToken, SourceTokens},
    style::FromOne,
};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

pub const CONTENT: &str = "Contents/content.hpf";
/// 꾸러미의 파트를 한 번 더 적어 두는 목록. 구역이 늘거나 줄 때만 고친다.
pub const RELATIONS: &str = "META-INF/container.rdf";

/// 목차에 적힌 그림과 OLE 개체, 그 뒤에 차트. 본문과 모양 표는 목차의 이름으로 이것들을 가리킨다.
pub fn resources(
    package: &Package,
    content: &Element,
    tokens: &mut SourceTokens,
) -> (ResourceNames, FromOne<Resource>, HashMap<SourceToken, String>) {
    let (mut names, mut files, mut resources) = (vec![], HashMap::new(), vec![]);
    for item in content.descendants().filter(|e| e.name == "item") {
        let (Some(id), Some(href)) = (item.attribute("id"), item.attribute("href")) else {
            continue;
        };
        if item.attribute("isEmbeded").is_none() && !href.starts_with("BinData/") {
            continue;
        }
        let embedded = item.attribute("isEmbeded") != Some("0");
        // 밖에 있다고 적고 안에 넣어 둔 것도 있다.
        let data = if package.has(href) {
            let token = tokens.issue();
            files.insert(token, href.to_owned());
            ResourceData::Stored(token)
        } else if embedded {
            ResourceData::Missing
        } else {
            ResourceData::Linked(href.to_owned())
        };
        let extension = href.rsplit_once('.').map_or("", |(_, extension)| extension);
        names.push(id.to_owned());
        resources.push(Resource {
            extension: extension.to_lowercase(),
            data,
        });
    }
    // 차트의 자료는 목차에 없고, 본문이 파트의 이름으로 가리킨다. 모양 표가 쓰는 번호가 밀리지 않게 맨 뒤에 둔다.
    let listed: HashSet<String> = files.values().cloned().collect();
    let charts = package.names.iter().filter(|name| name.starts_with("Chart/"));
    for name in charts
        .filter(|name| !listed.contains(*name))
        .cloned()
        .collect::<Vec<_>>()
    {
        let token = tokens.issue();
        resources.push(Resource {
            extension: "xml".into(),
            data: ResourceData::Stored(token),
        });
        names.push(name.clone());
        files.insert(token, name);
    }
    (ResourceNames::Listed(names), resources.into(), files)
}

/// 목차의 이름마다 가리키는 곳. 읽는 차례의 항목마다 목차를 처음부터 훑으면 둘의 곱만큼 걸려서, 작은 파일 하나가 여는 일을 끝나지 않게 만든다.
pub struct Items<'a>(HashMap<&'a str, Option<&'a str>>);

impl<'a> Items<'a> {
    pub fn of(content: &'a Element) -> Self {
        let mut own = HashMap::new();
        for item in content.descendants().filter(|e| e.name == "item") {
            if let Some(id) = item.attribute("id") {
                own.entry(id).or_insert(item.attribute("href"));
            }
        }
        Items(own)
    }

    /// 이 이름으로 적힌 파트
    pub fn part(&self, package: &Package, id: &str) -> Option<String> {
        let href = (*self.0.get(id)?)?;
        let known = [href.to_owned(), format!("Contents/{href}")];
        known.into_iter().find(|name| package.has(name))
    }
}

/// 구역 파트의 이름을 문서 순서대로
pub fn section_parts(package: &Package, content: &Element, items: &Items) -> Result<Vec<String>, ReadError> {
    let order = content
        .descendants()
        .filter(|e| e.name == "itemref")
        .filter_map(|e| e.attribute("idref"));
    let (mut parts, mut seen) = (vec![], HashSet::new());
    for name in order
        .filter_map(|id| items.part(package, id))
        .filter(|name| is_section(name))
    {
        // 같은 구역을 거듭 가리키면 작은 파일이 끝없이 불어나고, 저장할 때 무엇을 적어야 할지도 알 수 없다.
        if !seen.insert(name.clone()) {
            return Err(ReadError::Damaged(format!("{name}을 두 번 가리킨다")));
        }
        parts.push(name);
    }
    if parts.is_empty() {
        return Err(ReadError::Damaged("구역이 없다".into()));
    }
    Ok(parts)
}

pub fn is_section(name: &str) -> bool {
    let file = name.rsplit('/').next().unwrap_or(name);
    let digits = file.strip_prefix("section").and_then(|rest| rest.strip_suffix(".xml"));
    digits.is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// 목차에 더할 항목 하나
pub struct Item {
    pub id: String,
    pub path: String,
    pub media: String,
    /// 그림이면 문서에 넣었는지(1), 가리키기만 하는지(0)
    pub embedded: Option<u8>,
}

impl Item {
    /// 구역이나 바탕쪽
    pub fn part(id: String, path: String) -> Item {
        Item {
            id,
            path,
            media: "application/xml".into(),
            embedded: None,
        }
    }
}

/// 목차에서 바뀔 것
#[derive(Default)]
pub struct Changes {
    pub added: Vec<Item>,
    /// 그 가운데 읽는 차례의 끝에 이을 구역들의 id
    pub sections: Vec<String>,
    /// 뺄 파트의 이름
    pub removed: Vec<String>,
}

/// `parts`가 그림을 가리키는 이름들. 목차에 없는 것을 가리키기도 한다.
pub fn referenced<'a>(parts: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
    let after = parts
        .into_iter()
        .flat_map(|text| text.split("binaryItemIDRef=\"").skip(1));
    after
        .filter_map(|rest| Some(rest.split('"').next()?.to_owned()))
        .collect()
}

/// 더한 그림들의 파트. 새 이름을 `names`에 잇고, 목차에 적을 것을 `changes`에 더한다. `referenced`는 문서가 이미 가리키는 이름들이다. 목차에 없던 이름을 새 그림에 주면 없던 자리에 새 그림이 나타난다. `is_chart`는 목록의 몇 번째 것이 차트의 자료인가다. 한글은 차트를 목차에 적지 않는다.
#[allow(clippy::too_many_arguments)]
pub fn add_resources(
    package: &Package,
    content: &Element,
    referenced: &HashSet<String>,
    added: &[Resource],
    is_chart: impl Fn(usize) -> bool,
    names: &mut ResourceNames,
    changes: &mut Changes,
    report: &mut SaveReport,
) -> Vec<(String, Vec<u8>)> {
    let mut parts = vec![];
    for (at, own) in added.iter().enumerate() {
        report.rewritten.push(save::RESOURCE.into());
        if let (ResourceData::New(bytes), true) = (&own.data, is_chart(at)) {
            let taken = |name: &String| package.has(name);
            parts.push((names.add("Chart/chart", ".xml", taken), bytes.to_vec()));
            continue;
        }
        let (name, media) = match &own.extension[..] {
            "ole" => ("ole", "application/ole".to_owned()),
            extension => ("image", format!("image/{extension}")),
        };
        let path = |id: &str| format!("BinData/{id}.{}", own.extension);
        // 다른 프로그램은 목차의 이름과 다른 파일 이름을 쓰기도 해서, 이름이 비어 있어도 파일은 있을 수 있다.
        let taken = |id: &String| {
            referenced.contains(id)
                || package.has(&path(id))
                || content.descendants().any(|e| e.attribute("id") == Some(id))
        };
        let id = names.add(name, "", taken);
        let path = path(&id);
        let (path, embedded) = match &own.data {
            ResourceData::New(bytes) => {
                parts.push((path.clone(), bytes.to_vec()));
                (path, 1)
            }
            ResourceData::Linked(path) => (path.clone(), 0),
            ResourceData::Stored(_) | ResourceData::Missing => {
                report.lost.push(format!("내용을 모르는 {}", save::RESOURCE));
                (String::new(), 0)
            }
        };
        changes.added.push(Item {
            id,
            path,
            media,
            embedded: Some(embedded),
        });
    }
    parts
}

/// 고친 목차의 글
pub fn rewrite(
    text: &str,
    content: &Element,
    changes: &Changes,
    old: &Information,
    new: &Information,
    report: &mut SaveReport,
) -> Result<String, WriteError> {
    let missing = |what: &str| WriteError::Package(format!("{CONTENT}에 {what}이 없다"));
    let last = |name: &str| content.child(name).and_then(|own| own.elements().last());
    let item = last("manifest").ok_or_else(|| missing("목록"))?;
    let tag = &text[item.open.clone()];
    let prefix = tag
        .trim_start_matches('<')
        .split(':')
        .next()
        .filter(|_| tag.contains(':'));
    let prefix = prefix.map_or(String::new(), |prefix| format!("{prefix}:"));
    let mut items = Writer { out: String::new() };
    for own in &changes.added {
        let mut attributes: Vec<(&str, &dyn std::fmt::Display)> =
            vec![("id", &own.id), ("href", &own.path), ("media-type", &own.media)];
        // 한글이 적는 이름 그대로다.
        attributes.extend(
            own.embedded
                .as_ref()
                .map(|own| ("isEmbeded", own as &dyn std::fmt::Display)),
        );
        items.leaf(&format!("{prefix}item"), &attributes);
    }
    let mut edits: Vec<(Range<usize>, String)> = vec![(item.range.end..item.range.end, items.out)];
    let mut gone = vec![];
    for own in content.child("manifest").into_iter().flat_map(Element::elements) {
        let path = own.attribute("href").unwrap_or_default();
        let removed = |name: &String| name == path || *name == format!("Contents/{path}");
        if changes.removed.iter().any(removed) {
            gone.extend(own.attribute("id"));
            edits.push((own.range.clone(), String::new()));
        }
    }
    let order = content.child("spine").into_iter().flat_map(Element::elements);
    for own in order.filter(|own| own.attribute("idref").is_some_and(|id| gone.contains(&id))) {
        edits.push((own.range.clone(), String::new()));
    }
    if !changes.sections.is_empty() {
        // 스크립트가 뒤에 있으므로 끝이 아니라 마지막 구역의 뒤에 잇는다.
        let parts = content.child("manifest").into_iter().flat_map(Element::elements);
        let sections = parts.filter(|own| own.attribute("href").is_some_and(is_section));
        let sections: Vec<&str> = sections.filter_map(|own| own.attribute("id")).collect();
        let order = content.child("spine").into_iter().flat_map(Element::elements);
        let place = order.filter(|own| own.attribute("idref").is_some_and(|id| sections.contains(&id)));
        let place = place.last().ok_or_else(|| missing("읽는 차례"))?.range.end;
        let mut writer = Writer { out: String::new() };
        for id in &changes.sections {
            writer.leaf(&format!("{prefix}itemref"), &[("idref", id), ("linear", &"yes")]);
        }
        edits.push((place..place, writer.out));
    }
    match information::edits(content, old, new, &prefix) {
        Some(own) => {
            report
                .rewritten
                .extend((!own.is_empty()).then(|| "문서 정보".to_owned()));
            edits.extend(own);
        }
        None => report.lost.push("바뀐 문서 정보".into()),
    }
    Ok(splice(text, 0..text.len(), edits))
}

/// 한글이 적는 꼴의 파트 목록
pub fn relations(parts: &[String]) -> String {
    const PACKAGE: &str = "http://www.hancom.co.kr/hwpml/2016/meta/pkg#";
    let mut out = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">"#.to_owned();
    for part in parts {
        let kind = if is_section(part) { "SectionFile" } else { "HeaderFile" };
        out.push_str(&format!(r#"<rdf:Description rdf:about=""><ns0:hasPart xmlns:ns0="{PACKAGE}" rdf:resource="{part}"/></rdf:Description><rdf:Description rdf:about="{part}"><rdf:type rdf:resource="{PACKAGE}{kind}"/></rdf:Description>"#));
    }
    out + &format!(
        r#"<rdf:Description rdf:about=""><rdf:type rdf:resource="{PACKAGE}Document"/></rdf:Description></rdf:RDF>"#
    )
}
