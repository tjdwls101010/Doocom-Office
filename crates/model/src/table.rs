//! 표의 틀. 칸 안의 글은 `Control::lists`에 있다.

use crate::style::{BorderFillId, Wrap};
use doocom_geom::unit::HwpUnit;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub rows: u16,
    pub columns: u16,
    /// `Control::lists`의 앞에서부터 같은 순번으로 짝이 맞는다. 왼쪽 위에서 오른쪽으로, 줄마다 아래로 놓인다.
    pub cells: Vec<Cell>,
    /// 칸 사이의 틈
    pub spacing: HwpUnit,
    /// 칸이 따로 정하지 않았을 때의 안 여백
    pub padding: Sides,
    pub border_fill: Option<BorderFillId>,
    /// 칸의 테두리 위에 덮어 쓰는 영역의 테두리
    pub zones: Vec<Zone>,
    pub page_break: TableBreak,
    /// 쪽이 바뀌면 제목 줄을 되풀이한다.
    pub repeat_header: bool,
    /// 글이 늘어도 칸의 크기를 바꾸지 않는다.
    pub fixed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sides {
    pub left: HwpUnit,
    pub right: HwpUnit,
    pub top: HwpUnit,
    pub bottom: HwpUnit,
}

/// 표가 쪽을 넘을 때
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableBreak {
    /// 나누지 않는다.
    None,
    /// 걸린 칸을 통째로 다음 쪽으로 보낸다.
    BetweenCells,
    /// 걸린 칸의 글을 줄 단위로 나눈다.
    #[default]
    InsideCells,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// 왼쪽 위 자리. 0부터 센다.
    pub row: u16,
    pub column: u16,
    /// 합친 칸이 차지하는 줄과 칸의 수
    pub row_span: u16,
    pub column_span: u16,
    pub width: HwpUnit,
    pub height: HwpUnit,
    /// `own_padding`일 때만 쓴다. 아니면 표의 것을 따른다.
    pub padding: Sides,
    pub own_padding: bool,
    pub border_fill: Option<BorderFillId>,
    pub vertical_alignment: CellAlignment,
    pub wrap: Wrap,
    pub direction: TextDirection,
    pub header: bool,
    pub protected: bool,
    /// 양식 모드에서 고칠 수 있다.
    pub editable: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellAlignment {
    #[default]
    Top,
    Center,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextDirection {
    #[default]
    Horizontal,
    /// 세로로 쓰고 영문은 눕힌다.
    Vertical,
    /// 세로로 쓰고 영문도 세운다.
    VerticalUpright,
}

/// 두 칸을 모서리로 하는 네모. 끝 칸도 든다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zone {
    pub first_row: u16,
    pub first_column: u16,
    pub last_row: u16,
    pub last_column: u16,
    pub border_fill: Option<BorderFillId>,
}

impl Table {
    /// `(row, column)`을 덮는 칸의 순번. 합친 칸은 덮는 자리 어디로 불러도 같은 칸이다.
    pub fn cell_at(&self, row: u16, column: u16) -> Option<usize> {
        let covers = |start: u16, span: u16, at: u16| at >= start && at - start < span.max(1);
        self.cells
            .iter()
            .position(|cell| covers(cell.row, cell.row_span, row) && covers(cell.column, cell.column_span, column))
    }
}
