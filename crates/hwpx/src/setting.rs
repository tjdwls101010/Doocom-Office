//! 단 설정, 번호, 감추기, 머리말과 꼬리말

use crate::{
    header::{NUMBER_KINDS, Names, bit, border, color, value, write_border},
    shell::{Pairs, Shell, named},
    sub_list::{self, TextFrame},
    xml::{Attributes, Element},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    columns::{ColumnKind, ColumnOrder, ColumnWidth, ColumnWidths, Columns},
    frame::Align,
    number::{
        AutoNumber, HeaderFooter, Hidden, NewNumber, NumberFormat, NumberKind, PageEdge, PageNumber, PageNumberPlace,
        Pages,
    },
    paragraph::{ListRole, NoteKind, Setting},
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
        vertical_alignment: sub_list::read(element.child("subList")).alignment,
    })
}

/// 이 요소만으로 되는 컨트롤들. 구역 정의에 딸린 것은 `setup`이 적는다.
///
/// 성진: 형광펜은 원본이 있을 때만 남고 새로 적지 못해 잃었다고 말한다. 형광펜을 칠하는 명령을 만들 때 시작과 끝을 함께 적는다.
pub fn write(shell: &mut Shell, setting: &Setting) {
    match setting {
        Setting::Columns(own) => write_columns(shell, own),
        Setting::AutoNumber(own) => {
            let attributes: Attributes<'_> = &[("num", &own.number), ("numType", &named(COUNTED, &own.kind, "PAGE"))];
            shell.element("hp:autoNum", attributes, |shell| {
                write_number_format(shell, own.format);
            });
        }
        Setting::NewNumber(own) => {
            let attributes: Attributes<'_> = &[("num", &own.number), ("numType", &named(COUNTED, &own.kind, "PAGE"))];
            shell.leaf("hp:newNum", attributes);
        }
        Setting::PageNumber(own) => {
            let place = own.place.map(|place| (place.edge, place.align));
            let place = place.map_or("NONE", |place| named(PAGE_NUMBER_PLACES, &place, "NONE"));
            let attributes: Attributes<'_> = &[
                ("pos", &place),
                ("formatType", &named(NUMBER_KINDS, &own.number_kind, "DIGIT")),
                ("sideChar", &text_of(own.dash)),
            ];
            shell.leaf("hp:pageNum", attributes);
        }
        Setting::Hidden(own) => {
            let attributes: Attributes<'_> = &[
                ("hideHeader", &bit(own.header)),
                ("hideFooter", &bit(own.footer)),
                ("hideMasterPage", &bit(own.master_page)),
                ("hideBorder", &bit(own.border)),
                ("hideFill", &bit(own.background)),
                ("hidePageNum", &bit(own.page_number)),
            ];
            shell.leaf("hp:pageHiding", attributes);
        }
        Setting::HeaderFooter(own) => write_running(shell, *own),
        Setting::Note(kind) => write_note(shell, *kind),
        Setting::MasterPages(_) | Setting::Highlight(_) => {}
    }
}

fn write_columns(shell: &mut Shell, columns: &Columns) {
    let (same, gap, each): (_, _, &[ColumnWidth]) = match &columns.widths {
        ColumnWidths::Equal { gap } => (true, gap.0, &[]),
        ColumnWidths::Each(_) if columns.count <= 1 => (true, 0, &[]),
        ColumnWidths::Each(own) => (false, 0, own),
    };
    let attributes: Attributes<'_> = &[
        ("id", &""),
        ("type", &named(COLUMN_KINDS, &columns.kind, "NEWSPAPER")),
        ("layout", &named(COLUMN_ORDERS, &columns.order, "LEFT")),
        ("colCount", &columns.count),
        ("sameSz", &bit(same)),
        ("sameGap", &gap),
    ];
    if columns.line.is_none() && each.is_empty() {
        return shell.leaf("hp:colPr", attributes);
    }
    shell.element("hp:colPr", attributes, |shell| {
        if columns.line.is_some() {
            write_border(&mut shell.writer, "hp:colLine", columns.line);
        }
        for own in each {
            shell.leaf("hp:colSz", &[("width", &own.width), ("gap", &own.gap)]);
        }
    });
}

pub fn write_number_format(shell: &mut Shell, format: NumberFormat) {
    let attributes: Attributes<'_> = &[
        ("type", &named(NUMBER_KINDS, &format.number_kind, "DIGIT")),
        ("userChar", &text_of(format.symbol)),
        ("prefixChar", &text_of(format.prefix)),
        ("suffixChar", &text_of(format.suffix)),
        ("supscript", &bit(format.superscript)),
    ];
    shell.leaf("hp:autoNumFormat", attributes);
}

fn text_of(character: Option<char>) -> String {
    character.map_or(String::new(), String::from)
}

fn write_running(shell: &mut Shell, own: HeaderFooter) {
    let page = shell.page;
    let width = [page.left, page.right, page.gutter]
        .iter()
        .fold(page.width.0, |rest, part| rest.saturating_sub(part.0))
        .max(0);
    let (tag, height) = match own.edge {
        PageEdge::Top => ("hp:header", page.header),
        PageEdge::Bottom => ("hp:footer", page.footer),
    };
    let id = shell.id;
    let attributes: Attributes<'_> = &[("id", &id), ("applyPageType", &named(PAGES, &own.pages, "BOTH"))];
    let frame = TextFrame {
        alignment: own.vertical_alignment,
        width: HwpUnit(width),
        height,
        ..TextFrame::default()
    };
    let list = shell.list_of(ListRole::HeaderFooter, 0);
    shell.element(tag, attributes, |shell| shell.list(frame, list));
}

/// 주석의 번호와 장식 글자는 글 속의 번호에도 있다. 한글이 저장한 1,232개 가운데 1,224개가 같다.
fn write_note(shell: &mut Shell, kind: NoteKind) {
    let tag = match kind {
        NoteKind::Footnote => "hp:footNote",
        NoteKind::Endnote => "hp:endNote",
    };
    let list = shell.list_of(ListRole::Note, 0);
    let paragraphs = list.map(|at| &shell.lists[at].paragraphs[..]).unwrap_or_default();
    let mut controls = paragraphs.iter().flat_map(|own| own.controls());
    let number = controls.find_map(|(_, control)| match control.setting {
        Some(Setting::AutoNumber(own)) => Some(own),
        _ => None,
    });
    let number = number.unwrap_or_default();
    let mut attributes: Pairs = vec![("number", number.number.to_string())];
    let characters = [
        ("userChar", number.format.symbol),
        ("prefixChar", number.format.prefix),
        ("suffixChar", number.format.suffix),
    ];
    let characters = characters
        .into_iter()
        .filter_map(|(name, own)| Some((name, u32::from(own?).to_string())));
    attributes.extend(characters);
    attributes.push(("instId", shell.id.to_string()));
    shell.element_of(tag, &attributes, |shell| shell.list(TextFrame::default(), list));
}
