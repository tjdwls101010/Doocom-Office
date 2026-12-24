//! 구역 정의와 그 하위 레코드. 모자라는 값은 기본값으로 둔다.

use crate::{
    docinfo,
    frame::{short_length, sides},
    record::{CTRL_HEADER, FOOTNOTE_SHAPE, PAGE_BORDER_FILL, PAGE_DEF, Record, i32_at, u16_at, u32_at, words},
    setting::number_format,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::PageSetup,
    number::{MasterPage, MasterPages, Pages},
    paragraph::Setting,
    section_setup::{
        BackgroundArea, Binding, BorderBase, FirstPage, NoteLineLength, NoteNumbering, NotePlace, NoteShape,
        PageBorder, PageBorders, SectionSetup, Shown, StartNumbers,
    },
    style::{BorderFillId, NumberingId},
    table::TextDirection,
};

/// 용지 설정에서 용지 방향과 제본이 든 속성의 순번(4바이트씩)
const PAGE_ATTRIBUTES: usize = 9;

/// 쪽 번호를 어떻게 시작하는지의 갈래가 생긴 뒤의 구역 정의 길이. 갈래를 쓰지 않는 옛 판의 것은 38바이트다.
const WITH_START_KIND: usize = 47;

/// 구역의 용지, 개요 번호, 나머지 설정
pub fn read(bytes: &[u8], records: &[Record]) -> (PageSetup, Option<NumberingId>, SectionSetup) {
    let is_definition = |record: &Record| record.tag == CTRL_HEADER && bytes[record.data.clone()].starts_with(b"dces");
    let Some(at) = records.iter().position(is_definition) else {
        return Default::default();
    };
    let data = &bytes[records[at].data.clone()];
    let below = records[at + 1..].iter();
    let below = below.take_while(|record| record.level > records[at].level);
    let own = below.filter(|record| record.level == records[at].level + 1);
    let of = |tag: u16| own.clone().filter(move |record| record.tag == tag);
    let of = |tag: u16| of(tag).map(|record| &bytes[record.data.clone()]);
    let page = of(PAGE_DEF).next().map_or(vec![], words);
    let page_attributes = page.get(PAGE_ATTRIBUTES).copied().unwrap_or(0);
    let mut notes = of(FOOTNOTE_SHAPE);
    let mut borders = of(PAGE_BORDER_FILL).map(border);

    let defaults = SectionSetup::default();
    let attributes = u32_at(data, 4).unwrap_or(0);
    let bit = |at: u32| attributes & 1 << at != 0;
    let shown = |only: u32, hidden: u32| match (bit(only), bit(hidden)) {
        (true, _) => Shown::OnlyFirst,
        (_, true) => Shown::ExceptFirst,
        _ => Shown::EveryPage,
    };
    let positive = |at: usize| u16_at(data, at).filter(|value| *value != 0);
    let outline = positive(18).map(|id| NumberingId(id.into()));
    let setup = SectionSetup {
        landscape: page_attributes & 1 != 0,
        binding: match page_attributes >> 1 & 3 {
            1 => Binding::Facing,
            2 => Binding::Top,
            _ => Binding::Left,
        },
        starts_on: match attributes >> 20 & 3 {
            1 => Pages::Even,
            2 => Pages::Odd,
            _ => Pages::Every,
        },
        start_numbers: StartNumbers {
            // 갈래가 3(직접 정함)이 아니면 한글은 적힌 번호를 쓰지 않는다. 갈래가 없던 옛 판의 짧은 레코드는 번호가 있으면 쓴다.
            page: positive(20).filter(|_| attributes >> 20 & 3 == 3 || data.len() < WITH_START_KIND),
            figure: positive(22),
            table: positive(24),
            equation: positive(26),
        },
        first_page: FirstPage {
            hide_header: bit(0),
            hide_footer: bit(1),
            hide_master_page: bit(2),
            hide_page_number: bit(5),
            border: shown(8, 3),
            background: shown(9, 4),
        },
        hide_empty_lines: bit(19),
        line_grid: positive(10).map(|length| HwpUnit(length.into())),
        character_grid: positive(12).map(|length| HwpUnit(length.into())),
        column_gap: u16_at(data, 8).map_or(defaults.column_gap, |_| short_length(data, 8)),
        default_tab: i32_at(data, 14).map_or(defaults.default_tab, docinfo::measure),
        direction: match attributes >> 16 & 7 {
            1 => TextDirection::Vertical,
            2 => TextDirection::VerticalUpright,
            _ => TextDirection::Horizontal,
        },
        footnotes: notes.next().map_or(defaults.footnotes, |data| note(data, false)),
        endnotes: notes.next().map_or(defaults.endnotes, |data| note(data, true)),
        // 양쪽, 짝수, 홀수의 차례다.
        borders: PageBorders {
            every: borders.next(),
            even: borders.next(),
            odd: borders.next(),
        },
    };
    (page_setup(&page), outline, setup)
}

fn page_setup(values: &[u32]) -> PageSetup {
    let [
        width,
        height,
        left,
        right,
        top,
        bottom,
        header,
        footer,
        gutter,
        attributes,
        ..,
    ] = *values
    else {
        return PageSetup::default();
    };
    let length = |value: u32| HwpUnit(value.cast_signed());
    // 용지 방향이 "넓게"면 적힌 크기를 돌려 쓴다.
    let turned = attributes & 1 != 0;
    let (width, height) = if turned { (height, width) } else { (width, height) };
    PageSetup {
        width: length(width),
        height: length(height),
        left: length(left),
        right: length(right),
        top: length(top),
        bottom: length(bottom),
        header: length(header),
        footer: length(footer),
        gutter: length(gutter),
    }
}

/// 명세(표 133)는 구분선 길이를 2바이트라 하지만 파일에는 4바이트다. 그래서 뒤의 것들이 2바이트씩 밀린다.
fn note(data: &[u8], endnotes: bool) -> NoteShape {
    let attributes = u32_at(data, 0).unwrap_or(0);
    NoteShape {
        // 번호의 꼴은 아래 8비트이고 위 첨자는 12번 비트다.
        format: number_format(attributes & 0xFF | attributes >> 4 & 0x100, data, 4),
        start: u16_at(data, 10).unwrap_or(1),
        line_length: line_length(i32_at(data, 12).unwrap_or(0)),
        above_line: short_length(data, 16),
        below_line: short_length(data, 18),
        between_notes: short_length(data, 20),
        line: data.get(22..).and_then(docinfo::line),
        numbering: match attributes >> 10 & 3 {
            1 => NoteNumbering::EachSection,
            2 => NoteNumbering::EachPage,
            _ => NoteNumbering::Continuous,
        },
        place: match (endnotes, attributes >> 8 & 3) {
            (false, 1) => NotePlace::AcrossColumns,
            (false, 2) => NotePlace::RightmostColumn,
            (false, _) => NotePlace::EachColumn,
            (true, 1) => NotePlace::SectionEnd,
            (true, _) => NotePlace::DocumentEnd,
        },
        beneath_text: attributes & 1 << 13 != 0,
    }
}

/// 음수는 한글의 선택 상자에 있는 길이다: 5cm, 2cm, 단의 1/3, 단. 5cm는 한글 PDF에 그려진 선으로 확인했다.
fn line_length(value: i32) -> NoteLineLength {
    match value {
        -1 => NoteLineLength::Length(NoteLineLength::FIVE_CENTIMETERS),
        -2 => NoteLineLength::Length(NoteLineLength::TWO_CENTIMETERS),
        -3 => NoteLineLength::ThirdOfColumn,
        -4 => NoteLineLength::Column,
        length => NoteLineLength::Length(HwpUnit(length.max(0))),
    }
}

/// 속성의 위쪽 비트에는 뜻 없는 값이 남아 있기도 하다.
fn border(data: &[u8]) -> PageBorder {
    let attributes = u32_at(data, 0).unwrap_or(0);
    let border_fill = u16_at(data, 12).filter(|id| *id != 0);
    PageBorder {
        border_fill: border_fill.map(|id| BorderFillId(id.into())),
        // 명세는 1이 종이 기준이라 하지만 한글은 1이면 본문에서 잰다.
        from: if attributes & 1 != 0 {
            BorderBase::Body
        } else {
            BorderBase::Paper
        },
        margin: sides(data, 4),
        around_header: attributes & 1 << 1 != 0,
        around_footer: attributes & 1 << 2 != 0,
        background: match attributes >> 3 & 3 {
            1 => BackgroundArea::Page,
            2 => BackgroundArea::Border,
            _ => BackgroundArea::Paper,
        },
    }
}

/// 구역 끝에 따로 있는 바탕쪽의 목록 머리에서 쓰이는 쪽의 자리. 3은 마지막 쪽이고 4부터는 1쪽부터의 번호다. 명세에는 없고 `exam_science.hwp`와 `exam_kor`의 두 형식에서 확인했다.
const MASTER_PLACE: usize = 18;
const LAST_PAGE: u16 = 3;
/// 겹쳐 놓는다는 표시. `two-sections-2020`의 두 형식에서 확인했다. 본문의 앞에 놓는다는 표시는 켜진 문서를 보지 못해 자리를 모른다.
const MASTER_OVERLAPS: usize = 22;

/// 구역 정의에 딸린 바탕쪽들이 쓰이는 쪽. 구역 정의의 29~31비트가 양쪽, 짝수 쪽, 홀수 쪽의 것이 있다는 표시이고 목록도 그 차례다. 표시와 목록의 수가 맞지 않으면 알 수 없다.
pub fn master_pages<'a>(definition: &[u8], headers: impl Iterator<Item = &'a [u8]>) -> Option<Setting> {
    let attributes = u32_at(definition, 4).unwrap_or(0);
    let kinds = [
        (29, MasterPages::Every),
        (30, MasterPages::Even),
        (31, MasterPages::Odd),
    ];
    let mut plain = kinds.into_iter().filter(|(bit, _)| attributes & 1 << bit != 0);
    let mut masters = vec![];
    for header in headers {
        let pages = match u16_at(header, MASTER_PLACE) {
            Some(LAST_PAGE) => MasterPages::Last,
            Some(place) if place > LAST_PAGE => MasterPages::At(place - LAST_PAGE),
            _ => plain.next()?.1,
        };
        masters.push(MasterPage {
            pages,
            overlaps: u16_at(header, MASTER_OVERLAPS) == Some(1),
            in_front: false,
        });
    }
    (!masters.is_empty() && plain.next().is_none()).then_some(Setting::MasterPages(masters))
}
