//! 표의 줄과 칸의 자리, 쪽에서 나뉘는 곳. 칸 안의 글은 이미 위에서부터 놓여 있다.

use crate::object::Span;
use doocom_geom::unit::HwpUnit;
use doocom_model::table::{Cell, Sides, Table, TableBreak, TextDirection};
use std::{
    ops::Range,
    sync::{Arc, OnceLock},
};

/// 표가 쪽의 끝에 닿기 전에 비워 두는 길이. 칸의 크기를 고정한 표는 `RESERVE_FIXED`만 비운다.
const RESERVE: HwpUnit = HwpUnit(101);
const RESERVE_FIXED: HwpUnit = HwpUnit(2);
/// 다음 쪽에 따로 놓지 않고 버리는 빈 나머지의 한도. 버린 1259와 놓은 1303 사이에서, 10pt 빈 줄 하나에 기본 안 여백(141씩)을 두른 높이로 정했다.
const EMPTY_ROW: HwpUnit = HwpUnit(1282);

/// 칸 안에서 쪽이 바뀌어도 갈라지지 않는 것 하나: 줄이나 떠 있는 개체
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Piece {
    pub top: HwpUnit,
    pub bottom: HwpUnit,
    /// 나뉜 칸의 맨 위에 올 때 위에 두는 간격
    pub lead: HwpUnit,
    /// 나뉜 칸의 맨 아래에 올 때 아래에 두는 간격
    pub tail: HwpUnit,
    /// 쪽의 끝에서는 넘쳐도 되는 아래쪽. 떠 있는 개체의 바깥 아래 여백이다.
    pub hangs: HwpUnit,
}

/// 글까지 잰 표
#[derive(Debug)]
pub(crate) struct Grid {
    table: Table,
    /// `Table::cells`와 같은 순번
    contents: Vec<Vec<Piece>>,
    /// 줄마다 거기서 시작하는 칸. 표를 쪽마다 떼어 낼 때 그 쪽에 닿는 칸만 본다.
    starting: Vec<Vec<usize>>,
    /// 줄마다 거기서 끝나는 칸. 표를 벗어나는 칸은 마지막 줄에서 끝난다.
    ending: Vec<Vec<usize>>,
    /// 가장 많은 줄을 합친 칸의 줄 수
    longest: usize,
    /// 글을 놓지 않은 표의 줄들의 위쪽 끝. 마지막에 표의 아래쪽 끝을 하나 더 둔다.
    rows: Vec<HwpUnit>,
    columns: Vec<HwpUnit>,
    whole: OnceLock<Fragment>,
}

/// 한 쪽에 놓이는 표의 조각. 길이는 조각의 왼쪽 위에서 잰다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Fragment {
    pub height: HwpUnit,
    pub cells: Vec<CellPart>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CellPart {
    /// `Table::cells`의 순번
    pub cell: usize,
    pub top: HwpUnit,
    pub height: HwpUnit,
    /// 이 조각에 놓이는 글
    pub pieces: Range<usize>,
    /// 칸 안의 자리에서 이것을 빼면 조각 안의 자리다.
    pub origin: HwpUnit,
    pub text_height: HwpUnit,
    /// 앞 쪽에서 이어진 칸
    pub continued: bool,
    /// 다음 쪽으로 이어지는 칸
    pub continues: bool,
    /// 되풀이한 제목 줄
    pub repeated: bool,
}

/// 칸 안에 든 표에서 갈라지지 않는 것 하나. 여러 겹으로 든 표도 있으므로, 갈라질 때만 두는 안 여백을 자리에 넣지 않는다. 넣으면 이웃한 것끼리 겹쳐 가를 곳이 없어진다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Slice {
    pub top: HwpUnit,
    pub bottom: HwpUnit,
    /// 앞에서 갈라지면 위에 두는 안 여백
    pub lead: HwpUnit,
    /// 뒤에서 갈라지면 아래에 두는 안 여백
    pub tail: HwpUnit,
    /// 글 아래에 남은 높이. 쪽의 끝에서는 넘쳐도 되고, 넘친 만큼 버린다.
    pub hangs: HwpUnit,
}

/// 표를 앞에서부터 쪽마다 떼어 낸다.
#[derive(Clone, Debug)]
pub(crate) struct Breaker {
    grid: Arc<Grid>,
    /// 아직 놓지 않은 첫 줄
    row: usize,
    /// 칸마다 이미 놓은 글과 이미 쓴 높이
    placed: Vec<usize>,
    used: Vec<HwpUnit>,
    header: Header,
    began: bool,
}

#[derive(Clone, Copy, Debug)]
struct Header {
    rows: usize,
    height: HwpUnit,
}

impl Slice {
    /// 이것만 놓을 때 차지하는 자리
    pub fn area(self) -> Range<HwpUnit> {
        self.top - self.lead..self.bottom + self.tail
    }
}

impl Grid {
    /// `contents`는 칸마다의 글이다. 세로로 쓴 칸은 비워 준다.
    pub fn new(table: Table, contents: Vec<Vec<Piece>>) -> Self {
        let count = usize::from(table.rows);
        let (mut starting, mut ending) = (vec![vec![]; count], vec![vec![]; count + 1]);
        let mut longest = 1;
        for (index, cell) in table.cells.iter().enumerate() {
            let span = rows_of(cell);
            if span.start < count {
                starting[span.start].push(index);
                ending[span.end.min(count)].push(index);
                longest = longest.max(span.end - span.start);
            }
        }
        let columns = Self::columns(&table);
        let mut grid = Grid {
            table,
            contents,
            starting,
            ending,
            longest,
            rows: vec![],
            columns,
            whole: OnceLock::new(),
        };
        let spans = (0..grid.table.cells.len()).map(|cell| (grid.rows_of(cell), grid.full_height(cell)));
        grid.rows = edges(count, spans, grid.table.spacing);
        grid
    }

    pub fn table(&self) -> &Table {
        &self.table
    }

    /// 나누지 않은 표
    pub fn whole(self: &Arc<Self>) -> &Fragment {
        let everything = HwpUnit(i32::MAX / 2);
        let cut = || Breaker::new(self.clone()).next(everything, true).unwrap_or_default();
        self.whole.get_or_init(cut)
    }

    /// `from`줄 아래에 걸리면서 `to`줄까지에서 시작하는 칸. 표에 적힌 차례다.
    fn touching(&self, from: usize, to: usize) -> Vec<usize> {
        let first = (from + 1).saturating_sub(self.longest);
        let rows = &self.starting[first..(to + 1).min(self.starting.len())];
        let mut cells: Vec<usize> = rows.iter().flatten().copied().collect();
        cells.retain(|cell| self.rows_of(*cell).end > from);
        cells.sort_unstable();
        cells
    }

    /// 칸 안에 든 이 표가 갈라질 수 있는 곳으로 나눈 조각들. 위에서부터이고, 길이는 표의 위 끝에서 잰다. 나누지 않는 표면 비어 있다.
    ///
    /// 성진: 표의 한 줄에 놓인 칸들을 같은 높이에서 가른다. 한글은 칸마다 따로 가른다. 칸이 하나거나 글줄의 높이가 같으면 결과가 같고, 다르면 가를 곳이 준다. 어긋난 문서가 되풀이되면 칸마다의 상태를 두는 쪽으로 바꾼다.
    pub fn slices(&self) -> Vec<Slice> {
        if self.table.page_break == TableBreak::None {
            return vec![];
        }
        let (edges, count) = (self.rows(), usize::from(self.table.rows));
        let mut crossed = vec![false; count + 1];
        for cell in 0..self.table.cells.len() {
            let span = self.rows_of(cell);
            let inside = crossed.iter_mut().take(span.end.min(count)).skip(span.start + 1);
            inside.for_each(|crossed| *crossed = true);
        }
        let mut from = 0;
        let clean = (1..=count).filter(|row| !crossed[*row]);
        let mut out = vec![];
        for row in clean {
            let (top, bottom) = (edges[from] - self.table.spacing, edges[row]);
            out.extend(self.slices_in(from..row, top..bottom, edges));
            from = row;
        }
        out
    }

    /// 합친 칸을 가르지 않는 줄 묶음 하나를, 어느 칸의 글도 가르지 않는 곳에서 나눈다.
    fn slices_in(&self, rows: Range<usize>, whole: Range<HwpUnit>, edges: &[HwpUnit]) -> Vec<Slice> {
        let cells = (0..self.table.cells.len()).filter(|cell| rows.contains(&self.rows_of(*cell).start));
        let mut pieces: Vec<Slice> = vec![];
        if self.table.page_break == TableBreak::InsideCells {
            for cell in cells {
                let padding = padding(&self.table, &self.table.cells[cell]);
                let text = edges[self.rows_of(cell).start] + padding.top;
                pieces.extend(self.contents[cell].iter().map(|piece| Slice {
                    top: text + piece.top,
                    bottom: text + piece.bottom,
                    lead: padding.top + piece.lead,
                    tail: padding.bottom + piece.tail,
                    hangs: piece.hangs,
                }));
            }
        }
        pieces.sort_by_key(|piece| (piece.top, piece.bottom));
        // 겹치는 것들은 함께 간다.
        let mut groups: Vec<Slice> = vec![];
        for piece in pieces {
            match groups.last_mut() {
                Some(last) if piece.top < last.bottom => {
                    if piece.bottom >= last.bottom {
                        (last.bottom, last.tail, last.hangs) = (piece.bottom, piece.tail, piece.hangs);
                    }
                }
                _ => groups.push(piece),
            }
        }
        if groups.len() < 2 {
            return vec![Slice {
                top: whole.start,
                bottom: whole.end,
                lead: HwpUnit::ZERO,
                tail: HwpUnit::ZERO,
                hangs: HwpUnit::ZERO,
            }];
        }
        if let Some(first) = groups.first_mut() {
            (first.top, first.lead) = (whole.start, HwpUnit::ZERO);
        }
        if let Some(last) = groups.last_mut() {
            // 남은 높이는 여백이 아니라 표의 높이라 넘치지 않는다.
            (last.bottom, last.tail, last.hangs) = (whole.end, HwpUnit::ZERO, HwpUnit::ZERO);
        }
        groups
    }

    /// `slices`의 하나나 이어진 여럿을 합친 것만 있는 조각
    pub fn part(&self, own: Slice) -> Fragment {
        let edges = self.rows();
        let area = own.area();
        let part = |cell: usize| {
            let span = self.rows_of(cell);
            let top = edges[span.start];
            let bottom = edges[span.end.min(edges.len() - 1)] - self.table.spacing;
            if bottom <= area.start || top >= area.end {
                return None;
            }
            let text = top + padding(&self.table, &self.table.cells[cell]).top;
            let all = self.contents[cell].iter();
            let before = |edge: HwpUnit| all.clone().take_while(|piece| text + piece.top < edge).count();
            let pieces = before(own.top)..before(own.bottom);
            let (from, to) = (top.max(area.start), bottom.min(area.end));
            Some(CellPart {
                cell,
                top: from - area.start,
                height: to - from,
                origin: self.origin(cell, pieces.start),
                text_height: self.text(cell, pieces.clone()),
                pieces,
                continued: from > top,
                continues: to < bottom,
                repeated: false,
            })
        };
        Fragment {
            height: area.end - area.start,
            cells: (0..self.table.cells.len()).filter_map(part).collect(),
        }
    }

    /// 칸들의 왼쪽 끝. 마지막에 표의 오른쪽 끝을 하나 더 둔다.
    pub fn columns(table: &Table) -> Vec<HwpUnit> {
        let count = usize::from(table.columns);
        let spans = table.cells.iter().map(|cell| {
            let start = usize::from(cell.column);
            (start..start + usize::from(cell.column_span.max(1)), cell.width)
        });
        edges(count, spans, table.spacing)
    }

    /// 칸 하나의 좌우 끝. `columns`는 `Grid::columns`의 것이다.
    pub fn span(columns: &[HwpUnit], start: u16, count: u16, spacing: HwpUnit) -> Span {
        let from = usize::from(start).min(columns.len() - 1);
        let to = (from + usize::from(count.max(1))).min(columns.len() - 1);
        let left = columns[from];
        Span {
            left,
            right: (columns[to] - spacing).max(left),
        }
    }

    /// 이 표의 `Grid::columns`
    pub fn own_columns(&self) -> &[HwpUnit] {
        &self.columns
    }

    /// 줄들의 위쪽 끝. 마지막에 표의 아래쪽 끝을 하나 더 둔다.
    pub fn rows(&self) -> &[HwpUnit] {
        &self.rows
    }

    fn rows_of(&self, cell: usize) -> Range<usize> {
        rows_of(&self.table.cells[cell])
    }

    fn full_height(&self, cell: usize) -> HwpUnit {
        self.height_left(cell, 0, HwpUnit::ZERO)
    }

    /// 이미 `used`만큼 놓은 칸이 더 쓸 높이
    fn height_left(&self, cell: usize, placed: usize, used: HwpUnit) -> HwpUnit {
        let own = self.own_height_left(cell, placed, used);
        let left = self.text(cell, placed..self.contents[cell].len());
        // 글을 다 놓은 칸은 남은 높이만 채운다.
        if self.contents[cell].is_empty() || left == HwpUnit::ZERO && used > HwpUnit::ZERO {
            return own;
        }
        own.max(left + self.around(cell))
    }

    /// 칸에 적힌 높이에서 남은 것. 앞 쪽에 글을 하나도 놓지 못한 칸은 다음 쪽에서 온전한 높이로 다시 시작한다.
    fn own_height_left(&self, cell: usize, placed: usize, used: HwpUnit) -> HwpUnit {
        let own = &self.table.cells[cell];
        let restarts = own.row_span <= 1 && placed == 0 && !self.contents[cell].is_empty();
        let used = if restarts { HwpUnit::ZERO } else { used };
        (own.height - used).max(HwpUnit::ZERO)
    }

    /// 칸의 위아래 안 여백
    fn around(&self, cell: usize) -> HwpUnit {
        let padding = padding(&self.table, &self.table.cells[cell]);
        padding.top + padding.bottom
    }

    /// 이 글들만 놓았을 때의 높이
    fn text(&self, cell: usize, pieces: Range<usize>) -> HwpUnit {
        let origin = self.origin(cell, pieces.start);
        let pieces = self.contents[cell][pieces].iter();
        let bottoms = pieces.map(|piece| piece.bottom + piece.tail - origin);
        bottoms.fold(HwpUnit::ZERO, HwpUnit::max)
    }

    fn origin(&self, cell: usize, first: usize) -> HwpUnit {
        let first = self.contents[cell].get(first);
        first.map_or(HwpUnit::ZERO, |piece| piece.top - piece.lead)
    }

    /// `room`에 들어가는 마지막 글의 다음
    fn fitting(&self, cell: usize, from: usize, room: HwpUnit) -> usize {
        let (origin, around) = (self.origin(cell, from), self.around(cell));
        let rest = self.contents[cell][from..].iter();
        from + rest
            .take_while(|piece| piece.bottom - piece.hangs + piece.tail - origin + around <= room)
            .count()
    }
}

fn rows_of(cell: &Cell) -> Range<usize> {
    let start = usize::from(cell.row);
    start..start + usize::from(cell.row_span.max(1))
}

/// 칸이 실제로 쓰는 안 여백. 깨진 값처럼 적힌 음수는 0으로 본다.
pub(crate) fn padding(table: &Table, cell: &Cell) -> Sides {
    let sides = if cell.own_padding { cell.padding } else { table.padding };
    let at_least_zero = |side: HwpUnit| side.max(HwpUnit::ZERO);
    Sides {
        left: at_least_zero(sides.left),
        right: at_least_zero(sides.right),
        top: at_least_zero(sides.top),
        bottom: at_least_zero(sides.bottom),
    }
}

/// 규칙 "표의 경계": 줄(칸)의 경계는 거기서 끝나는 칸들 가운데 가장 먼 끝이다. 그래서 합친 칸이 모자라면 마지막 줄이 커진다.
fn edges(count: usize, spans: impl Iterator<Item = (Range<usize>, HwpUnit)>, spacing: HwpUnit) -> Vec<HwpUnit> {
    let mut ending: Vec<Vec<(usize, HwpUnit)>> = vec![vec![]; count + 1];
    for (span, size) in spans {
        if span.start < count {
            ending[span.end.min(count)].push((span.start, size.max(HwpUnit::ZERO)));
        }
    }
    let mut edges = vec![spacing];
    for ending in &ending[1..] {
        let empty = edges[edges.len() - 1] + spacing;
        let ends = ending.iter().map(|(start, size)| edges[*start] + *size + spacing);
        let edge = ends.fold(empty, HwpUnit::max);
        edges.push(edge);
    }
    edges
}

impl Breaker {
    pub fn new(grid: Arc<Grid>) -> Self {
        let table = &grid.table;
        let is_header = |row: &usize| {
            let covers = |cell: &Cell| {
                let start = usize::from(cell.row);
                cell.header && (start..start + usize::from(cell.row_span.max(1))).contains(row)
            };
            table.cells.iter().any(covers)
        };
        let rows = match table.repeat_header {
            true => (0..usize::from(table.rows)).take_while(is_header).count(),
            false => 0,
        };
        let height = if rows == 0 {
            HwpUnit::ZERO
        } else {
            grid.rows()[rows] - table.spacing
        };
        let cells = table.cells.len();
        Breaker {
            grid,
            row: 0,
            placed: vec![0; cells],
            used: vec![HwpUnit::ZERO; cells],
            header: Header { rows, height },
            began: false,
        }
    }

    pub fn finished(&self) -> bool {
        self.row >= usize::from(self.grid.table.rows)
    }

    /// `room`에 들어가는 만큼 떼어 낸다. 지금 자리에는 아무것도 놓을 수 없어 다음 쪽으로 가야 하면 `None`이다. `whole_page`면 비어 있는 쪽이라, 들어가지 않아도 놓는다.
    pub fn next(&mut self, room: HwpUnit, whole_page: bool) -> Option<Fragment> {
        let grid = self.grid.clone();
        let table = &grid.table;
        let count = usize::from(table.rows);
        let reserve = if table.fixed { RESERVE_FIXED } else { RESERVE };
        let mut room = room - reserve;
        let repeats = self.began && self.row >= self.header.rows && self.header.height < room;
        let base = if repeats { self.header.height } else { HwpUnit::ZERO };
        room -= base;

        let first_row = self.row;
        let start_of = |cell: usize| grid.rows_of(cell).start.saturating_sub(first_row);
        let end_of = |cell: usize| grid.rows_of(cell).end.min(count) - first_row;
        let last = count - first_row;
        // 들어가지 않는 첫 줄까지만 센다. 긴 표에서 쪽마다 남은 줄을 모두 세면 줄 수의 제곱만큼 걸린다.
        let mut edges = vec![table.spacing];
        while edges.len() <= last && edges[edges.len() - 1] <= room {
            edges.push(self.edge_after(&edges));
        }
        // 통째로 들어가는 줄의 수
        let mut whole = edges[1..].iter().take_while(|end| **end <= room).count();

        if whole < last && table.page_break == TableBreak::None && !whole_page {
            return None;
        }
        let mut fragment = Fragment::default();
        if whole == last || table.page_break == TableBreak::None {
            self.take_all(&mut fragment, &mut edges, base);
            return Some(self.finish(fragment, base + edges[last], last, repeats));
        }

        let live = grid.touching(first_row, first_row + whole);
        // 걸린 줄에 있는 칸마다 어디까지 들어가는가
        let crossing: Vec<usize> = live
            .iter()
            .copied()
            .filter(|cell| start_of(*cell) <= whole && whole < end_of(*cell))
            .collect();
        let mut cut: Vec<usize> = crossing
            .iter()
            .map(|cell| {
                self.grid
                    .fitting(*cell, self.placed[*cell], room - edges[start_of(*cell)])
            })
            .collect();
        let advances = |cut: &[usize]| {
            let mut cells = crossing.iter().zip(cut);
            cells.any(|(cell, end)| start_of(*cell) == whole && *end > self.placed[*cell])
        };
        let already_open = crossing.iter().any(|cell| start_of(*cell) < whole);
        let mut splits =
            table.page_break == TableBreak::InsideCells && room > edges[whole] && (advances(&cut) || already_open);
        if !splits && whole == 0 {
            if !whole_page {
                return None;
            }
            // 빈 쪽에도 들어가지 않는 줄은 억지로 자른다.
            splits = true;
            if crossing.iter().zip(&cut).all(|(cell, end)| *end == self.placed[*cell]) {
                for (cell, end) in crossing.iter().zip(&mut cut) {
                    *end = (*end + 1).min(self.grid.contents[*cell].len());
                }
            }
        }

        if !splits {
            if table.page_break == TableBreak::BetweenCells {
                // 합친 칸도 가르지 않는 경계까지 되돌아간다. 그런 곳이 없으면 그 자리에서 나눈다.
                let clean = |row: &usize| !live.iter().any(|cell| start_of(*cell) < *row && *row < end_of(*cell));
                whole = (1..=whole).rev().find(clean).unwrap_or(whole);
            }
            let bottom = edges[whole] - table.spacing;
            for cell in live.iter().copied().filter(|cell| start_of(*cell) < whole) {
                let top = edges[start_of(cell)];
                if end_of(cell) <= whole {
                    let end = self.grid.contents[cell].len();
                    self.place(
                        &mut fragment,
                        cell,
                        end,
                        base,
                        top..edges[end_of(cell)] - table.spacing,
                        true,
                    );
                } else {
                    let end = self.grid.fitting(cell, self.placed[cell], bottom - top);
                    self.place(&mut fragment, cell, end, base, top..bottom, false);
                }
            }
            return Some(self.finish(fragment, base + edges[whole], whole, repeats));
        }

        let mut bottom = edges[whole];
        for (cell, end) in crossing.iter().zip(&cut) {
            let top = edges[start_of(*cell)];
            let left = self.grid.own_height_left(*cell, self.placed[*cell], self.used[*cell]);
            // 칸에 적힌 높이가 남은 자리보다 크면 쪽 끝까지 채운다.
            let here = room - top;
            let pieces = self.placed[*cell]..*end;
            let hangs = pieces
                .clone()
                .next_back()
                .map_or(HwpUnit::ZERO, |last| grid.contents[*cell][last].hangs);
            let text = match pieces.is_empty() {
                true => HwpUnit::ZERO,
                false => self.grid.text(*cell, pieces) + self.grid.around(*cell),
            };
            // 넘쳐도 되는 만큼은 쪽 끝에서 자른다.
            let text = if text > here { (text - hangs).max(here) } else { text };
            bottom = bottom.max(top + if left > here { here } else { left.max(text) });
        }
        // 규칙 "빈 나머지": 걸린 줄에서 끝나는 칸들의 글을 다 놓았거나 칸이 비어 있고, 그 줄에 적힌 높이의 나머지가 `EMPTY_ROW`보다 크지 않으면 버린다. 더 크면 빈 조각이 다음 쪽에 놓인다.
        let used_up = crossing
            .iter()
            .zip(&cut)
            .filter(|(cell, _)| end_of(**cell) == whole + 1)
            .all(|(cell, end)| {
                let used = bottom - edges[start_of(*cell)];
                let left = grid.own_height_left(*cell, self.placed[*cell], self.used[*cell]) - used;
                let texts = &grid.contents[*cell];
                *end == texts.len() && left <= EMPTY_ROW
            });
        // 앞의 줄을 하나라도 놓으면 견줄 것이 없다.
        let state = |own: &Self| -> Vec<_> { live.iter().map(|cell| (own.placed[*cell], own.used[*cell])).collect() };
        let before = (whole == 0).then(|| state(self));
        self.take_rows(&mut fragment, &live, whole, &edges, base);
        for (cell, end) in crossing.iter().zip(&cut) {
            let complete = used_up && end_of(*cell) == whole + 1;
            self.place(
                &mut fragment,
                *cell,
                *end,
                base,
                edges[start_of(*cell)]..bottom,
                complete,
            );
        }
        if used_up {
            return Some(self.finish(fragment, base + bottom + table.spacing, whole + 1, repeats));
        }
        if before.is_some_and(|before| before == state(self)) {
            // 자리가 없어 아무것도 줄지 않았다. 남은 것을 모두 놓아 끝낸다.
            let mut rest = Fragment::default();
            self.take_all(&mut rest, &mut edges, base);
            return Some(self.finish(rest, base + edges[last], last, repeats));
        }
        Some(self.finish(fragment, base + bottom + table.spacing, whole, repeats))
    }

    /// 규칙 "표의 경계"로 다음 줄의 끝을 셈한다. `edges`는 `self.row`부터의 앞 줄들이다.
    fn edge_after(&self, edges: &[HwpUnit]) -> HwpUnit {
        let (grid, spacing) = (&self.grid, self.grid.table.spacing);
        let empty = edges[edges.len() - 1] + spacing;
        let ending = grid.ending[self.row + edges.len()].iter().map(|cell| {
            let start = grid.rows_of(*cell).start.saturating_sub(self.row);
            let height = grid.height_left(*cell, self.placed[*cell], self.used[*cell]);
            edges[start] + height.max(HwpUnit::ZERO) + spacing
        });
        ending.fold(empty, HwpUnit::max)
    }

    /// 남은 줄을 모두 놓는다. `edges`도 끝까지 채운다.
    fn take_all(&mut self, fragment: &mut Fragment, edges: &mut Vec<HwpUnit>, base: HwpUnit) {
        let count = usize::from(self.grid.table.rows);
        let last = count - self.row;
        while edges.len() <= last {
            edges.push(self.edge_after(edges));
        }
        let live = self.grid.touching(self.row, count);
        self.take_rows(fragment, &live, last, edges, base);
    }

    /// 앞의 `rows`줄 안에서 끝나는 칸을 끝까지 놓는다.
    fn take_rows(&mut self, fragment: &mut Fragment, live: &[usize], rows: usize, edges: &[HwpUnit], base: HwpUnit) {
        let count = usize::from(self.grid.table.rows);
        for cell in live.iter().copied() {
            let span = self.grid.rows_of(cell);
            let (start, end) = (span.start.saturating_sub(self.row), span.end.min(count) - self.row);
            if end <= rows {
                let bottom = edges[end] - self.grid.table.spacing;
                let all = self.grid.contents[cell].len();
                self.place(fragment, cell, all, base, edges[start]..bottom, true);
            }
        }
    }

    fn place(
        &mut self,
        fragment: &mut Fragment,
        cell: usize,
        end: usize,
        base: HwpUnit,
        area: Range<HwpUnit>,
        complete: bool,
    ) {
        let pieces = self.placed[cell]..end;
        fragment.cells.push(CellPart {
            cell,
            top: base + area.start,
            height: area.end - area.start,
            origin: self.grid.origin(cell, pieces.start),
            text_height: self.grid.text(cell, pieces.clone()),
            pieces,
            continued: self.used[cell] > HwpUnit::ZERO,
            continues: !complete,
            repeated: false,
        });
        self.placed[cell] = end;
        if !complete {
            self.used[cell] += area.end - area.start;
        }
    }

    fn finish(&mut self, mut fragment: Fragment, height: HwpUnit, rows: usize, repeats: bool) -> Fragment {
        self.row += rows;
        self.began = true;
        fragment.height = height;
        if repeats {
            let edges = self.grid.rows();
            for cell in self.grid.touching(0, self.header.rows.saturating_sub(1)) {
                let span = self.grid.rows_of(cell);
                if span.end > self.header.rows {
                    continue;
                }
                let pieces = 0..self.grid.contents[cell].len();
                fragment.cells.push(CellPart {
                    cell,
                    top: edges[span.start],
                    height: edges[span.end] - self.grid.table.spacing - edges[span.start],
                    origin: self.grid.origin(cell, 0),
                    text_height: self.grid.text(cell, pieces.clone()),
                    pieces,
                    continued: false,
                    continues: false,
                    repeated: true,
                });
            }
        }
        fragment
    }
}

/// 글이 칸을 키우는가. 세로로 쓴 칸은 글이 길어도 커지지 않는다.
pub(crate) fn grows(cell: &Cell) -> bool {
    cell.direction == TextDirection::Horizontal
}
