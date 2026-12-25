//! 칸·글상자·각주·머리말의 글을 담는 `subList`의 속성

use crate::{
    header::{Names, value},
    shell::{Pairs, named},
    xml::Element,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    style::Wrap,
    table::{CellAlignment, TextDirection},
};

const ALIGNMENTS: &Names<CellAlignment> = &[
    ("TOP", CellAlignment::Top),
    ("CENTER", CellAlignment::Center),
    ("BOTTOM", CellAlignment::Bottom),
];

const WRAPS: &Names<Wrap> = &[
    ("BREAK", Wrap::Break),
    ("SQUEEZE", Wrap::Squeeze),
    ("KEEP", Wrap::Overflow),
];

/// 구역의 글자 방향도 같은 이름이다.
pub const DIRECTIONS: &Names<TextDirection> = &[
    ("HORIZONTAL", TextDirection::Horizontal),
    ("VERTICAL", TextDirection::Vertical),
    ("VERTICALALL", TextDirection::VerticalUpright),
];

#[derive(Clone, Copy, Debug, Default)]
pub struct TextFrame {
    pub alignment: CellAlignment,
    pub wrap: Wrap,
    pub direction: TextDirection,
    /// 한글은 머리말과 바탕쪽에만 크기를 적고 다른 곳에는 0을 적는다.
    pub width: HwpUnit,
    pub height: HwpUnit,
}

/// `holder` 바로 아래의 글 목록에 적혔지만 모델에 담지 않는, 글이 놓이는 방식. 세로 정렬은 머리말과 꼬리말과 캡션의 것만 모델에 있고, 칸과 글상자는 모두 모델에 있어 여기서 보지 않는다.
pub fn unmodeled(holder: &Element) -> Option<&'static str> {
    let own = read(holder.child("subList"));
    let known = matches!(&holder.name[..], "header" | "footer" | "caption") || own.alignment == Default::default();
    let plain = known && own.wrap == Default::default() && own.direction == Default::default();
    (!plain).then_some("글의 방향과 줄바꿈과 세로 정렬")
}

/// `list`는 `subList`다. 없는 속성은 기본값이다.
pub fn read(list: Option<&Element>) -> TextFrame {
    let Some(list) = list else { return TextFrame::default() };
    TextFrame {
        alignment: value(ALIGNMENTS, list, "vertAlign").unwrap_or_default(),
        wrap: value(WRAPS, list, "lineWrap").unwrap_or_default(),
        direction: value(DIRECTIONS, list, "textDirection").unwrap_or_default(),
        ..TextFrame::default()
    }
}

pub fn attributes(frame: TextFrame) -> Pairs {
    let zero = || "0".to_owned();
    vec![
        ("id", String::new()),
        (
            "textDirection",
            named(DIRECTIONS, &frame.direction, "HORIZONTAL").into(),
        ),
        ("lineWrap", named(WRAPS, &frame.wrap, "BREAK").into()),
        ("vertAlign", named(ALIGNMENTS, &frame.alignment, "TOP").into()),
        ("linkListIDRef", zero()),
        ("linkListNextIDRef", zero()),
        ("textWidth", frame.width.0.max(0).to_string()),
        ("textHeight", frame.height.0.max(0).to_string()),
        ("hasTextRef", zero()),
        ("hasNumRef", zero()),
    ]
}
