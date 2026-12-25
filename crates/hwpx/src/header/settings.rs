//! 모양 표 밖에 있는 문서 전체의 설정: 시작 번호, 금칙 글자, 호환 문서

use super::{Names, name, value};
use crate::xml::{Attributes, Element, Writer};
use base64::{Engine, prelude::BASE64_STANDARD};
use doocom_model::document_setup::{Compatibility, DocumentSetup, FirstNumbers, ForbiddenCharacters};
use std::{fmt::Display, sync::Arc};

/// 한컴이 공개한 OWPML 모델(`enumdef.h`)의 이름과 차례다. HWP의 번호 0, 1, 2와 같다.
const PROGRAMS: &Names<Compatibility> = &[
    ("HWP201X", Compatibility::Current),
    ("HWP200X", Compatibility::Hangul2007),
    ("MS_WORD", Compatibility::Word),
];
/// 한글은 빈 금칙 목록을 빈칸 하나로 적는다.
const NO_CHARACTERS: &str = " ";

/// `head`에서 읽은 설정과, 모델에 옮기지 못하는 것들의 이름
pub fn read(head: &Element) -> (DocumentSetup, Vec<&'static str>) {
    let mut unmodeled = vec![];
    let numbers = head.child("beginNum");
    let first = |name: &str| numbers.map_or(1, |own| own.number::<u16>(name)).max(1);
    let program = head.child("compatibleDocument");
    let compatibility = program.map(|own| value(PROGRAMS, own, "targetProgram"));
    if compatibility == Some(None) {
        unmodeled.push("모르는 프로그램에 맞춘 호환 문서");
    }
    // 새 한글은 정한 것이 없어도 비어 있는 갈래 다섯을 적는다. 항목마다 HWP의 어느 비트인지는 짝이 없어 모른다.
    let is_empty = |own: &Element| {
        matches!(&own.name[..], "char" | "paragraph" | "section" | "object" | "field")
            && own.attributes.is_empty()
            && own.elements().next().is_none()
    };
    let layout = program.and_then(|own| own.child("layoutCompatibility"));
    if layout.is_some_and(|own| !own.elements().all(is_empty)) {
        unmodeled.push("레이아웃 호환성 설정");
    }
    let lists = head.child("forbiddenWordList").map(forbidden);
    if lists == Some(None) {
        unmodeled.push("금칙 글자");
    }
    let lists = lists.flatten().filter(|own| own.0.iter().any(|own| !own.is_empty()));
    let setup = DocumentSetup {
        first_numbers: FirstNumbers {
            page: first("page"),
            footnote: first("footnote"),
            endnote: first("endnote"),
            figure: first("pic"),
            table: first("tbl"),
            equation: first("equation"),
        },
        compatibility: compatibility.flatten().unwrap_or_default(),
        forbidden: lists.map(Arc::new),
    };
    (setup, unmodeled)
}

/// 목록마다 UTF-16으로 적은 글의 base64다.
fn forbidden(element: &Element) -> Option<ForbiddenCharacters> {
    let list = |own: &Element| {
        let text: String = own.own_text().split_whitespace().collect();
        let bytes = BASE64_STANDARD.decode(text).ok()?;
        let (units, rest) = bytes.as_chunks::<2>();
        let units: Vec<u16> = units.iter().map(|own| u16::from_le_bytes(*own)).collect();
        let text = String::from_utf16(&units).ok().filter(|_| rest.is_empty())?;
        Some(if text == NO_CHARACTERS { String::new() } else { text })
    };
    let lists: Option<Vec<String>> = element.elements().map(list).collect();
    lists?.try_into().ok().map(ForbiddenCharacters)
}

pub fn write_first_numbers(writer: &mut Writer, own: FirstNumbers) {
    let numbers: Attributes<'_> = &[
        ("page", &own.page),
        ("footnote", &own.footnote),
        ("endnote", &own.endnote),
        ("pic", &own.figure),
        ("tbl", &own.table),
        ("equation", &own.equation),
    ];
    writer.leaf("hh:beginNum", numbers);
}

/// 모양 표 뒤에 놓는 설정
pub fn write(writer: &mut Writer, setup: &DocumentSetup) {
    /// 한글이 base64의 줄을 바꾸는 길이
    const LINE: usize = 76;
    if let Some(ForbiddenCharacters(lists)) = setup.forbidden.as_deref() {
        writer.element("hh:forbiddenWordList", &[("itemCnt", &lists.len())], |writer| {
            for list in lists {
                let list = if list.is_empty() { NO_CHARACTERS } else { list };
                let bytes: Vec<u8> = list.encode_utf16().flat_map(u16::to_le_bytes).collect();
                let mut text = BASE64_STANDARD.encode(bytes);
                let breaks = (LINE..text.len()).step_by(LINE).collect::<Vec<_>>();
                breaks.into_iter().rev().for_each(|at| text.insert(at, '\n'));
                writer.element("hh:forbiddenWord", &[], |writer| writer.text(&text));
            }
        });
    }
    let program: &dyn Display = &name(PROGRAMS, &setup.compatibility).unwrap_or(PROGRAMS[0].0);
    writer.element("hh:compatibleDocument", &[("targetProgram", program)], |writer| {
        writer.leaf("hh:layoutCompatibility", &[]);
    });
}
