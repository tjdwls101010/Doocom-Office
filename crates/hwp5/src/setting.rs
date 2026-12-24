//! 단 설정, 번호, 감추기, 머리말과 꼬리말의 컨트롤 머리. 모자라는 값은 0으로 본다.

use crate::{
    docinfo,
    frame::short_length,
    record::{u16_at, u32_at},
};
use doocom_model::{
    columns::{ColumnKind, ColumnOrder, ColumnWidth, ColumnWidths, Columns},
    frame::Align,
    number::{
        AutoNumber, HeaderFooter, Hidden, NewNumber, NumberFormat, NumberKind, PageEdge, PageNumber, PageNumberPlace,
        Pages,
    },
    paragraph::{NoteKind, Setting},
    table::CellAlignment,
};

/// `data`는 컨트롤의 이름부터다.
pub fn read(id: &[u8], data: &[u8]) -> Option<Setting> {
    let data = data.get(4..)?;
    let attributes = u32_at(data, 0).unwrap_or(0);
    Some(match id {
        b"cold" => Setting::Columns(columns(data)),
        b"atno" => Setting::AutoNumber(AutoNumber {
            kind: number_kind(attributes),
            number: u16_at(data, 4).unwrap_or(0),
            format: number_format(attributes >> 4, data, 6),
        }),
        b"nwno" => Setting::NewNumber(NewNumber {
            kind: number_kind(attributes),
            number: u16_at(data, 4).unwrap_or(0),
        }),
        b"pgnp" => Setting::PageNumber(PageNumber {
            place: page_number_place(attributes >> 8 & 0xF),
            number_kind: attributes as u8,
            // 앞의 사용자 기호와 장식 글자는 한글이 비워 둔다.
            dash: character(data, 10),
        }),
        b"pghd" => Setting::Hidden(hidden(attributes)),
        b"head" => running(PageEdge::Top, attributes),
        b"foot" => running(PageEdge::Bottom, attributes),
        b"fn  " => Setting::Note(NoteKind::Footnote),
        b"en  " => Setting::Note(NoteKind::Endnote),
        _ => return None,
    })
}

fn columns(data: &[u8]) -> Columns {
    let attributes = u16_at(data, 0).unwrap_or(0);
    let count = (attributes >> 2 & 0xFF).max(1);
    let equal = attributes & 1 << 12 != 0 || count == 1;
    // 너비가 같지 않으면 단마다의 너비가 사이의 간격과 번갈아 적혀 있다. 명세(표 138)에는 간격이 없다. 단위는 길이가 아니라 전체를 32768로 본 몫이다.
    let listed = if equal { 0 } else { usize::from(count) * 2 - 1 };
    let share = |index: usize| u16_at(data, 4 + index * 2).unwrap_or(0).into();
    let own = |index: usize| ColumnWidth {
        width: share(index * 2),
        gap: if index * 2 + 1 < listed {
            share(index * 2 + 1)
        } else {
            0
        },
    };
    let widths = if equal {
        ColumnWidths::Equal {
            gap: short_length(data, 2),
        }
    } else {
        ColumnWidths::each((0..count.into()).map(own).collect())
    };
    Columns {
        kind: match attributes & 3 {
            1 => ColumnKind::Balanced,
            2 => ColumnKind::Parallel,
            _ => ColumnKind::Normal,
        },
        count,
        widths,
        order: match attributes >> 10 & 3 {
            1 => ColumnOrder::FromRight,
            2 => ColumnOrder::Mirrored,
            _ => ColumnOrder::FromLeft,
        },
        // 목록 뒤에는 속성의 위쪽 2바이트가 있다.
        line: data.get(6 + listed * 2..).and_then(docinfo::line),
    }
}

fn number_kind(attributes: u32) -> NumberKind {
    match attributes & 0xF {
        1 => NumberKind::Footnote,
        2 => NumberKind::Endnote,
        3 => NumberKind::Figure,
        4 => NumberKind::Table,
        5 => NumberKind::Equation,
        // 명세에는 없다. 한글은 HWPX에 `TOTAL_PAGE`로 적는다.
        6 => NumberKind::TotalPages,
        _ => NumberKind::Page,
    }
}

/// `attributes`의 아래 8비트가 번호의 꼴이고 그다음이 위 첨자다. 사용자 기호와 앞뒤 장식 글자는 `at`에 이어져 있다.
pub fn number_format(attributes: u32, data: &[u8], at: usize) -> NumberFormat {
    NumberFormat {
        number_kind: attributes as u8,
        superscript: attributes & 1 << 8 != 0,
        symbol: character(data, at),
        prefix: character(data, at + 2),
        suffix: character(data, at + 4),
    }
}

/// 0이면 글자가 없는 것이다.
fn character(data: &[u8], at: usize) -> Option<char> {
    let unit = u16_at(data, at).filter(|unit| *unit != 0)?;
    char::from_u32(unit.into())
}

fn page_number_place(code: u32) -> Option<PageNumberPlace> {
    let (edge, align) = match code {
        1 => (PageEdge::Top, Align::Start),
        2 => (PageEdge::Top, Align::Center),
        3 => (PageEdge::Top, Align::End),
        4 => (PageEdge::Bottom, Align::Start),
        5 => (PageEdge::Bottom, Align::Center),
        6 => (PageEdge::Bottom, Align::End),
        7 => (PageEdge::Top, Align::Outside),
        8 => (PageEdge::Bottom, Align::Outside),
        9 => (PageEdge::Top, Align::Inside),
        10 => (PageEdge::Bottom, Align::Inside),
        _ => return None,
    };
    Some(PageNumberPlace { edge, align })
}

fn hidden(attributes: u32) -> Hidden {
    let bit = |at: u32| attributes & 1 << at != 0;
    Hidden {
        header: bit(0),
        footer: bit(1),
        master_page: bit(2),
        border: bit(3),
        background: bit(4),
        page_number: bit(5),
    }
}

/// 위쪽 비트에는 뜻 없는 값이 남아 있기도 하다.
fn running(edge: PageEdge, attributes: u32) -> Setting {
    let pages = match attributes & 3 {
        1 => Pages::Even,
        2 => Pages::Odd,
        _ => Pages::Every,
    };
    Setting::HeaderFooter(HeaderFooter {
        edge,
        pages,
        // 목록 머리에 있어서 목록을 읽은 쪽이 채운다.
        vertical_alignment: CellAlignment::default(),
    })
}
