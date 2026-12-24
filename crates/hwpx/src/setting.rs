//! 단 설정, 번호, 감추기, 머리말과 꼬리말

use crate::{
    header::{NUMBER_KINDS, Names, border, color, value},
    table,
    xml::Element,
};
use doocom_model::{
    columns::{ColumnKind, ColumnOrder, ColumnWidth, ColumnWidths, Columns},
    frame::Align,
    number::{
        AutoNumber, HeaderFooter, Hidden, NewNumber, NumberFormat, NumberKind, PageEdge, PageNumber, PageNumberPlace,
        Pages,
    },
    paragraph::{NoteKind, Setting},
};

const COLUMN_KINDS: &Names<ColumnKind> = &[
    ("NEWSPAPER", ColumnKind::Normal),
    ("BALANCED_NEWSPAPER", ColumnKind::Balanced),
    ("PARALLEL", ColumnKind::Parallel),
];

const COLUMN_ORDERS: &Names<ColumnOrder> = &[
    ("LEFT", ColumnOrder::FromLeft),
    ("RIGHT", ColumnOrder::FromRight),
    ("MIRROR", ColumnOrder::Mirrored),
];

const COUNTED: &Names<NumberKind> = &[
    ("PAGE", NumberKind::Page),
    ("FOOTNOTE", NumberKind::Footnote),
    ("ENDNOTE", NumberKind::Endnote),
    ("PICTURE", NumberKind::Figure),
    ("TABLE", NumberKind::Table),
    ("EQUATION", NumberKind::Equation),
    ("TOTAL_PAGE", NumberKind::TotalPages),
];

pub const PAGES: &Names<Pages> = &[("BOTH", Pages::Every), ("EVEN", Pages::Even), ("ODD", Pages::Odd)];

/// `NONE`은 쪽 번호를 놓지 않는 것이다.
const PAGE_NUMBER_PLACES: &Names<(PageEdge, Align)> = &[
    ("TOP_LEFT", (PageEdge::Top, Align::Start)),
    ("TOP_CENTER", (PageEdge::Top, Align::Center)),
    ("TOP_RIGHT", (PageEdge::Top, Align::End)),
    ("BOTTOM_LEFT", (PageEdge::Bottom, Align::Start)),
    ("BOTTOM_CENTER", (PageEdge::Bottom, Align::Center)),
    ("BOTTOM_RIGHT", (PageEdge::Bottom, Align::End)),
    ("OUTSIDE_TOP", (PageEdge::Top, Align::Outside)),
    ("OUTSIDE_BOTTOM", (PageEdge::Bottom, Align::Outside)),
    ("INSIDE_TOP", (PageEdge::Top, Align::Inside)),
    ("INSIDE_BOTTOM", (PageEdge::Bottom, Align::Inside)),
];

pub fn read(element: &Element) -> Option<Setting> {
    Some(match element.name.as_str() {
        "colPr" => Setting::Columns(columns(element)),
        "markpenBegin" => Setting::Highlight(element.attribute("color").and_then(color)?),
        "autoNum" => Setting::AutoNumber(AutoNumber {
            kind: value(COUNTED, element, "numType").unwrap_or_default(),
            number: element.number("num"),
            format: number_format(element),
        }),
        "newNum" => Setting::NewNumber(NewNumber {
            kind: value(COUNTED, element, "numType").unwrap_or_default(),
            number: element.number("num"),
        }),
        "pageNum" => Setting::PageNumber(PageNumber {
            place: value(PAGE_NUMBER_PLACES, element, "pos").map(|(edge, align)| PageNumberPlace { edge, align }),
            number_kind: value(NUMBER_KINDS, element, "formatType").unwrap_or_default(),
            dash: character(element, "sideChar"),
        }),
        "pageHiding" => Setting::Hidden(Hidden {
            header: element.flag("hideHeader"),
            footer: element.flag("hideFooter"),
            master_page: element.flag("hideMasterPage"),
            border: element.flag("hideBorder"),
            background: element.flag("hideFill"),
            page_number: element.flag("hidePageNum"),
        }),
        "header" => running(PageEdge::Top, element),
        "footer" => running(PageEdge::Bottom, element),
        "footNote" => Setting::Note(NoteKind::Footnote),
        "endNote" => Setting::Note(NoteKind::Endnote),
        _ => return None,
    })
}

fn columns(element: &Element) -> Columns {
    let count = element.number::<u16>("colCount").clamp(1, Columns::MOST);
    let sizes = element.elements().filter(|e| e.name == "colSz");
    let mut own: Vec<ColumnWidth> = sizes
        .map(|size| ColumnWidth {
            width: size.number("width"),
            gap: size.number("gap"),
        })
        .collect();
    let widths = if element.flag("sameSz") || count == 1 || own.is_empty() {
        ColumnWidths::Equal {
            gap: element.length("sameGap"),
        }
    } else {
        // 적힌 수가 단의 수와 다른 깨진 파일도 짝은 맞춘다.
        own.resize(count.into(), ColumnWidth::default());
        if let Some(last) = own.last_mut() {
            last.gap = 0;
        }
        ColumnWidths::each(own)
    };
    Columns {
        kind: value(COLUMN_KINDS, element, "type").unwrap_or_default(),
        count,
        widths,
        order: value(COLUMN_ORDERS, element, "layout").unwrap_or_default(),
        line: element.child("colLine").and_then(border),
    }
}

/// `parent` 안의 `autoNumFormat`. 없으면 기본 꼴이다.
pub fn number_format(parent: &Element) -> NumberFormat {
    parent
        .child("autoNumFormat")
        .map_or(NumberFormat::default(), |own| NumberFormat {
            number_kind: value(NUMBER_KINDS, own, "type").unwrap_or_default(),
            symbol: character(own, "userChar"),
            prefix: character(own, "prefixChar"),
            suffix: character(own, "suffixChar"),
            superscript: own.flag("supscript"),
        })
}

fn character(element: &Element, name: &str) -> Option<char> {
    element.attribute(name)?.chars().next()
}

fn running(edge: PageEdge, element: &Element) -> Setting {
    let pages = value(PAGES, element, "applyPageType").unwrap_or_default();
    Setting::HeaderFooter(HeaderFooter {
        edge,
        pages,
        vertical_alignment: table::vertical_alignment(element.child("subList")),
    })
}
