//! 구역 설정(`secPr`)

use crate::{
    frame::sides,
    header::{Names, border, measure, value},
    setting::{PAGES, number_format},
    xml::Element,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::PageSetup,
    number::{MasterPage, MasterPages},
    section_setup::{
        BackgroundArea, Binding, BorderBase, FirstPage, NoteLineLength, NoteNumbering, NotePlace, NoteShape,
        PageBorder, PageBorders, SectionSetup, Shown, StartNumbers,
    },
    style::BorderFillId,
    table::TextDirection,
};

const BINDINGS: &Names<Binding> = &[
    ("LEFT_ONLY", Binding::Left),
    ("LEFT_RIGHT", Binding::Facing),
    ("TOP_BOTTOM", Binding::Top),
];

const DIRECTIONS: &Names<TextDirection> = &[
    ("HORIZONTAL", TextDirection::Horizontal),
    ("VERTICAL", TextDirection::Vertical),
    ("VERTICALALL", TextDirection::VerticalUpright),
];

const SHOWN: &Names<Shown> = &[
    ("SHOW_ALL", Shown::EveryPage),
    ("HIDE_FIRST", Shown::ExceptFirst),
    ("SHOW_FIRST", Shown::OnlyFirst),
];

const NUMBERINGS: &Names<NoteNumbering> = &[
    ("CONTINUOUS", NoteNumbering::Continuous),
    ("ON_SECTION", NoteNumbering::EachSection),
    ("ON_PAGE", NoteNumbering::EachPage),
];

const FOOTNOTE_PLACES: &Names<NotePlace> = &[
    ("EACH_COLUMN", NotePlace::EachColumn),
    ("MERGED_COLUMN", NotePlace::AcrossColumns),
    ("RIGHT_MOST_COLUMN", NotePlace::RightmostColumn),
];

const ENDNOTE_PLACES: &Names<NotePlace> = &[
    ("END_OF_DOCUMENT", NotePlace::DocumentEnd),
    ("END_OF_SECTION", NotePlace::SectionEnd),
];

/// 이름과 반대다. 한글은 `PAPER`면 본문에서, `CONTENT`면 종이에서 잰다.
const BORDER_BASES: &Names<BorderBase> = &[("PAPER", BorderBase::Body), ("CONTENT", BorderBase::Paper)];

const BACKGROUND_AREAS: &Names<BackgroundArea> = &[
    ("PAPER", BackgroundArea::Paper),
    ("PAGE", BackgroundArea::Page),
    ("BORDER", BackgroundArea::Border),
];

pub fn read(element: &Element) -> SectionSetup {
    let defaults = SectionSetup::default();
    let page = element.child("pagePr");
    let grid = |name: &str| element.child("grid").map(|e| e.length(name));
    let grid = |name: &str| grid(name).filter(|length| *length > HwpUnit::ZERO);
    let start = element.child("startNum");
    let number = |name: &str| start.map(|e| e.number(name)).filter(|number| *number != 0);
    let first = element.child("visibility");
    let hides = |name: &str| first.is_some_and(|e| e.flag(name));
    let shown = |name: &str| first.and_then(|e| value(SHOWN, e, name)).unwrap_or_default();
    let note = |name: &str, defaults: NoteShape, places| {
        let own = element.child(name);
        own.map_or(defaults, |own| note(own, defaults, places))
    };
    let starts_on = start.and_then(|e| value(PAGES, e, "pageStartsOn"));
    SectionSetup {
        landscape: page.is_some_and(is_turned),
        binding: page.and_then(|e| value(BINDINGS, e, "gutterType")).unwrap_or_default(),
        starts_on: starts_on.unwrap_or_default(),
        start_numbers: StartNumbers {
            // 이어서 매기거나(`BOTH`) 짝수·홀수에 맞추는 구역이면 한글은 적힌 번호를 쓰지 않는다.
            page: number("page").filter(|_| starts_on.is_none()),
            figure: number("pic"),
            table: number("tbl"),
            equation: number("equation"),
        },
        first_page: FirstPage {
            hide_header: hides("hideFirstHeader"),
            hide_footer: hides("hideFirstFooter"),
            hide_master_page: hides("hideFirstMasterPage"),
            hide_page_number: hides("hideFirstPageNum"),
            border: shown("border"),
            background: shown("fill"),
        },
        hide_empty_lines: hides("hideFirstEmptyLine"),
        line_grid: grid("lineGrid"),
        character_grid: grid("charGrid"),
        column_gap: match element.attribute("spaceColumns") {
            Some(_) => element.length("spaceColumns"),
            None => defaults.column_gap,
        },
        // `tabStop`은 HWP처럼 두 배이고, 새 한글은 실제 길이를 `tabStopVal`에 함께 적는다.
        default_tab: if element.attribute("tabStopVal").is_some() {
            measure(element.number("tabStopVal"), 1, element.attribute("tabStopUnit"))
        } else if element.attribute("tabStop").is_some() {
            measure(element.number("tabStop"), 2, None)
        } else {
            defaults.default_tab
        },
        direction: value(DIRECTIONS, element, "textDirection").unwrap_or_default(),
        footnotes: note("footNotePr", defaults.footnotes, FOOTNOTE_PLACES),
        endnotes: note("endNotePr", defaults.endnotes, ENDNOTE_PLACES),
        borders: PageBorders {
            every: page_border(element, "BOTH"),
            even: page_border(element, "EVEN"),
            odd: page_border(element, "ODD"),
        },
    }
}

/// WIDELY는 적힌 그대로, NARROWLY는 돌려 쓰는 용지다.
fn is_turned(page: &Element) -> bool {
    page.attribute("landscape") == Some("NARROWLY")
}

pub fn page(section: &Element) -> PageSetup {
    let Some(page) = section.descendants().find(|e| e.name == "pagePr") else {
        return PageSetup::A4;
    };
    let length = |element: &Element, name: &str| HwpUnit(element.number(name));
    let (width, height) = (length(page, "width"), length(page, "height"));
    let (width, height) = if is_turned(page) {
        (height, width)
    } else {
        (width, height)
    };
    let mut setup = PageSetup {
        width,
        height,
        ..PageSetup::default()
    };
    if let Some(margin) = page.child("margin") {
        setup.left = length(margin, "left");
        setup.right = length(margin, "right");
        setup.top = length(margin, "top");
        setup.bottom = length(margin, "bottom");
        setup.header = length(margin, "header");
        setup.footer = length(margin, "footer");
        setup.gutter = length(margin, "gutter");
    }
    setup
}

/// 없는 자식의 값은 `defaults`를 따른다.
fn note(element: &Element, defaults: NoteShape, places: &Names<NotePlace>) -> NoteShape {
    let line = element.child("noteLine");
    let spacing = element.child("noteSpacing");
    let space = |name: &str, default| {
        let own = spacing.filter(|e| e.attribute(name).is_some());
        own.map_or(default, |e| e.length(name))
    };
    let numbering = element.child("numbering");
    let place = element.child("placement");
    NoteShape {
        format: match element.child("autoNumFormat") {
            Some(_) => number_format(element),
            None => defaults.format,
        },
        line: line.map_or(defaults.line, border),
        line_length: line.map_or(defaults.line_length, |e| line_length(e.length("length"))),
        above_line: space("aboveLine", defaults.above_line),
        below_line: space("belowLine", defaults.below_line),
        between_notes: space("betweenNotes", defaults.between_notes),
        numbering: numbering
            .and_then(|e| value(NUMBERINGS, e, "type"))
            .unwrap_or(defaults.numbering),
        start: numbering
            .filter(|e| e.attribute("newNum").is_some())
            .map_or(defaults.start, |e| e.number("newNum")),
        place: place.and_then(|e| value(places, e, "place")).unwrap_or(defaults.place),
        beneath_text: place.is_some_and(|e| e.flag("beneathText")),
    }
}

/// 음수는 한글의 선택 상자에 있는 길이다: 5cm, 2cm, 단의 1/3, 단. 5cm는 한글 PDF에 그려진 선으로 확인했다.
fn line_length(length: HwpUnit) -> NoteLineLength {
    match length.0 {
        -1 => NoteLineLength::Length(NoteLineLength::FIVE_CENTIMETERS),
        -2 => NoteLineLength::Length(NoteLineLength::TWO_CENTIMETERS),
        -3 => NoteLineLength::ThirdOfColumn,
        -4 => NoteLineLength::Column,
        _ => NoteLineLength::Length(length.max(HwpUnit::ZERO)),
    }
}

fn page_border(section: &Element, pages: &str) -> Option<PageBorder> {
    let mut borders = section.elements().filter(|e| e.name == "pageBorderFill");
    let own = borders.find(|e| e.attribute("type") == Some(pages))?;
    let border_fill = own.number("borderFillIDRef");
    Some(PageBorder {
        border_fill: (border_fill != 0).then_some(BorderFillId(border_fill)),
        from: value(BORDER_BASES, own, "textBorder").unwrap_or_default(),
        margin: own.child("offset").map(sides).unwrap_or_default(),
        around_header: own.flag("headerInside"),
        around_footer: own.flag("footerInside"),
        background: value(BACKGROUND_AREAS, own, "fillArea").unwrap_or_default(),
    })
}

/// 바탕쪽 파트의 뿌리에 적힌 쓰이는 곳. 임의 쪽은 몇 번째 쪽인지를 따로 적는다.
pub fn master_page(root: &Element) -> MasterPage {
    MasterPage {
        pages: match root.attribute("type") {
            Some("EVEN") => MasterPages::Even,
            Some("ODD") => MasterPages::Odd,
            Some("LAST_PAGE") => MasterPages::Last,
            Some("OPTIONAL_PAGE") => MasterPages::At(root.number("pageNumber")),
            _ => MasterPages::Every,
        },
        overlaps: root.flag("pageDuplicate"),
        in_front: root.flag("pageFront"),
    }
}
