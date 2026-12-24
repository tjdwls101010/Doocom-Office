//! 표 레코드와 칸의 목록 머리

use crate::{
    codes::{Bits, Codes, set},
    frame::{sides as read_sides, sides_bytes},
    patch,
    record::{Record, TABLE, i32_at, u16_at, u32_at},
    shape::below,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    style::{BorderFillId, Wrap},
    table::{Cell, CellAlignment, Table, TableBreak, TextDirection, Zone},
};

// 표 레코드(명세 표 75)
const ROWS_AT: usize = 4;
const COLUMNS_AT: usize = 6;
const SPACING_AT: usize = 8;
const PADDING_AT: usize = 10;
/// 줄마다의 칸 수(2바이트씩). 그 뒤가 테두리, 영역의 수, 영역이다.
const COUNTS_AT: usize = 18;
const ZONE_LENGTH: usize = 10;
const PAGE_BREAK: Bits = Bits(0, 2);
const REPEAT_HEADER: Bits = Bits::one(2);
const FIXED: Bits = Bits::one(3);
/// 명세(표 76)는 0과 2를 모두 "나누지 않음"이라 하지만, 한글은 2를 HWPX에 `CELL`로 적는다.
const PAGE_BREAKS: Codes<TableBreak> = Codes(&[
    (0, TableBreak::None),
    (1, TableBreak::BetweenCells),
    (2, TableBreak::InsideCells),
]);

// 목록 머리. 명세(표 65)와 달리 글의 방향·줄바꿈·세로 정렬은 속성의 위쪽 16비트에 있고, 칸만의 속성이 그 뒤 2바이트에 있다. 두 형식으로 저장한 문서의 칸 34,360개로 확인했다.
const LIST_AT: usize = 2;
const DIRECTION: Bits = Bits(16, 3);
const LINE_WRAP: Bits = Bits(19, 2);
const VERTICAL_ALIGNMENT: Bits = Bits(21, 2);
pub const DIRECTIONS: Codes<TextDirection> = Codes(&[
    (0, TextDirection::Horizontal),
    (1, TextDirection::Vertical),
    (2, TextDirection::VerticalUpright),
]);
const WRAPS: Codes<Wrap> = Codes(&[(0, Wrap::Break), (1, Wrap::Squeeze), (2, Wrap::Overflow)]);
const ALIGNMENTS: Codes<CellAlignment> = Codes(&[
    (0, CellAlignment::Top),
    (1, CellAlignment::Center),
    (2, CellAlignment::Bottom),
]);
const OWN_AT: usize = 6;
const OWN_PADDING: Bits = Bits::one(0);
const PROTECTED: Bits = Bits::one(1);
const HEADER: Bits = Bits::one(2);
const EDITABLE: Bits = Bits::one(3);
// 칸의 자리(명세 표 80)
const COLUMN_AT: usize = 8;
const ROW_AT: usize = 10;
const COLUMN_SPAN_AT: usize = 12;
const ROW_SPAN_AT: usize = 14;
const WIDTH_AT: usize = 16;
const HEIGHT_AT: usize = 20;
const CELL_PADDING_AT: usize = 24;
const BORDER_FILL_AT: usize = 32;
/// 글이 들어가는 너비. 칸 446,000여 개에서 99.6%가 칸의 너비와 같다.
const TEXT_WIDTH_AT: usize = 34;
const CELL_LENGTH: usize = 47;

/// 글이 놓이는 방향, 줄바꿈, 세로 정렬. 칸과 글상자의 목록 머리가 같은 자리에 적는다.
pub type Placed = (TextDirection, Wrap, CellAlignment);

/// `records`는 표 컨트롤의 레코드 전부이고, `headers`는 칸마다의 목록 머리다.
pub fn read<'a>(stream: &[u8], records: &[Record], headers: impl Iterator<Item = &'a [u8]>) -> Option<Table> {
    // 표 레코드보다 앞에 있는 캡션에도 표가 들 수 있다. 그 표의 레코드는 수준이 더 깊다.
    let own = below(records).find(|part| part[0].tag == TABLE)?;
    let cells = headers.map(read_cell).collect::<Option<_>>()?;
    read_record(&stream[own[0].data.clone()], cells)
}

pub fn read_record(data: &[u8], cells: Vec<Cell>) -> Option<Table> {
    let attributes = u32_at(data, 0)?;
    let rows = u16_at(data, ROWS_AT)?;
    let tail = COUNTS_AT + 2 * usize::from(rows);
    let zones = data.get(tail + 4..).unwrap_or_default().as_chunks::<ZONE_LENGTH>().0;
    let zones = zones.iter().take(u16_at(data, tail + 2).unwrap_or(0).into());
    let border_fill = border_fill(u16_at(data, tail)?);
    Some(Table {
        rows,
        columns: u16_at(data, COLUMNS_AT)?,
        cells,
        spacing: HwpUnit(u16_at(data, SPACING_AT)?.into()),
        padding: read_sides(data, PADDING_AT),
        border_fill,
        zones: zones.filter_map(|data| zone(data)).collect(),
        page_break: PAGE_BREAKS.read(PAGE_BREAK.of(attributes)).unwrap_or(TableBreak::None),
        repeat_header: REPEAT_HEADER.is_set(attributes),
        fixed: FIXED.is_set(attributes),
    })
}

/// 표 레코드. 줄마다의 칸 수부터는 모두 아는 값이라 새로 적고, 그 앞의 모르는 비트는 원본에서 옮긴다.
pub fn rewrite(old: Option<(&[u8], &Table)>, new: &Table, lost: &mut Vec<String>) -> Vec<u8> {
    let after = write(new);
    let Some((raw, was)) = old else { return after };
    if raw.len() < COUNTS_AT || write(was)[COUNTS_AT..] == after[COUNTS_AT..] {
        let read = |data: &[u8]| read_record(data, new.cells.clone());
        return patch::settled(Some((raw, was)), new, write, read, lost);
    }
    let head = |table: &Table| write(table)[..COUNTS_AT].to_vec();
    let read = |data: &[u8]| read_record(&[data, &after[COUNTS_AT..]].concat(), new.cells.clone());
    let mut out = patch::settled(Some((&raw[..COUNTS_AT], was)), new, head, read, lost);
    out.extend(&after[COUNTS_AT..]);
    out
}

pub fn write(table: &Table) -> Vec<u8> {
    let attributes = PAGE_BREAK.put(PAGE_BREAKS.code(table.page_break))
        | REPEAT_HEADER.put(table.repeat_header)
        | FIXED.put(table.fixed);
    let mut out = Vec::from(attributes.to_le_bytes());
    set(&mut out, ROWS_AT, &table.rows.to_le_bytes());
    set(&mut out, COLUMNS_AT, &table.columns.to_le_bytes());
    let spacing = table.spacing.0.clamp(0, u16::MAX.into()) as u16;
    set(&mut out, SPACING_AT, &spacing.to_le_bytes());
    set(&mut out, PADDING_AT, &sides_bytes(table.padding));
    // 명세는 이 자리를 "Row Size"라고만 한다. 줄마다 그 줄에서 시작하는 칸의 수다.
    let mut counts = vec![0u16; table.rows.into()];
    for cell in &table.cells {
        if let Some(count) = counts.get_mut(usize::from(cell.row)) {
            *count += 1;
        }
    }
    out.extend(counts.iter().flat_map(|count| count.to_le_bytes()));
    out.extend(border_code(table.border_fill));
    let zones = &table.zones[..table.zones.len().min(u16::MAX.into())];
    out.extend((zones.len() as u16).to_le_bytes());
    for zone in zones {
        // 명세(표 78)는 열이 먼저라 하지만 파일에는 행이 먼저다. 두 형식으로 저장한 문서의 영역 29개가 모두 그렇다.
        for at in [zone.first_row, zone.first_column, zone.last_row, zone.last_column] {
            out.extend(at.to_le_bytes());
        }
        out.extend(border_code(zone.border_fill));
    }
    out
}

pub fn read_cell(data: &[u8]) -> Option<Cell> {
    let own = u32::from(u16_at(data, OWN_AT)?);
    let (direction, wrap, vertical_alignment) = placed(data);
    let border_fill = border_fill(u16_at(data, BORDER_FILL_AT)?);
    Some(Cell {
        column: u16_at(data, COLUMN_AT)?,
        row: u16_at(data, ROW_AT)?,
        column_span: u16_at(data, COLUMN_SPAN_AT)?.max(1),
        row_span: u16_at(data, ROW_SPAN_AT)?.max(1),
        width: HwpUnit(i32_at(data, WIDTH_AT)?),
        height: HwpUnit(i32_at(data, HEIGHT_AT)?),
        padding: read_sides(data, CELL_PADDING_AT),
        own_padding: OWN_PADDING.is_set(own),
        border_fill,
        direction,
        wrap,
        vertical_alignment,
        protected: PROTECTED.is_set(own),
        header: HEADER.is_set(own),
        editable: EDITABLE.is_set(own),
    })
}

/// 칸의 목록 머리. 문단의 수는 비워 둔다.
pub fn write_cell(cell: &Cell) -> Vec<u8> {
    let mut out = vec![0; CELL_LENGTH];
    put_placed(&mut out, (cell.direction, cell.wrap, cell.vertical_alignment));
    let own = OWN_PADDING.put(cell.own_padding)
        | PROTECTED.put(cell.protected)
        | HEADER.put(cell.header)
        | EDITABLE.put(cell.editable);
    for (at, value) in [
        (OWN_AT, own as u16),
        (COLUMN_AT, cell.column),
        (ROW_AT, cell.row),
        (COLUMN_SPAN_AT, cell.column_span),
        (ROW_SPAN_AT, cell.row_span),
    ] {
        set(&mut out, at, &value.to_le_bytes());
    }
    for (at, length) in [
        (WIDTH_AT, cell.width),
        (HEIGHT_AT, cell.height),
        (TEXT_WIDTH_AT, cell.width),
    ] {
        set(&mut out, at, &length.0.to_le_bytes());
    }
    set(&mut out, CELL_PADDING_AT, &sides_bytes(cell.padding));
    set(&mut out, BORDER_FILL_AT, &border_code(cell.border_fill));
    out
}

/// `data`는 목록 머리다.
pub fn placed(data: &[u8]) -> Placed {
    let attributes = u32_at(data, LIST_AT).unwrap_or(0);
    (
        DIRECTIONS.read(DIRECTION.of(attributes)).unwrap_or_default(),
        WRAPS.read(LINE_WRAP.of(attributes)).unwrap_or_default(),
        ALIGNMENTS.read(VERTICAL_ALIGNMENT.of(attributes)).unwrap_or_default(),
    )
}

pub fn put_placed(data: &mut Vec<u8>, (direction, wrap, alignment): Placed) {
    let attributes = DIRECTION.put(DIRECTIONS.code(direction))
        | LINE_WRAP.put(WRAPS.code(wrap))
        | VERTICAL_ALIGNMENT.put(ALIGNMENTS.code(alignment));
    set(data, LIST_AT, &attributes.to_le_bytes());
}

fn zone(data: &[u8]) -> Option<Zone> {
    Some(Zone {
        first_row: u16_at(data, 0)?,
        first_column: u16_at(data, 2)?,
        last_row: u16_at(data, 4)?,
        last_column: u16_at(data, 6)?,
        border_fill: border_fill(u16_at(data, 8)?),
    })
}

/// 0은 테두리가 없는 것이다.
pub fn border_fill(id: u16) -> Option<BorderFillId> {
    (id != 0).then_some(BorderFillId(id.into()))
}

pub fn border_code(id: Option<BorderFillId>) -> [u8; 2] {
    let id = id.and_then(|id| u16::try_from(id.0).ok());
    id.unwrap_or(0).to_le_bytes()
}
