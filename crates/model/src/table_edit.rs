//! 표의 줄과 칸을 고친다. 칸과 그 글은 늘 함께 움직이고, 끝나면 칸들이 표를 빈틈도 겹침도 없이 덮는다.
//!
//! 줄에 하는 일과 칸에 하는 일은 같다. 줄에 하는 것만 만들고, 칸에 할 때는 표를 뒤집어 같은 일을 하고 다시 뒤집는다.

use crate::{
    frame::Extent,
    paragraph::{Control, List, ListRole, Paragraph},
    step::ListPlace,
    table::{Block, Cell, Table, Zone},
    validate::{CellPlace, tiling_problem},
};
use doocom_geom::unit::HwpUnit;
use std::{ops::Range, sync::Arc};

/// 고치는 동안의 표
pub struct TableEdit {
    table: Table,
    cells: Vec<Held>,
}

/// 표를 고치지 못한 까닭
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TableError {
    /// 이 표나 이 인자로는 할 수 없는 일
    Refused(String),
    /// 고친 표의 칸이 맞물리지 않는다. 고치는 코드의 결함이다.
    Broken(String),
}

impl From<String> for TableError {
    fn from(reason: String) -> Self {
        TableError::Refused(reason)
    }
}

/// 칸 하나와 그 글
struct Held {
    cell: Cell,
    paragraphs: Vec<Arc<Paragraph>>,
    /// 여기 모인 옛 칸들의 순번과, 그 칸의 글 앞에 놓인 문단의 수. 새 칸이면 비어 있다.
    from: Vec<(usize, usize)>,
    /// 합치면서 빈 문단을 버린 옛 칸들의 순번. 남은 칸의 글 끝으로 옮긴다.
    dropped: Vec<usize>,
}

impl Table {
    /// 줄이나 칸을 끼워 만들 수 있는 가장 큰 표
    pub const MOST_ROWS: u16 = 5000;
    pub const MOST_COLUMNS: u16 = 250;
    /// 줄이거나 나눌 때 남겨야 하는 줄의 높이와 칸의 너비(1mm)
    pub const LEAST: HwpUnit = HwpUnit(283);

    /// 칸마다의 너비. 합친 칸이 끝나는 곳만 아는 칸은 0이다.
    pub fn column_widths(&self) -> Vec<HwpUnit> {
        sizes(
            self.columns,
            self.spacing,
            self.cells
                .iter()
                .map(|cell| (cell.column, cell.column_span, cell.width)),
        )
    }

    /// 줄마다의 높이. 글이 넘쳐 늘어난 것은 들지 않는다.
    pub fn row_heights(&self) -> Vec<HwpUnit> {
        sizes(
            self.rows,
            self.spacing,
            self.cells.iter().map(|cell| (cell.row, cell.row_span, cell.height)),
        )
    }

    /// 칸들이 표를 빈틈없이 덮지 않으면 그 까닭
    pub fn problem(&self) -> Option<String> {
        let place = |cell: &Cell| CellPlace {
            row: cell.row.into(),
            column: cell.column.into(),
            row_span: cell.row_span.into(),
            column_span: cell.column_span.into(),
        };
        let cells: Vec<_> = self.cells.iter().map(place).collect();
        tiling_problem(self.rows.into(), self.columns.into(), &cells)
    }
}

/// 규칙 "표의 경계": 경계는 거기서 끝나는 칸들 가운데 가장 먼 끝이다.
fn sizes(count: u16, spacing: HwpUnit, spans: impl Iterator<Item = (u16, u16, HwpUnit)>) -> Vec<HwpUnit> {
    let count = usize::from(count);
    let mut ending: Vec<Vec<(usize, HwpUnit)>> = vec![vec![]; count + 1];
    for (start, span, size) in spans {
        let (start, end) = (usize::from(start), usize::from(start) + usize::from(span.max(1)));
        if start < count {
            ending[end.min(count)].push((start, size.max(HwpUnit::ZERO)));
        }
    }
    let mut edges = vec![HwpUnit::ZERO];
    for ending in &ending[1..] {
        let empty = edges[edges.len() - 1] + spacing;
        let ends = ending.iter().map(|(start, size)| edges[*start] + *size + spacing);
        edges.push(ends.fold(empty, HwpUnit::max));
    }
    edges.windows(2).map(|pair| pair[1] - pair[0] - spacing).collect()
}

fn total(sizes: &[HwpUnit], spacing: HwpUnit) -> HwpUnit {
    let gaps = sizes.len().saturating_sub(1) as i32;
    sizes.iter().copied().sum::<HwpUnit>() + HwpUnit(spacing.0.saturating_mul(gaps))
}

fn range(from: u16, to: u16) -> Range<usize> {
    usize::from(from)..usize::from(to)
}

impl Control {
    /// 표를 고치고 옛 목록들이 간 곳을 돌려준다. 실패하면 아무것도 바뀌지 않는다. 개체의 크기는 표가 커지거나 작아진 만큼 바뀐다.
    pub fn edit_table(
        &mut self,
        edit: impl FnOnce(&mut TableEdit) -> Result<(), String>,
    ) -> Result<Vec<ListPlace>, TableError> {
        let table = self.table.as_deref().ok_or_else(|| "표가 아니다".to_owned())?;
        if let Some(problem) = table.problem() {
            return Err(format!("칸의 위치가 손상된 표라 줄과 칸을 편집할 수 없다: {problem}").into());
        }
        let count = table.cells.len();
        let are_cells = |lists: &[List]| lists.iter().all(|list| list.role == ListRole::Cell);
        if !self.lists.get(..count).is_some_and(are_cells) {
            return Err("칸의 글을 모두 읽을 수 없는 표라 줄과 칸을 편집할 수 없다"
                .to_owned()
                .into());
        }
        let mut own = TableEdit::of(table, &self.lists[..count]);
        edit(&mut own)?;
        let before = (table.column_widths(), table.row_heights());
        let (table, lists, mut places) = own.finish(count)?;
        let moved = |rest: usize| ListPlace::At {
            list: lists.len() + rest,
            after: 0,
        };
        places.extend((0..self.lists.len() - count).map(moved));
        if let Some(frame) = &mut self.frame {
            for (extent, now, old) in [
                (&mut frame.width, table.column_widths(), before.0),
                (&mut frame.height, table.row_heights(), before.1),
            ] {
                if let Extent::Length(length) = extent {
                    *length += total(&now, table.spacing) - total(&old, table.spacing);
                }
            }
        }
        self.lists.splice(..count, lists);
        self.table = Some(Box::new(table));
        Ok(places)
    }
}

impl TableEdit {
    fn of(table: &Table, lists: &[List]) -> Self {
        let held = |(at, (cell, list)): (usize, (&Cell, &List))| Held {
            cell: cell.clone(),
            paragraphs: list.paragraphs.clone(),
            from: vec![(at, 0)],
            dropped: vec![],
        };
        TableEdit {
            table: Table {
                cells: vec![],
                ..table.clone()
            },
            cells: table.cells.iter().zip(lists).enumerate().map(held).collect(),
        }
    }

    fn finish(mut self, before: usize) -> Result<(Table, Vec<List>, Vec<ListPlace>), TableError> {
        self.cells.sort_by_key(|own| (own.cell.row, own.cell.column));
        let mut places = vec![ListPlace::Gone; before];
        for (list, own) in self.cells.iter().enumerate() {
            for (old, after) in &own.from {
                places[*old] = ListPlace::At { list, after: *after };
            }
            let index = own.paragraphs.len().saturating_sub(1);
            let offset = own.paragraphs.last().map_or(0, |p| p.len());
            for old in &own.dropped {
                places[*old] = ListPlace::End { list, index, offset };
            }
        }
        let (cells, paragraphs): (Vec<_>, Vec<_>) =
            self.cells.into_iter().map(|own| (own.cell, own.paragraphs)).unzip();
        let table = Table { cells, ..self.table };
        if let Some(problem) = table.problem() {
            return Err(TableError::Broken(format!("표의 칸이 맞물리지 않는다: {problem}")));
        }
        let list = |paragraphs| List {
            role: ListRole::Cell,
            paragraphs,
        };
        Ok((table, paragraphs.into_iter().map(list).collect(), places))
    }

    /// 줄과 칸을 뒤집는다.
    fn transpose(&mut self) {
        let table = &mut self.table;
        std::mem::swap(&mut table.rows, &mut table.columns);
        for zone in &mut table.zones {
            std::mem::swap(&mut zone.first_row, &mut zone.first_column);
            std::mem::swap(&mut zone.last_row, &mut zone.last_column);
        }
        for Held { cell, .. } in &mut self.cells {
            std::mem::swap(&mut cell.row, &mut cell.column);
            std::mem::swap(&mut cell.row_span, &mut cell.column_span);
            std::mem::swap(&mut cell.width, &mut cell.height);
        }
    }

    fn on_columns<T>(&mut self, edit: impl FnOnce(&mut Self) -> T) -> T {
        self.transpose();
        let out = edit(self);
        self.transpose();
        out
    }

    /// 줄마다의 높이(뒤집었으면 칸마다의 너비)
    fn heights(&self) -> Vec<HwpUnit> {
        let spans = self
            .cells
            .iter()
            .map(|own| (own.cell.row, own.cell.row_span, own.cell.height));
        sizes(self.table.rows, self.table.spacing, spans)
    }

    /// 이 줄에서 시작하는 칸이 있는가
    fn starts(&self, row: u16) -> bool {
        self.cells.iter().any(|own| own.cell.row == row)
    }

    /// `at`번째 줄 앞에 줄을 끼운다. 새 칸의 모양은 `like`줄을 따른다. `like`는 `at`이거나 그 바로 앞이어야 한다.
    pub fn insert_rows(&mut self, at: u16, count: u16, like: u16) -> Result<(), String> {
        let most = Table::MOST_ROWS;
        if self.table.rows.saturating_add(count) > most {
            return Err(format!(
                "표는 {most}줄까지 만들 수 있다. 지금 {}줄이다",
                self.table.rows
            ));
        }
        self.insert(at, count, like);
        Ok(())
    }

    /// `at`번째 칸 앞에 칸을 끼운다.
    pub fn insert_columns(&mut self, at: u16, count: u16, like: u16) -> Result<(), String> {
        let most = Table::MOST_COLUMNS;
        if self.table.columns.saturating_add(count) > most {
            return Err(format!(
                "표는 {most}칸까지 만들 수 있다. 지금 {}칸이다",
                self.table.columns
            ));
        }
        self.on_columns(|own| own.insert(at, count, like));
        Ok(())
    }

    fn insert(&mut self, at: u16, count: u16, like: u16) {
        let height = self.heights()[usize::from(like)];
        let added = HwpUnit((height + self.table.spacing).0.saturating_mul(count.into()));
        let mut new = vec![];
        for own in &mut self.cells {
            let block = own.cell.block();
            let crosses = block.top < at && at < block.bottom;
            if (block.top..block.bottom).contains(&like) && !crosses {
                new.extend((0..count).map(|row| Held {
                    cell: Cell {
                        row: at + row,
                        row_span: 1,
                        height,
                        // 같은 이름의 칸이 둘이 되면 이름으로 부를 수 없다.
                        name: String::new(),
                        ..own.cell.clone()
                    },
                    paragraphs: vec![blank_like(&own.paragraphs)],
                    from: vec![],
                    dropped: vec![],
                }));
            }
            if crosses {
                own.cell.row_span += count;
                own.cell.height += added;
            } else if block.top >= at {
                own.cell.row += count;
            }
        }
        self.cells.extend(new);
        self.table.rows += count;
        for zone in &mut self.table.zones {
            zone.first_row += if zone.first_row >= at { count } else { 0 };
            zone.last_row += if zone.last_row >= at { count } else { 0 };
        }
    }

    pub fn delete_rows(&mut self, rows: Range<u16>) -> Result<(), String> {
        if rows.start == 0 && rows.end >= self.table.rows {
            return Err(format!(
                "{}줄을 모두 지울 수는 없다. 표를 없애려면 표를 지운다",
                self.table.rows
            ));
        }
        self.tidily(|own| own.delete(rows));
        Ok(())
    }

    pub fn delete_columns(&mut self, columns: Range<u16>) -> Result<(), String> {
        if columns.start == 0 && columns.end >= self.table.columns {
            return Err(format!(
                "{}칸을 모두 지울 수는 없다. 표를 없애려면 표를 지운다",
                self.table.columns
            ));
        }
        self.tidily(|own| own.on_columns(|own| own.delete(columns)));
        Ok(())
    }

    /// 줄들을 없앤다. 걸친 칸은 없앤 만큼 작아진다.
    fn delete(&mut self, rows: Range<u16>) {
        let heights = self.heights();
        let spacing = self.table.spacing;
        self.cells.retain_mut(|own| {
            let block = own.cell.block();
            let lost = block.top.max(rows.start)..block.bottom.min(rows.end);
            if lost.start < lost.end {
                let count = lost.end - lost.start;
                if count == block.bottom - block.top {
                    return false;
                }
                let gone = range(lost.start, lost.end).map(|row| heights[row] + spacing);
                own.cell.height = (own.cell.height - gone.sum()).max(HwpUnit::ZERO);
                own.cell.row_span = block.bottom - block.top - count;
            }
            own.cell.row = before(block.top, &rows);
            true
        });
        self.drop_rows(&rows);
    }

    /// 지운 줄만큼 표와 영역 테두리를 줄인다.
    fn drop_rows(&mut self, rows: &Range<u16>) {
        self.table.rows -= rows.end - rows.start;
        self.table.zones.retain_mut(|zone| {
            let (first, end) = (before(zone.first_row, rows), before(zone.last_row + 1, rows));
            *zone = Zone {
                first_row: first,
                last_row: end.saturating_sub(1),
                ..*zone
            };
            first < end
        });
    }

    /// 규칙 "시작하는 칸이 없는 줄": 합치거나 지운 뒤에 어느 칸도 시작하지 않는 줄과 칸은 없앤다. 한글이 저장한 표 1,977개에 그런 줄은 하나도 없고, 칸이 하나인 표 578개는 모두 1줄 1칸이다.
    ///
    /// 원래부터 그런 칸이 있던 표(1,977개 가운데 37개)는 우리가 만든 것이 아니므로 그대로 둔다.
    fn tidily(&mut self, edit: impl FnOnce(&mut Self)) {
        let clean = |own: &Self| (0..own.table.rows).all(|row| own.starts(row));
        let rows = clean(self);
        let columns = self.on_columns(|own| clean(own));
        edit(self);
        if rows {
            self.collapse();
        }
        if columns {
            self.on_columns(Self::collapse);
        }
    }

    fn collapse(&mut self) {
        for row in (0..self.table.rows).rev() {
            if self.starts(row) {
                continue;
            }
            for Held { cell, .. } in &mut self.cells {
                if cell.row > row {
                    cell.row -= 1;
                } else if cell.block().bottom > row {
                    cell.row_span -= 1;
                }
            }
            self.drop_rows(&(row..row + 1));
        }
    }

    /// 네모의 칸들을 하나로 합친다. 글은 차례대로 모이고, 빈 칸의 빈 문단은 버린다. `block`은 어느 칸도 가르지 않아야 한다.
    pub fn merge(&mut self, block: Block) -> Result<(), String> {
        let count = self.cells.iter().filter(|own| block.covers(&own.cell.block())).count();
        if count < 2 {
            return Err("칸이 하나뿐이라 합칠 것이 없다. 둘 이상을 선택한다".into());
        }
        let spacing = self.table.spacing;
        let height = total(&self.heights()[range(block.top, block.bottom)], spacing);
        let width = total(
            &self.on_columns(|own| own.heights())[range(block.left, block.right)],
            spacing,
        );
        self.tidily(|own| {
            let cells = std::mem::take(&mut own.cells);
            let (inside, outside): (Vec<_>, Vec<_>) =
                cells.into_iter().partition(|own| block.covers(&own.cell.block()));
            own.cells = outside;
            let whole = inside.into_iter().reduce(Held::joined);
            own.cells.extend(whole.map(|whole| Held {
                cell: Cell {
                    row: block.top,
                    column: block.left,
                    row_span: block.bottom - block.top,
                    column_span: block.right - block.left,
                    width,
                    height,
                    ..whole.cell
                },
                ..whole
            }));
        });
        Ok(())
    }

    /// 네모의 칸마다 `rows`줄 `columns`칸으로 고르게 나눈다. 글은 첫 칸에 남는다.
    pub fn split(&mut self, block: Block, rows: u16, columns: u16) -> Result<(), String> {
        if rows == 0 || columns == 0 || rows == 1 && columns == 1 {
            return Err("나눌 줄과 칸의 수는 1부터이고, 적어도 하나는 2 이상이어야 한다".into());
        }
        let inside = self.cells.iter().filter(|own| block.covers(&own.cell.block()));
        // 나누는 동안 자리가 밀리므로 칸을 옛 순번으로 찾는다.
        let names: Vec<usize> = inside.filter_map(|own| own.from.first().map(|(old, _)| *old)).collect();
        for name in names {
            let across = self.on_columns(|own| own.cut(name, columns))?;
            let down = self.cut(name, rows)?;
            let Some(at) = self.find(name) else { continue };
            let own = self.cells.remove(at);
            let (tall, wide) = (self.heights_of(&own.cell, &down), self.widths_of(&own.cell, &across));
            for (row, (rows, height)) in down.windows(2).zip(tall).enumerate() {
                for (column, (columns, width)) in across.windows(2).zip(&wide).enumerate() {
                    let first = row == 0 && column == 0;
                    self.cells.push(Held {
                        cell: Cell {
                            row: rows[0],
                            column: columns[0],
                            row_span: rows[1] - rows[0],
                            column_span: columns[1] - columns[0],
                            width: *width,
                            height,
                            name: if first { own.cell.name.clone() } else { String::new() },
                            ..own.cell.clone()
                        },
                        paragraphs: match first {
                            true => own.paragraphs.clone(),
                            false => vec![blank_like(&own.paragraphs)],
                        },
                        from: if first { own.from.clone() } else { vec![] },
                        dropped: if first { own.dropped.clone() } else { vec![] },
                    });
                }
            }
        }
        if self.table.rows > Table::MOST_ROWS || self.table.columns > Table::MOST_COLUMNS {
            return Err(format!(
                "나누면 {}줄 {}칸이 된다. 표는 {}줄 {}칸까지다",
                self.table.rows,
                self.table.columns,
                Table::MOST_ROWS,
                Table::MOST_COLUMNS
            ));
        }
        Ok(())
    }

    fn find(&self, name: usize) -> Option<usize> {
        let is = |own: &Held| own.from.first().is_some_and(|(old, _)| *old == name);
        self.cells.iter().position(is)
    }

    /// 칸이 걸친 높이를 `count`로 고르게 나누는 경계들의 줄 번호. 그 자리에 경계가 없으면 줄을 갈라 만든다. 가른 줄의 다른 칸들은 두 줄을 함께 차지해 그대로 보인다.
    fn cut(&mut self, name: usize, count: u16) -> Result<Vec<u16>, String> {
        let Some(at) = self.find(name) else {
            return Err("나눌 칸이 없다".into());
        };
        let own = self.cells[at].cell.block();
        let spacing = self.table.spacing;
        let size = total(&self.heights()[range(own.top, own.bottom)], spacing);
        // 나눈 칸 사이에도 틈이 생긴다.
        let each = (size.0 - spacing.0.saturating_mul(i32::from(count) - 1)) / i32::from(count);
        if each < Table::LEAST.0 {
            let most = ((size.0 + spacing.0) / (Table::LEAST.0 + spacing.0)).max(1);
            return Err(format!("칸이 작아 {count}개로 나눌 수 없다. {most}개까지 나눌 수 있다"));
        }
        let mut edges = vec![own.top];
        for part in 1..count {
            let target = i64::from(size.0 + spacing.0) * i64::from(part) / i64::from(count);
            edges.push(self.edge_at(edges[0], HwpUnit(target as i32)));
        }
        edges.push(self.cells[at].cell.block().bottom);
        Ok(edges)
    }

    /// `top`줄에서 `down`만큼 내려간 곳에서 시작하는 줄. 없으면 거기 있는 줄을 가른다.
    fn edge_at(&mut self, top: u16, down: HwpUnit) -> u16 {
        /// 이만큼 가까운 경계는 같은 자리로 본다. 고르게 나눈 칸들의 끝수다.
        const NEAR: i32 = 20;
        let mut left = down;
        let mut row = top;
        for height in &self.heights()[usize::from(top)..] {
            if left.0 <= NEAR {
                return row;
            }
            if left.0 < height.0 + self.table.spacing.0 - NEAR {
                break;
            }
            left = left - *height - self.table.spacing;
            row += 1;
        }
        for Held { cell, .. } in &mut self.cells {
            let block = cell.block();
            if block.top > row {
                cell.row += 1;
            } else if block.bottom > row {
                cell.row_span = block.bottom - block.top + 1;
            }
        }
        for zone in &mut self.table.zones {
            zone.first_row += u16::from(zone.first_row > row);
            zone.last_row += u16::from(zone.last_row >= row);
        }
        self.table.rows += 1;
        row + 1
    }

    /// 가른 경계 사이의 높이. 마지막 것이 끝수를 갖는다.
    fn heights_of(&self, cell: &Cell, edges: &[u16]) -> Vec<HwpUnit> {
        shares(cell.height, edges.len() - 1, self.table.spacing)
    }

    fn widths_of(&self, cell: &Cell, edges: &[u16]) -> Vec<HwpUnit> {
        shares(cell.width, edges.len() - 1, self.table.spacing)
    }

    /// 줄들의 높이를 바꾼다. 걸친 칸도 그만큼 커지거나 작아진다.
    pub fn resize_rows(&mut self, sizes: &[(u16, HwpUnit)]) -> Result<(), String> {
        let heights = self.heights();
        let mut change = vec![HwpUnit::ZERO; heights.len()];
        for (row, size) in sizes {
            if *size < Table::LEAST {
                return Err(format!(
                    "줄의 높이와 칸의 너비는 1mm보다 작을 수 없다. {}pt가 된다",
                    size.to_points()
                ));
            }
            change[usize::from(*row)] = *size - heights[usize::from(*row)];
        }
        for Held { cell, .. } in &mut self.cells {
            let block = cell.block();
            let by: HwpUnit = change[range(block.top, block.bottom)].iter().copied().sum();
            cell.height = (cell.height + by).max(HwpUnit::ZERO);
        }
        Ok(())
    }

    pub fn resize_columns(&mut self, sizes: &[(u16, HwpUnit)]) -> Result<(), String> {
        self.on_columns(|own| own.resize_rows(sizes))
    }

    /// 줄들의 높이를 같게 한다. 모두 합친 높이는 그대로다.
    pub fn equalize_rows(&mut self, rows: Range<u16>) -> Result<(), String> {
        let sizes = self.heights()[range(rows.start, rows.end)].iter().copied().sum();
        let even = shares(sizes, usize::from(rows.end - rows.start), HwpUnit::ZERO);
        self.resize_rows(&rows.zip(even).collect::<Vec<_>>())
    }

    pub fn equalize_columns(&mut self, columns: Range<u16>) -> Result<(), String> {
        self.on_columns(|own| own.equalize_rows(columns))
    }

    /// 표 전체의 높이를 정한다. 줄마다의 비율은 그대로다.
    pub fn resize_height(&mut self, whole: HwpUnit) -> Result<(), String> {
        let heights = self.heights();
        let gaps = total(&heights, self.table.spacing) - total(&heights, HwpUnit::ZERO);
        let now = i64::from(total(&heights, HwpUnit::ZERO).0);
        let target = i64::from((whole - gaps).0);
        let least = Table::LEAST.0 * heights.len() as i32 + gaps.0;
        if whole.0 < least {
            return Err(format!(
                "표가 너무 작다. {}줄(칸)이라 {}pt 이상이어야 한다",
                heights.len(),
                HwpUnit(least).to_points()
            ));
        }
        // 비율대로 나눈 자리를 반올림해, 줄마다의 끝수가 쌓이지 않게 한다.
        let edge = |upto: usize| -> i64 {
            let part: i64 = heights[..upto].iter().map(|own| i64::from(own.0)).sum();
            match now {
                0 => target * upto as i64 / heights.len() as i64,
                _ => part * target / now,
            }
        };
        let size = |row: usize| HwpUnit((edge(row + 1) - edge(row)) as i32).max(Table::LEAST);
        let sizes: Vec<_> = (0..heights.len()).map(|row| (row as u16, size(row))).collect();
        self.resize_rows(&sizes)
    }

    pub fn resize_width(&mut self, whole: HwpUnit) -> Result<(), String> {
        self.on_columns(|own| own.resize_height(whole))
    }
}

impl Held {
    /// `other`의 글을 뒤에 모은다.
    fn joined(mut self, other: Held) -> Held {
        match (is_blank(&self.paragraphs), is_blank(&other.paragraphs)) {
            (_, true) => {
                self.dropped.extend(other.from.into_iter().map(|(old, _)| old));
            }
            (true, false) => {
                self.dropped.extend(self.from.into_iter().map(|(old, _)| old));
                self.paragraphs = other.paragraphs;
                self.from = other.from;
            }
            (false, false) => {
                let start = self.paragraphs.len();
                self.paragraphs.extend(other.paragraphs);
                let moved = other.from.into_iter().map(|(old, after)| (old, start + after));
                self.from.extend(moved);
            }
        }
        self.dropped.extend(other.dropped);
        self
    }
}

/// `rows`를 지운 뒤에 `row`의 자리
fn before(row: u16, rows: &Range<u16>) -> u16 {
    row - row.min(rows.end).saturating_sub(rows.start)
}

/// 사이에 틈을 두고 고르게 나눈 크기들. 마지막 것이 끝수를 갖는다.
fn shares(whole: HwpUnit, count: usize, spacing: HwpUnit) -> Vec<HwpUnit> {
    let count = count as i32;
    let room = whole.0 - spacing.0.saturating_mul(count - 1);
    let each = room.max(0) / count;
    let last = room.max(0) - each * (count - 1);
    (0..count)
        .map(|at| HwpUnit(if at + 1 == count { last } else { each }))
        .collect()
}

fn is_blank(paragraphs: &[Arc<Paragraph>]) -> bool {
    matches!(paragraphs, [only] if only.is_empty())
}

/// 같은 모양의 빈 문단
fn blank_like(paragraphs: &[Arc<Paragraph>]) -> Arc<Paragraph> {
    let own = paragraphs.first().map(|own| own.blank_like());
    Arc::new(own.unwrap_or_else(|| Paragraph::new(Default::default(), Default::default(), Default::default())))
}
