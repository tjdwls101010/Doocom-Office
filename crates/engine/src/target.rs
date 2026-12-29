//! 명령이 가리키는 곳을 지금 문서에서 찾는다: 글의 범위, 칸의 묶음, 개체

use crate::{
    address::{Address, CellRange, ObjectAddress},
    edit::Part,
    follow::Walk,
    registry::{CommandError, Context},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    columns::ColumnWidths,
    document::Document,
    frame::Extent,
    object::TextBox,
    paragraph::{Control, ListRole, Paragraph, Setting},
    position::{ParagraphPath, Position},
    section_setup::Binding,
    step::{Side, Step, map_object_through, map_through},
    table::{Block, Table},
};
use std::{ops::Range, sync::Arc};

impl Context<'_> {
    /// 한 목록 안의 두 자리. 앞 명령이 경계에 넣은 글은 이 범위의 글이 아니므로 양 끝을 안쪽으로 찾는다. 빈 범위에서 나누기나 끼워 넣기가 일어나 뒤집히면 끝 자리의 빈 범위로 맞춘다.
    pub fn range(&self, from: &Address, to: &Address) -> Result<Range<Position>, CommandError> {
        let (whole_from, whole_to) = (self.locate(from, |_| 0)?, self.locate(to, |length| length)?);
        if !whole_from.path.same_list(&whole_to.path) {
            return Err(CommandError::Refused(
                "구역이나 표의 칸을 넘는 범위는 사용할 수 없다. 구역마다, 칸마다 따로 한다".into(),
            ));
        }
        if whole_from > whole_to {
            return Err(CommandError::Refused(format!(
                "범위의 처음이 끝보다 뒤에 있다(처음 {from}, 끝 {to})"
            )));
        }
        let (first, last) = (from, to);
        let from = self.resolve(from, Side::After, |_| 0)?;
        let to = self.resolve(to, Side::Before, |length| length)?;
        if self.is_torn(&whole_from.path, &whole_to.path, (&from.path, &to.path)) {
            return Err(CommandError::Refused(format!(
                "앞 명령이 문단을 옮겨 이 범위가 이어져 있지 않다(처음 {first}, 끝 {last}). 옮기는 명령을 뒤로 보내거나, 문단마다 따로 부른다"
            )));
        }
        if from > to {
            return Ok(to.clone()..to);
        }
        if !from.path.same_list(&to.path) {
            return Err(CommandError::Refused(
                "구역이나 표의 칸을 넘는 범위는 사용할 수 없다. 구역마다, 칸마다 따로 한다".into(),
            ));
        }
        Ok(from..to)
    }

    /// 앞 명령이 옮긴 문단이 이 범위에 끼었거나 빠졌는가. 두 끝만 따라가면 부른 적 없는 문단까지 범위에 든다.
    fn is_torn(
        &self,
        first: &ParagraphPath,
        last: &ParagraphPath,
        (from, to): (&ParagraphPath, &ParagraphPath),
    ) -> bool {
        if !self.draft.steps.iter().any(|own| matches!(own, Step::Move { .. })) {
            return false;
        }
        let walk = Walk::of(&self.draft.steps);
        let every = (0..)
            .map(|index| first.with_index(index))
            .take_while(|own| self.original.paragraph(own).is_some());
        every.into_iter().any(|path| {
            let is_mine = (first.index()..=last.index()).contains(&path.index());
            let now = walk.path(&path);
            // 지운 문단은 어디에도 없다.
            now.is_some_and(|now| {
                is_mine != (now.same_list(from) && (from.index()..=to.index()).contains(&now.index()))
            })
        })
    }

    /// 본문의 두 자리가 서로 다른 구역에 있으면, 구역마다의 범위. 구역의 설정은 들지 않는다. 빈 범위도 낸다.
    pub fn across_sections(&self, from: &Address, to: &Address) -> Result<Option<Vec<Range<Position>>>, CommandError> {
        let from = self.resolve(from, Side::After, |_| 0)?;
        let to = self.resolve(to, Side::Before, |length| length)?;
        let (first, last) = (from.path.section(), to.path.section());
        if !from.path.is_body() || !to.path.is_body() || first >= last {
            return Ok(None);
        }
        let part = |section: usize| {
            let count = self.draft.document.sections.get(section)?.paragraphs.len();
            let start = if section == first {
                from.clone()
            } else {
                let path = ParagraphPath::body(section, 0);
                let offset = self.draft.paragraph(&path)?.text_start();
                Position { path, offset }
            };
            let end = if section == last {
                to.clone()
            } else {
                let path = ParagraphPath::body(section, count.checked_sub(1)?);
                let offset = self.draft.paragraph(&path)?.len();
                Position { path, offset }
            };
            Some(start..end)
        };
        Ok(Some((first..=last).filter_map(part).collect()))
    }

    /// 모양을 바꿀 곳들. 한 표의 두 칸을 가리키면 그 둘을 모서리로 하는 네모의 칸 모두다. `inside`면 범위에 놓인 표와 글상자 안의 글까지 든다.
    pub fn span(&self, from: &Address, to: &Address, inside: bool) -> Result<Vec<Part>, CommandError> {
        let mut parts: Vec<Part> = match self.cell_block(from, to)? {
            Some(paths) => paths.iter().filter_map(|path| self.whole(path)).collect(),
            None => match self.across_sections(from, to)? {
                Some(ranges) => ranges
                    .iter()
                    .flat_map(|own| self.between(&own.start, &own.end))
                    .collect(),
                None => {
                    let Range { start, end } = self.range(from, to)?;
                    self.between(&start, &end)
                }
            },
        };
        if inside {
            let mut all = vec![];
            for part in parts {
                let held = |at: &Position| part.range.contains(&at.offset);
                all.extend(self.paragraphs_inside(&part.path, held));
                all.push(part);
            }
            parts = all;
        }
        Ok(parts)
    }

    /// 한 목록 안의 두 자리 사이에 걸친 문단들
    pub fn between(&self, start: &Position, end: &Position) -> Vec<Part> {
        let part = |index: usize| {
            let own = self.whole(&start.path.with_index(index))?;
            let first = if index == start.path.index() { start.offset } else { 0 };
            let last = if index == end.path.index() {
                end.offset
            } else {
                own.range.end
            };
            let to_end = index != end.path.index() || first <= own.range.start && last == own.range.end;
            Some(Part {
                range: first.min(last)..last,
                to_end,
                ..own
            })
        };
        (start.path.index()..=end.path.index()).filter_map(part).collect()
    }

    /// 문단 전체. 앞에 놓인 구역 설정은 뺀다.
    pub fn whole(&self, path: &ParagraphPath) -> Option<Part> {
        let paragraph = self.draft.paragraph(path)?;
        Some(Part {
            path: path.clone(),
            range: paragraph.text_start()..paragraph.len(),
            to_end: true,
        })
    }

    fn paragraphs_inside(&self, path: &ParagraphPath, held: impl Fn(&Position) -> bool) -> Vec<Part> {
        let Some(paragraph) = self.draft.paragraph(path) else {
            return vec![];
        };
        let mut left: Vec<(ParagraphPath, &Arc<Paragraph>)> = paragraph
            .inside(path)
            .filter(|(path, _)| path.owner().is_some_and(|(owner, _)| held(&owner)))
            .collect();
        let mut out = vec![];
        while let Some((path, paragraph)) = left.pop() {
            left.extend(paragraph.inside(&path));
            out.extend(self.whole(&path));
        }
        out
    }

    /// 두 주소가 한 표의 서로 다른 칸이면 그 사이의 칸에 든 문단들
    fn cell_block(&self, from: &Address, to: &Address) -> Result<Option<Vec<ParagraphPath>>, CommandError> {
        let (first, last) = (self.locate(from, |_| 0)?, self.locate(to, |length| length)?);
        let (Some((owner, a)), Some((other, b))) = (first.path.owner(), last.path.owner()) else {
            return Ok(None);
        };
        if owner != other || a == b {
            return Ok(None);
        }
        let first = self.resolve(from, Side::After, |_| 0)?;
        let last = self.resolve(to, Side::Before, |length| length)?;
        let (Some((owner, a)), Some((_, b))) = (first.path.owner(), last.path.owner()) else {
            return Ok(None);
        };
        let Some(control) = self.draft.control(&owner) else {
            return Ok(None);
        };
        let is_cell = |list: usize| control.lists.get(list).is_some_and(|own| own.role == ListRole::Cell);
        let table = control.table.as_deref().filter(|_| is_cell(a) && is_cell(b));
        let Some(block) = table.and_then(|table| table.block_of(a, b)) else {
            return Err(CommandError::Refused(format!(
                "한 표의 칸이 아니라 함께 고를 수 없다({from}, {to}). 따로 한다"
            )));
        };
        Ok(Some(paragraphs_of(&owner, control, block)))
    }

    /// 개체가 놓인 글자 자리
    pub fn object(&self, address: &ObjectAddress) -> Result<Position, CommandError> {
        let at = self.locate_object(address)?;
        self.follow(address, |steps| map_object_through(steps, &at))
    }

    fn locate_object(&self, address: &ObjectAddress) -> Result<Position, CommandError> {
        address
            .resolve(self.original)
            .map_err(|reason| bad_object(address, reason))
    }

    /// 표가 놓인 글자 자리와 그 틀
    pub fn table(&self, address: &ObjectAddress) -> Result<(Position, &Table), CommandError> {
        let at = self.object(address)?;
        let control = self.draft.control(&at);
        let table = control.and_then(|control| control.table.as_deref());
        let table = table.ok_or_else(|| bad_object(address, "표가 아니거나, 칸의 위치를 읽을 수 없는 표다".into()))?;
        Ok((at, table))
    }

    /// 표의 칸 묶음. 적지 않으면 표 전체다. 합친 칸이 걸치면 그 칸을 다 품도록 넓힌다.
    pub fn cells(&self, address: &ObjectAddress, cells: Option<CellRange>) -> Result<Block, CommandError> {
        let (_, table) = self.table(address)?;
        let Some(CellRange { first, last }) = cells else {
            return Ok(table.whole());
        };
        let list = |(row, column)| self.cell(address, row, column);
        let block = table.block_of(list(first)?, list(last)?);
        block.ok_or_else(|| CommandError::Internal("칸을 찾을 수 없다".into()))
    }

    /// 연 시점의 `row`줄 `column`칸(0부터)을 덮던 칸이 지금 몇 번째 칸인가
    fn cell(&self, address: &ObjectAddress, row: usize, column: usize) -> Result<usize, CommandError> {
        let at = self.locate_object(address)?;
        let table = self.original_table(address)?;
        let found = u16::try_from(row).ok().zip(u16::try_from(column).ok());
        let found = found.and_then(|(row, column)| table.cell_at(row, column));
        let size = || format!("이 표는 {}행 {}열이다", table.rows, table.columns);
        let list = found.ok_or_else(|| bad_object(address, size()))?;
        let inside = Position {
            path: ParagraphPath::inside(&at, list, 0),
            offset: 0,
        };
        let now = self.follow(address, |steps| map_through(steps, &inside, Side::Before))?;
        let owner = now.path.owner();
        owner
            .map(|(_, list)| list)
            .ok_or_else(|| CommandError::Internal("칸이 표 밖으로 나갔다".into()))
    }

    fn original_table(&self, address: &ObjectAddress) -> Result<&Table, CommandError> {
        let at = self.locate_object(address)?;
        let paragraph = self.original.paragraph(&at.path);
        let control = paragraph.and_then(|own| own.controls().find(|(offset, _)| *offset == at.offset));
        let table = control.and_then(|(_, control)| control.table.as_deref());
        table.ok_or_else(|| bad_object(address, "표가 아니거나, 칸의 위치를 읽을 수 없는 표다".into()))
    }

    /// 연 시점의 `row`번째(1부터) 줄이 지금 몇 번째(0부터) 줄인가
    pub fn row(&self, address: &ObjectAddress, row: u16) -> Result<u16, CommandError> {
        self.track_line(address, row, true)
    }

    /// 연 시점의 `column`번째(1부터) 칸이 지금 몇 번째(0부터) 칸인가
    pub fn column(&self, address: &ObjectAddress, column: u16) -> Result<u16, CommandError> {
        self.track_line(address, column, false)
    }

    /// 연 시점의 줄(또는 열)이 지금 몇 번째인가. 그 줄(열)에 걸친 칸이 하나라도 남아 있으면 남아 있는 것이다.
    fn track_line(&self, address: &ObjectAddress, line: u16, is_row: bool) -> Result<u16, CommandError> {
        let original = self.original_table(address)?;
        let (total, unit) = if is_row {
            (original.rows, "행")
        } else {
            (original.columns, "열")
        };
        let at = line.checked_sub(1).filter(|at| *at < total);
        let at = at.ok_or_else(|| bad_object(address, format!("{line}{unit}이 없다. 이 표는 {total}{unit}이다")))?;
        let (_, current) = self.table(address)?;
        let start_of = |cell: &doocom_model::table::Cell| if is_row { cell.row } else { cell.column };
        let span_of = |cell: &doocom_model::table::Cell| if is_row { cell.row_span } else { cell.column_span };
        let mut last_err = None;
        let mut started = false;
        let mut found: Option<u16> = None;
        for cell in original.cells.iter().filter(|cell| start_of(cell) == at) {
            started = true;
            match self.cell(address, cell.row.into(), cell.column.into()) {
                Ok(list) => {
                    let now = current.cells.get(list).map_or(at, start_of);
                    found = Some(found.map_or(now, |best| best.max(now)));
                }
                Err(err) => last_err = Some(err),
            }
        }
        if let Some(now) = found {
            return Ok(now);
        }
        if !started {
            for cell in original
                .cells
                .iter()
                .filter(|cell| start_of(cell) < at && at < start_of(cell) + span_of(cell).max(1))
            {
                match self.cell(address, cell.row.into(), cell.column.into()) {
                    Ok(list) => {
                        if let Some(now) = current.cells.get(list) {
                            let delta = at - start_of(cell);
                            if delta < span_of(now).max(1) {
                                return Ok(start_of(now) + delta);
                            }
                        }
                    }
                    Err(err) => last_err = Some(err),
                }
            }
        }
        Err(last_err.unwrap_or_else(|| bad_object(address, format!("{line}{unit}이 지워졌다"))))
    }
}

/// 이 문단의 글이 쓸 수 있는 너비. 새 표와 글상자의 너비가 된다.
pub fn room(document: &Document, path: &ParagraphPath) -> HwpUnit {
    let own = match path.owner() {
        None => column_width(document, path),
        Some((owner, list)) => {
            let outer = document.paragraph(&owner.path);
            let control = outer.and_then(|own| own.controls().find(|(at, _)| *at == owner.offset));
            let cell = control.and_then(|(_, control)| {
                let table = control.table.as_deref()?;
                let cell = table.cells.get(list)?;
                let sides = if cell.own_padding { cell.padding } else { table.padding };
                Some(cell.width - sides.left - sides.right)
            });
            let inside = || {
                let frame = control?.1.frame.as_deref()?;
                match frame.width {
                    Extent::Length(width) => Some(width - TextBox::MARGIN.left - TextBox::MARGIN.right),
                    Extent::Share { .. } => None,
                }
            };
            cell.or_else(inside).unwrap_or_else(|| room(document, &owner.path))
        }
    };
    let shape = document
        .paragraph(path)
        .and_then(|own| document.styles.para_shape(own.para_shape));
    let margins = shape.map_or(HwpUnit::ZERO, |own| {
        document.styles.length(own.margin_left) + document.styles.length(own.margin_right)
    });
    // 여백이 너비보다 큰 문서도 있다.
    if own > margins {
        own - margins
    } else {
        own.max(HwpUnit(1000))
    }
}

/// 본문 문단이 놓이는 단의 너비. 단마다 너비가 다르면 첫 단의 것이다.
fn column_width(document: &Document, path: &ParagraphPath) -> HwpUnit {
    let Some(section) = document.sections.get(path.section()) else {
        return HwpUnit::ZERO;
    };
    let page = &section.page;
    let beside = if section.setup.binding == Binding::Top {
        HwpUnit::ZERO
    } else {
        page.gutter
    };
    let width = page.width - page.left - page.right - beside;
    let until = section.paragraphs.iter().take(path.index() + 1);
    let settings = until
        .flat_map(|own| own.controls())
        .filter_map(|(_, control)| match &control.setting {
            Some(Setting::Columns(own)) => Some(own),
            _ => None,
        });
    match settings.last() {
        Some(own) if own.count > 1 => match &own.widths {
            ColumnWidths::Equal { gap } => {
                let count = i32::from(own.count);
                HwpUnit((width.0 - gap.0.saturating_mul(count - 1)) / count)
            }
            ColumnWidths::Each(shares) => {
                let whole: i64 = shares.iter().map(|own| i64::from(own.width) + i64::from(own.gap)).sum();
                let first = shares.first().map_or(0, |own| i64::from(own.width));
                HwpUnit((i64::from(width.0) * first / whole.max(1)) as i32)
            }
        },
        _ => width,
    }
}

pub fn bad_object(address: &ObjectAddress, reason: String) -> CommandError {
    CommandError::BadAddress {
        address: address.to_string(),
        reason,
    }
}

/// 문단 맨 앞(글 시작 앞)에 단 설정이 놓여 있는가
pub(crate) fn has_leading_columns(paragraph: &Paragraph) -> bool {
    let start = paragraph.text_start();
    paragraph
        .controls()
        .take_while(|(at, _)| *at < start)
        .any(|(_, own)| own.kind == doocom_model::paragraph::ControlKind::Columns)
}

/// 본문의 범위를 구역 경계와 구역 가운데의 문단 앞 단 설정에서 나눈다. 각 조각은 설정을 건드리지 않고 지울 수 있다. 빈 조각은 뺀다.
pub(crate) fn body_ranges(document: &Document, range: Range<Position>) -> Vec<Range<Position>> {
    if range.start >= range.end {
        return vec![];
    }
    if !range.start.path.is_body() || !range.end.path.is_body() {
        return vec![range];
    }
    let (first_section, last_section) = (range.start.path.section(), range.end.path.section());
    let mut out = vec![];
    for section in first_section..=last_section {
        let Some(paragraphs) = document.sections.get(section).map(|own| &own.paragraphs) else {
            continue;
        };
        if paragraphs.is_empty() {
            continue;
        }
        let first = if section == first_section {
            range.start.path.index()
        } else {
            0
        };
        let last = if section == last_section {
            range.end.path.index()
        } else {
            paragraphs.len() - 1
        };
        let edge = |index: usize, offset: usize| Position {
            path: ParagraphPath::body(section, index),
            offset,
        };
        let mut start = if section == first_section {
            range.start.clone()
        } else {
            edge(0, paragraphs[0].text_start())
        };
        for index in first + 1..=last {
            if has_leading_columns(&paragraphs[index]) {
                let end = edge(index - 1, paragraphs[index - 1].len());
                if start < end {
                    out.push(start..end);
                }
                start = edge(index, paragraphs[index].text_start());
            }
        }
        let end = if section == last_section {
            range.end.clone()
        } else {
            edge(last, paragraphs[last].len())
        };
        if start < end {
            out.push(start..end);
        }
    }
    out
}

/// 칸 묶음에 든 문단들의 길
pub fn paragraphs_of(owner: &Position, control: &Control, block: Block) -> Vec<ParagraphPath> {
    let table = control.table.as_deref();
    let cells = table.into_iter().flat_map(|table| table.cells_in(block));
    let paths = cells.flat_map(|list| {
        let count = control.lists.get(list).map_or(0, |own| own.paragraphs.len());
        (0..count).map(move |index| (list, index))
    });
    paths
        .map(|(list, index)| ParagraphPath::inside(owner, list, index))
        .collect()
}
