//! 단 설정, 번호, 감추기, 머리말과 꼬리말, 각주와 미주의 컨트롤 머리. 모자라는 값은 0으로 본다.

use crate::{
    codes::{Bits, Codes},
    docinfo, field,
    frame::{short, short_length},
    mark,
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

const COLUMN_KIND: Bits = Bits(0, 2);
const COLUMN_COUNT: Bits = Bits(2, 8);
const COLUMN_ORDER: Bits = Bits(10, 2);
const EQUAL_WIDTHS: Bits = Bits::one(12);
const COLUMN_KINDS: Codes<ColumnKind> = Codes(&[
    (0, ColumnKind::Normal),
    (1, ColumnKind::Balanced),
    (2, ColumnKind::Parallel),
]);
const COLUMN_ORDERS: Codes<ColumnOrder> = Codes(&[
    (0, ColumnOrder::FromLeft),
    (1, ColumnOrder::FromRight),
    (2, ColumnOrder::Mirrored),
]);

const NUMBERED: Bits = Bits(0, 4);
/// 6은 명세에 없다. 한글은 HWPX에 `TOTAL_PAGE`로 적는다.
const NUMBER_KINDS: Codes<NumberKind> = Codes(&[
    (0, NumberKind::Page),
    (1, NumberKind::Footnote),
    (2, NumberKind::Endnote),
    (3, NumberKind::Figure),
    (4, NumberKind::Table),
    (5, NumberKind::Equation),
    (6, NumberKind::TotalPages),
]);

/// 쪽 번호의 꼴과 자리
const PAGE_NUMBER_KIND: Bits = Bits(0, 8);
const PLACE: Bits = Bits(8, 4);
const PLACES: Codes<PageNumberPlace> = Codes(&[
    (1, place(PageEdge::Top, Align::Start)),
    (2, place(PageEdge::Top, Align::Center)),
    (3, place(PageEdge::Top, Align::End)),
    (4, place(PageEdge::Bottom, Align::Start)),
    (5, place(PageEdge::Bottom, Align::Center)),
    (6, place(PageEdge::Bottom, Align::End)),
    (7, place(PageEdge::Top, Align::Outside)),
    (8, place(PageEdge::Bottom, Align::Outside)),
    (9, place(PageEdge::Top, Align::Inside)),
    (10, place(PageEdge::Bottom, Align::Inside)),
]);

const PAGES: Bits = Bits(0, 2);
pub const PAGE_KINDS: Codes<Pages> = Codes(&[(0, Pages::Every), (1, Pages::Even), (2, Pages::Odd)]);

const fn place(edge: PageEdge, align: Align) -> PageNumberPlace {
    PageNumberPlace { edge, align }
}

/// `data`는 컨트롤의 이름부터다.
pub fn read(id: &[u8], data: &[u8]) -> Option<Setting> {
    let data = data.get(4..)?;
    let attributes = u32_at(data, 0).unwrap_or(0);
    let kind = NUMBER_KINDS.read(NUMBERED.of(attributes)).unwrap_or_default();
    let running = |edge| {
        // 위쪽 비트에는 뜻 없는 값이 남아 있기도 하다.
        let pages = PAGE_KINDS.read(PAGES.of(attributes)).unwrap_or_default();
        // 세로 정렬은 목록 머리에 있다.
        Setting::HeaderFooter(HeaderFooter {
            edge,
            pages,
            vertical_alignment: CellAlignment::Top,
        })
    };
    Some(match id {
        b"cold" => Setting::Columns(columns(data)),
        b"atno" => Setting::AutoNumber(AutoNumber {
            kind,
            number: u16_at(data, 4).unwrap_or(0),
            format: number_format(attributes >> 4, data, 6),
        }),
        b"nwno" => Setting::NewNumber(NewNumber {
            kind,
            number: u16_at(data, 4).unwrap_or(0),
        }),
        b"pgnp" => Setting::PageNumber(PageNumber {
            place: PLACES.read(PLACE.of(attributes)),
            number_kind: PAGE_NUMBER_KIND.of(attributes) as u8,
            // 앞의 사용자 기호와 장식 글자는 한글이 비워 둔다.
            dash: character(data, 10),
        }),
        b"pghd" => Setting::Hidden(hidden(attributes)),
        b"pgct" => Setting::PageParity(PAGE_KINDS.read(PAGES.of(attributes)).unwrap_or_default()),
        b"tcmt" => Setting::HiddenComment,
        b"tcps" => Setting::Overlap(mark::read_overlap(data)?),
        b"tdut" => Setting::Ruby(mark::read_ruby(data)?),
        b"idxm" => {
            let (first, second) = mark::read_index(data)?;
            Setting::IndexMark { first, second }
        }
        b"head" => running(PageEdge::Top),
        b"foot" => running(PageEdge::Bottom),
        b"fn  " => Setting::Note(NoteKind::Footnote),
        b"en  " => Setting::Note(NoteKind::Endnote),
        _ => return None,
    })
}

/// 원본이 없는 컨트롤의 머리에 적는, 모델 밖에서 정해지는 값
#[derive(Clone, Copy, Default)]
pub struct Issued {
    /// 문서 안에서 겹치지 않는 번호
    pub id: u32,
    /// 주석이면 저장할 때의 번호와 그 앞뒤의 장식
    pub note: AutoNumber,
}

/// 글 속에 적는 제어 문자와 컨트롤의 이름. 바탕쪽은 구역 정의가, 형광펜 같은 영역은 문단의 영역 태그가, 제목 차례 표시는 글 속의 단위가 적으므로 없다.
pub fn name(setting: &Setting) -> Option<(u16, &'static [u8; 4])> {
    Some(match setting {
        Setting::Columns(_) => (2, b"cold"),
        Setting::HeaderFooter(HeaderFooter { edge, .. }) => match edge {
            PageEdge::Top => (16, b"head"),
            PageEdge::Bottom => (16, b"foot"),
        },
        Setting::Note(NoteKind::Footnote) => (17, b"fn  "),
        Setting::Note(NoteKind::Endnote) => (17, b"en  "),
        Setting::AutoNumber(_) => (18, b"atno"),
        Setting::NewNumber(_) => (21, b"nwno"),
        Setting::PageNumber(_) => (21, b"pgnp"),
        Setting::Hidden(_) => (21, b"pghd"),
        Setting::PageParity(_) => (21, b"pgct"),
        Setting::HiddenComment => (15, b"tcmt"),
        Setting::Bookmark(_) => (22, b"bokm"),
        Setting::IndexMark { .. } => (22, b"idxm"),
        Setting::Overlap(_) => (23, b"tcps"),
        Setting::Ruby(_) => (23, b"tdut"),
        Setting::Field(own) => (field::BEGIN_CODE, field::name(own.kind)),
        Setting::MasterPages(_)
        | Setting::Highlight(_)
        | Setting::CharStyle(_)
        | Setting::Tracked(_)
        | Setting::TitleMark { .. } => return None,
    })
}

/// 컨트롤 머리
pub fn write(setting: &Setting, issued: Issued) -> Vec<u8> {
    let numbered = |kind| NUMBERED.put(NUMBER_KINDS.code(kind));
    let mut out: Vec<u8> = name(setting).into_iter().flat_map(|(_, name)| *name).rev().collect();
    match setting {
        Setting::Columns(columns) => put_columns(&mut out, columns),
        Setting::AutoNumber(own) => {
            let attributes = numbered(own.kind) | number_attributes(own.format) << 4;
            out.extend(attributes.to_le_bytes());
            out.extend(own.number.to_le_bytes());
            out.extend(decorations(own.format));
        }
        Setting::NewNumber(own) => {
            out.extend(numbered(own.kind).to_le_bytes());
            out.extend(own.number.to_le_bytes());
        }
        Setting::PageNumber(own) => {
            let place = own.place.map_or(0, |place| PLACES.code(place));
            let attributes = PAGE_NUMBER_KIND.put(own.number_kind) | PLACE.put(place);
            out.extend(attributes.to_le_bytes());
            out.extend([0; 6]);
            out.extend(character_code(own.dash));
        }
        Setting::Hidden(own) => out.extend(hidden_attributes(own).to_le_bytes()),
        Setting::HeaderFooter(own) => {
            out.extend(PAGES.put(PAGE_KINDS.code(own.pages)).to_le_bytes());
            // 번호. 한글이 저장한 문서에 모두 0인 것도 있다.
            out.extend([0; 4]);
        }
        Setting::Note(_) => {
            // 번호, 앞뒤의 장식, 쓰지 않는 4바이트, 고유 번호. 명세에는 없다.
            out.extend(u32::from(issued.note.number).to_le_bytes());
            out.extend(character_code(issued.note.format.prefix));
            out.extend(character_code(issued.note.format.suffix));
            out.extend([0; 4]);
            out.extend(issued.id.to_le_bytes());
        }
        Setting::PageParity(own) => out.extend(PAGES.put(PAGE_KINDS.code(*own)).to_le_bytes()),
        Setting::IndexMark { first, second } => out.extend(mark::write_index(first, second)),
        Setting::Overlap(own) => out.extend(mark::write_overlap(own)),
        Setting::Ruby(own) => out.extend(mark::write_ruby(own)),
        // 이름은 `CTRL_DATA`에, 필드의 머리는 `field`가 적는다.
        Setting::Bookmark(_) | Setting::HiddenComment | Setting::Field(_) => {}
        Setting::MasterPages(_)
        | Setting::Highlight(_)
        | Setting::CharStyle(_)
        | Setting::Tracked(_)
        | Setting::TitleMark { .. } => {}
    }
    out
}

fn columns(data: &[u8]) -> Columns {
    let attributes = u16_at(data, 0).unwrap_or(0).into();
    let count = COLUMN_COUNT.of(attributes).max(1) as u16;
    let equal = EQUAL_WIDTHS.is_set(attributes) || count == 1;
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
        kind: COLUMN_KINDS.read(COLUMN_KIND.of(attributes)).unwrap_or_default(),
        count,
        widths,
        order: COLUMN_ORDERS.read(COLUMN_ORDER.of(attributes)).unwrap_or_default(),
        // 목록 뒤에는 속성의 위쪽 2바이트가 있다.
        line: data.get(6 + listed * 2..).and_then(docinfo::line),
    }
}

fn put_columns(out: &mut Vec<u8>, columns: &Columns) {
    let count = columns.count.clamp(1, Columns::MOST);
    let equal = matches!(columns.widths, ColumnWidths::Equal { .. }) || count == 1;
    let attributes = COLUMN_KIND.put(COLUMN_KINDS.code(columns.kind))
        | COLUMN_COUNT.put(count)
        | COLUMN_ORDER.put(COLUMN_ORDERS.code(columns.order))
        | EQUAL_WIDTHS.put(equal);
    out.extend((attributes as u16).to_le_bytes());
    match &columns.widths {
        ColumnWidths::Equal { gap } => out.extend(short(*gap)),
        ColumnWidths::Each(_) if equal => out.extend([0; 2]),
        ColumnWidths::Each(shares) => {
            out.extend([0; 2]);
            let shares = shares.iter().flat_map(|own| [own.width, own.gap]);
            let listed = shares.chain(std::iter::repeat(0)).take(usize::from(count) * 2 - 1);
            let share = |share: u32| u16::try_from(share).unwrap_or(u16::MAX).to_le_bytes();
            out.extend(listed.flat_map(share));
        }
    }
    out.extend([0; 2]);
    out.extend(docinfo::line_bytes(columns.line));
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

/// `number_format`이 받는 속성
pub fn number_attributes(format: NumberFormat) -> u32 {
    u32::from(format.number_kind) | u32::from(format.superscript) << 8
}

/// 사용자 기호와 앞뒤 장식 글자
pub fn decorations(format: NumberFormat) -> Vec<u8> {
    [format.symbol, format.prefix, format.suffix]
        .map(character_code)
        .concat()
}

/// 0이면 글자가 없는 것이다.
fn character(data: &[u8], at: usize) -> Option<char> {
    let unit = u16_at(data, at).filter(|unit| *unit != 0)?;
    char::from_u32(unit.into())
}

/// 두 단위가 드는 글자는 적을 수 없어 0이 된다.
fn character_code(character: Option<char>) -> [u8; 2] {
    let unit = character.and_then(|own| u16::try_from(u32::from(own)).ok());
    unit.unwrap_or(0).to_le_bytes()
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

fn hidden_attributes(hidden: &Hidden) -> u32 {
    let bits = [
        hidden.header,
        hidden.footer,
        hidden.master_page,
        hidden.border,
        hidden.background,
        hidden.page_number,
    ];
    bits.iter().rev().fold(0, |sum, bit| sum << 1 | u32::from(*bit))
}
