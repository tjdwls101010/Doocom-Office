use crate::record::{Record, TABLE, i32_at, u16_at, u32_at};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    style::{BorderFillId, Wrap},
    table::{Cell, CellAlignment, Sides, Table, TableBreak, TextDirection, Zone},
};

/// 칸의 속성이 목록 머리에서 시작하는 자리
const CELL_AT: usize = 8;
const ZONE_LENGTH: usize = 10;

/// `records`는 표 컨트롤의 레코드 전부이고, `headers`는 칸마다의 목록 머리다. 명세(표 75)의 자리와 같다.
pub fn read<'a>(stream: &[u8], records: &[Record], headers: impl Iterator<Item = &'a [u8]>) -> Option<Table> {
    let data = records.iter().find(|record| record.tag == TABLE)?;
    let data = &stream[data.data.clone()];
    let attributes = u32_at(data, 0)?;
    let rows = u16_at(data, 4)?;
    // 줄마다의 칸 수(2바이트씩)를 건너뛴다. 칸의 자리에서 알 수 있다.
    let tail = 18 + 2 * usize::from(rows);
    let zones = data.get(tail + 4..).unwrap_or_default().as_chunks::<ZONE_LENGTH>().0;
    let zones = zones.iter().take(u16_at(data, tail + 2).unwrap_or(0).into());
    Some(Table {
        rows,
        columns: u16_at(data, 6)?,
        cells: headers.map(cell).collect::<Option<_>>()?,
        spacing: HwpUnit(u16_at(data, 8)?.into()),
        padding: sides(data, 10)?,
        border_fill: border_fill(u16_at(data, tail)?),
        zones: zones.filter_map(|data| zone(data)).collect(),
        // 명세(표 76)는 0과 2를 모두 "나누지 않음"이라 하지만, 한글은 2를 HWPX에 `CELL`로 적는다.
        page_break: match attributes & 3 {
            1 => TableBreak::BetweenCells,
            2 => TableBreak::InsideCells,
            _ => TableBreak::None,
        },
        repeat_header: attributes & 1 << 2 != 0,
        fixed: attributes & 1 << 3 != 0,
    })
}

/// 목록 머리. 명세(표 65)와 달리 글의 방향·줄바꿈·세로 정렬은 속성의 위쪽 16비트에 있고, 칸만의 속성이 그 뒤 2바이트에 있다. 두 형식으로 저장한 문서의 칸 34,360개로 확인했다.
fn cell(data: &[u8]) -> Option<Cell> {
    let list = u32_at(data, 2)?;
    let own = u16_at(data, 6)?;
    Some(Cell {
        column: u16_at(data, CELL_AT)?,
        row: u16_at(data, CELL_AT + 2)?,
        column_span: u16_at(data, CELL_AT + 4)?.max(1),
        row_span: u16_at(data, CELL_AT + 6)?.max(1),
        width: HwpUnit(i32_at(data, CELL_AT + 8)?),
        height: HwpUnit(i32_at(data, CELL_AT + 12)?),
        padding: sides(data, CELL_AT + 16)?,
        own_padding: own & 1 != 0,
        border_fill: border_fill(u16_at(data, CELL_AT + 24)?),
        direction: direction(list),
        wrap: wrap(list),
        vertical_alignment: vertical_alignment(list),
        protected: own & 1 << 1 != 0,
        header: own & 1 << 2 != 0,
        editable: own & 1 << 3 != 0,
    })
}

/// `list`는 목록 머리의 속성이다. 글상자도 같은 자리에 적는다.
pub fn direction(list: u32) -> TextDirection {
    match list >> 16 & 7 {
        1 => TextDirection::Vertical,
        2 => TextDirection::VerticalUpright,
        _ => TextDirection::Horizontal,
    }
}

pub fn wrap(list: u32) -> Wrap {
    match list >> 19 & 3 {
        1 => Wrap::Squeeze,
        2 => Wrap::Overflow,
        _ => Wrap::Break,
    }
}

pub fn vertical_alignment(list: u32) -> CellAlignment {
    match list >> 21 & 3 {
        1 => CellAlignment::Center,
        2 => CellAlignment::Bottom,
        _ => CellAlignment::Top,
    }
}

/// 명세(표 78)는 열이 먼저라 하지만 파일에는 행이 먼저다. 두 형식으로 저장한 문서의 영역 29개가 모두 그렇다.
fn zone(data: &[u8]) -> Option<Zone> {
    Some(Zone {
        first_row: u16_at(data, 0)?,
        first_column: u16_at(data, 2)?,
        last_row: u16_at(data, 4)?,
        last_column: u16_at(data, 6)?,
        border_fill: border_fill(u16_at(data, 8)?),
    })
}

fn sides(data: &[u8], at: usize) -> Option<Sides> {
    let length = |index: usize| Some(HwpUnit(u16_at(data, at + index * 2)?.cast_signed().into()));
    Some(Sides {
        left: length(0)?,
        right: length(1)?,
        top: length(2)?,
        bottom: length(3)?,
    })
}

fn border_fill(id: u16) -> Option<BorderFillId> {
    (id != 0).then_some(BorderFillId(id.into()))
}
