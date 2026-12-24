//! 꾸러미: 파트의 이름과 자리, 뿌리 파일, 목차

use super::{Known, Texts};
use crate::{ReadError, package::Package};
use doocom_model::validate::Findings;
use std::{collections::HashSet, io::Cursor};
use zip::{CompressionMethod, ZipArchive};

const MIMETYPE: &str = "mimetype";
const CONTENT: &str = "Contents/content.hpf";
const CONTAINER: &str = "META-INF/container.xml";
const RELATIONS: &str = "META-INF/container.rdf";
const REQUIRED: [&str; 7] = [
    MIMETYPE,
    "version.xml",
    "settings.xml",
    CONTAINER,
    CONTENT,
    "Contents/header.xml",
    "Contents/section0.xml",
];

pub fn archive(bytes: &[u8], package: &Package, findings: &mut Findings) -> Result<(), ReadError> {
    for name in REQUIRED {
        findings.check(package.has(name), "필수 파트", name, || "없다".into());
    }
    let mut known = HashSet::new();
    for name in &package.names {
        let ok = known.insert(name) && !name.ends_with('/');
        findings.check(ok, "파트의 이름", name, || "되풀이되거나 폴더다".into());
    }
    let first = package.names.first().map_or("", String::as_str);
    findings.check(first == MIMETYPE, "mimetype의 자리", first, || {
        "첫 파트가 mimetype이 아니다".into()
    });
    if !package.has(MIMETYPE) {
        return Ok(());
    }
    let damaged = |error: zip::result::ZipError| ReadError::Damaged(error.to_string());
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(damaged)?;
    let file = archive.by_name(MIMETYPE).map_err(damaged)?;
    let (method, extra) = (file.compression(), file.extra_data().map_or(0, |extra| extra.len()));
    findings.check(
        method == CompressionMethod::Stored && extra == 0,
        "mimetype의 압축",
        MIMETYPE,
        || format!("{method:?}이고 덧붙인 값이 {extra}바이트다"),
    );
    drop(file);
    let content = package.read_bytes(MIMETYPE)?;
    findings.check(
        content == b"application/hwp+zip",
        "mimetype의 내용",
        MIMETYPE,
        || String::from_utf8_lossy(&content).into_owned(),
    );
    Ok(())
}

/// 파트 목록은 없기도 하다. 있으면 구역이 모두 적혀 있다.
pub fn relations(texts: &mut Texts, sections: &[String], findings: &mut Findings) -> Result<(), ReadError> {
    if !texts.package.has(RELATIONS) {
        return Ok(());
    }
    let (_, root) = texts.parse(RELATIONS)?;
    let named = root.descendants().filter(|own| own.name == "hasPart");
    let named = named.filter_map(|own| own.attribute("resource"));
    let named: Vec<&str> = named.filter(|part| part.starts_with("Contents/section")).collect();
    findings.check(named == sections, "파트 목록", RELATIONS, || format!("{named:?}"));
    Ok(())
}

pub fn container(texts: &mut Texts, findings: &mut Findings) -> Result<(), ReadError> {
    let Some(root) = texts.read(CONTAINER, "container", findings)? else {
        return Ok(());
    };
    // 미리보기 글을 뿌리 파일로 적고 파트는 두지 않은 문서가 있어, 나머지 뿌리 파일은 보지 않는다.
    let mut files = root.descendants().filter(|element| element.name == "rootfile");
    let ok = files.any(|file| file.attribute("full-path") == Some(CONTENT));
    findings.check(ok, "뿌리 파일", CONTAINER, || {
        format!("{CONTENT}를 가리키지 않는다")
    });
    Ok(())
}

/// 목차에서 읽는 차례대로의 구역 파트
pub fn contents(texts: &mut Texts, known: &mut Known, findings: &mut Findings) -> Result<Vec<String>, ReadError> {
    let count = (0..).take_while(|index| known.parts.contains(&section(*index))).count();
    let sections: Vec<String> = (0..count).map(section).collect();
    let is_section = |name: &&String| name.starts_with("Contents/section") && name.ends_with(".xml");
    let all = known.parts.iter().filter(is_section).count();
    findings.check(all == count, "구역 파트의 이름", "Contents/", || {
        format!("구역 {all}개 가운데 {count}개만 번호가 이어진다")
    });
    let Some(root) = texts.read(CONTENT, "package", findings)? else {
        return Ok(sections);
    };
    let mut listed = HashSet::new();
    for item in root.descendants().filter(|element| element.name == "item") {
        let [id, path, kind] = ["id", "href", "media-type"].map(|name| item.attribute(name).unwrap_or_default());
        let place = format!("목차의 {id}");
        let new = !known.items.contains_key(id) && listed.insert(path.to_owned());
        let ok = new && [id, path, kind].iter().all(|value| !value.is_empty());
        findings.check(ok, "목차의 항목", &place, || {
            format!("이름이 되풀이되거나 비었다: {path:?} {kind:?}")
        });
        // 문서 밖의 파일을 가리키는 그림에는 파트가 없다. 속성의 철자는 한글이 적는 그대로다.
        let outside = item.attribute("isEmbeded") == Some("0");
        findings.check(
            outside || known.parts.contains(path),
            "목차의 파트",
            &place,
            || format!("{path}가 없다"),
        );
        known.items.insert(id.to_owned(), path.to_owned());
    }
    for name in &texts.package.names {
        let own = ["Contents/", "BinData/", "Scripts/"]
            .iter()
            .any(|folder| name.starts_with(folder));
        if (own || name == "settings.xml") && name != CONTENT && !name.ends_with('/') {
            findings.check(listed.contains(name), "목차에 있는 파트", name, || {
                "목차에 없다".into()
            });
        }
    }
    let order = root.descendants().filter(|element| element.name == "itemref");
    let order: Vec<&str> = order.map(|own| own.attribute("idref").unwrap_or_default()).collect();
    let paths: Vec<Option<&str>> = order
        .iter()
        .map(|id| known.items.get(*id).map(String::as_str))
        .collect();
    let unique = order.iter().collect::<HashSet<_>>().len() == order.len();
    let expected = std::iter::once("Contents/header.xml").chain(sections.iter().map(String::as_str));
    let bodies = paths.iter().flatten().copied();
    let bodies = bodies.filter(|path| path.starts_with("Contents/section") || *path == "Contents/header.xml");
    let ok = unique && paths.iter().all(Option::is_some) && bodies.eq(expected);
    findings.check(ok, "읽는 차례", CONTENT, || format!("{order:?}"));
    Ok(sections)
}

fn section(index: usize) -> String {
    format!("Contents/section{index}.xml")
}
