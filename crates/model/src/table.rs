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
    /// 라벨 문서로 만든 표면 그 용지의 규격
    pub label: Option<Label>,
}

/// 라벨 용지. 한글은 표를 다시 만들 때 쓰려고 적어 두고 조판에는 쓰지 않는다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Label {
    pub top: HwpUnit,
    pub left: HwpUnit,
    pub width: HwpUnit,
    pub height: HwpUnit,
    pub column_gap: HwpUnit,
    pub row_gap: HwpUnit,
    pub columns: i32,
    pub rows: i32,
    pub landscape: bool,
    pub page_width: HwpUnit,
    pub page_height: HwpUnit,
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
    /// 누름틀처럼 부르는 칸의 필드 이름
    pub name: String,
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

/// 표에서 네모로 이어진 칸들. 줄과 칸은 0부터 세고, `bottom`과 `right`는 들지 않는다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub top: u16,
    pub left: u16,
    pub bottom: u16,
    pub right: u16,
}

impl Cell {
    /// 이 칸이 덮는 자리
    pub fn block(&self) -> Block {
        Block {
            top: self.row,
            left: self.column,
            bottom: self.row.saturating_add(self.row_span.max(1)),
            right: self.column.saturating_add(self.column_span.max(1)),
        }
    }
}

impl Block {
    pub fn covers(&self, other: &Block) -> bool {
        self.top <= other.top && self.left <= other.left && self.bottom >= other.bottom && self.right >= other.right
    }

    fn meets(&self, other: &Block) -> bool {
        self.top < other.bottom && other.top < self.bottom && self.left < other.right && other.left < self.right
    }

    fn with(&self, other: &Block) -> Block {
        Block {
            top: self.top.min(other.top),
            left: self.left.min(other.left),
            bottom: self.bottom.max(other.bottom),
            right: self.right.max(other.right),
        }
    }
}

impl Table {
    pub fn whole(&self) -> Block {
        Block {
            top: 0,
            left: 0,
            bottom: self.rows,
            right: self.columns,
        }
    }

    /// 두 칸을 모두 품는 가장 작은 네모. 합친 칸이 걸치면 그 칸을 가르지 않도록 넓힌다. 없는 칸이면 `None`이다.
    pub fn block_of(&self, a: usize, b: usize) -> Option<Block> {
        let block = self.cells.get(a)?.block().with(&self.cells.get(b)?.block());
        Some(self.widened(block))
    }

    /// 걸친 칸을 모두 품을 때까지 넓힌 네모
    pub fn widened(&self, mut block: Block) -> Block {
        loop {
            let crossing = self.cells.iter().map(Cell::block);
            let crossing = crossing.filter(|cell| block.meets(cell));
            let wider = crossing.fold(block, |block, cell| block.with(&cell));
            if wider == block {
                return block;
            }
            block = wider;
        }
    }

    /// 네모에 온전히 든 칸들의 순번
    pub fn cells_in(&self, block: Block) -> impl Iterator<Item = usize> + '_ {
        let inside = move |(_, cell): &(usize, &Cell)| block.covers(&cell.block());
        self.cells.iter().enumerate().filter(inside).map(|(at, _)| at)
    }
}
