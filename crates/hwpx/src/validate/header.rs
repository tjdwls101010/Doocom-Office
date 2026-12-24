//! 머리 파트: 모양 표의 수와 차례와 번호, 표끼리 가리키는 번호

use super::Known;
use crate::xml::Element;
use doocom_model::validate::Findings;

const PART: &str = "Contents/header.xml";
/// 모양 표가 놓이는 차례와 항목의 이름, 첫 번호, 비어 있지 않은가. 번호는 빠짐없이 이어진다.
const TABLES: [(&str, &str, u32, bool); 11] = [
    ("fontfaces", "", 0, true),
    ("borderFills", "borderFill", 1, true),
    ("charProperties", "charPr", 0, true),
    ("tabProperties", "tabPr", 0, true),
    ("numberings", "numbering", 1, false),
    ("bullets", "bullet", 1, false),
    ("paraProperties", "paraPr", 0, true),
    ("styles", "style", 0, true),
    ("memoProperties", "memoPr", 1, false),
    ("trackChanges", "", 0, false),
    ("trackChangeAuthors", "", 0, false),
];
const LANGUAGES: [&str; 7] = ["HANGUL", "LATIN", "HANJA", "JAPANESE", "OTHER", "SYMBOL", "USER"];
/// 글자 모양을 정하지 않았다는 표시
const NO_SHAPE: u32 = u32::MAX;

pub fn number(element: &Element, name: &str) -> Option<u32> {
    element.attribute(name)?.parse().ok()
}

fn named<'a>(element: &'a Element, name: &'a str) -> impl Iterator<Item = &'a Element> {
    element.elements().filter(move |own| own.name == name)
}

/// 수를 적은 속성이 있고 자식의 수와 같은가
pub fn counts(place: &str, element: &Element, findings: &mut Findings) {
    let children = |name: &str| {
        element
            .elements()
            .filter(|own| name.is_empty() || own.name == name)
            .count()
    };
    let mut check = |attribute: &str, child: &str| {
        let written = element.attribute(attribute);
        let own = children(child);
        let ok = written.is_some_and(|written| written.parse() == Ok(own));
        findings.check(ok, "적힌 수와 자식의 수", place, || {
            format!("<{}>의 {attribute}가 {written:?}인데 자식은 {own}개다", element.name)
        });
    };
    match &element.name[..] {
        "secPr" => check("masterPageCnt", "masterPage"),
        "compose" => check("charPrCnt", "charPr"),
        "parameters" | "parameterset" | "listParam" => check("cnt", ""),
        "fontface" => check("fontCnt", ""),
        name if TABLES.iter().any(|(table, ..)| *table == name) || element.attribute("itemCnt").is_some() => {
            check("itemCnt", "");
        }
        _ => {}
    }
}

/// 테두리는 없을 때도 0번이 아니라 선이 없는 테두리를 가리킨다. 가리키는 속성이 빠져서도 안 된다.
pub fn border(place: &str, element: &Element, known: &Known, findings: &mut Findings) {
    let id = number(element, "borderFillIDRef");
    findings.check(known.has("borderFill", id), "가리키는 테두리", place, || {
        format!("<{}>이 {id:?}번을 가리킨다", element.name)
    });
}

pub fn check(root: &Element, sections: usize, known: &mut Known, findings: &mut Findings) {
    findings.check(
        number(root, "secCnt") == u32::try_from(sections).ok(),
        "구역의 수",
        PART,
        || format!("secCnt가 {:?}인데 구역 파트는 {sections}개다", root.attribute("secCnt")),
    );
    let Some(list) = root.child("refList") else {
        findings.check(false, "모양 표의 차례", PART, || "refList가 없다".into());
        return;
    };
    let names: Vec<&str> = list.elements().map(|own| own.name.as_str()).collect();
    let place = |name: &&str| TABLES.iter().position(|(own, ..)| own == name);
    let places: Option<Vec<usize>> = names.iter().map(place).collect();
    let ordered = places.is_some_and(|places| places.is_sorted_by(|a, b| a < b));
    findings.check(ordered, "모양 표의 차례", PART, || format!("{names:?}"));
    for (table, item, start, needed) in TABLES {
        let items = list.child(table).into_iter().flat_map(Element::elements);
        let ids: Vec<Option<u32>> = items.map(|own| number(own, "id")).collect();
        findings.check(
            !needed || !ids.is_empty(),
            "비어 있지 않은 모양 표",
            PART,
            || format!("{table}이 비었다"),
        );
        if item.is_empty() {
            continue;
        }
        let sequence = (start..).map(Some).take(ids.len());
        findings.check(ids.iter().copied().eq(sequence), "모양 표의 번호", PART, || {
            format!("{table}의 번호가 {start}부터 이어지지 않는다")
        });
        known.ids.insert(item, ids.into_iter().flatten().collect());
    }
    let fonts = fonts(list, findings);
    let known = &*known;
    for element in root.descendants() {
        let place = || {
            format!(
                "{PART}의 {} {}",
                element.name,
                element.attribute("id").unwrap_or_default()
            )
        };
        counts(PART, element, findings);
        match &element.name[..] {
            "charPr" => {
                border(&place(), element, known, findings);
                fonts_of(&place(), element, &fonts, findings);
            }
            "paraPr" => para_shape(&place(), element, known, findings),
            "style" => style(&place(), element, known, findings),
            "numbering" => {
                let levels: Vec<Option<u32>> = named(element, "paraHead").map(|own| number(own, "level")).collect();
                let ok = levels.len() >= 7 && levels.iter().copied().eq((1..).map(Some).take(levels.len()));
                findings.check(ok, "번호의 수준", &place(), || format!("{levels:?}"));
            }
            "paraHead" => {
                let shape = number(element, "charPrIDRef");
                let ok = shape == Some(NO_SHAPE) || known.has("charPr", shape);
                findings.check(ok, "문단 머리가 가리키는 글자 모양", PART, || {
                    format!("{shape:?}")
                });
            }
            "trackChange" => {
                let author = number(element, "authorID");
                let authors = list.child("trackChangeAuthors").into_iter().flat_map(Element::elements);
                let ok = author.is_some() && authors.map(|own| number(own, "id")).any(|id| id == author);
                findings.check(ok, "변경 추적의 사람", &place(), || format!("{author:?}"));
            }
            "img" => super::body::image(&place(), element, known, findings),
            _ => {}
        }
    }
}

/// 언어마다의 글꼴 수
fn fonts(list: &Element, findings: &mut Findings) -> Vec<u32> {
    let faces: Vec<&Element> = list
        .child("fontfaces")
        .into_iter()
        .flat_map(Element::elements)
        .collect();
    let languages: Vec<&str> = faces
        .iter()
        .map(|own| own.attribute("lang").unwrap_or_default())
        .collect();
    findings.check(languages == LANGUAGES, "글꼴의 언어", PART, || {
        format!("{languages:?}")
    });
    for face in &faces {
        let ids = named(face, "font").map(|own| number(own, "id"));
        findings.check(
            ids.eq((0..).map(Some).take(face.elements().count())),
            "모양 표의 번호",
            PART,
            || {
                format!(
                    "{} 글꼴의 번호가 0부터 이어지지 않는다",
                    face.attribute("lang").unwrap_or_default()
                )
            },
        );
    }
    let count = |language: &&str| {
        let own = faces.iter().find(|own| own.attribute("lang") == Some(language));
        own.map_or(0, |own| own.elements().count() as u32)
    };
    LANGUAGES.iter().map(count).collect()
}

fn fonts_of(place: &str, element: &Element, fonts: &[u32], findings: &mut Findings) {
    let own = element.child("fontRef");
    let missing = LANGUAGES.iter().zip(fonts).find(|(language, count)| {
        let id = own.and_then(|own| number(own, &language.to_lowercase()));
        id.is_none_or(|id| id >= **count)
    });
    findings.check(missing.is_none(), "글자 모양이 가리키는 글꼴", place, || {
        format!("{} 글꼴이 표에 없다", missing.map_or("", |(language, _)| language))
    });
}

fn para_shape(place: &str, element: &Element, known: &Known, findings: &mut Findings) {
    let tab = number(element, "tabPrIDRef");
    findings.check(
        known.has("tabPr", tab),
        "문단 모양이 가리키는 탭",
        place,
        || format!("{tab:?}"),
    );
    for (name, rule) in [
        ("heading", "문단 모양이 가리키는 문단 머리"),
        ("border", "가리키는 테두리"),
    ] {
        let found = element.descendants().any(|own| own.name == name);
        findings.check(found, rule, place, || format!("<{name}>이 없다"));
    }
    for own in element.descendants() {
        match &own.name[..] {
            "border" => border(place, own, known, findings),
            "heading" => {
                let (kind, id) = (own.attribute("type").unwrap_or_default(), number(own, "idRef"));
                let known_kind = matches!(kind, "NONE" | "OUTLINE" | "NUMBER" | "BULLET");
                findings.check(known_kind, "문단 머리의 갈래", place, || kind.into());
                // 번호와 글머리표도 정하지 않았으면 0이다. 개요의 번호는 구역이 정한다.
                let table = match kind {
                    "NUMBER" => "numbering",
                    "BULLET" => "bullet",
                    _ => "",
                };
                findings.check(
                    id == Some(0) || known.has(table, id),
                    "문단 모양이 가리키는 문단 머리",
                    place,
                    || format!("{kind} {id:?}"),
                );
            }
            _ => {}
        }
    }
}

/// 글자 스타일의 문단 모양과 다음 스타일은 한글이 저장한 문서에서도 표 밖을 가리켜 보지 않는다.
fn style(place: &str, element: &Element, known: &Known, findings: &mut Findings) {
    let kind = element.attribute("type").unwrap_or_default();
    findings.check(matches!(kind, "PARA" | "CHAR"), "스타일의 갈래", place, || {
        kind.into()
    });
    let [para, char, next] = ["paraPrIDRef", "charPrIDRef", "nextStyleIDRef"].map(|name| number(element, name));
    let para_known = known.has("paraPr", para) && known.has("style", next);
    let ok = known.has("charPr", char) && (kind != "PARA" || para_known);
    findings.check(ok, "스타일이 가리키는 모양", place, || {
        format!("문단 모양 {para:?}, 글자 모양 {char:?}, 다음 스타일 {next:?}")
    });
}
