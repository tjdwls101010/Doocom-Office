//! 글이 아닌 것을 고른 상태: 셀 블록과 개체

use crate::{
    address::{Address, CellRange, ObjectAddress},
    fields::{self, FieldEntry},
    queries::{is_behind, kind_of},
    registry::CommandError,
    session::{Motion, Session},
};
use doocom_model::{
    position::{ParagraphPath, Position},
    table::{Block, Table},
};
use serde::Serialize;

/// 쪽 위의 한 점 아래에 있는 것
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Under {
    /// 그 점이 놓인 글자의 앞. 개체 위면 없다.
    pub at: Option<Address>,
    /// 거기 걸린 하이퍼링크
    pub link: Option<FieldEntry>,
}

/// 고른 칸이나 개체. 문서가 바뀌면 뜻이 달라지므로, 글이나 표의 틀을 바꾸는 명령 뒤에는 버린다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked {
    /// 표가 놓인 자리와, 처음 고른 칸과 마지막으로 늘린 칸의 순번
    Cells {
        table: Position,
        first: usize,
        last: usize,
    },
    Object(Position),
}

/// 지금 고른 것. 주소는 명령에 그대로 줄 수 있다.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Selected {
    /// 고른 것이 없다.
    Caret {
        at: Address,
    },
    Text {
        from: Address,
        to: Address,
    },
    /// 셀 블록. `from`과 `to`는 `char.format`처럼 글을 다루는 명령에, `table`과 `cells`는 `cell`과 `table` 명령에 준다.
    Cells {
        table: ObjectAddress,
        cells: CellRange,
        from: Address,
        to: Address,
    },
    Object {
        object: ObjectAddress,
    },
}

impl Session {
    /// 표의 칸들을 고른다. 칸을 적지 않으면 표 전체다.
    pub fn select_cells(&mut self, table: &ObjectAddress, cells: Option<CellRange>) -> Result<(), CommandError> {
        self.commit_composing();
        let (owner, first, last) = self.looking(|context| {
            let block = context.cells(table, cells)?;
            let (at, own) = context.table(table)?;
            let corner = |row: u16, column: u16| own.cell_at(row, column).unwrap_or(0);
            Ok((
                at,
                corner(block.top, block.left),
                corner(block.bottom - 1, block.right - 1),
            ))
        })?;
        self.pick_cells(owner, first, last);
        Ok(())
    }

    /// 커서가 있는 칸을 고른다(F5). 표 안이 아니면 거짓이다.
    pub fn select_cell_at_caret(&mut self) -> bool {
        self.commit_composing();
        let mut inside = std::iter::successors(self.caret().path.owner(), |(owner, _)| owner.path.owner());
        let found = inside.find(|(owner, list)| self.table_at(owner).is_some_and(|table| *list < table.cells.len()));
        let Some((owner, list)) = found else { return false };
        self.pick_cells(owner, list, list);
        true
    }

    /// F5. 셀 블록이 없으면 커서가 있는 칸을 고르고, 이미 있으면 표 전체로 넓힌다. 표 안이 아니면 거짓이다.
    pub fn select_block(&mut self) -> bool {
        let Some(Picked::Cells { table, .. }) = &self.picked else {
            return self.select_cell_at_caret();
        };
        let owner = table.clone();
        let last = self.table_at(&owner).map_or(0, |own| own.cells.len().saturating_sub(1));
        let corner = self
            .table_at(&owner)
            .and_then(|own| own.cell_at(own.rows.checked_sub(1)?, own.columns.checked_sub(1)?));
        self.pick_cells(owner, 0, corner.unwrap_or(last));
        true
    }

    /// 셀 블록을 옆 칸으로 옮긴다. `extend`면 처음 고른 칸을 두고 늘린다. 셀 블록이 없거나 그쪽에 칸이 없으면 거짓이다.
    pub fn move_cells(&mut self, motion: Motion, extend: bool) -> bool {
        let Some(Picked::Cells {
            table: owner,
            first,
            last,
        }) = self.picked.clone()
        else {
            return false;
        };
        let next = self.table_at(&owner).and_then(|table| beside(table, last, motion));
        let Some(next) = next else { return false };
        self.pick_cells(owner, if extend { first } else { next }, next);
        true
    }

    pub fn select_object(&mut self, object: &ObjectAddress) -> Result<(), CommandError> {
        self.commit_composing();
        let at = self.looking(|context| context.object(object))?;
        self.move_to(at.clone(), false);
        self.picked = Some(Picked::Object(at));
        Ok(())
    }

    /// 쪽 위의 한 점(HWPUNIT)에 놓인 개체. 겹쳤으면 가장 안쪽의 것이다.
    pub fn object_at(&mut self, page: usize, x: f64, y: f64) -> Option<ObjectAddress> {
        let pages = self.active_pages();
        let page = pages.iter().nth(page)?;
        let inside =
            |from: i32, size: i32, at: f64| at >= f64::from(from) && at <= f64::from(from.saturating_add(size));
        let hits = page.objects().iter().filter(|own| {
            let area = own.area;
            inside(area.left.0, area.width.0, x) && inside(area.top.0, area.height.0, y)
        });
        // 글 뒤에 깔린 그림은 그 위의 글을 누를 때 고르지 않는다. 고르면 글을 끌어 고르려던 것이 그림을 옮기고, ⌫가 그림을 지운다.
        let hits = hits.filter(|own| !(is_behind(&own.control) && page.text_covers(&own.area, x, y)));
        let deep = |at: &Position| std::iter::successors(at.path.owner(), |(own, _)| own.path.owner()).count();
        let found = hits.max_by_key(|own| deep(&own.owner))?;
        ObjectAddress::of(self.document(), &found.owner)
    }

    /// 쪽 위의 한 점 바로 아래에 있는 글자와 링크. 커서를 옮기지 않는다. 글자도 링크가 걸린 개체도 없는 점이면 `None`이다.
    pub fn under(&mut self, page: usize, x: f64, y: f64) -> Option<Under> {
        /// 보이는 글자를 이만큼까지만 찾는다. 수십 쪽에 걸친 문단에서 쪽의 첫 줄 옆을 지나면, 앞의 글자가 모두 다른 쪽에 있어 문단의 처음까지 가게 된다.
        const NEAR: usize = 64;
        let pages = self.active_pages();
        let letter = pages.hit(page, x, y).and_then(|spot| {
            let Position { path, offset } = spot.position;
            let length = self.document().paragraph(&path)?.len();
            let at = |offset| Position {
                path: path.clone(),
                offset,
            };
            // 점이 글자의 오른쪽 반이면 커서는 그 글자의 뒤에 선다. 글자 사이에는 링크의 처음과 끝처럼 너비가 없는 것도 있어, 양쪽으로 처음 만나는 보이는 글자를 본다.
            let area = |offset: usize| {
                let areas = pages.areas_on(&(at(offset)..at(offset + 1)), page..page + 1);
                areas.into_iter().find(|own| own.width > 0.0)
            };
            let before = (0..offset).rev().take(NEAR).find_map(|own| Some((own, area(own)?)));
            let after = (offset..length).take(NEAR).find_map(|own| Some((own, area(own)?)));
            let holds = |own: &doocom_layout::Area| {
                (own.x..=own.x + own.width).contains(&x) && (own.top..=own.top + own.height).contains(&y)
            };
            let mut near = [before, after].into_iter().flatten();
            near.find(|(_, own)| holds(own)).map(|(offset, _)| at(offset))
        });
        let object = self.object_at(page, x, y);
        let object = object.and_then(|own| own.resolve(self.document()).ok());
        let document = self.document();
        let link = |at: &Position| {
            let own = fields::here(document, at)?.entry(document);
            own.link.is_some().then_some(own)
        };
        let at = letter.clone().or(object.clone())?;
        let link = letter
            .as_ref()
            .and_then(link)
            .or_else(|| object.as_ref().and_then(link));
        Some(Under {
            at: letter.map(|_| Address::at(document, &at)),
            link,
        })
    }

    /// 글 뒤에 깔린 개체의 이 점을 글이 덮고 있는가. 이미 고른 것의 몸통을 잡은 것인지 그 위의 글을 누른 것인지 가른다.
    pub fn is_text_over(&mut self, object: &ObjectAddress, page: usize, x: f64, y: f64) -> bool {
        let Ok(owner) = object.resolve(self.document()) else {
            return false;
        };
        let pages = self.active_pages();
        let Some(page) = pages.iter().nth(page) else {
            return false;
        };
        let mut own = page.objects().iter().filter(|own| own.owner == owner);
        own.any(|own| is_behind(&own.control) && page.text_covers(&own.area, x, y))
    }

    /// 쪽 위의 한 점을 누르면 고를 그림, 도형, 수식. 글상자는 테두리를 눌러야 고르고, 안쪽을 누르면 글을 고치려는 것이다. 표는 칸을 고치는 일이 많아 고르지 않는다. 아무것도 바꾸지 않아, 누르기 전에 물을 수 있다.
    pub fn pickable_at(&mut self, page: usize, x: f64, y: f64) -> Option<ObjectAddress> {
        /// 글상자의 테두리로 보는 폭(4pt)
        const EDGE: f64 = 400.0;
        let object = self.object_at(page, x, y)?;
        let pages = self.active_pages();
        let owner = object.resolve(self.document()).ok()?;
        let own = pages
            .iter()
            .nth(page)?
            .objects()
            .iter()
            .find(|own| own.owner == owner)?;
        let kind = kind_of(&own.control);
        let area = own.area;
        let (left, top) = (f64::from(area.left.0), f64::from(area.top.0));
        let (right, bottom) = (left + f64::from(area.width.0), top + f64::from(area.height.0));
        let near = |at: f64, edge: f64| (at - edge).abs() <= EDGE;
        let on_edge = near(x, left) || near(x, right) || near(y, top) || near(y, bottom);
        (kind != "table" && (kind != "text_box" || on_edge)).then_some(object)
    }

    /// 쪽 위의 한 점을 눌러 `pickable_at`이 말하는 것을 고른다. 고를 것이 없으면 거짓이고 아무것도 바뀌지 않는다.
    pub fn select_object_at(&mut self, page: usize, x: f64, y: f64) -> bool {
        self.pickable_at(page, x, y)
            .is_some_and(|object| self.select_object(&object).is_ok())
    }

    /// 지금 고른 것
    pub fn selected(&self) -> Selected {
        let document = self.document();
        let at = |own: &Position| Address::at(document, own);
        let picked = self.picked.as_ref().and_then(|own| match own {
            Picked::Object(owner) => ObjectAddress::of(document, owner).map(|object| Selected::Object { object }),
            Picked::Cells { table, first, last } => {
                let own = self.table_at(table)?;
                let Block {
                    top,
                    left,
                    bottom,
                    right,
                } = own.block_of(*first, *last)?;
                let corner = |row: u16, column: u16| own.cell_at(row, column);
                let (start, end) = (corner(top, left)?, corner(bottom - 1, right - 1)?);
                let path = |list: usize| ParagraphPath::inside(table, list, 0);
                let cell = |row: u16, column: u16| (usize::from(row), usize::from(column));
                Some(Selected::Cells {
                    table: ObjectAddress::of(document, table)?,
                    cells: CellRange {
                        first: cell(top, left),
                        last: cell(bottom - 1, right - 1),
                    },
                    from: Address::of(document, &path(start)),
                    to: Address::of(document, &self.last_of(&path(end))),
                })
            }
        });
        picked.unwrap_or_else(|| match self.selection() {
            Some(own) => Selected::Text {
                from: at(&own.start),
                to: at(&own.end),
            },
            None => Selected::Caret { at: at(self.caret()) },
        })
    }

    /// 같은 목록의 마지막 문단
    pub(crate) fn last_of(&self, path: &ParagraphPath) -> ParagraphPath {
        let next = |own: &ParagraphPath| Some(own.with_index(own.index() + 1));
        let all = std::iter::successors(Some(path.clone()), next);
        let known = all.take_while(|own| self.document().paragraph(own).is_some());
        known.last().unwrap_or_else(|| path.clone())
    }

    /// 줄마다 왼쪽부터 셀 때 커서가 있는 칸의 앞이나 뒤 칸에서, 이쪽에 가까운 글의 끝. 합친 칸은 한 번만 센다.
    pub(crate) fn beside_cell(&self, forward: bool) -> Option<Position> {
        let (owner, own) = self.caret().path.owner()?;
        let table = self.table_at(&owner)?;
        let here = table.cells.get(own).map(|cell| (cell.row, cell.column))?;
        let cells = table.cells.iter().enumerate();
        let cells = cells.map(|(list, cell)| ((cell.row, cell.column), list));
        let (_, next) = if forward {
            cells.filter(|(at, _)| *at > here).min()?
        } else {
            cells.filter(|(at, _)| *at < here).max()?
        };
        let first = ParagraphPath::inside(&owner, next, 0);
        let path = if forward { first } else { self.last_of(&first) };
        let offset = if forward {
            0
        } else {
            self.document().paragraph(&path)?.len()
        };
        Some(Position { path, offset })
    }

    /// 앞이나 뒤 칸의 처음으로 커서를 옮긴다(Tab). 표 안이 아니거나 그쪽에 칸이 없으면 거짓이다.
    pub fn step_cell(&mut self, forward: bool) -> bool {
        self.commit_composing();
        let Some(next) = self.beside_cell(forward) else {
            return false;
        };
        let start = Position {
            path: next.path.with_index(0),
            offset: 0,
        };
        self.move_to(start, false);
        true
    }

    /// 선택의 두 끝이 같은 표의 다른 칸에 있으면 그 표와 두 칸
    pub(crate) fn cells_apart(&self) -> Option<(Position, usize, usize)> {
        let around = |own: &Position| -> Vec<(Position, usize)> {
            std::iter::successors(own.path.owner(), |(own, _)| own.path.owner()).collect()
        };
        let (first, last) = (around(self.anchor()), around(self.caret()));
        first.into_iter().find_map(|(table, first)| {
            let (_, last) = last.iter().find(|(own, _)| *own == table)?;
            let cells = self.table_at(&table)?.cells.len();
            (first != *last && first < cells && *last < cells).then_some((table, first, *last))
        })
    }

    fn table_at(&self, owner: &Position) -> Option<&Table> {
        let paragraph = self.document().paragraph(&owner.path)?;
        let (_, control) = paragraph.controls().find(|(at, _)| *at == owner.offset)?;
        control.table.as_deref()
    }

    /// 커서는 마지막으로 고른 칸에 둔다. 블록을 풀고 글을 치면 거기에 들어간다.
    pub(crate) fn pick_cells(&mut self, table: Position, first: usize, last: usize) {
        let caret = Position {
            path: ParagraphPath::inside(&table, last, 0),
            offset: 0,
        };
        self.move_to(caret, false);
        self.picked = Some(Picked::Cells { table, first, last });
    }
}

/// 칸에서 그쪽으로 맞닿은 칸
fn beside(table: &Table, cell: usize, motion: Motion) -> Option<usize> {
    let own = table.cells.get(cell)?.block();
    let (row, column) = match motion {
        Motion::Left => (own.top, own.left.checked_sub(1)?),
        Motion::Right => (own.top, own.right),
        Motion::Up => (own.top.checked_sub(1)?, own.left),
        Motion::Down => (own.bottom, own.left),
        Motion::LineStart => (own.top, 0),
        Motion::LineEnd => (own.top, table.columns.checked_sub(1)?),
        Motion::DocumentStart => (0, 0),
        Motion::DocumentEnd => (table.rows.checked_sub(1)?, table.columns.checked_sub(1)?),
    };
    table.cell_at(row, column)
}
