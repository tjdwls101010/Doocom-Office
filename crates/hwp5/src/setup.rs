//! 구역 정의와 그 하위 레코드. 모자라는 값은 기본값으로 둔다.

use crate::{
    codes::{Bits, Codes, set},
    docinfo,
    frame::{short, short_length, sides, sides_bytes},
    patch,
    record::{CTRL_HEADER, FOOTNOTE_SHAPE, PAGE_BORDER_FILL, PAGE_DEF, Record, i32_at, u16_at, u32_at, words},
    setting::{PAGE_KINDS, decorations, number_format},
    table::{DIRECTIONS, border_code, border_fill},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::PageSetup,
    number::MasterPages,
    section_setup::{
        BackgroundArea, Binding, BorderBase, FirstPage, NoteLineLength, NoteNumbering, NotePlace, NoteShape,
        PageBorder, PageBorders, SectionSetup, Shown, StartNumbers,
    },
    style::NumberingId,
};

/// 컨트롤 머리에 거꾸로 적힌 이름
pub const NAME: &[u8; 4] = b"dces";

// 구역 정의에서, 이름부터 센 자리(명세 표 129)
const ATTRIBUTES_AT: usize = 4;
const COLUMN_GAP_AT: usize = 8;
const LINE_GRID_AT: usize = 10;
const CHARACTER_GRID_AT: usize = 12;
const DEFAULT_TAB_AT: usize = 14;
const OUTLINE_AT: usize = 18;
const PAGE_NUMBER_AT: usize = 20;
const FIGURE_NUMBER_AT: usize = 22;
const TABLE_NUMBER_AT: usize = 24;
const EQUATION_NUMBER_AT: usize = 26;
const DEFINITION_LENGTH: usize = 47;
// 속성(명세 표 130)
const HIDE_HEADER: Bits = Bits::one(0);
const HIDE_FOOTER: Bits = Bits::one(1);
const HIDE_MASTER_PAGE: Bits = Bits::one(2);
const HIDE_PAGE_NUMBER: Bits = Bits::one(5);
/// 첫 쪽에 감추는 비트와 첫 쪽에만 보이는 비트
const BORDER_SHOWN: (Bits, Bits) = (Bits::one(3), Bits::one(8));
const BACKGROUND_SHOWN: (Bits, Bits) = (Bits::one(4), Bits::one(9));
const DIRECTION: Bits = Bits(16, 3);
const HIDE_EMPTY_LINES: Bits = Bits::one(19);
/// 3은 번호를 직접 정한 것이고 그 번호는 `start_numbers`에 있다.
const STARTS_ON: Bits = Bits(20, 2);
/// 양쪽, 짝수 쪽, 홀수 쪽의 바탕쪽이 있다는 표시. 있는 것의 목록이 이 차례로 놓인다. 명세에는 없고, 바탕쪽이 있는 구역 80개와 HWPX의 짝에서 확인했다.
const MASTER_PAGES: [(Bits, MasterPages); 3] = [
    (Bits::one(29), MasterPages::Every),
    (Bits::one(30), MasterPages::Even),
    (Bits::one(31), MasterPages::Odd),
];

/// 용지 설정에서 용지 방향과 제본이 든 속성의 순번(4바이트씩)
const PAGE_ATTRIBUTES: usize = 9;
const PAGE_WORDS: usize = 10;
const LANDSCAPE: Bits = Bits::one(0);
const BINDING: Bits = Bits(1, 2);
const BINDINGS: Codes<Binding> = Codes(&[(0, Binding::Left), (1, Binding::Facing), (2, Binding::Top)]);

/// 쪽 번호를 어떻게 시작하는지의 갈래가 생긴 뒤의 구역 정의 길이. 갈래를 쓰지 않는 옛 판의 것은 38바이트다.
const WITH_START_KIND: usize = 47;
/// 시작하는 갈래 가운데 번호를 직접 정한 것
const OWN_NUMBER: u32 = 3;

// 각주와 미주의 모양. 명세(표 133)는 구분선 길이를 2바이트라 하지만 파일에는 4바이트다. 그래서 뒤의 것들이 2바이트씩 밀린다.
const DECORATIONS_AT: usize = 4;
const START_AT: usize = 10;
const LINE_LENGTH_AT: usize = 12;
const ABOVE_LINE_AT: usize = 16;
const BELOW_LINE_AT: usize = 18;
const BETWEEN_NOTES_AT: usize = 20;
const LINE_AT: usize = 22;
const NUMBER_KIND: Bits = Bits(0, 8);
const PLACE: Bits = Bits(8, 2);
const NUMBERING: Bits = Bits(10, 2);
const SUPERSCRIPT: Bits = Bits::one(12);
const BENEATH_TEXT: Bits = Bits::one(13);
const NUMBERINGS: Codes<NoteNumbering> = Codes(&[
    (0, NoteNumbering::Continuous),
    (1, NoteNumbering::EachSection),
    (2, NoteNumbering::EachPage),
]);
const FOOTNOTE_PLACES: Codes<NotePlace> = Codes(&[
    (0, NotePlace::EachColumn),
    (1, NotePlace::AcrossColumns),
    (2, NotePlace::RightmostColumn),
]);
const ENDNOTE_PLACES: Codes<NotePlace> = Codes(&[(0, NotePlace::DocumentEnd), (1, NotePlace::SectionEnd)]);

// 쪽 테두리
const BORDER_MARGIN_AT: usize = 4;
const BORDER_FILL_AT: usize = 12;
const FROM: Bits = Bits::one(0);
const AROUND_HEADER: Bits = Bits::one(1);
const AROUND_FOOTER: Bits = Bits::one(2);
const BACKGROUND: Bits = Bits(3, 2);
/// 명세는 1이 종이 기준이라 하지만 한글은 1이면 본문에서 잰다.
const BASES: Codes<BorderBase> = Codes(&[(0, BorderBase::Paper), (1, BorderBase::Body)]);
const BACKGROUNDS: Codes<BackgroundArea> = Codes(&[
    (0, BackgroundArea::Paper),
    (1, BackgroundArea::Page),
    (2, BackgroundArea::Border),
]);
/// 정하지 않은 쪽 테두리의 자리에 한글이 적는 것. 테두리가 없다.
const NO_BORDER: PageBorder = PageBorder {
    border_fill: None,
    from: BorderBase::Body,
    margin: doocom_model::table::Sides {
        left: HwpUnit(1417),
        right: HwpUnit(1417),
        top: HwpUnit(1417),
        bottom: HwpUnit(1417),
    },
    around_header: false,
    around_footer: false,
    background: BackgroundArea::Paper,
};

/// 구역 정의가 정하는 것 전부
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Definition {
    pub page: PageSetup,
    pub outline: Option<NumberingId>,
    pub setup: SectionSetup,
}

/// `records`에서 처음 나오는 구역 정의
pub fn read(bytes: &[u8], records: &[Record]) -> Definition {
    let is_definition = |record: &Record| record.tag == CTRL_HEADER && bytes[record.data.clone()].starts_with(NAME);
    let Some(at) = records.iter().position(is_definition) else {
        return Definition::default();
    };
    let data = &bytes[records[at].data.clone()];
    let below = records[at + 1..].iter();
    let below = below.take_while(|record| record.level > records[at].level);
    let own = below.filter(|record| record.level == records[at].level + 1);
    let of = |tag: u16| own.clone().filter(move |record| record.tag == tag);
    let of = |tag: u16| of(tag).map(|record| &bytes[record.data.clone()]);
    let mut notes = of(FOOTNOTE_SHAPE);
    let mut borders = of(PAGE_BORDER_FILL).map(border);
    let (outline, mut setup) = read_definition(data);
    let (page, landscape, binding) = of(PAGE_DEF).next().map(read_page).unwrap_or_default();
    (setup.landscape, setup.binding) = (landscape, binding);
    setup.footnotes = notes.next().map_or(setup.footnotes, |data| note(data, false));
    setup.endnotes = notes.next().map_or(setup.endnotes, |data| note(data, true));
    // 양쪽, 짝수, 홀수의 차례다.
    setup.borders = PageBorders {
        every: borders.next(),
        even: borders.next(),
        odd: borders.next(),
    };
    Definition { page, outline, setup }
}

/// 구역 정의의 머리만 읽는다.
fn read_definition(data: &[u8]) -> (Option<NumberingId>, SectionSetup) {
    let defaults = SectionSetup::default();
    let attributes = u32_at(data, ATTRIBUTES_AT).unwrap_or(0);
    let shown = |(hidden, only): (Bits, Bits)| match (only.is_set(attributes), hidden.is_set(attributes)) {
        (true, _) => Shown::OnlyFirst,
        (_, true) => Shown::ExceptFirst,
        _ => Shown::EveryPage,
    };
    let positive = |at: usize| u16_at(data, at).filter(|value| *value != 0);
    let outline = positive(OUTLINE_AT).map(|id| NumberingId(id.into()));
    let setup = SectionSetup {
        starts_on: PAGE_KINDS.read(STARTS_ON.of(attributes)).unwrap_or_default(),
        start_numbers: StartNumbers {
            // 직접 정한 것이 아니면 한글은 적힌 번호를 쓰지 않는다. 갈래가 없던 옛 판의 짧은 레코드는 번호가 있으면 쓴다.
            page: positive(PAGE_NUMBER_AT)
                .filter(|_| STARTS_ON.of(attributes) == OWN_NUMBER || data.len() < WITH_START_KIND),
            figure: positive(FIGURE_NUMBER_AT),
            table: positive(TABLE_NUMBER_AT),
            equation: positive(EQUATION_NUMBER_AT),
        },
        first_page: FirstPage {
            hide_header: HIDE_HEADER.is_set(attributes),
            hide_footer: HIDE_FOOTER.is_set(attributes),
            hide_master_page: HIDE_MASTER_PAGE.is_set(attributes),
            hide_page_number: HIDE_PAGE_NUMBER.is_set(attributes),
            border: shown(BORDER_SHOWN),
            background: shown(BACKGROUND_SHOWN),
        },
        hide_empty_lines: HIDE_EMPTY_LINES.is_set(attributes),
        line_grid: positive(LINE_GRID_AT).map(|length| HwpUnit(length.into())),
        character_grid: positive(CHARACTER_GRID_AT).map(|length| HwpUnit(length.into())),
        column_gap: u16_at(data, COLUMN_GAP_AT).map_or(defaults.column_gap, |_| short_length(data, COLUMN_GAP_AT)),
        default_tab: i32_at(data, DEFAULT_TAB_AT).map_or(defaults.default_tab, docinfo::measure),
        direction: DIRECTIONS.read(DIRECTION.of(attributes)).unwrap_or_default(),
        ..defaults
    };
    (outline, setup)
}

fn definition_bytes((outline, setup): &(Option<NumberingId>, SectionSetup)) -> Vec<u8> {
    let shown = |(hidden, only): (Bits, Bits), shown: Shown| {
        only.put(shown == Shown::OnlyFirst) | hidden.put(shown == Shown::ExceptFirst)
    };
    let first = setup.first_page;
    let attributes = HIDE_HEADER.put(first.hide_header)
        | HIDE_FOOTER.put(first.hide_footer)
        | HIDE_MASTER_PAGE.put(first.hide_master_page)
        | HIDE_PAGE_NUMBER.put(first.hide_page_number)
        | shown(BORDER_SHOWN, first.border)
        | shown(BACKGROUND_SHOWN, first.background)
        | DIRECTION.put(DIRECTIONS.code(setup.direction))
        | HIDE_EMPTY_LINES.put(setup.hide_empty_lines)
        | STARTS_ON.put(match setup.start_numbers.page {
            Some(_) => OWN_NUMBER,
            None => PAGE_KINDS.code(setup.starts_on),
        });
    let mut out = vec![0; DEFINITION_LENGTH];
    set(&mut out, 0, NAME);
    set(&mut out, ATTRIBUTES_AT, &attributes.to_le_bytes());
    set(&mut out, COLUMN_GAP_AT, &short(setup.column_gap));
    set(
        &mut out,
        DEFAULT_TAB_AT,
        &docinfo::measure_code(setup.default_tab).to_le_bytes(),
    );
    let grid = |grid: Option<HwpUnit>| grid.map_or(0, |length| u16::try_from(length.0).unwrap_or(u16::MAX));
    let outline = outline.and_then(|id| u16::try_from(id.0).ok());
    for (at, value) in [
        (LINE_GRID_AT, grid(setup.line_grid)),
        (CHARACTER_GRID_AT, grid(setup.character_grid)),
        (OUTLINE_AT, outline.unwrap_or(0)),
        (PAGE_NUMBER_AT, setup.start_numbers.page.unwrap_or(0)),
        (FIGURE_NUMBER_AT, setup.start_numbers.figure.unwrap_or(0)),
        (TABLE_NUMBER_AT, setup.start_numbers.table.unwrap_or(0)),
        (EQUATION_NUMBER_AT, setup.start_numbers.equation.unwrap_or(0)),
    ] {
        set(&mut out, at, &value.to_le_bytes());
    }
    out
}

/// 구역 정의의 목록들이 쓰이는 쪽. 양쪽, 짝수 쪽, 홀수 쪽의 것만이다.
pub fn master_pages(data: &[u8]) -> impl Iterator<Item = MasterPages> {
    let attributes = u32_at(data, ATTRIBUTES_AT).unwrap_or(0);
    let own = MASTER_PAGES.into_iter().filter(move |(bit, _)| bit.is_set(attributes));
    own.map(|(_, pages)| pages)
}

/// 구역 정의에 딸린 바탕쪽의 표시를 `masters`대로 고친다.
pub fn mark_master_pages(definition: &mut Vec<u8>, masters: &[MasterPages]) {
    let mut attributes = u32_at(definition, ATTRIBUTES_AT).unwrap_or(0);
    for (bit, pages) in MASTER_PAGES {
        attributes &= !bit.put(true);
        attributes |= bit.put(masters.contains(&pages));
    }
    set(definition, ATTRIBUTES_AT, &attributes.to_le_bytes());
}

/// 원본의 구역 정의와 그 하위 레코드(태그와 내용), 그리고 거기에 적힌 뜻
pub struct Original<'a> {
    pub own: Definition,
    pub header: &'a [u8],
    pub below: Vec<(u16, &'a [u8])>,
}

/// 구역 정의의 머리와, 용지·주석 모양·쪽 테두리의 레코드. 한글은 언제나 여섯을 이 차례로 적는다.
pub fn write(new: &Definition, original: Option<&Original>, lost: &mut Vec<String>) -> (Vec<u8>, Vec<(u16, Vec<u8>)>) {
    fn raw<'a>(original: Option<&Original<'a>>, tag: u16, index: usize) -> Option<&'a [u8]> {
        let mut own = original?.below.iter().filter(|(known, _)| *known == tag);
        own.nth(index).map(|(_, data)| *data)
    }
    let old = original.map(|original| &original.own);
    let head = |own: &Definition| {
        // 하위 레코드에 적히는 것은 견주지 않는다.
        let defaults = SectionSetup::default();
        let setup = SectionSetup {
            landscape: defaults.landscape,
            binding: defaults.binding,
            footnotes: defaults.footnotes,
            endnotes: defaults.endnotes,
            borders: defaults.borders,
            ..own.setup
        };
        (own.outline, setup)
    };
    let old_head = old.map(head);
    let mut raw_header = original.map(|own| own.header.to_vec());
    // 직접 정했다는 갈래와 번호는 둘이 함께 있어야 뜻이 있다. 하나만 남아 있던 것은 시작 쪽을 바꿀 때 치운다.
    let start = |own: &Definition| (own.setup.starts_on, own.setup.start_numbers.page);
    if let (Some(raw), Some(was)) = (&mut raw_header, old)
        && was.setup.start_numbers.page.is_none()
        && start(was) != start(new)
        && raw.len() >= PAGE_NUMBER_AT + 2
    {
        set(raw, PAGE_NUMBER_AT, &[0; 2]);
        if let Some(attributes) = u32_at(raw, ATTRIBUTES_AT).filter(|own| STARTS_ON.of(*own) == OWN_NUMBER) {
            let attributes = attributes & !STARTS_ON.put(OWN_NUMBER);
            set(raw, ATTRIBUTES_AT, &attributes.to_le_bytes());
        }
    }
    let header = patch::settled(
        raw_header.as_deref().zip(old_head.as_ref()),
        &head(new),
        definition_bytes,
        |data| Some(read_definition(data)),
        lost,
    );
    let page = |own: &Definition| (own.page, own.setup.landscape, own.setup.binding);
    let old_page = old.map(page);
    let page = patch::settled(
        raw(original, PAGE_DEF, 0).zip(old_page.as_ref()),
        &page(new),
        page_bytes,
        |data| Some(read_page(data)),
        lost,
    );
    let mut below = vec![(PAGE_DEF, page)];
    let notes = |own: &Definition| [own.setup.footnotes, own.setup.endnotes];
    for (index, own) in notes(new).iter().enumerate() {
        let endnotes = index == 1;
        let old = old.map(|old| notes(old)[index]);
        // 선이 없을 때 남아 있는 굵기와 색은 뜻이 없다. 선을 그으면 덮는다.
        let mut raw = raw(original, FOOTNOTE_SHAPE, index).map(<[u8]>::to_vec);
        if let (Some(raw), Some(NoteShape { line: None, .. }), Some(_)) = (&mut raw, old, own.line) {
            let bare = docinfo::line_bytes(None);
            raw.iter_mut()
                .skip(LINE_AT)
                .zip(bare)
                .for_each(|(own, bare)| *own = bare);
        }
        let data = patch::settled(
            raw.as_deref().zip(old.as_ref()),
            own,
            |own| note_bytes(own, endnotes),
            |data| Some(note(data, endnotes)),
            lost,
        );
        below.push((FOOTNOTE_SHAPE, data));
    }
    let borders = |own: &Definition| {
        let PageBorders { every, even, odd } = own.setup.borders;
        [every, even, odd].map(|own| own.unwrap_or(NO_BORDER))
    };
    for (index, own) in borders(new).iter().enumerate() {
        let old = old.map(|old| borders(old)[index]);
        let data = patch::settled(
            raw(original, PAGE_BORDER_FILL, index).zip(old.as_ref()),
            own,
            border_bytes,
            |data| Some(border(data)),
            lost,
        );
        below.push((PAGE_BORDER_FILL, data));
    }
    (header, below)
}

/// 모두 적으면 같은 뜻이 되는 것. 정하지 않은 쪽 테두리는 테두리가 없는 것으로 적힌다.
pub fn as_written(own: &Definition) -> Definition {
    let PageBorders { every, even, odd } = own.setup.borders;
    let [every, even, odd] = [every, even, odd].map(|own| Some(own.unwrap_or(NO_BORDER)));
    let mut own = own.clone();
    own.setup.borders = PageBorders { every, even, odd };
    own
}

/// 용지와 용지 방향과 제본
fn read_page(data: &[u8]) -> (PageSetup, bool, Binding) {
    let values = words(data);
    let attributes = values.get(PAGE_ATTRIBUTES).copied().unwrap_or(0);
    let binding = BINDINGS.read(BINDING.of(attributes)).unwrap_or_default();
    (page_setup(&values), LANDSCAPE.is_set(attributes), binding)
}

fn page_bytes((page, landscape, binding): &(PageSetup, bool, Binding)) -> Vec<u8> {
    let PageSetup {
        width,
        height,
        left,
        right,
        top,
        bottom,
        header,
        footer,
        gutter,
    } = *page;
    // 용지 방향이 "넓게"면 돌리기 전의 크기를 적는다.
    let (width, height) = if *landscape { (height, width) } else { (width, height) };
    let lengths = [width, height, left, right, top, bottom, header, footer, gutter];
    let mut out: Vec<u8> = lengths.iter().flat_map(|length| length.0.to_le_bytes()).collect();
    let attributes = LANDSCAPE.put(*landscape) | BINDING.put(BINDINGS.code(*binding));
    out.extend(attributes.to_le_bytes());
    debug_assert_eq!(out.len(), PAGE_WORDS * 4);
    out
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

fn note(data: &[u8], endnotes: bool) -> NoteShape {
    let attributes = u32_at(data, 0).unwrap_or(0);
    let kind = NUMBER_KIND.of(attributes) | u32::from(SUPERSCRIPT.is_set(attributes)) << 8;
    let place = PLACE.of(attributes);
    NoteShape {
        format: number_format(kind, data, DECORATIONS_AT),
        start: u16_at(data, START_AT).unwrap_or(1),
        line_length: line_length(i32_at(data, LINE_LENGTH_AT).unwrap_or(0)),
        above_line: short_length(data, ABOVE_LINE_AT),
        below_line: short_length(data, BELOW_LINE_AT),
        between_notes: short_length(data, BETWEEN_NOTES_AT),
        line: data.get(LINE_AT..).and_then(docinfo::line),
        numbering: NUMBERINGS.read(NUMBERING.of(attributes)).unwrap_or_default(),
        place: if endnotes {
            ENDNOTE_PLACES.read(place).unwrap_or(NotePlace::DocumentEnd)
        } else {
            FOOTNOTE_PLACES.read(place).unwrap_or(NotePlace::EachColumn)
        },
        beneath_text: BENEATH_TEXT.is_set(attributes),
    }
}

fn note_bytes(own: &NoteShape, endnotes: bool) -> Vec<u8> {
    let places = if endnotes { &ENDNOTE_PLACES } else { &FOOTNOTE_PLACES };
    let attributes = NUMBER_KIND.put(own.format.number_kind)
        | PLACE.put(places.code(own.place))
        | NUMBERING.put(NUMBERINGS.code(own.numbering))
        | SUPERSCRIPT.put(own.format.superscript)
        | BENEATH_TEXT.put(own.beneath_text);
    let mut out = Vec::from(attributes.to_le_bytes());
    set(&mut out, DECORATIONS_AT, &decorations(own.format));
    set(&mut out, START_AT, &own.start.to_le_bytes());
    set(
        &mut out,
        LINE_LENGTH_AT,
        &line_length_code(own.line_length).to_le_bytes(),
    );
    set(&mut out, ABOVE_LINE_AT, &short(own.above_line));
    set(&mut out, BELOW_LINE_AT, &short(own.below_line));
    set(&mut out, BETWEEN_NOTES_AT, &short(own.between_notes));
    set(&mut out, LINE_AT, &docinfo::line_bytes(own.line));
    out
}

/// 한글의 선택 상자에 있는 길이는 음수로 적힌다: 5cm, 2cm, 단의 1/3, 단. 5cm는 한글 PDF에 그려진 선으로 확인했다.
const LINE_LENGTHS: [(i32, NoteLineLength); 4] = [
    (-1, NoteLineLength::Length(NoteLineLength::FIVE_CENTIMETERS)),
    (-2, NoteLineLength::Length(NoteLineLength::TWO_CENTIMETERS)),
    (-3, NoteLineLength::ThirdOfColumn),
    (-4, NoteLineLength::Column),
];

fn line_length(value: i32) -> NoteLineLength {
    let known = LINE_LENGTHS.iter().find(|(code, _)| *code == value);
    known.map_or(NoteLineLength::Length(HwpUnit(value.max(0))), |(_, length)| *length)
}

fn line_length_code(length: NoteLineLength) -> i32 {
    let known = LINE_LENGTHS.iter().find(|(_, own)| *own == length);
    match (known, length) {
        (Some((code, _)), _) => *code,
        (None, NoteLineLength::Length(length)) => length.0,
        (None, _) => 0,
    }
}

/// 속성의 위쪽 비트에는 뜻 없는 값이 남아 있기도 하다.
fn border(data: &[u8]) -> PageBorder {
    let attributes = u32_at(data, 0).unwrap_or(0);
    PageBorder {
        border_fill: u16_at(data, BORDER_FILL_AT).and_then(border_fill),
        from: BASES.read(FROM.of(attributes)).unwrap_or_default(),
        margin: sides(data, BORDER_MARGIN_AT),
        around_header: AROUND_HEADER.is_set(attributes),
        around_footer: AROUND_FOOTER.is_set(attributes),
        background: BACKGROUNDS.read(BACKGROUND.of(attributes)).unwrap_or_default(),
    }
}

fn border_bytes(own: &PageBorder) -> Vec<u8> {
    let attributes = FROM.put(BASES.code(own.from))
        | AROUND_HEADER.put(own.around_header)
        | AROUND_FOOTER.put(own.around_footer)
        | BACKGROUND.put(BACKGROUNDS.code(own.background));
    let mut out = Vec::from(attributes.to_le_bytes());
    set(&mut out, BORDER_MARGIN_AT, &sides_bytes(own.margin));
    set(&mut out, BORDER_FILL_AT, &border_code(own.border_fill));
    out
}
