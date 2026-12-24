//! 문단 목록 하나를 단에 위에서부터 놓는다. 본문은 쪽과 단을 넘어가고, 칸·글상자·각주·머리말은 끝이 없는 단 하나에 놓는다.
//!
//! 한글이 저장한 줄의 자리가 있으면, 연 순간에 같은 규칙으로 놓아 보며 "우리 예측과 저장값의 차이"를 줄마다 적어 둔다(배우기). 다시 놓을 때는 예측에 그 차이를 더한다. 그래서 고치지 않은 문서는 저장된 배치 그대로이고, 고치면 고친 만큼만 움직인다.

use crate::{
    content::{Column, Hung, Item, Known, Note, Placed, Remark, Sheet, Shift, Turn},
    line_break::Shaper,
    measure::Measure,
    object::{Margins, Object, Span, Zone, below, openings},
    reflow::around,
    stored_turn::{Follows, turns_page},
    table::{Breaker, Fragment},
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    columns::{ColumnKind, ColumnOrder, ColumnWidths, Columns},
    frame::{Align, TextWrap},
    section_setup::NoteShape,
    source_token::SourceToken,
    stored_layout::Line,
    style::Styles,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// 다시 놓으며 쪽이 바뀌는 것을 되풀이해 맞추는 한도
const TURNS: usize = 8;
/// 배분 다단의 높이를 맞출 때 함께 보는 문단의 수
const BALANCED: usize = 600;
/// 다음 문단과 함께 묶인 문단들을 한 번에 보는 수. 한 쪽보다 긴 묶음은 어차피 옮기지 않는다.
const CHAINED: usize = 600;
/// 한 쪽에서 감추는 빈 줄의 수
const HIDDEN: u8 = 2;

/// 글이 흐르는 영역
#[derive(Clone, Copy, Debug)]
pub(crate) struct Field {
    pub width: HwpUnit,
    pub height: HwpUnit,
    pub paper_width: HwpUnit,
    pub paper_height: HwpUnit,
    /// 종이의 왼쪽 위에서 본문의 왼쪽 위까지
    pub paper_left: HwpUnit,
    pub paper_top: HwpUnit,
    /// 쪽이 없다: 칸, 글상자, 각주
    pub endless: bool,
    /// 쪽의 맨 위에 오는 빈 줄을 감춘다.
    pub hide_empty_lines: bool,
    pub footnotes: NoteShape,
}

impl Field {
    pub fn endless(width: HwpUnit) -> Self {
        let height = HwpUnit(i32::MAX / 4);
        Field {
            width,
            height,
            paper_width: width,
            paper_height: height,
            paper_left: HwpUnit::ZERO,
            paper_top: HwpUnit::ZERO,
            endless: true,
            hide_empty_lines: false,
            footnotes: NoteShape::FOOTNOTE,
        }
    }
}

/// 어디까지 놓았는가
#[derive(Clone, Debug)]
struct Cursor {
    page: usize,
    block: usize,
    column: usize,
    /// 새 단을 열 때마다 는다.
    serial: usize,
    /// 본문의 위 끝에서 단의 위 끝까지
    top: HwpUnit,
    /// 단의 위 끝에서 다음 줄까지
    y: HwpUnit,
    /// 이 단에 놓은 줄의 수
    placed: usize,
    hidden: u8,
    /// 이 쪽에서 앞 단들이 내려온 가장 아래. 본문의 위 끝에서 잰다.
    low: HwpUnit,
    zones: Vec<Zone>,
    notes: Vec<HwpUnit>,
    /// 각주가 넘쳐 더 놓을 자리가 없다.
    full: bool,
    /// 다음 단의 맨 위로 넘긴 개체
    waiting: Vec<Waiting>,
    /// 다음 단으로 넘긴 각주
    notes_left: Vec<Note>,
    setting: Arc<Columns>,
    /// 배분 다단에서 맞춘 높이와, 그것을 정한 (쪽, 단 묶음)
    cap: Option<HwpUnit>,
    capped: Option<(usize, usize)>,
    /// 이 단에 마지막으로 놓은 줄
    last: Option<Last>,
    /// 앞 단들에 마지막으로 놓은 줄
    turned_from: Option<Last>,
    /// 저장된 자리에 더해야 이 단의 자리가 되는 값. 저장된 자리를 믿지 않고 다시 놓은 줄부터 0이 아니다.
    base: HwpUnit,
}

/// 놓은 줄
#[derive(Clone, Copy, Debug)]
struct Last {
    line: Line,
    /// 파일에 적힌 자리. 배울 때 다시 놓은 줄에서만 `line.top`과 다르다.
    written: HwpUnit,
}

impl Last {
    fn as_written(&self) -> Line {
        Line {
            top: self.written,
            ..self.line
        }
    }
}

#[derive(Clone, Debug)]
struct Waiting {
    item: usize,
    offset: usize,
    object: Arc<Object>,
    margins: Margins,
    breaker: Option<Breaker>,
    continued: bool,
}

/// 개체가 달린 줄
struct Host {
    /// 위 간격을 넣기 전의 자리
    y: HwpUnit,
    before: HwpUnit,
    height: HwpUnit,
}

/// 쪽이나 종이에 자리를 정한 개체
#[derive(Clone, Debug)]
struct Fixed {
    item: usize,
    offset: usize,
    object: Arc<Object>,
    margins: Margins,
    column: usize,
}

/// 문단에 달린 고정된 개체와 그것이 놓인 쪽
#[derive(Clone, Debug)]
pub(crate) struct Pin {
    paragraph: SourceToken,
    offset: usize,
    page: usize,
    column: usize,
}

pub(crate) struct Flow<'a> {
    pub measure: &'a mut Measure,
    pub styles: &'a Arc<Styles>,
    pub field: Field,
    pub items: &'a [Item],
    /// 쪽마다, 자리가 정해진 개체. 같은 쪽의 앞선 줄에도 미치므로 미리 놓아 본 결과를 쓴다.
    fixed: HashMap<usize, Vec<Fixed>>,
    /// 배운 차이. `items`와 짝이다.
    pub learned: Vec<Arc<[Shift]>>,
    pub cuts: Vec<usize>,
}

impl<'a> Flow<'a> {
    pub fn new(measure: &'a mut Measure, styles: &'a Arc<Styles>, field: Field, items: &'a [Item]) -> Self {
        Flow {
            measure,
            styles,
            field,
            items,
            fixed: HashMap::new(),
            learned: vec![],
            cuts: vec![],
        }
    }

    /// 쪽이나 종이에 자리를 정한 개체가 놓일 쪽을 미리 안다. 연 순간의 것에서 시작하면 되풀이가 같은 답으로 모인다.
    pub fn expect(&mut self, pins: &[Pin]) {
        if pins.is_empty() {
            return;
        }
        let items = self.items.iter().enumerate();
        let items: HashMap<_, _> = items.map(|(index, item)| (item.paragraph.source, index)).collect();
        for pin in pins {
            let Some(item) = items.get(&Some(pin.paragraph)).copied() else {
                continue;
            };
            let own = &self.items[item];
            let object = own.objects.iter().find(|(offset, _)| *offset == pin.offset);
            let Some((_, object)) = object.filter(|(_, object)| object.is_fixed() && object.pushes_text()) else {
                continue;
            };
            self.fixed.entry(pin.page).or_default().push(Fixed {
                item,
                offset: pin.offset,
                object: object.clone(),
                margins: own.rules.margins,
                column: pin.column,
            });
        }
    }

    /// 놓은 뒤에, 쪽이나 종이에 자리를 정한 개체가 놓인 쪽
    pub fn pins(&self) -> Vec<Pin> {
        let own = self.fixed.iter();
        let own = own.flat_map(|(page, own)| own.iter().map(move |own| (*page, own)));
        own.filter_map(|(page, own)| {
            Some(Pin {
                paragraph: self.items[own.item].paragraph.source?,
                offset: own.offset,
                page,
                column: own.column,
            })
        })
        .collect()
    }

    /// 처음부터 끝까지 놓는다.
    pub fn run(&mut self) -> Sheet {
        let places = |fixed: &HashMap<usize, Vec<Fixed>>| {
            let own = fixed.iter();
            let own = own.flat_map(|(page, own)| own.iter().map(move |f| (f.item, f.offset, *page, f.column)));
            let mut own: Vec<_> = own.collect();
            own.sort_unstable();
            own
        };
        // 앞의 글을 밀면 제 문단까지 다른 쪽으로 밀려나는 개체. 앞의 글은 밀지 않게 해야 되풀이가 끝난다.
        let mut loose: HashSet<(usize, usize)> = HashSet::new();
        let mut before = places(&self.fixed);
        for _ in 1..TURNS {
            let sheet = self.run_once();
            if self.field.endless {
                return sheet;
            }
            let mut fixed: HashMap<usize, Vec<Fixed>> = HashMap::new();
            for column in &sheet.columns {
                let own = column.objects.iter();
                let own = own.filter(|hung| hung.object.is_fixed() && hung.object.pushes_text());
                let own = own.map(|hung| Fixed {
                    item: hung.item,
                    offset: hung.offset,
                    object: hung.object.clone(),
                    margins: self.items[hung.item].rules.margins,
                    column: self.index_of(column, &sheet),
                });
                let own: Vec<Fixed> = own.collect();
                if !own.is_empty() {
                    fixed.entry(column.page).or_default().extend(own);
                }
            }
            let found = places(&fixed);
            let moved = before.iter().filter(|own| !found.contains(own));
            loose.extend(moved.map(|(item, offset, ..)| (*item, *offset)));
            for own in fixed.values_mut() {
                own.retain(|own| !loose.contains(&(own.item, own.offset)));
            }
            let found = places(&fixed);
            if found == before {
                return sheet;
            }
            before = found;
            self.fixed = fixed;
        }
        self.run_once()
    }

    /// 한 단 묶음 안에서 몇 번째 단인가
    fn index_of(&self, column: &Column, sheet: &Sheet) -> usize {
        let same = sheet
            .columns
            .iter()
            .filter(|other| (other.page, other.block) == (column.page, column.block));
        same.take_while(|other| !std::ptr::eq(*other, column)).count()
    }

    fn run_once(&mut self) -> Sheet {
        let mut sheet = Sheet::default();
        self.learned.clear();
        self.cuts.clear();
        let setting = Arc::new(Columns::default());
        let mut cursor = Cursor {
            page: 0,
            block: 0,
            column: 0,
            serial: 0,
            top: HwpUnit::ZERO,
            y: HwpUnit::ZERO,
            placed: 0,
            hidden: 0,
            low: HwpUnit::ZERO,
            zones: vec![],
            notes: vec![],
            full: false,
            waiting: vec![],
            notes_left: vec![],
            setting,
            cap: None,
            capped: None,
            last: None,
            turned_from: None,
            base: HwpUnit::ZERO,
        };
        // 첫 단은 첫 문단의 단 설정을 읽고 연다.
        if let Some(first) = self.items.first().and_then(|item| item.columns.last()) {
            cursor.setting = first.clone();
        }
        self.open(&mut cursor, Some(&mut sheet));
        for index in 0..self.items.len() {
            self.paragraph(&mut cursor, index, &mut sheet);
        }
        // 넘긴 개체와 각주가 남았으면 쪽을 더 연다.
        while !cursor.waiting.is_empty() || !cursor.notes_left.is_empty() {
            let left = (cursor.waiting.len(), cursor.notes_left.len());
            self.turn(&mut cursor, false, Some(&mut sheet));
            let stuck = cursor.waiting.iter().all(|waiting| waiting.breaker.is_none())
                && left == (cursor.waiting.len(), cursor.notes_left.len())
                && cursor.notes_left.is_empty();
            if stuck {
                break;
            }
        }
        sheet
    }

    /// 단들의 가로 구간
    fn columns(&self, setting: &Columns) -> Vec<Span> {
        columns(setting, self.field.width)
    }

    fn column(&self, cursor: &Cursor) -> Span {
        let own = self.columns(&cursor.setting);
        own[cursor.column.min(own.len() - 1)]
    }

    /// 지금 자리에 새 단을 연다. 기다리던 개체와 각주를 먼저 놓는다.
    fn open(&mut self, cursor: &mut Cursor, mut sheet: Option<&mut Sheet>) {
        let span = self.column(cursor);
        if let Some(sheet) = sheet.as_deref_mut() {
            sheet.columns.push(Column {
                page: cursor.page,
                left: span.left,
                top: cursor.top,
                width: span.right - span.left,
                block: cursor.block,
                setting: cursor.setting.clone(),
                ..Column::default()
            });
        }
        cursor.serial += 1;
        cursor.y = HwpUnit::ZERO;
        cursor.placed = 0;
        cursor.hidden = 0;
        cursor.full = false;
        cursor.turned_from = cursor.last.take().or(cursor.turned_from);
        cursor.base = HwpUnit::ZERO;
        cursor.zones.clear();
        let mut top = HwpUnit::ZERO;
        for waiting in std::mem::take(&mut cursor.waiting) {
            top = self.hang_waiting(cursor, waiting, top, sheet.as_deref_mut());
        }
        for note in std::mem::take(&mut cursor.notes_left) {
            self.add_note(cursor, note, HwpUnit::ZERO, sheet.as_deref_mut());
        }
        let fixed = self.fixed.get(&cursor.page).into_iter().flatten();
        let fixed = fixed.filter(|own| {
            let of_paper = matches!(
                own.object.frame.horizontal.area,
                doocom_model::frame::Area::Page | doocom_model::frame::Area::Paper
            );
            of_paper || own.column == cursor.column
        });
        let zones = fixed.map(|own| {
            let top = own.object.top(&self.field, HwpUnit::ZERO, cursor.top);
            self.zone(&own.object, top, span, own.margins, (own.item, own.offset))
        });
        cursor.zones.extend(zones);
    }

    /// 다음 단으로 간다. `page`면 다음 쪽의 첫 단이다.
    fn turn(&mut self, cursor: &mut Cursor, page: bool, sheet: Option<&mut Sheet>) {
        cursor.low = cursor.low.max(cursor.top + cursor.y);
        let across = self.field.footnotes.place == doocom_model::section_setup::NotePlace::AcrossColumns;
        if page || cursor.column + 1 >= usize::from(cursor.setting.count) {
            cursor.page += 1;
            cursor.column = 0;
            cursor.top = HwpUnit::ZERO;
            cursor.low = HwpUnit::ZERO;
            cursor.notes.clear();
        } else {
            cursor.column += 1;
            if !across {
                cursor.notes.clear();
            }
        }
        self.open(cursor, sheet);
    }

    /// 규칙 "단 묶음": 한 쪽에서 단 설정이 바뀌면 앞 단들의 가장 아래에서 새 단들이 시작한다.
    fn new_block(&mut self, cursor: &mut Cursor, setting: &Arc<Columns>, sheet: Option<&mut Sheet>) {
        cursor.top = cursor.low.max(cursor.top + cursor.y);
        cursor.low = cursor.top;
        cursor.block += 1;
        cursor.column = 0;
        cursor.setting = setting.clone();
        self.open(cursor, sheet);
        cursor.placed = 1;
    }

    /// 단에 글이 들어갈 수 있는 아래쪽 끝
    fn limit(&self, cursor: &Cursor) -> HwpUnit {
        if cursor.full {
            return HwpUnit(-1);
        }
        cursor
            .cap
            .unwrap_or_else(|| self.field.height - cursor.top - self.notes_height(&cursor.notes))
    }

    /// 각주들과 구분선이 차지하는 높이
    fn notes_height(&self, notes: &[HwpUnit]) -> HwpUnit {
        let shape = &self.field.footnotes;
        let Some(between) = notes.len().checked_sub(1) else {
            return HwpUnit::ZERO;
        };
        let gaps: HwpUnit = std::iter::repeat_n(shape.between_notes, between).sum();
        shape.above_line + shape.below_line + notes.iter().copied().sum() + gaps
    }

    /// 본문이 `y`까지 찬 단에 각주를 놓는다. 다 들어가지 않으면 들어가는 줄까지만 놓고 나머지는 다음 단으로 넘긴다.
    fn add_note(&mut self, cursor: &mut Cursor, note: Note, y: HwpUnit, sheet: Option<&mut Sheet>) {
        let rows = note.remark.block.rows();
        let rows = &rows[note.lines.clone()];
        let Some(first) = rows.first().map(|row| row.0) else {
            return;
        };
        let mut heights = cursor.notes.clone();
        heights.push(HwpUnit::ZERO);
        let room = self.field.height - cursor.top - y - self.notes_height(&heights);
        // 비어 있는 단에도 들어가지 않는 줄은 그대로 놓는다. 아니면 끝없이 넘어간다.
        let least = usize::from(cursor.placed == 0 && cursor.notes.is_empty() && !cursor.full);
        let fits = if cursor.full {
            0
        } else {
            rows.iter().take_while(|row| row.1 - first <= room).count().max(least)
        };
        let split = note.lines.start + fits;
        if fits > 0 {
            let height = rows[fits - 1].1 - first;
            cursor.notes.push(height);
            if let Some(column) = sheet.and_then(|sheet| sheet.columns.last_mut()) {
                column.notes.push(Note {
                    lines: note.lines.start..split,
                    height,
                    ..note.clone()
                });
            }
        }
        if split < note.lines.end {
            cursor.full = true;
            cursor.notes_left.push(Note {
                lines: split..note.lines.end,
                ..note
            });
        }
    }

    fn zone(&self, object: &Object, top: HwpUnit, column: Span, margins: Margins, owner: (usize, usize)) -> Zone {
        Zone {
            top,
            bottom: top + object.outer_height(),
            span: object.span(&self.field, column, margins),
            whole: object.frame.wrap == TextWrap::TopAndBottom,
            flow: object.frame.flow,
            owner,
        }
    }

    /// 표에서 `top`부터 지금 단에 들어가는 만큼 떼어 낸다. 칸 안의 각주도 그 줄이 놓인 쪽의 아래에 놓이므로 표가 쓸 자리가 그만큼 준다.
    fn cut(
        &self,
        cursor: &Cursor,
        breaker: &mut Breaker,
        object: &Object,
        offset: usize,
        top: HwpUnit,
        at_top: bool,
    ) -> Option<(Fragment, Vec<Remark>)> {
        let room = self.limit(cursor) - top - object.around();
        let mut taken = HwpUnit::ZERO;
        loop {
            let mut trial = breaker.clone();
            let fragment = trial.next(room - taken, at_top)?;
            let remarks = object.remarks(offset, Some(&fragment));
            let mut heights = cursor.notes.clone();
            heights.extend(remarks.iter().map(|remark| remark.block.height));
            let added = self.notes_height(&heights) - self.notes_height(&cursor.notes);
            // 각주까지 들어가거나, 더 줄여도 소용없으면 이대로 둔다.
            if added <= taken || fragment.height + added <= room || remarks.is_empty() {
                *breaker = trial;
                return Some((fragment, remarks));
            }
            taken = added;
        }
    }

    /// 앞 단에서 넘어온 개체를 `top`에 놓고, 그다음에 올 수 있는 자리를 낸다.
    fn hang_waiting(
        &mut self,
        cursor: &mut Cursor,
        mut waiting: Waiting,
        top: HwpUnit,
        mut sheet: Option<&mut Sheet>,
    ) -> HwpUnit {
        let span = self.column(cursor);
        let object = waiting.object.clone();
        let mut zone = self.zone(&object, top, span, waiting.margins, (waiting.item, waiting.offset));
        let mut fragment = None;
        let mut remarks = object.remarks(waiting.offset, None);
        if let Some(breaker) = &mut waiting.breaker {
            match self.cut(cursor, breaker, &object, waiting.offset, top, top == HwpUnit::ZERO) {
                Some((own, notes)) => {
                    zone.bottom = top + own.height + object.around();
                    (fragment, remarks) = (Some(own), notes);
                    if !breaker.finished() {
                        zone.bottom = zone.bottom.max(self.limit(cursor));
                    }
                }
                // 앞의 것들이 자리를 다 썼다. 다시 다음 단으로 간다.
                None => {
                    cursor.waiting.push(waiting);
                    return top;
                }
            }
        }
        let filled = zone.bottom;
        if let Some(column) = sheet.as_deref_mut().and_then(|sheet| sheet.columns.last_mut()) {
            column.objects.push(Hung {
                item: waiting.item,
                offset: waiting.offset,
                left: zone.span.left + object.frame.margin.left,
                top: top + object.body_top(),
                object: object.clone(),
                fragment,
                continued: waiting.continued,
            });
        }
        let pushes = object.pushes_text();
        if pushes {
            cursor.zones.push(zone);
        }
        for remark in remarks {
            self.add_note(cursor, Note::whole(waiting.item, remark), filled, sheet.as_deref_mut());
        }
        if waiting.breaker.as_ref().is_some_and(|breaker| !breaker.finished()) {
            waiting.continued = true;
            cursor.waiting.push(waiting);
        }
        if pushes { filled } else { top }
    }

    /// 문단 하나를 놓는다. 놓기 전에 단 설정과 쪽 나누기를 따른다.
    fn paragraph(&mut self, cursor: &mut Cursor, index: usize, sheet: &mut Sheet) {
        let items = self.items;
        let item = &items[index];
        let mut fresh = false;
        if !self.field.endless {
            for setting in &item.columns {
                if cursor.placed > 0 && !item.rules.starts_page {
                    self.new_block(cursor, setting, Some(sheet));
                    fresh = true;
                } else if !Arc::ptr_eq(&cursor.setting, setting) {
                    cursor.setting = setting.clone();
                    // 아직 아무것도 놓지 않은 단이라 너비만 고친다.
                    if cursor.placed == 0 && cursor.column == 0 {
                        let span = self.column(cursor);
                        if let Some(column) = sheet.columns.last_mut() {
                            (column.left, column.width) = (span.left, span.right - span.left);
                            column.setting = setting.clone();
                        }
                    }
                }
            }
            if cursor.placed > 0 && item.rules.starts_page {
                self.turn(cursor, true, Some(sheet));
            } else if cursor.placed > 0 && item.rules.starts_column && !fresh {
                self.turn(cursor, false, Some(sheet));
            }
            if !item.columns.is_empty() || cursor.capped != Some((cursor.page, cursor.block)) {
                cursor.cap = None;
                cursor.capped = Some((cursor.page, cursor.block));
                if cursor.setting.count > 1 && cursor.setting.kind == ColumnKind::Balanced {
                    cursor.cap = self.balance(cursor, index);
                }
            }
        }
        cursor.y += item.gap;
        let shifts = self.place(cursor, index, Some(sheet));
        self.learned.push(shifts.into());
    }

    /// 배분 다단: 단 설정이 끝날 때까지의 글이 지금 쪽에 다 들어가면, 다 들어가는 가장 낮은 높이로 단을 맞춘다.
    fn balance(&mut self, cursor: &Cursor, index: usize) -> Option<HwpUnit> {
        let rest = self.items[index + 1..].iter();
        let run = rest
            .take_while(|item| item.columns.is_empty() && !item.rules.starts_page)
            .count();
        let run = index..index + 1 + run;
        if run.len() > BALANCED || self.items[run.clone()].iter().any(|item| item.rules.starts_column) {
            return None;
        }
        let height = self.field.height - cursor.top;
        let mut fits = |cap: Option<HwpUnit>| {
            let mut trial = cursor.clone();
            trial.cap = cap;
            run.clone().all(|index| {
                self.place(&mut trial, index, None);
                trial.page == cursor.page
            })
        };
        if !fits(None) {
            return None;
        }
        let (mut low, mut high) = (0, height.0);
        while high - low > 4 {
            let middle = low + (high - low) / 2;
            if fits(Some(HwpUnit(middle))) {
                high = middle;
            } else {
                low = middle;
            }
        }
        Some(HwpUnit(high))
    }

    /// 문단 보호와 다음 문단과 함께: 지금 자리에 놓으면 갈라져서 통째로 다음 단으로 가야 하는가
    fn moves_whole(&mut self, cursor: &Cursor, index: usize) -> bool {
        let items = self.items;
        let here = cursor.serial;
        let mut trial = cursor.clone();
        // 묶인 문단들을 차례로 놓아 보며 처음으로 갈라지는 곳을 찾는다.
        for at in index..items.len().min(index + CHAINED) {
            let rules = items[at].rules;
            let (first, shifts) = self.place_lines(&mut trial, at, None);
            if trial.serial != here {
                // 연 문서도 같은 줄에서 갈라져 있었으면 한글이 옮기지 않은 묶음이다.
                let turned = shifts.iter().position(|shift| shift.turn.turns());
                let known = turned.and_then(|line| items[at].known.at(line));
                if at > index && known.is_some_and(|known| known.turn.turns()) {
                    return false;
                }
                return if first != here { at > index } else { rules.keep_lines };
            }
            let follows = |next: &Item| next.columns.is_empty() && !next.rules.starts_page && !next.rules.starts_column;
            if !rules.keep_with_next || !items.get(at + 1).is_some_and(follows) {
                return false;
            }
        }
        false
    }

    fn place(&mut self, cursor: &mut Cursor, index: usize, mut sheet: Option<&mut Sheet>) -> Vec<Shift> {
        let item = &self.items[index];
        if cursor.placed > 0 && !self.field.endless && (item.rules.keep_lines || item.rules.keep_with_next) {
            let stored_first = match (&item.known, sheet.is_some()) {
                (Known::Stored, true) => Some(self.stored_turn(cursor, item, 0).is_some()),
                (known, _) => match known.at(0).map(|shift| shift.turn) {
                    Some(Turn::Stays(_)) => Some(false),
                    Some(Turn::Forced) => Some(true),
                    _ => None,
                },
            };
            // 묶음의 가운데에서 옮기면 앞 문단과 갈라진다. 새 단에서도 갈라지는 긴 묶음은 옮겨도 소용없다.
            let chained = index > 0 && self.items[index - 1].rules.keep_with_next && !item.rules.keep_lines;
            let ours = !chained && self.moves_whole(cursor, index) && {
                let mut fresh = cursor.clone();
                self.turn(&mut fresh, false, None);
                !self.moves_whole(&fresh, index)
            };
            if ours && stored_first != Some(false) {
                self.turn(cursor, false, sheet.as_deref_mut());
            }
            let mut shifts = self.place_lines(cursor, index, sheet).1;
            if let Some(first) = shifts.first_mut() {
                match (ours, stored_first) {
                    (true, Some(true)) => first.turn = Turn::Here,
                    (true, Some(false)) => first.turn = Turn::Stays(first_top(item)),
                    _ => {}
                }
            }
            return shifts;
        }
        self.place_lines(cursor, index, sheet).1
    }

    /// 저장된 줄의 자리로 보아 `at`번째 줄에서 단이 바뀌는가. 바뀌면 그 줄의 저장된 위 끝이다.
    fn stored_turn(&self, cursor: &mut Cursor, item: &Item, at: usize) -> Option<HwpUnit> {
        let line = &item.lines[at];
        let last = cursor.last.as_ref()?;
        let follows = if at > 0 { Follows::Line } else { Follows::of(item) };
        let gap = last.line.text_height + last.line.spacing + if at > 0 { HwpUnit::ZERO } else { item.rules.before };
        let fits_after = !turns_page(&last.line, line, gap, follows);
        let turns = turns_page(&last.as_written(), line, gap, follows);
        // 다시 놓은 줄의 다음 줄은 파일의 자리가 앞줄을 놓은 자리와 이어지면 이 단에서 잰 것이다. 쪽을 나누지 않고 이어 적은 줄은 한 줄뿐일 때가 많다.
        if !self.field.endless && cursor.base != HwpUnit::ZERO && fits_after && (turns || cursor.base > HwpUnit::ZERO) {
            cursor.base = HwpUnit::ZERO;
            return None;
        }
        turns.then_some(line.top)
    }

    /// 문단의 줄과 거기 달린 개체를 놓는다. 첫 줄이 놓인 단과 줄마다의 차이를 낸다.
    fn place_lines(&mut self, cursor: &mut Cursor, index: usize, mut sheet: Option<&mut Sheet>) -> (usize, Vec<Shift>) {
        let items = self.items;
        let item = &items[index];
        let rules = item.rules;
        // 미주의 줄은 저장된 것을 쓰되 자리는 규칙으로 정한다. 미주의 간격만 바꾸고 다시 조판하지 않은 문서가 있다.
        let learning = matches!(item.known, Known::Stored) && sheet.is_some() && item.path.is_none();
        let mut lines: Vec<Line> = item.lines.to_vec();
        let mut shifts = vec![Shift::default(); lines.len()];
        let mut shaper = None;
        // 글자처럼 취급한 개체는 줄과 함께 놓인다.
        let pushing = item.objects.iter().filter(|(_, object)| !object.frame.as_character);
        let pushing: Vec<(usize, Arc<Object>)> = pushing.cloned().collect();
        let floats = pushing.iter().filter(|(_, object)| object.pushes_text());
        let restless = floats.clone().count() > 1
            || floats
                .clone()
                .any(|(_, object)| object.frame.allow_overlap && object.frame.keep_in_page);
        // 글이 없는 문단의 줄은 제 개체에 밀리지 않고 제자리에 남는다.
        let stays = rules.blank && !rules.yields && !restless;

        let mut y = cursor.y + rules.before;
        let mut at = 0;
        let mut first_serial = None;
        // 줄마다, 그 줄의 개체를 달아 둔 단
        let mut hung: HashMap<usize, usize> = HashMap::new();
        // 저장된 배치에 따라 이미 단을 바꾼 줄
        let mut turned: Option<usize> = None;
        // 그 가운데 파일의 자리가 아니라 우리 규칙으로 바꾼 줄
        let mut own_turn: Option<usize> = None;
        // 이 단에 놓은, 이 문단의 줄이 시작하는 순번들
        let mut here: Vec<usize> = vec![];
        while at < lines.len() {
            let first = at == 0;
            let before = if first { rules.before } else { HwpUnit::ZERO };
            let column = self.column(cursor);
            // 어울림으로 놓인 개체의 옆이면 줄을 그 자리에서 다시 나눈다.
            let beside = cursor.zones.iter().any(|zone| !zone.whole);
            if beside && matches!(item.known, Known::Ours(_)) {
                let own = Span {
                    left: rules.margins.left,
                    right: column.right - column.left - rules.margins.right,
                };
                let open = |height| {
                    let top = below(cursor.zones.iter(), column, y, height);
                    openings(cursor.zones.iter(), own, top, height)
                };
                let shaper = shaper.get_or_insert_with(|| {
                    Shaper::new(self.measure, &item.paragraph, self.styles, &item.inlines, item.wrap)
                });
                around(
                    shaper,
                    self.measure,
                    &mut lines,
                    at,
                    own,
                    column.right - column.left,
                    open,
                );
                shifts.resize(lines.len(), Shift::default());
            }
            let group = group_at(&lines, at);
            let line = lines[at];
            let end = lines.get(group.end).map(|next| next.start);
            let holds = |offset: usize| (first || line.start <= offset) && end.is_none_or(|end| offset < end);
            let mine: Vec<(usize, Arc<Object>)> =
                pushing.iter().filter(|(offset, _)| holds(*offset)).cloned().collect();
            let fit = line.height.min(line.text_height);

            let known = if learning { None } else { item.known.at(at) };
            let mut stored = if learning && turned != Some(at) {
                self.stored_turn(cursor, item, at)
            } else {
                None
            };
            // 규칙 "채우지 않은 자리": 잇달아 0으로 적힌 줄이 한 쪽에 들어가면 쪽이 바뀐 것이 아니라 자리를 적지 않은 것이다. 다른 프로그램이 만든 문서가 그렇고, 한글은 다시 조판한다.
            // 쪽이나 종이에 놓인 개체만 든 빈 문단도 줄의 자리가 0으로 적히곤 한다.
            let only_fixed = rules.blank && !mine.is_empty() && mine.iter().all(|(_, object)| object.is_fixed());
            let zeros = line.top == HwpUnit::ZERO
                && (only_fixed
                    || cursor
                        .last
                        .is_some_and(|last| last.written == HwpUnit::ZERO || last.line.top == HwpUnit::ZERO));
            let room = self.limit(cursor);
            let fits_here = || self.field.endless || below(cursor.zones.iter(), column, y, line.height) + fit <= room;
            // 쪽의 아래에 붙은 제 개체와 겹치는 줄은 이 쪽에 들어가지 않는다.
            let over = first
                && cursor.placed > 0
                && !self.field.endless
                && mine.iter().any(|(offset, object)| {
                    let fixed = object.is_fixed() && object.frame.keep_in_page;
                    let owner = (index, *offset);
                    let top = object.top(&self.field, HwpUnit::ZERO, cursor.top);
                    fixed
                        && object.frame.vertical.align == Align::End
                        && y + line.text_height + line.spacing
                            > self.zone(object, top, column, rules.margins, owner).top
                });
            let unfilled = stored.is_some() && zeros && !over && fits_here();
            if unfilled {
                stored = None;
            }
            // 규칙 "나누지 않은 자리": 본문의 아래 끝보다 아래에서 시작하는 줄과, 아래 끝을 넘고도 다음 줄이 그 밑에 이어지는 줄은 쪽을 나누지 않고 이어 적은 것이다.
            let bottom = self.field.height - cursor.top;
            let raw = line.top + cursor.base;
            let next = lines.get(group.end).map(|next| next.top);
            let next = next.or_else(|| items.get(index + 1)?.lines.first().map(|next| next.top));
            let goes_on = raw + fit > bottom && next.is_some_and(|next| next > line.top);
            // 다음 글이 쪽의 맨 위로 돌아가면 이 줄은 쪽 끝에서 넘친 채 앞 쪽에 남은 것이다. 그 사이의 빈 문단도 그렇다.
            let returns = || {
                if let Some(next) = lines.get(group.end) {
                    return next.top == HwpUnit::ZERO;
                }
                let rest = items[index + 1..].iter();
                let mut rest = rest.skip_while(|next| {
                    let below = next.lines.first().is_some_and(|own| own.top >= line.top);
                    next.rules.blank && below
                });
                let next = rest.next().and_then(|next| next.lines.first());
                next.is_some_and(|next| next.top == HwpUnit::ZERO)
            };
            let beyond = raw >= bottom && !returns();
            let undivided = learning && !self.field.endless && (beyond || goes_on);
            // 다시 놓은 앞줄보다 위에 적혔는데 새 쪽은 아니다.
            let behind = learning
                && stored.is_none()
                && cursor
                    .last
                    .is_some_and(|last| last.written != last.line.top && raw < last.line.top);
            // 우리 규칙으로 단을 바꾸었거나 적힌 자리로는 새 쪽인 줄 알 수 없다. 앞 단에서 이어 잰 자리다.
            let follows = if at > 0 { Follows::Line } else { Follows::of(item) };
            let carried = learning
                && cursor.last.is_none()
                && !self.field.endless
                && (own_turn == Some(at)
                    || cursor.zones.is_empty()
                        && raw > y
                        && cursor.turned_from.is_some_and(|last| {
                            !turns_page(&last.as_written(), &Line { top: raw, ..line }, HwpUnit(1), follows)
                        }));
            // 규칙 "겹치는 자리": 표나 그림이 막은 곳에 적힌 줄은 그 자리에 있을 수 없다. 표가 다음 쪽으로 이어질 때 그 뒤의 줄이 그렇고, 다음 단에서 잰 자리다.
            let collides = learning && below(cursor.zones.iter(), column, raw, line.height) > raw && !stays;
            // 여기서 단을 바꾸는가. 우리 규칙의 답과 실제로 따를 답이다.
            let decide = |flow: &Self, cursor: &Cursor, top: HwpUnit| {
                let ours = cursor.placed > 0 && !flow.field.endless && top + fit > flow.limit(cursor);
                let follow = if learning && cursor.last.is_some() {
                    stored.is_some() || (undivided || collides || unfilled || behind) && ours && turned != Some(at)
                } else {
                    match known.map(|known| known.turn) {
                        // 앞줄도 이 줄도 쪽의 맨 위면 다시 열 때 자리를 적지 않은 것으로 읽힌다.
                        Some(Turn::Forced) => {
                            let zeros = before == HwpUnit::ZERO
                                && cursor.last.is_some_and(|last| last.line.top == HwpUnit::ZERO);
                            cursor.placed > 0 && turned != Some(at) && !(zeros && !ours)
                        }
                        Some(Turn::Stays(until)) => {
                            ours && top + known.map_or(HwpUnit::ZERO, |known| known.down) > until
                        }
                        _ => ours,
                    }
                };
                (ours, follow)
            };
            let hides = self.field.hide_empty_lines && rules.empty;

            if !mine.is_empty() && !hides && !rules.widow_orphan && hung.get(&at) != Some(&cursor.serial) {
                let top = below(cursor.zones.iter(), column, y, line.height);
                let (ours, follow) = decide(self, cursor, top);
                let over = over && matches!(item.known, Known::Ours(_));
                if follow || over {
                    shifts[at].turn = if ours || over { Turn::Here } else { Turn::Forced };
                    own_turn = stored.is_none().then_some(at);
                    self.turn(cursor, false, sheet.as_deref_mut());
                    here.clear();
                    turned = Some(at);
                    y = before;
                    continue;
                }
            }
            if hung.get(&at) != Some(&cursor.serial) {
                hung.insert(at, cursor.serial);
                self.hang(
                    cursor,
                    index,
                    &mine,
                    Host {
                        y: y - before,
                        before,
                        height: line.height,
                    },
                    sheet.as_deref_mut(),
                );
                // 이 줄에 달린 그림 옆이면 이 줄부터 다시 나눈다.
                let beside = mine
                    .iter()
                    .any(|(_, object)| object.frame.wrap != TextWrap::TopAndBottom);
                if beside && matches!(item.known, Known::Ours(_)) {
                    continue;
                }
            }
            let is_mine = |zone: &&Zone| zone.owner.0 == index && holds(zone.owner.1);
            let column = self.column(cursor);
            let top = if stays {
                below(
                    cursor.zones.iter().filter(|zone| !is_mine(zone)),
                    column,
                    y,
                    line.height,
                )
            } else {
                below(cursor.zones.iter(), column, y, line.height)
            };
            let (ours, follow) = decide(self, cursor, top);
            if follow && self.field.endless {
                // 칸 안에서 저장된 줄의 자리가 위로 돌아가면 표가 거기서 쪽을 넘은 것이다.
                if let Some(stored) = stored {
                    self.cuts.push(
                        sheet
                            .as_deref()
                            .and_then(|sheet| sheet.columns.last())
                            .map_or(0, |own| own.lines.len()),
                    );
                    cursor.base = top - stored;
                    cursor.last = None;
                    turned = Some(at);
                }
            } else if follow {
                if hides && cursor.hidden < HIDDEN && !learning && known.is_none() {
                    // 감춘 줄은 자리를 차지하지 않는다.
                    cursor.hidden += 1;
                    self.emit(item, index, &lines, group.clone(), top, sheet.as_deref_mut());
                    first_serial.get_or_insert(cursor.serial);
                    at = group.end;
                    y = cursor.y - rules.after;
                    continue;
                }
                let mut back = at;
                let bound = learning || known.is_some_and(|known| matches!(known.turn, Turn::Here | Turn::Forced));
                if rules.widow_orphan && !bound && lines.len() > group.len() && !here.is_empty() {
                    if group.end == lines.len() {
                        back = here[here.len() - 1];
                    }
                    if group_at(&lines, 0).end == back {
                        back = 0;
                    }
                    let whole = cursor.placed <= here.len();
                    if back < at && back == 0 && whole {
                        back = at;
                    }
                }
                // 줄만 보면 들어가는데 제 개체에 밀려 넘친 줄이면, 개체는 이 단에 남고 줄만 넘어간다.
                let free = below(
                    cursor.zones.iter().filter(|zone| !is_mine(zone)),
                    column,
                    y,
                    line.height,
                );
                let alone = back == at && !mine.is_empty() && free + fit <= self.limit(cursor);
                let from = lines[back].start;
                let retract = |offset: usize| (back == 0 || offset >= from) && !(alone && holds(offset));
                cursor
                    .zones
                    .retain(|zone| zone.owner.0 != index || !retract(zone.owner.1));
                cursor
                    .waiting
                    .retain(|waiting| waiting.item != index || waiting.continued || !retract(waiting.offset));
                if let Some(own) = sheet.as_deref_mut().and_then(|sheet| sheet.columns.last_mut()) {
                    own.objects
                        .retain(|own| own.item != index || own.continued || !retract(own.offset));
                    own.lines.retain(|own| own.item != index || own.line.start < from);
                }
                hung.retain(|line, _| *line < back);
                if back == 0 {
                    first_serial = None;
                }
                shifts[back].turn = if ours || back < at { Turn::Here } else { Turn::Forced };
                own_turn = stored.is_none().then_some(back);
                self.turn(cursor, false, sheet.as_deref_mut());
                here.clear();
                turned = Some(back);
                if alone {
                    hung.insert(at, cursor.serial);
                }
                at = back;
                y = if back == 0 { rules.before } else { HwpUnit::ZERO };
                continue;
            } else if ours {
                shifts[at].turn = Turn::Stays(if learning { line.top + cursor.base } else { top });
            }

            // 앞 문단의 개체가 막은 곳에 적혔는데 우리 규칙으로는 이 단에 들어간다. 적힌 자리를 믿지 않는다. 제 개체와 겹치면 틀린 것은 우리가 놓은 개체의 자리다.
            let others = cursor.zones.iter().filter(|zone| zone.owner.0 != index);
            let misplaced = collides && below(others, column, raw, line.height) > raw;
            if undivided || misplaced || behind || carried || unfilled && !only_fixed {
                cursor.base = top - line.top;
            }
            let final_top = if learning {
                let stored = if unfilled { top } else { line.top + cursor.base };
                let redone = stored != line.top || cursor.last.is_some_and(|last| last.written != last.line.top);
                let stored = match redone && !self.field.endless {
                    true => self.readable(cursor, item, at, top, stored - top, &line),
                    false => stored,
                };
                shifts[at].down = stored - top;
                stored
            } else {
                let down = known.map_or(HwpUnit::ZERO, |known| known.down);
                self.readable(cursor, item, at, top, down, &line)
            };
            // 제 개체도 줄과 함께 움직인다.
            let by = final_top - top;
            if by != HwpUnit::ZERO && first {
                self.shift_own(cursor, index, &mine, by, sheet.as_deref_mut());
            }
            first_serial.get_or_insert(cursor.serial);
            self.emit(item, index, &lines, group.clone(), final_top, sheet.as_deref_mut());
            here.push(at);
            cursor.placed += 1;
            cursor.last = Some(Last {
                line: Line {
                    top: final_top,
                    ..lines[group.end - 1]
                },
                written: if learning { line.top } else { final_top },
            });
            for (_, remark) in item.footnotes.iter().filter(|(offset, _)| holds(*offset)) {
                let note = Note::whole(index, remark.clone());
                self.add_note(cursor, note, final_top + line.text_height, sheet.as_deref_mut());
            }
            y = final_top + line.text_height + line.spacing;
            at = group.end;
        }
        cursor.y = y + rules.after;
        (first_serial.unwrap_or(cursor.serial), shifts)
    }

    /// 저장한 뒤 다시 읽을 때 새 쪽으로 읽히지 않는 자리로 고친다.
    fn readable(&self, cursor: &Cursor, item: &Item, at: usize, top: HwpUnit, down: HwpUnit, line: &Line) -> HwpUnit {
        let follows = if at > 0 { Follows::Line } else { Follows::of(item) };
        let moved = top + down;
        let Some(Last { line: last, .. }) = &cursor.last else {
            // 쪽의 맨 위가 아닌 자리는 앞 쪽의 마지막 줄보다 위일 때만 새 쪽으로 읽힌다.
            let from = cursor
                .turned_from
                .map(|last| last.line)
                .filter(|_| down > HwpUnit::ZERO);
            // 앞 쪽의 표가 이어져 넘어온 줄은 표와 겹치는 자리라 다시 열어도 새 쪽으로 읽힌다.
            let reads = !cursor.zones.is_empty()
                || from.is_none_or(|last| turns_page(&last, &Line { top: moved, ..*line }, HwpUnit(1), follows));
            return if reads { moved } else { top }.max(HwpUnit::ZERO);
        };
        let gap = last.text_height + last.spacing + if at > 0 { HwpUnit::ZERO } else { item.rules.before };
        let top = moved.max(last.top);
        if turns_page(last, &Line { top, ..*line }, gap, follows) {
            return last.top + HwpUnit(1);
        }
        top
    }

    fn emit(
        &self,
        item: &Item,
        index: usize,
        lines: &[Line],
        group: std::ops::Range<usize>,
        top: HwpUnit,
        sheet: Option<&mut Sheet>,
    ) {
        let Some(column) = sheet.and_then(|sheet| sheet.columns.last_mut()) else {
            return;
        };
        for at in group {
            column.lines.push(Placed {
                item: index,
                line: Line { top, ..lines[at] },
                end: lines.get(at + 1).map_or(item.paragraph.len(), |next| next.start),
                first: at == 0,
                last: at + 1 == lines.len(),
            });
        }
    }

    fn shift_own(
        &self,
        cursor: &mut Cursor,
        index: usize,
        mine: &[(usize, Arc<Object>)],
        by: HwpUnit,
        sheet: Option<&mut Sheet>,
    ) {
        let moves = |owner: (usize, usize)| {
            owner.0 == index
                && mine
                    .iter()
                    .any(|(offset, object)| *offset == owner.1 && !object.is_fixed())
        };
        for zone in cursor.zones.iter_mut().filter(|zone| moves(zone.owner)) {
            zone.top += by;
            zone.bottom += by;
        }
        if let Some(column) = sheet.and_then(|sheet| sheet.columns.last_mut()) {
            for hung in column
                .objects
                .iter_mut()
                .filter(|hung| moves((hung.item, hung.offset)) && !hung.continued)
            {
                hung.top += by;
            }
        }
    }

    /// 한 줄에 달린 개체들을 단에 놓는다.
    fn hang(
        &mut self,
        cursor: &mut Cursor,
        index: usize,
        objects: &[(usize, Arc<Object>)],
        Host { y, before, height }: Host,
        mut sheet: Option<&mut Sheet>,
    ) {
        if objects.is_empty() {
            return;
        }
        let column = self.column(cursor);
        let margins = self.items[index].rules.margins;
        // 줄이 앞 개체에 밀려 내려가면 개체도 밀린 자리에서 잰다.
        let free = below(cursor.zones.iter(), column, y + before, height);
        let line = if free == y + before { y } else { free };
        for (offset, object) in objects {
            let owner = (index, *offset);
            let fixed = object.is_fixed();
            let mut zone = self.zone(
                object,
                object.top(&self.field, line, cursor.top),
                column,
                margins,
                owner,
            );
            let pushes = object.pushes_text() && !(self.field.endless && object.is_on_paper());
            // 칸 안에서는 겹침을 허용한 개체는 쌓지 않는다.
            let stacks = !self.field.endless || !object.frame.allow_overlap;
            if pushes && !fixed && zone.whole && stacks {
                // 규칙 "한 문단의 자리 차지 개체": 가로로 겹치면 서로 겹치지 않게 아래로 쌓인다.
                loop {
                    let met = cursor.zones.iter().find(|other| {
                        other.owner.0 == index
                            && other.whole
                            && zone.top < other.bottom
                            && zone.bottom > other.top
                            && zone.span.left < other.span.right
                            && zone.span.right > other.span.left
                    });
                    let Some(met) = met else { break };
                    let by = met.bottom - zone.top;
                    if by <= HwpUnit::ZERO {
                        break;
                    }
                    zone.top += by;
                    zone.bottom += by;
                }
            }
            let mut fragment = None;
            let limit = self.limit(cursor);
            let mut remarks = if self.field.endless {
                vec![]
            } else {
                object.remarks(*offset, None)
            };
            let notes = |own: &[Remark]| own.iter().map(|remark| remark.block.height).sum::<HwpUnit>();
            // 글의 앞이나 뒤에 놓인 것도 쪽에 들어가지 않으면 나뉘거나 다음 쪽으로 간다.
            if !fixed && !self.field.endless && zone.bottom + notes(&remarks) > limit {
                let mut waiting = Waiting {
                    item: index,
                    offset: *offset,
                    object: object.clone(),
                    margins,
                    breaker: object.breaker(),
                    continued: false,
                };
                let at_top = cursor.placed == 0 && zone.top <= HwpUnit::ZERO;
                if let Some(breaker) = &mut waiting.breaker {
                    match self.cut(cursor, breaker, object, *offset, zone.top, at_top) {
                        Some((own, notes)) => {
                            zone.bottom = zone.top + own.height + object.around();
                            (fragment, remarks) = (Some(own), notes);
                            if !breaker.finished() {
                                zone.bottom = zone.bottom.max(limit);
                                waiting.continued = true;
                                cursor.waiting.push(waiting);
                            }
                        }
                        None => {
                            cursor.waiting.push(waiting);
                            continue;
                        }
                    }
                } else if object.frame.keep_in_page && !at_top && zone.bottom > limit {
                    // 규칙 "나뉘지 않는 개체": 쪽에 다 들어가지 않으면 개체만 다음 단의 맨 위로 가고 글은 이어진다.
                    cursor.waiting.push(waiting);
                    continue;
                }
            }
            if let Some(own) = sheet.as_deref_mut().and_then(|sheet| sheet.columns.last_mut()) {
                own.objects.push(Hung {
                    item: index,
                    offset: *offset,
                    object: object.clone(),
                    left: zone.span.left + object.frame.margin.left,
                    top: zone.top + object.body_top(),
                    fragment,
                    continued: false,
                });
            }
            for remark in remarks {
                self.add_note(
                    cursor,
                    Note::whole(index, remark),
                    zone.bottom.min(limit),
                    sheet.as_deref_mut(),
                );
            }
            // 쪽과 종이에 놓인 개체의 자리는 단을 열 때 이미 막아 두었다.
            let known = self.fixed.get(&cursor.page).into_iter().flatten();
            let known = known.clone().any(|own| (own.item, own.offset) == (index, *offset));
            if pushes && !(fixed && known) {
                cursor.zones.push(zone);
            }
        }
    }
}

fn first_top(item: &Item) -> HwpUnit {
    item.lines.first().map_or(HwpUnit::ZERO, |line| line.top)
}

/// 같은 높이에 나란히 놓인 줄들. 개체의 양옆으로 나뉜 줄이다.
fn group_at(lines: &[Line], at: usize) -> std::ops::Range<usize> {
    let beside = lines[at..].windows(2);
    let beside = beside
        .take_while(|pair| pair[1].top == pair[0].top && pair[1].left > pair[0].left && pair[1].width > HwpUnit::ZERO);
    at..at + 1 + beside.count()
}

/// 단들의 가로 구간. 글이 채우는 차례다.
pub(crate) fn columns(setting: &Columns, width: HwpUnit) -> Vec<Span> {
    let count = i32::from(setting.count.max(1));
    let mut out: Vec<Span> = match &setting.widths {
        ColumnWidths::Equal { gap } => {
            let gaps = HwpUnit(gap.0.saturating_mul(count - 1));
            let own = HwpUnit((width - gaps).0.div_euclid(count));
            let spans = (0..count).map(|index| {
                let left = HwpUnit((own + *gap).0.saturating_mul(index));
                Span {
                    left,
                    right: left + own,
                }
            });
            spans.collect()
        }
        ColumnWidths::Each(shares) => {
            let whole: u64 = shares.iter().map(|own| u64::from(own.width) + u64::from(own.gap)).sum();
            let scaled = |share: u64| HwpUnit((share as f64 * f64::from(width.0) / whole.max(1) as f64).round() as i32);
            let mut at = 0u64;
            let spans = shares.iter().map(|own| {
                let left = scaled(at);
                at += u64::from(own.width);
                let right = scaled(at);
                at += u64::from(own.gap);
                Span { left, right }
            });
            spans.collect()
        }
    };
    // 성진: 맞쪽을 홀수 쪽처럼 본다. 짝수 쪽을 뒤집으려면 쪽 번호가 필요하다.
    if setting.order == ColumnOrder::FromRight {
        out.reverse();
    }
    out
}
