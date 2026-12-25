//! 글자 겹침, 덧말, 찾아보기, 숨은 설명과, 본문의 한 구간을 두르는 표시

use crate::{
    header::{Names, bit, color, value},
    setting::PAGES,
    shell::{Shell, named},
    sub_list::TextFrame,
    xml::{Attributes, Element},
};
use doocom_model::{
    mark::{Overlap, OverlapOutline, Ruby, RubyAlign, RubyPlace},
    paragraph::{ListRole, Setting},
    style::{CharShapeId, StyleId},
};

const OUTLINES: &Names<OverlapOutline> = &[
    ("CHAR", OverlapOutline::None),
    ("SHAPE_CIRCLE", OverlapOutline::Circle),
    ("SHAPE_REVERSAL_CIRCLE", OverlapOutline::FilledCircle),
    ("SHAPE_RECTANGLE", OverlapOutline::Rectangle),
    ("SHAPE_REVERSAL_RECTANGLE", OverlapOutline::FilledRectangle),
    ("SHAPE_TRIANGLE", OverlapOutline::Triangle),
    // 한글이 적는 그대로다.
    ("SHAPE_REVERSAL_TIRANGLE", OverlapOutline::FilledTriangle),
    ("SHAPE_LIGHT", OverlapOutline::Light),
    ("SHAPE_RHOMBUS", OverlapOutline::Diamond),
    ("SHAPE_REVERSAL_RHOMBUS", OverlapOutline::FilledDiamond),
    ("SHAPE_ROUNDED_RECTANGLE", OverlapOutline::RoundedRectangle),
    ("SHAPE_EMPTY_CIRCULATE_TRIANGLE", OverlapOutline::Recycle),
    ("SHAPE_THIN_CIRCULATE_TRIANGLE", OverlapOutline::ThinRecycle),
    ("SHAPE_THICK_CIRCULATE_TRIANGLE", OverlapOutline::ThickRecycle),
];
/// 한글은 겹칠 글자의 수와 상관없이 글자 모양 열 개를 적는다.
const SHAPES: usize = 10;
const NO_SHAPE: u32 = u32::MAX;

const PLACES: &Names<RubyPlace> = &[
    ("TOP", RubyPlace::Top),
    ("BOTTOM", RubyPlace::Bottom),
    ("CENTER", RubyPlace::Center),
];

const ALIGNS: &Names<RubyAlign> = &[
    ("JUSTIFY", RubyAlign::Justify),
    ("LEFT", RubyAlign::Left),
    ("RIGHT", RubyAlign::Right),
    ("CENTER", RubyAlign::Center),
    ("DISTRIBUTE", RubyAlign::Distribute),
    ("DISTRIBUTE_SPACE", RubyAlign::DistributeSpace),
];

pub fn read(element: &Element) -> Option<Setting> {
    let text = |name: &str| element.child(name).map(Element::own_text).unwrap_or_default();
    Some(match element.name.as_str() {
        "markpenBegin" => Setting::Highlight(element.attribute("color").and_then(color)?),
        // 이름과 달리 1이 제목 차례에 넣는 것이다. 같은 문서의 HWP 두 개에서 25개가 모두 "제목 차례 표시"다.
        "titleMark" => Setting::TitleMark {
            listed: element.flag("ignore"),
        },
        "bookmark" => Setting::Bookmark(element.attribute("name").unwrap_or_default().to_owned()),
        "indexmark" => Setting::IndexMark {
            first: text("firstKey"),
            second: text("secondKey"),
        },
        "hiddenComment" => Setting::HiddenComment,
        "pageNumCtrl" => Setting::PageParity(value(PAGES, element, "pageStartsOn").unwrap_or_default()),
        "compose" => Setting::Overlap(overlap(element)),
        "dutmal" => Setting::Ruby(Ruby {
            text: text("mainText"),
            above: text("subText"),
            place: value(PLACES, element, "posType").unwrap_or_default(),
            size: element.number("szRatio"),
            option: element.number("option"),
            style: StyleId(element.number("styleIDRef")),
            align: value(ALIGNS, element, "align").unwrap_or_default(),
        }),
        _ => return None,
    })
}

fn overlap(element: &Element) -> Overlap {
    let shapes = element.elements().filter(|own| own.name == "charPr");
    let shapes = shapes.map(|own| Some(own.number::<u32>("prIDRef")).filter(|id| *id != NO_SHAPE));
    let mut shapes: Vec<_> = shapes.map(|id| id.map(CharShapeId)).collect();
    while shapes.pop_if(|last| last.is_none()).is_some() {}
    Overlap {
        text: element.attribute("composeText").unwrap_or_default().to_owned(),
        outline: value(OUTLINES, element, "circleType").unwrap_or_default(),
        size: element.number("charSz"),
        spread: element.attribute("composeType") != Some("OVERLAP"),
        shapes,
    }
}

/// 요소 하나로 끝나는 것들. 구간을 두르는 것은 `write/mark.rs`가 짝을 알고 적는다.
pub fn write(shell: &mut Shell, setting: &Setting) {
    match setting {
        Setting::TitleMark { listed } => shell.leaf("hp:titleMark", &[("ignore", &bit(*listed))]),
        Setting::Bookmark(name) => shell.leaf("hp:bookmark", &[("name", name)]),
        Setting::IndexMark { first, second } => shell.element("hp:indexmark", &[], |shell| {
            shell.element("hp:firstKey", &[], |shell| shell.writer.text(first));
            if !second.is_empty() {
                shell.element("hp:secondKey", &[], |shell| shell.writer.text(second));
            }
        }),
        Setting::HiddenComment => {
            let list = shell.list_of(ListRole::Other, 0);
            shell.element("hp:hiddenComment", &[], |shell| shell.list(TextFrame::default(), list));
        }
        Setting::PageParity(own) => {
            shell.leaf("hp:pageNumCtrl", &[("pageStartsOn", &named(PAGES, own, "BOTH"))]);
        }
        Setting::Overlap(own) => write_overlap(shell, own),
        Setting::Ruby(own) => {
            let attributes: Attributes<'_> = &[
                ("posType", &named(PLACES, &own.place, "TOP")),
                ("szRatio", &own.size),
                ("option", &own.option),
                ("styleIDRef", &own.style.0),
                ("align", &named(ALIGNS, &own.align, "CENTER")),
            ];
            shell.element("hp:dutmal", attributes, |shell| {
                shell.element("hp:mainText", &[], |shell| shell.writer.text(&own.text));
                shell.element("hp:subText", &[], |shell| shell.writer.text(&own.above));
            });
        }
        _ => {}
    }
}

fn write_overlap(shell: &mut Shell, own: &Overlap) {
    let attributes: Attributes<'_> = &[
        ("circleType", &named(OUTLINES, &own.outline, "CHAR")),
        ("charSz", &own.size),
        ("composeType", &if own.spread { "SPREAD" } else { "OVERLAP" }),
        ("charPrCnt", &SHAPES),
        ("composeText", &own.text),
    ];
    shell.element("hp:compose", attributes, |shell| {
        let shapes = own.shapes.iter().map(|own| own.map_or(NO_SHAPE, |own| own.0));
        for id in shapes.chain(std::iter::repeat(NO_SHAPE)).take(SHAPES) {
            shell.leaf("hp:charPr", &[("prIDRef", &id)]);
        }
    });
}
