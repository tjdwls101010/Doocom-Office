//! 위아래 화살표가 갈 줄. 쪽의 줄 목록은 만든 차례라 표에서는 옆 칸의 줄이 다음에 온다. 그래서 같은 글(본문, 칸 하나)의 줄과 거기 놓인 표를 보이는 자리로 견준다.

use doocom_layout::{Page, PageLine, PageObject, Pages, Spot};
use doocom_model::{
    position::{ParagraphPath, Position},
    table::Table,
};
use std::cmp::Ordering;

/// 이보다 작은 차이는 같은 높이로 본다(1pt).
const SAME: f64 = 100.0;

/// 커서가 설 수 있는 한 줄이나, 그 자리를 혼자 차지하는 표
#[derive(Clone, Copy)]
enum Row<'a> {
    Line(&'a PageLine),
    Table(&'a PageObject),
}

/// 지금 있는 자리
struct Here {
    page: usize,
    frame: usize,
    top: f64,
    bottom: f64,
    /// 표에서 나오는 길인가
    leaving: bool,
    at: Position,
}

pub(crate) struct Rows<'a> {
    pub pages: &'a Pages,
    /// 지키려는 가로 자리
    pub x: f64,
    pub down: bool,
}

fn table_of(own: &PageObject) -> Option<&Table> {
    own.control.table.as_deref()
}

fn in_line(own: &PageObject) -> bool {
    own.control.frame.as_ref().is_some_and(|frame| frame.as_character)
}

fn holds(line: &PageLine, at: &Position) -> bool {
    line.path == at.path && (line.line.start..line.end).contains(&at.offset)
}

/// 본문은 구역이 달라도 이어지는 글이다.
fn same_text(a: &ParagraphPath, b: &ParagraphPath) -> bool {
    a.is_body() && b.is_body() || a.same_list(b)
}

impl<'a> Rows<'a> {
    fn page(&self, page: usize) -> Option<&'a Page> {
        self.pages.iter().nth(page).map(|page| &**page)
    }

    /// `from`에서 한 줄 위나 아래. 더 갈 곳이 없으면 `None`이다. 글상자와 각주에서는 밖으로 나가지 않는다.
    pub fn next(&self, from: &Spot) -> Option<Spot> {
        let (number, line) = self.pages.line_of(from)?;
        let page = self.page(number)?;
        let line = page.lines().get(line)?;
        // 표만 있는 줄에서 표의 앞에 섰으면 아래가, 뒤에 섰으면 위가 표 안이다.
        let ahead = |own: &&PageObject| (own.owner.offset >= from.position.offset) == self.down;
        let inline = self.tables_in(page, line).filter(ahead);
        let floating = Self::seated(page, line).filter(ahead);
        let is_seat = self.is_seat(page, line);
        let inward = self.nearest(inline.chain(floating.filter(|_| is_seat)));
        if let Some(table) = inward
            && (is_seat || self.only_tables(page, line))
        {
            return self.enter(number, table);
        }
        let mut list = line.path.clone();
        let mut here = self.at_line(number, page, line);
        let mut beside = None;
        loop {
            if let Some((page, row)) = self.after(&list, &here) {
                return self.stop(page, row);
            }
            let Some((owner, cell)) = list.owner() else {
                // 글이 함께 있는 줄에서도, 줄이 더 없으면 옆의 표로 들어간다.
                return beside.or_else(|| self.enter(number, inward?));
            };
            let table = self.fragment(here.page, &owner)?;
            let cells = &table_of(table)?.cells;
            let own = cells.get(cell)?.block();
            let row = if self.down {
                Some(own.bottom)
            } else {
                own.top.checked_sub(1)
            };
            if let Some(found) = row.and_then(|row| self.cell_on(here.page, &owner, row, cell)) {
                return self.text_edge(found.0, &ParagraphPath::inside(&owner, found.1, 0));
            }
            // 표를 나온다. 밖에도 갈 줄이 없으면 표의 앞이나 뒤에 선다.
            let page = self.page(here.page)?;
            let outer = page.lines().iter().find(|line| holds(line, &owner));
            list = owner.path.clone();
            // 따로 놓인 표의 글이 표보다 위에 보이는 줄이면, 내려가다가 위로 튀게 되므로 거기로 가지 않는다.
            if in_line(table) || outer.is_some_and(|line| self.is_seat(page, line)) {
                beside.get_or_insert(Spot {
                    position: Position {
                        path: owner.path.clone(),
                        offset: owner.offset + usize::from(self.down),
                    },
                    line_end: false,
                });
            }
            here = match outer {
                Some(line) if in_line(table) => self.at_line(here.page, page, line),
                _ => Here {
                    page: here.page,
                    frame: self.frame_of(page, table)?,
                    top: f64::from(table.area.top.0),
                    bottom: f64::from((table.area.top + table.area.height).0),
                    leaving: true,
                    at: owner,
                },
            };
        }
    }

    fn at_line(&self, number: usize, page: &Page, line: &PageLine) -> Here {
        let top = page.top_of(line);
        Here {
            page: number,
            frame: line.frame,
            top,
            bottom: top + f64::from(line.line.height.0),
            leaving: false,
            at: Position {
                path: line.path.clone(),
                offset: line.line.start,
            },
        }
    }

    /// `list`에서 `here`의 다음 줄. 단과 쪽을 넘어간다.
    fn after(&self, list: &ParagraphPath, here: &Here) -> Option<(usize, Row<'a>)> {
        let page = self.page(here.page)?;
        let rows = self.rows(page, list);
        let beyond = |(frame, row): &(usize, Row<'a>)| {
            let (top, bottom) = extent(page, row);
            let in_way = match (row, self.down) {
                // 표에서 나올 때 옆에 흐르는 줄로 가지 않는다.
                (_, true) if here.leaving => top >= here.bottom - SAME,
                (Row::Table(own), true) => {
                    let is_own = own.owner.path == here.at.path && own.owner.offset >= here.at.offset;
                    top > here.top + SAME || is_own && bottom > here.bottom
                }
                (_, true) => top > here.top + SAME,
                (Row::Line(_), false) => top < here.top - SAME,
                (Row::Table(_), false) => bottom <= here.top + SAME,
            };
            *frame == here.frame && in_way
        };
        if let Some(row) = self.first(page, rows.iter().filter(|row| beyond(row)).copied().collect()) {
            return Some((here.page, row));
        }
        // 다음 단
        let further = |frame: &usize| {
            if self.down {
                *frame > here.frame
            } else {
                *frame < here.frame
            }
        };
        let frames = rows.iter().map(|(frame, _)| *frame).filter(further);
        let next = if self.down { frames.min() } else { frames.max() };
        if let Some(next) = next {
            let row = self.first(page, rows.into_iter().filter(|(frame, _)| *frame == next).collect());
            return Some((here.page, row?));
        }
        // 다음 쪽. 되풀이한 제목 줄과, 지나온 쪽에서 이어진 표는 이미 지나온 것이다. 표는 놓은 글보다 뒤 쪽으로 밀려나 있을 수 있어 글의 차례로 가리지 않는다.
        let last = self.pages.iter().len();
        let reach = if list.is_body() { last } else { 1 };
        let mut number = here.page;
        for _ in 0..reach {
            let passed = number;
            number = if self.down { number + 1 } else { number.checked_sub(1)? };
            let page = self.page(number)?;
            let mut rows = self.rows(page, list);
            rows.retain(|(_, row)| match row {
                Row::Line(line) => {
                    let order = line.path.cmp(&here.at.path).then(line.line.start.cmp(&here.at.offset));
                    here.leaving || order == if self.down { Ordering::Greater } else { Ordering::Less }
                }
                Row::Table(own) => self.fragment(passed, &own.owner).is_none(),
            });
            if let Some(row) = self.edge(page, rows) {
                return Some((number, row));
            }
        }
        None
    }

    /// 한 쪽에 놓인 `list`의 줄과, 줄 밖에 따로 놓인 표
    fn rows(&self, page: &'a Page, list: &ParagraphPath) -> Vec<(usize, Row<'a>)> {
        let tables = || {
            let own = page.objects().iter();
            own.filter(|own| table_of(own).is_some() && !in_line(own) && same_text(&own.owner.path, list))
        };
        let lines = page
            .lines()
            .iter()
            .filter(|line| same_text(&line.path, list) && !self.is_seat(page, line));
        let lines: Vec<_> = lines.map(|line| (line.frame, Row::Line(line))).collect();
        let tables = tables().filter_map(|own| {
            let (left, right) = (
                f64::from(own.area.left.0),
                f64::from((own.area.left + own.area.width).0),
            );
            let frame = self.frame_of(page, own)?;
            let row = Row::Table(own);
            let beside = lines
                .iter()
                .filter(|(at, line)| *at == frame && overlap(page, &row, line));
            // 옆으로 글이 흐르는 표에는 가로 자리가 그 안일 때만 들어간다. 글과 겹쳐 놓은 표는 글을 따라가는 길에 없다.
            let mut beside = beside.peekable();
            let is_free = beside.peek().is_none()
                || (left..=right).contains(&self.x) && beside.all(|(_, line)| self.off(page, line) > 0.0);
            is_free.then_some((frame, row))
        });
        let tables: Vec<_> = tables.collect();
        lines.into_iter().chain(tables).collect()
    }

    /// 이 줄의 글에 놓였지만 줄 밖에 따로 있는 표들
    fn seated(page: &'a Page, line: &'a PageLine) -> impl Iterator<Item = &'a PageObject> {
        let own = page.objects().iter();
        own.filter(move |own| table_of(own).is_some() && !in_line(own) && holds(line, &own.owner))
    }

    /// 표를 놓은 글뿐이라 빈 줄이 그 표와 겹쳐 있는가. 거기 보이는 것은 표다.
    fn is_seat(&self, page: &'a Page, line: &'a PageLine) -> bool {
        Self::seated(page, line).any(|own| overlap(page, &Row::Table(own), &Row::Line(line)))
            && self.x_of(line, line.line.start) == self.x_of(line, line.end)
    }

    /// 표가 놓인 틀. 표를 놓은 글이 이 쪽에 없으면 표의 처음이 든 틀 가운데 첫 것이다.
    fn frame_of(&self, page: &Page, own: &PageObject) -> Option<usize> {
        let line = page.lines().iter().find(|line| holds(line, &own.owner));
        line.or_else(|| page.lines().iter().find(|line| same_text(&line.path, &own.owner.path)))
            .map(|line| line.frame)
            .or(Some(0))
    }

    /// 갈 쪽에서 가장 먼저 만나는 단의 가장 먼저 만나는 줄
    fn edge(&self, page: &'a Page, rows: Vec<(usize, Row<'a>)>) -> Option<Row<'a>> {
        let frames = rows.iter().map(|(frame, _)| *frame);
        let frame = if self.down { frames.min() } else { frames.max() }?;
        self.first(page, rows.into_iter().filter(|(own, _)| *own == frame).collect())
    }

    /// 가는 쪽으로 가장 가까운 줄. 높이가 같은 것이 여럿이면 가로로 가까운 것이다.
    fn first(&self, page: &Page, rows: Vec<(usize, Row<'a>)>) -> Option<Row<'a>> {
        let near = |row: &Row<'a>| {
            let (top, bottom) = extent(page, row);
            // 글자가 큰 줄은 다음 줄에 걸치기도 한다. 줄은 위 끝의 차례다.
            match (row, self.down) {
                (_, true) => top,
                (Row::Line(_), false) => -top,
                (Row::Table(_), false) => -bottom,
            }
        };
        let best = rows
            .iter()
            .map(|(_, row)| row)
            .min_by(|a, b| near(a).total_cmp(&near(b)))
            .copied()?;
        // 그림 양옆으로 나뉜 줄은 높이가 같다.
        let level = |row: &Row<'a>| match (row, &best) {
            (Row::Line(_), Row::Line(_)) => (extent(page, row).0 - extent(page, &best).0).abs() <= SAME,
            _ => near(row) - near(&best) <= SAME,
        };
        let rows = rows.into_iter().map(|(_, row)| row).filter(level);
        rows.min_by(|a, b| self.off(page, a).total_cmp(&self.off(page, b)))
    }

    /// 지키려는 가로 자리가 그 너비 밖으로 벗어난 거리
    fn off(&self, page: &Page, row: &Row<'_>) -> f64 {
        let (left, width) = match row {
            Row::Line(line) => {
                let frame = page.frames().get(line.frame).copied().unwrap_or_default();
                let width = if line.line.width.0 == 0 {
                    frame.width
                } else {
                    line.line.width
                };
                (frame.left + line.line.left, width)
            }
            Row::Table(own) => (own.area.left, own.area.width),
        };
        away(self.x, left.0, width.0)
    }

    fn stop(&self, number: usize, row: Row<'a>) -> Option<Spot> {
        match row {
            Row::Table(own) => self.enter(number, own),
            Row::Line(line) => {
                let page = self.page(number)?;
                let over = |own: &&PageObject| {
                    self.only_tables(page, line) || away(self.x, own.area.left.0, own.area.width.0) == 0.0
                };
                match self.nearest(self.tables_in(page, line).filter(over)) {
                    Some(table) => self.enter(number, table),
                    None => self.on(line),
                }
            }
        }
    }

    /// 줄 안에 글자처럼 놓인 표들
    fn tables_in(&self, page: &'a Page, line: &'a PageLine) -> impl Iterator<Item = &'a PageObject> {
        let own = page.objects().iter();
        own.filter(move |own| table_of(own).is_some() && in_line(own) && holds(line, &own.owner))
    }

    /// 표의 앞과 뒤에 보이는 글이 없는 줄인가. 빈칸, 폭이 없는 표시, 넘쳐서 자리를 잃은 글은 보이지 않는다.
    fn only_tables(&self, page: &'a Page, line: &'a PageLine) -> bool {
        let owners = || self.tables_in(page, line).map(|own| own.owner.offset);
        let (Some(first), Some(last)) = (owners().min(), owners().max()) else {
            return false;
        };
        let empty = |from: usize, to: usize| {
            let units = line.paragraph.units().get(from..to).unwrap_or_default();
            units.iter().all(|unit| *unit == u16::from(b' ')) || self.x_of(line, from) == self.x_of(line, to)
        };
        empty(line.line.start, first) && empty(last + 1, line.end)
    }

    fn nearest(&self, tables: impl Iterator<Item = &'a PageObject>) -> Option<&'a PageObject> {
        let across = |own: &PageObject| away(self.x, own.area.left.0, own.area.width.0);
        tables.min_by(|a, b| across(a).total_cmp(&across(b)))
    }

    /// 표의 가까운 쪽 끝 줄에 있는 칸으로 들어간다.
    fn enter(&self, number: usize, table: &PageObject) -> Option<Spot> {
        let cells = &table_of(table)?.cells;
        let shown = || {
            table
                .cells
                .iter()
                .filter_map(|(cell, area)| Some((*cell, cells.get(*cell)?.block(), area)))
        };
        let edge = if self.down {
            shown().map(|(_, block, _)| block.top).min()?
        } else {
            shown().map(|(_, block, _)| block.bottom).max()? - 1
        };
        let on_edge = shown().filter(|(_, block, _)| (block.top..block.bottom).contains(&edge));
        let across = |area: &doocom_layout::Frame| away(self.x, area.left.0, area.width.0);
        // 두 칸의 경계에 걸치면 글이 거기서 시작하는 뒤 칸이다.
        let (cell, ..) =
            on_edge.min_by(|a, b| across(a.2).total_cmp(&across(b.2)).then(b.2.left.0.cmp(&a.2.left.0)))?;
        self.text_edge(number, &ParagraphPath::inside(&table.owner, cell, 0))
    }

    fn fragment(&self, number: usize, owner: &Position) -> Option<&'a PageObject> {
        self.page(number)?.objects().iter().find(|own| own.owner == *owner)
    }

    /// 표의 `row`번째 줄에서 가로로 가장 가까운 칸. 좁은 칸에서 글이 넘쳐 나와 있어도 `from`의 너비 안에서 견주고, 경계에 걸치면 `from`과 세로로 이어진 칸이다. 표가 쪽에서 나뉘었으면 옆 쪽에 있을 수 있다.
    fn cell_on(&self, number: usize, owner: &Position, row: u16, from: usize) -> Option<(usize, usize)> {
        let here = self.fragment(number, owner)?;
        let area = here
            .cells
            .iter()
            .find(|(cell, _)| *cell == from)
            .map(|(_, area)| *area)?;
        let (left, right) = (f64::from(area.left.0), f64::from((area.left + area.width).0));
        let x = self.x.min(right).max(left);
        let from = table_of(here)?.cells.get(from)?.block();
        let beside = if self.down {
            Some(number + 1)
        } else {
            number.checked_sub(1)
        };
        [Some(number), beside].into_iter().flatten().find_map(|number| {
            let table = self.fragment(number, owner)?;
            let cells = &table_of(table)?.cells;
            let holds = |cell: usize| {
                cells
                    .get(cell)
                    .is_some_and(|own| (own.block().top..own.block().bottom).contains(&row))
            };
            let on_row = table.cells.iter().filter(|(cell, _)| holds(*cell));
            let across = |area: &doocom_layout::Frame| away(x, area.left.0, area.width.0);
            let beside = |cell: usize| {
                cells
                    .get(cell)
                    .is_none_or(|own| own.block().left >= from.right || own.block().right <= from.left)
            };
            let (cell, _) = on_row.min_by(|a, b| {
                let nearer = across(&a.1).total_cmp(&across(&b.1));
                nearer
                    .then(beside(a.0).cmp(&beside(b.0)))
                    .then(b.1.left.0.cmp(&a.1.left.0))
            })?;
            Some((number, *cell))
        })
    }

    /// 칸 하나의 글에서 가까운 쪽 끝 줄. 칸이 여러 쪽에 걸쳐 이 쪽에 글이 없으면 글이 있는 쪽을 찾는다.
    fn text_edge(&self, mut number: usize, list: &ParagraphPath) -> Option<Spot> {
        loop {
            let page = self.page(number)?;
            if let Some(row) = self.edge(page, self.rows(page, list)) {
                return self.stop(number, row);
            }
            number = if self.down { number + 1 } else { number.checked_sub(1)? };
        }
    }

    fn spot(line: &PageLine, offset: usize) -> Spot {
        Spot {
            position: Position {
                path: line.path.clone(),
                offset,
            },
            line_end: offset == line.end && line.wraps(),
        }
    }

    fn x_of(&self, line: &PageLine, offset: usize) -> f64 {
        let caret = self.pages.caret(&Self::spot(line, offset));
        caret.map_or(f64::INFINITY, |caret| caret.x)
    }

    /// 줄에서 가로로 가장 가까운 글자 사이. 같은 자리에 여럿이면 처음 것이다.
    fn on(&self, line: &PageLine) -> Option<Spot> {
        let x = |offset: usize| self.x_of(line, offset);
        // 줄 나눔 글자의 뒤는 다음 줄이다.
        let last = if line.last || line.wraps() {
            line.end
        } else {
            line.end.saturating_sub(1).max(line.line.start)
        };
        // 글자 사이는 왼쪽부터 차례로 놓인다.
        let reaching = |goal: f64| {
            let (mut low, mut high) = (line.line.start, last);
            while low < high {
                let middle = usize::midpoint(low, high);
                if x(middle) < goal {
                    low = middle + 1
                } else {
                    high = middle
                }
            }
            low
        };
        let right = reaching(self.x);
        let mut best = right;
        if right > line.line.start {
            let left = reaching(x(right - 1));
            if self.x - x(left) <= x(right) - self.x || x(right) < self.x {
                best = if x(right) < self.x { right } else { left };
            }
        }
        // 문자 하나가 두 단위면 그 가운데는 자리가 아니다. 보이는 자리가 같은 쪽으로 옮긴다.
        if !line.paragraph.is_boundary(best) {
            best = if x(best + 1) == x(best) { best + 1 } else { best - 1 };
        }
        Some(Self::spot(line, best))
    }
}

/// 위와 아래 끝
fn extent(page: &Page, row: &Row<'_>) -> (f64, f64) {
    match row {
        Row::Line(line) => {
            let top = page.top_of(line);
            (top, top + f64::from(line.line.height.0))
        }
        Row::Table(own) => (f64::from(own.area.top.0), f64::from((own.area.top + own.area.height).0)),
    }
}

fn overlap(page: &Page, a: &Row<'_>, b: &Row<'_>) -> bool {
    let ((top, bottom), (above, below)) = (extent(page, a), extent(page, b));
    above < bottom - SAME && below > top + SAME
}

/// `x`가 너비 밖으로 벗어난 거리
fn away(x: f64, left: i32, width: i32) -> f64 {
    let (left, right) = (f64::from(left), f64::from(left.saturating_add(width)));
    (left - x).max(x - right).max(0.0)
}
