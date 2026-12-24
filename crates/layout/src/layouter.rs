//! 문서 하나를 거듭 조판한다. 개체 안의 글을 먼저 놓고 본문을 흘린 뒤 쪽마다 펼친다.

use crate::{
    content::{Block, Column, Hung, Item, Known, Note, Part, Placed, Remark, Rules, Sheet, Shift},
    flow::{Field, Flow, Pin, columns},
    learned::learn,
    line_break::{Shaper, break_lines},
    measure::Measure,
    object::{Inside, Margins, Object, Span, extent},
    pages::{Frame, Page, PageLine, PageObject, Pages, boundaries},
    table::{Grid, grows, padding},
};
use doocom_fonts::Fonts;
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::{Document, PageSetup, Section},
    frame::{Area, CaptionSide},
    paragraph::{Control, List, ListRole, NoteKind, Paragraph, Setting},
    position::{ParagraphPath, Position},
    section_setup::{Binding, NotePlace, SectionSetup},
    source_token::SourceToken,
    stored_layout::{Line, SettledLayout, StoredLayout},
    style::{self, CharShapeId, Heading, ParaShape, Styles, Wrap},
    table::{CellAlignment, Table},
};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

/// 글상자의 안 여백. 한글의 기본값 1mm다.
///
/// 성진: 글상자마다의 여백을 모델이 아직 읽지 않는다. 도형의 내용을 읽을 때(M4-3) 바꾼다.
const TEXT_BOX_PADDING: HwpUnit = HwpUnit(283);

/// 입력기가 조합하고 있어 아직 문서에 들어가지 않은 글자
#[derive(Clone, Debug)]
pub struct Composing {
    pub at: Position,
    pub text: String,
    /// 확정되면 갖게 될 모양. 없으면 앞 글자를 따른다.
    pub shape: Option<CharShapeId>,
}

/// 문서 하나를 거듭 조판한다. 연 순간의 배치와 이미 나눈 줄을 기억해서, 바뀐 문단만 새로 계산한다.
pub struct Layouter {
    measure: Measure,
    opened: HashMap<SourceToken, OpenedParagraph>,
    /// 연 순간의 모든 문단. 저장된 줄이 없던 것도 든다.
    untouched: HashMap<SourceToken, Arc<Paragraph>>,
    /// 연 순간에 고정된 개체가 놓인 쪽. 구역마다다.
    pins: HashMap<usize, Vec<Pin>>,
    broken: HashMap<usize, Broken>,
    objects: HashMap<usize, Composed>,
    /// 지난번에 쓴 것. 이번에도 쓰인 것만 옮겨 와서 지워진 문단의 것이 쌓이지 않는다.
    old_broken: HashMap<usize, Broken>,
    old_objects: HashMap<usize, Composed>,
}

/// 연 순간의 문단과 그 배치. 이것이 차이를 재는 기준이다.
struct OpenedParagraph {
    paragraph: Arc<Paragraph>,
    /// 바로 앞 문단과 뒤 문단
    before: Option<SourceToken>,
    after: Option<SourceToken>,
    column: HwpUnit,
    /// 한글이 저장한 줄
    lines: Arc<[Line]>,
    /// 줄에 든 개체의 높이
    inlines: Vec<(usize, HwpUnit)>,
    shifts: Arc<[Shift]>,
    placed: Arc<[Line]>,
    redone: bool,
}

/// 우리가 나눈 줄. 주소를 열쇠로 쓰므로 문단을 함께 들고 있어 그 주소가 다시 쓰이지 않게 한다.
struct Broken {
    paragraph: Arc<Paragraph>,
    styles: Arc<Styles>,
    column: HwpUnit,
    wrap: Wrap,
    inlines: Vec<(usize, HwpUnit)>,
    lines: Arc<[Line]>,
}

struct Composed {
    control: Arc<Control>,
    styles: Arc<Styles>,
    /// 개체가 놓인 단의 너비와 본문 단의 너비
    columns: (HwpUnit, HwpUnit),
    object: Arc<Object>,
}

/// 지금 놓는 문단의 앞에 있는, 연 순간부터 있던 문단
#[derive(Clone, Copy, Default)]
struct Above {
    token: Option<SourceToken>,
    /// 사이에 새로 끼어든 문단이 없다.
    direct: bool,
}

type StoredLines = HashMap<SourceToken, Arc<[Line]>>;

/// 글이 놓이는 둘레
#[derive(Clone, Copy)]
struct Around<'a> {
    styles: &'a Arc<Styles>,
    /// 본문의 영역. 크기를 쪽이나 종이에 대한 비율로 적은 개체가 쓴다.
    field: &'a Field,
    column: HwpUnit,
    /// 본문 단의 너비. 칸 안에 달린 각주도 쪽의 아래에 이 너비로 놓인다.
    page_column: HwpUnit,
    wrap: Wrap,
    /// 본문인가. 단 설정은 본문에서만 쓴다.
    body: bool,
    /// 연 순간의 배치를 배우는 중이면 저장된 줄
    stored: Option<&'a StoredLines>,
}

impl Layouter {
    pub fn new(stored: StoredLayout, fonts: Fonts) -> Self {
        let mut layouter = Layouter {
            measure: Measure::new(fonts),
            opened: HashMap::new(),
            untouched: HashMap::new(),
            pins: HashMap::new(),
            broken: HashMap::new(),
            objects: HashMap::new(),
            old_broken: HashMap::new(),
            old_objects: HashMap::new(),
        };
        layouter.learn(&stored);
        let document = &stored.opened;
        for section in 0..document.sections.len() {
            layouter.flow(document, section, Some(&stored.lines));
        }
        layouter
    }

    /// 저장된 줄로 글꼴마다 어느 폭으로 재야 하는지 알아낸다.
    pub fn learn(&mut self, stored: &StoredLayout) {
        learn(&mut self.measure, stored);
    }

    /// 재는 데 쓰는 글꼴. 쪽의 글자를 그리려면 같은 것을 써야 한다.
    pub fn fonts(&self) -> &Fonts {
        &self.measure.fonts
    }

    /// 문서 전체를 조판한다. `composing`은 이번 결과에만 반영된다.
    pub fn layout(&mut self, document: &Document, composing: Option<&Composing>) -> Pages {
        let composed = composing.and_then(|composing| with_composing(document, composing));
        let document = composed.as_ref().unwrap_or(document);
        self.old_broken = std::mem::take(&mut self.broken);
        self.old_objects = std::mem::take(&mut self.objects);
        let mut pages = vec![];
        let mut settled = SettledLayout::default();
        for index in 0..document.sections.len() {
            let (items, sheet) = self.flow(document, index, None);
            let mut spread = Spread {
                layouter: self,
                styles: &document.styles,
                section: &document.sections[index],
                path: ParagraphPath::body(index, 0),
                settled: &mut settled,
                frames: vec![],
                lines: vec![],
                objects: vec![],
            };
            pages.extend(spread.pages(&items, &sheet));
        }
        self.old_broken.clear();
        self.old_objects.clear();
        Pages::new(pages, settled)
    }

    /// 저장된 줄을 쓰지 않고 문단 하나를 너비가 `column`인 단이나 칸에서 나눈다. `wrap`은 그 칸의 설정이다. 줄의 위치(`top`)는 정하지 않는다. 글꼴의 폭을 몰라 짐작한 글자가 있으면 둘째 값이 거짓이다.
    pub fn break_paragraph(
        &mut self,
        paragraph: &Paragraph,
        styles: &Styles,
        column: HwpUnit,
        wrap: Wrap,
    ) -> (Vec<Line>, bool) {
        let known = self.measure.cells(paragraph, styles).iter().all(|cell| !cell.guessed);
        (break_lines(&mut self.measure, paragraph, styles, column, wrap), known)
    }

    /// 구역 하나를 흘린다. `stored`가 있으면 저장된 배치를 배운다.
    fn flow(&mut self, document: &Document, index: usize, stored: Option<&StoredLines>) -> (Vec<Item>, Sheet) {
        let section = &document.sections[index];
        let field = field(section);
        let around = Around {
            styles: &document.styles,
            field: &field,
            column: field.width,
            page_column: field.width,
            wrap: Wrap::Break,
            body: true,
            stored,
        };
        let mut items = self.items(&section.paragraphs, &around);
        self.endnotes(document, index, &around, &mut items);
        let mut flow = Flow::new(&mut self.measure, &document.styles, field, &items);
        if stored.is_none() {
            flow.expect(self.pins.get(&index).map_or(&[], Vec::as_slice));
        }
        let sheet = flow.run();
        let learned = std::mem::take(&mut flow.learned);
        if stored.is_some() {
            let pins = flow.pins();
            self.pins.insert(index, pins);
        }
        if stored.is_some() {
            let lines = sheet.columns.iter().flat_map(|column| &column.lines);
            self.remember(&items, &learned, lines, &[]);
        }
        (items, sheet)
    }

    /// 미주는 구역이나 문서의 끝에서 본문처럼 이어진다.
    fn endnotes(&mut self, document: &Document, index: usize, around: &Around<'_>, items: &mut Vec<Item>) {
        let ends = |at: usize| {
            document.sections[at].setup.endnotes.place == NotePlace::SectionEnd || at + 1 == document.sections.len()
        };
        if !ends(index) {
            return;
        }
        let from = (0..index).rev().find(|at| ends(*at)).map_or(0, |at| at + 1);
        let shape = &document.sections[index].setup.endnotes;
        let mut gap = shape.above_line + shape.below_line;
        let sections = document.sections.iter().enumerate().take(index + 1).skip(from);
        for (section, own) in sections {
            for (at, paragraph) in own.paragraphs.iter().enumerate() {
                for (offset, control) in paragraph.controls() {
                    if !matches!(control.setting, Some(Setting::Note(NoteKind::Endnote))) {
                        continue;
                    }
                    let owner = Position {
                        path: ParagraphPath::body(section, at),
                        offset,
                    };
                    for (number, list) in control.lists.iter().enumerate() {
                        let mut own = self.items(&list.paragraphs, around);
                        for (inside, item) in own.iter_mut().enumerate() {
                            item.path = Some(ParagraphPath::inside(&owner, number, inside));
                        }
                        if let Some(first) = own.first_mut() {
                            first.gap = gap;
                        }
                        let spacing = own.last().and_then(|item| Some(item.lines.last()?.spacing));
                        gap = shape.between_notes - spacing.unwrap_or_default();
                        items.append(&mut own);
                    }
                }
            }
        }
    }

    /// 배운 차이를 문단마다 적어 둔다.
    fn remember<'p>(
        &mut self,
        items: &[Item],
        learned: &[Arc<[Shift]>],
        lines: impl Iterator<Item = &'p Placed>,
        cuts: &[usize],
    ) {
        let placed = by_item(items, lines);
        let stored = |item: &Item| matches!(item.known, Known::Stored);
        // 나뉜 칸의 저장된 자리는 조각마다 다시 재므로 견줄 수 없다.
        let moved = |(item, placed): (&Item, &Vec<Line>)| stored(item) && placed[..] != item.lines[..];
        let redone = cuts.is_empty() && items.iter().zip(&placed).any(moved);
        let mut before = None;
        for ((item, shifts), placed) in items.iter().zip(learned).zip(placed) {
            let token = item.paragraph.source;
            if let Some(token) = token {
                self.untouched.insert(token, item.paragraph.clone());
            }
            if let (Some(token), Known::Stored) = (token, &item.known) {
                let opened = OpenedParagraph {
                    paragraph: item.paragraph.clone(),
                    before,
                    after: None,
                    column: item.column,
                    lines: item.lines.clone(),
                    inlines: item.inlines.clone(),
                    shifts: shifts.clone(),
                    placed: placed.into(),
                    redone,
                };
                self.opened.insert(token, opened);
            }
            if let Some(above) = before.and_then(|before| self.opened.get_mut(&before)) {
                above.after = token;
            }
            before = token;
        }
    }

    fn items(&mut self, paragraphs: &[Arc<Paragraph>], around: &Around<'_>) -> Vec<Item> {
        let mut above = Above::default();
        let mut out = Vec::with_capacity(paragraphs.len());
        let mut around = *around;
        for paragraph in paragraphs {
            let settings = paragraph.controls().filter_map(|(_, control)| match &control.setting {
                Some(Setting::Columns(own)) => Some(own),
                _ => None,
            });
            if let Some(setting) = settings.last().filter(|_| around.body) {
                // 성진: 단마다 너비가 다르면 첫 단의 너비로 나눈다. 저장된 줄은 그대로 쓰므로 그런 문서에서 고친 문단만 다를 수 있다.
                let own = columns(setting, around.field.width)[0];
                around.column = own.right - own.left;
                around.page_column = around.column;
            }
            out.push(self.item(paragraph, &around, &above));
            above = match paragraph.source {
                Some(token) => Above {
                    token: Some(token),
                    direct: true,
                },
                None => Above { direct: false, ..above },
            };
        }
        out
    }

    fn item(&mut self, paragraph: &Arc<Paragraph>, around: &Around<'_>, above: &Above) -> Item {
        let styles = around.styles;
        let (mut objects, mut footnotes, mut inlines, mut settings) = (vec![], vec![], vec![], vec![]);
        for (offset, control) in paragraph.controls() {
            if control.frame.is_some() {
                let object = self.object(control, around);
                if object.frame.as_character {
                    inlines.push((offset, object.outer_height()));
                    footnotes.extend(object.remarks(offset, None).into_iter().map(|remark| (offset, remark)));
                }
                objects.push((offset, object));
            }
            match &control.setting {
                Some(Setting::Columns(own)) => settings.push(Arc::new(own.clone())),
                Some(Setting::Note(NoteKind::Footnote)) => {
                    let list = control.lists.first();
                    let block = list.map(|list| self.block(list, around, around.page_column, Wrap::Break));
                    footnotes.extend(block.map(|block| {
                        let remark = Remark {
                            route: vec![],
                            offset,
                            block,
                        };
                        (offset, remark)
                    }));
                }
                _ => {}
            }
        }
        let shape = styles.para_shape(paragraph.para_shape);
        let length =
            |own: fn(&ParaShape) -> style::Measure| shape.map_or(HwpUnit::ZERO, |shape| styles.length(own(shape)));
        let is_text = |unit: &u16| !doocom_model::paragraph::has_inline(*unit);
        let blank = !paragraph.units().iter().any(is_text);
        let rules = Rules {
            before: length(|shape| shape.space_before),
            after: length(|shape| shape.space_after),
            margins: Margins {
                left: length(|shape| shape.margin_left),
                right: length(|shape| shape.margin_right),
            },
            widow_orphan: shape.is_some_and(|shape| shape.widow_orphan),
            keep_with_next: shape.is_some_and(|shape| shape.keep_with_next),
            keep_lines: shape.is_some_and(|shape| shape.keep_lines),
            starts_page: paragraph.breaks.page || shape.is_some_and(|shape| shape.page_break_before),
            starts_column: paragraph.breaks.column,
            blank,
            empty: paragraph.is_empty(),
            yields: length(|shape| shape.indent) > HwpUnit::ZERO
                || shape.is_some_and(|shape| !matches!(shape.heading, Heading::None))
                || !inlines.is_empty(),
        };
        let mut item = Item {
            path: None,
            paragraph: paragraph.clone(),
            lines: Arc::default(),
            rules,
            objects,
            footnotes,
            inlines,
            wrap: around.wrap,
            column: around.column,
            columns: settings,
            known: Known::Ours(self.gap_known(paragraph, above)),
            gap: HwpUnit::ZERO,
        };
        if let Some(stored) = around.stored {
            let lines = paragraph.source.and_then(|token| stored.get(&token));
            if let Some(lines) = lines.filter(|lines| self.believable(paragraph, lines, styles)) {
                item.lines = lines.clone();
                item.known = Known::Stored;
                return item;
            }
        } else if let Some(opened) = paragraph.source.and_then(|token| self.opened.get(&token))
            && opened.column == around.column
            && opened.inlines == item.inlines
            && (Arc::ptr_eq(&opened.paragraph, paragraph) || opened.paragraph.same_outside(paragraph))
        {
            item.lines = opened.lines.clone();
            item.known = Known::Learned {
                shifts: opened.shifts.clone(),
                first: self.gap_known(paragraph, above),
                placed: opened.placed.clone(),
                redone: opened.redone,
            };
            return item;
        }
        item.lines = self.broken_lines(&item, around);
        item
    }

    /// 연 순간에도 이웃이던 두 문단 사이면 그때 배운 차이
    ///
    /// 이웃 사이에 새 문단이 끼면 차이가 사라지지 않게 한쪽에 남긴다. 앞 문단에 개체가 달렸으면 대개 그 개체의 높이에서 온 것이라 바로 뒤에 오는 새 문단이 갖고, 아니면 원래의 뒤 문단이 갖는다. 쪽은 원래대로 뒤 문단에서 바뀐다.
    fn gap_known(&self, paragraph: &Paragraph, above: &Above) -> Option<Shift> {
        let own = paragraph.source.and_then(|token| self.opened.get(&token));
        let before = above.token.and_then(|token| self.opened.get(&token));
        let object_above = before.is_some_and(|before| {
            let mut controls = before.paragraph.controls();
            controls.any(|(_, control)| control.kind.is_object())
        });
        if let Some(own) = own {
            let shift = own.shifts.first().copied().filter(|_| own.before == above.token)?;
            let taken = !above.direct && object_above && !shift.turn.turns();
            return (!taken).then_some(shift);
        }
        let next = self.opened.get(&before?.after?)?;
        let shift = next.shifts.first().copied()?;
        (above.direct && object_above && !shift.turn.turns()).then_some(Shift {
            down: shift.down,
            ..Shift::default()
        })
    }

    /// 우리가 나눈 줄. 지난번에 나눈 것과 입력이 같으면 그대로 쓴다.
    fn broken_lines(&mut self, item: &Item, around: &Around<'_>) -> Arc<[Line]> {
        let paragraph = &item.paragraph;
        let key = Arc::as_ptr(paragraph) as usize;
        let same = |broken: &&Broken| {
            Arc::ptr_eq(&broken.paragraph, paragraph)
                && Arc::ptr_eq(&broken.styles, around.styles)
                && (broken.column, broken.wrap) == (around.column, around.wrap)
                && broken.inlines == item.inlines
        };
        let known = self
            .broken
            .get(&key)
            .filter(same)
            .or(self.old_broken.get(&key).filter(same));
        let lines = match known {
            Some(broken) => broken.lines.clone(),
            None => {
                let shaper = Shaper::new(&mut self.measure, paragraph, around.styles, &item.inlines, around.wrap);
                shaper.lines(&mut self.measure, 0, around.column).into()
            }
        };
        let broken = Broken {
            paragraph: paragraph.clone(),
            styles: around.styles.clone(),
            column: around.column,
            wrap: around.wrap,
            inlines: item.inlines.clone(),
            lines: Arc::clone(&lines),
        };
        self.broken.insert(key, broken);
        lines
    }

    /// 한글이 만든 파일에도 높이가 0이거나 긴 문단이 한 줄로만 적힌 것이 있다. 한글은 이런 줄을 무시하고 다시 조판한다.
    fn believable(&mut self, paragraph: &Paragraph, lines: &[Line], styles: &Styles) -> bool {
        if lines.iter().any(|line| line.height <= HwpUnit::ZERO) {
            return false;
        }
        let [only] = lines else { return true };
        // 줄 끝의 빈칸은 넘쳐도 그 줄에 매달린다.
        let cells = self.measure.cells(paragraph, styles);
        let hanging = cells
            .iter()
            .rev()
            .take_while(|cell| cell.character == Some(' '))
            .count();
        let drawn = cells[..cells.len() - hanging].iter();
        let text = drawn.filter(|cell| cell.character != Some(crate::measure::OBJECT_CHARACTER));
        // 우리가 재는 폭은 대체 글꼴의 것이라 조금 넘치는 것으로는 의심하지 않는다.
        let natural: i64 = text.map(|cell| i64::from(cell.advance())).sum();
        natural * 4 <= i64::from(only.width.0) * 5
    }

    /// 끝이 없는 단에 문단 목록 하나를 놓는다.
    fn block(&mut self, list: &List, around: &Around<'_>, column: HwpUnit, wrap: Wrap) -> Arc<Block> {
        let own = Around {
            column,
            wrap,
            body: false,
            ..*around
        };
        let items = self.items(&list.paragraphs, &own);
        let mut flow = Flow::new(&mut self.measure, around.styles, Field::endless(column), &items);
        let mut sheet = flow.run();
        let (learned, cuts) = (std::mem::take(&mut flow.learned), std::mem::take(&mut flow.cuts));
        let Column { lines, objects, .. } = sheet.columns.pop().unwrap_or_default();
        if around.stored.is_some() {
            self.remember(&items, &learned, lines.iter(), &cuts);
        }
        let mut remarks = vec![];
        for (at, placed) in lines.iter().enumerate() {
            let own = items[placed.item].footnotes.iter();
            let own = own.filter(|(offset, _)| {
                (placed.first || *offset >= placed.line.start) && (placed.last || *offset < placed.end)
            });
            remarks.extend(own.map(|(_, remark)| (at, placed.item, remark.clone())));
        }
        for hung in objects.iter().filter(|hung| !hung.object.frame.as_character) {
            // 떠 있는 개체의 각주는 그 문단의 첫 줄과 함께 간다.
            let at = lines.iter().position(|placed| placed.item == hung.item).unwrap_or(0);
            let own = hung.object.remarks(hung.offset, None).into_iter();
            remarks.extend(own.map(|remark| (at, hung.item, remark)));
        }
        let bottoms = lines.iter().map(|placed| placed.line.top + placed.line.height);
        let hung = objects.iter().filter(|hung| hung.object.fills_cell());
        let hung = hung.map(|hung| hung.top - hung.object.body_top() + hung.object.outer_height());
        let mut block = Block {
            height: bottoms.chain(hung).fold(HwpUnit::ZERO, HwpUnit::max),
            items,
            lines,
            objects,
            width: column,
            cuts,
            remarks,
            pieces: vec![],
        };
        block.split();
        Arc::new(block)
    }

    /// 개체 안의 글을 놓고 크기를 정한다.
    fn object(&mut self, control: &Arc<Control>, around: &Around<'_>) -> Arc<Object> {
        let key = Arc::as_ptr(control) as usize;
        let same = |own: &&Composed| {
            Arc::ptr_eq(&own.control, control)
                && Arc::ptr_eq(&own.styles, around.styles)
                && own.columns == (around.column, around.page_column)
        };
        let known = self
            .objects
            .get(&key)
            .filter(same)
            .or(self.old_objects.get(&key).filter(same));
        let object = match known {
            Some(own) => own.object.clone(),
            None => Arc::new(self.compose(control, around)),
        };
        let composed = Composed {
            control: control.clone(),
            styles: around.styles.clone(),
            columns: (around.column, around.page_column),
            object: object.clone(),
        };
        self.objects.insert(key, composed);
        object
    }

    fn compose(&mut self, control: &Arc<Control>, around: &Around<'_>) -> Object {
        let frame = control.frame.as_deref().cloned().unwrap_or_default();
        let field = around.field;
        let mut width = extent(frame.width, |area| match area {
            Area::Paper => field.paper_width,
            Area::Page => field.width,
            Area::Column | Area::Paragraph => around.column,
        });
        let mut height = extent(frame.height, |area| match area {
            Area::Paper => field.paper_height,
            _ => field.height,
        });
        let inside = match &control.table {
            Some(table) => {
                let mut cells = Vec::with_capacity(table.cells.len());
                let columns = Grid::columns(table);
                for (cell, list) in table.cells.iter().zip(&control.lists) {
                    let padding = padding(table, cell);
                    // 규칙 "칸의 너비": 좁게 적힌 칸도 열의 너비까지 넓혀 글을 나눈다. 세로로 쓰는 칸은 높이가 줄의 너비다.
                    let across = Grid::span(&columns, cell.column, cell.column_span, table.spacing);
                    let inner = match grows(cell) {
                        true => across.right - across.left - padding.left - padding.right,
                        false => cell.height - padding.top - padding.bottom,
                    };
                    let inner = inner.max(HwpUnit::ZERO);
                    cells.push(self.block(list, around, inner, cell.wrap));
                }
                let content = table.cells.iter().zip(&cells);
                let content = content.map(|(cell, block)| match grows(cell) {
                    true => block.pieces.iter().map(|(piece, _)| *piece).collect(),
                    false => vec![],
                });
                let grid = Arc::new(Grid::new(Table::clone(table), content.collect()));
                let last = |edges: Vec<HwpUnit>| edges.last().copied().unwrap_or_default();
                (width, height) = (last(Grid::columns(table)), last(grid.rows()));
                Inside::Table { grid, cells }
            }
            None => {
                let texts = control.lists.iter().enumerate();
                let texts = texts.filter(|(_, list)| !matches!(list.role, ListRole::Caption | ListRole::Cell));
                let inner = (width - TEXT_BOX_PADDING - TEXT_BOX_PADDING).max(HwpUnit::ZERO);
                let texts: Vec<_> = texts.collect();
                let texts = texts
                    .into_iter()
                    .map(|(index, list)| (index, self.block(list, around, inner, Wrap::Break)));
                Inside::Texts(texts.collect())
            }
        };
        let caption = control.lists.iter().find(|list| list.role == ListRole::Caption);
        let caption = caption.zip(frame.caption).map(|(list, own)| {
            let room = match own.side {
                CaptionSide::Left | CaptionSide::Right => own.width,
                _ if own.over_margin => width + frame.margin.left + frame.margin.right,
                _ => width,
            };
            self.block(list, around, room, Wrap::Break)
        });
        Object {
            control: control.clone(),
            frame,
            width,
            height,
            caption,
            inside,
        }
    }
}

/// 조합 중인 글자를 넣은 문서
fn with_composing(document: &Document, composing: &Composing) -> Option<Document> {
    let mut document = document.clone();
    let path = &composing.at.path;
    let paragraph = Arc::make_mut(document.list_mut(path)?.get_mut(path.index())?);
    let offset = composing.at.offset.min(paragraph.len());
    paragraph.insert_text(offset, &composing.text, composing.shape);
    Some(document)
}

fn field(section: &Section) -> Field {
    let (page, setup) = (&section.page, &section.setup);
    let body = body_frame(page, setup);
    Field {
        width: body.width,
        height: body.height,
        paper_width: page.width,
        paper_height: page.height,
        paper_left: body.left,
        paper_top: body.top,
        endless: false,
        hide_empty_lines: setup.hide_empty_lines,
        footnotes: setup.footnotes,
    }
}

/// 본문이 놓이는 네모
///
/// 성진: 맞쪽 편집에서 짝수 쪽의 좌우 여백을 바꾸지 않는다. 쪽 번호를 매기게 되면(M4-4) 넣는다.
pub(crate) fn body_frame(page: &PageSetup, setup: &SectionSetup) -> Frame {
    let on_top = setup.binding == Binding::Top;
    let (beside, above) = if on_top {
        (HwpUnit::ZERO, page.gutter)
    } else {
        (page.gutter, HwpUnit::ZERO)
    };
    Frame {
        left: page.left + beside,
        top: page.top + page.header + above,
        width: page.width - page.left - page.right - beside,
        height: page.height - page.top - page.header - page.bottom - page.footer - above,
    }
}

/// 놓인 줄을 문단마다 모은다.
fn by_item<'p>(items: &[Item], lines: impl Iterator<Item = &'p Placed>) -> Vec<Vec<Line>> {
    let mut out = vec![vec![]; items.len()];
    for placed in lines {
        out[placed.item].push(placed.line);
    }
    out
}

/// 놓인 결과를 쪽마다의 틀과 줄로 펼친다.
struct Spread<'a> {
    layouter: &'a mut Layouter,
    styles: &'a Arc<Styles>,
    section: &'a Section,
    /// 지금 펼치는 목록의 첫 문단
    path: ParagraphPath,
    settled: &'a mut SettledLayout,
    frames: Vec<Frame>,
    lines: Vec<PageLine>,
    objects: Vec<PageObject>,
}

impl Spread<'_> {
    fn pages(&mut self, items: &[Item], sheet: &Sheet) -> Vec<Arc<Page>> {
        let body = body_frame(&self.section.page, &self.section.setup);
        let count = sheet.columns.last().map_or(0, |column| column.page + 1);
        let mut out = Vec::with_capacity(count);
        let mut columns = sheet.columns.iter().peekable();
        for page in 0..count {
            while let Some(column) = columns.next_if(|column| column.page == page) {
                let frame = Frame {
                    left: body.left + column.left,
                    top: body.top + column.top,
                    width: column.width,
                    height: body.height - column.top,
                };
                self.list(
                    items,
                    &column.lines,
                    &column.objects,
                    frame,
                    HwpUnit::ZERO,
                    0..column.lines.len(),
                );
                self.notes(items, &column.notes, frame);
            }
            out.push(Arc::new(Page::new(
                self.section.page,
                std::mem::take(&mut self.frames),
                std::mem::take(&mut self.lines),
                std::mem::take(&mut self.objects),
                self.styles,
                &self.layouter.measure,
            )));
        }
        self.settle(items, sheet.columns.iter().flat_map(|column| &column.lines), &[]);
        out
    }

    fn path_of(&self, items: &[Item], index: usize) -> ParagraphPath {
        items[index].path.clone().unwrap_or_else(|| self.path.with_index(index))
    }

    /// 문단 목록의 줄 가운데 `shown`과 개체들을 `frame`에 펼친다. `origin`은 목록에서 이 틀의 위 끝에 오는 자리다.
    fn list(
        &mut self,
        items: &[Item],
        lines: &[Placed],
        objects: &[Hung],
        frame: Frame,
        origin: HwpUnit,
        shown: std::ops::Range<usize>,
    ) {
        let index = self.frames.len();
        self.frames.push(frame);
        for placed in &lines[shown] {
            let item = &items[placed.item];
            let line = PageLine {
                frame: index,
                path: self.path_of(items, placed.item),
                paragraph: item.paragraph.clone(),
                line: Line {
                    top: placed.line.top - origin,
                    ..placed.line
                },
                end: placed.end,
                first: placed.first,
                last: placed.last,
            };
            let on_line = item.objects.iter().filter(|(offset, object)| {
                object.frame.as_character && *offset >= line.line.start && *offset < line.end
            });
            let on_line: Vec<_> = on_line.cloned().collect();
            if !on_line.is_empty() {
                let left = f64::from((frame.left + line.line.left).0);
                let edges = boundaries(&mut self.layouter.measure, self.styles, &line, None, frame.width, left);
                for (offset, object) in on_line {
                    let x = HwpUnit(edges[offset - line.line.start].round() as i32);
                    // 개체도 글자처럼 높이의 85% 자리가 기준선에 온다.
                    let height = object.outer_height();
                    let above = HwpUnit((f64::from(height.0) * crate::line_break::BASELINE).round() as i32);
                    let hung = Hung {
                        item: placed.item,
                        offset,
                        left: x - frame.left + object.frame.margin.left,
                        top: line.line.top + line.line.baseline - above + object.body_top(),
                        object,
                        fragment: None,
                        continued: false,
                    };
                    self.object(items, &hung, frame);
                }
            }
            self.lines.push(line);
        }
        for hung in objects.iter().filter(|hung| !hung.object.frame.as_character) {
            let hung = Hung {
                top: hung.top - origin,
                ..hung.clone()
            };
            self.object(items, &hung, frame);
        }
    }

    /// 단의 아래에 붙인 각주들
    fn notes(&mut self, items: &[Item], notes: &[Note], column: Frame) {
        let shape = &self.section.setup.footnotes;
        let heights: HwpUnit = notes.iter().map(|note| note.height).sum();
        let gaps: HwpUnit = notes.iter().skip(1).map(|_| shape.between_notes).sum();
        let mut top = column.top + column.height - heights - gaps;
        for note in notes {
            let mut path = self.path_of(items, note.item);
            for (offset, list, paragraph) in &note.remark.route {
                let owner = Position { path, offset: *offset };
                path = ParagraphPath::inside(&owner, *list, *paragraph);
            }
            let owner = Position {
                path,
                offset: note.remark.offset,
            };
            let origin = note
                .remark
                .block
                .lines
                .get(note.lines.start)
                .map_or(HwpUnit::ZERO, |line| line.line.top);
            let frame = Frame {
                top,
                height: note.height,
                ..column
            };
            self.inside(&owner, 0, &note.remark.block, frame, origin, note.lines.clone(), None);
            top += note.height + shape.between_notes;
        }
    }

    /// 개체와 그 안의 글. `column`은 개체의 자리를 잰 틀이다.
    fn object(&mut self, items: &[Item], hung: &Hung, column: Frame) {
        let object = &hung.object;
        let (mut left, mut top) = (column.left + hung.left, column.top + hung.top);
        if object.is_on_paper() && !self.path.is_body() {
            // 칸 안에 달렸어도 종이 위 제자리에 놓인다.
            let field = field(self.section);
            let span = object.span(&field, Span::default(), Margins::default());
            left = field.paper_left + span.left + object.frame.margin.left;
            top = field.paper_top + object.top(&field, HwpUnit::ZERO, HwpUnit::ZERO) + object.body_top();
        }
        let height = hung.fragment.as_ref().map_or(object.height, |own| own.height);
        let owner = Position {
            path: self.path_of(items, hung.item),
            offset: hung.offset,
        };
        let area = Frame {
            left,
            top,
            width: object.width,
            height,
        };
        self.objects.push(PageObject {
            owner: owner.clone(),
            control: object.control.clone(),
            area,
            cells: vec![],
        });
        let own = self.objects.len() - 1;
        match &object.inside {
            Inside::Table { grid, cells } => {
                let whole = || grid.whole();
                let fragment = hung.fragment.clone().unwrap_or_else(whole);
                let columns = Grid::columns(grid.table());
                for part in &fragment.cells {
                    let cell = &grid.table().cells[part.cell];
                    let across = Grid::span(&columns, cell.column, cell.column_span, grid.table().spacing);
                    let area = Frame {
                        left: left + across.left,
                        top: top + part.top,
                        width: across.right - across.left,
                        height: part.height,
                    };
                    self.objects[own].cells.push((part.cell, area));
                    let padding = padding(grid.table(), cell);
                    let free = part.height - padding.top - padding.bottom - part.text_height;
                    let down = match cell.vertical_alignment {
                        _ if free <= HwpUnit::ZERO => HwpUnit::ZERO,
                        CellAlignment::Top => HwpUnit::ZERO,
                        CellAlignment::Center => HwpUnit(free.0 / 2),
                        CellAlignment::Bottom => free,
                    };
                    let inner = Frame {
                        left: area.left + padding.left,
                        top: area.top + padding.top + down,
                        width: (area.width - padding.left - padding.right).max(HwpUnit::ZERO),
                        height: (area.height - padding.top - padding.bottom - down).max(HwpUnit::ZERO),
                    };
                    let block = &cells[part.cell];
                    let pieces = grows(cell).then(|| part.pieces.clone());
                    self.inside(
                        &owner,
                        part.cell,
                        block,
                        inner,
                        part.origin,
                        0..block.lines.len(),
                        pieces,
                    );
                }
            }
            Inside::Texts(texts) => {
                for (list, block) in texts {
                    let frame = Frame {
                        left: left + TEXT_BOX_PADDING,
                        top: top + TEXT_BOX_PADDING,
                        width: block.width,
                        height: (height - TEXT_BOX_PADDING - TEXT_BOX_PADDING).max(HwpUnit::ZERO),
                    };
                    self.inside(&owner, *list, block, frame, HwpUnit::ZERO, 0..block.lines.len(), None);
                }
            }
        }
        let caption = object
            .control
            .lists
            .iter()
            .position(|list| list.role == ListRole::Caption);
        if let (Some(list), Some(block), Some(own)) = (caption, &object.caption, object.frame.caption)
            && !hung.continued
        {
            let mut frame = Frame {
                left,
                top,
                width: block.width,
                height: block.height,
            };
            match own.side {
                CaptionSide::Top => frame.top = top - own.gap - block.height,
                CaptionSide::Bottom => frame.top = top + height + own.gap,
                CaptionSide::Left => frame.left = left - own.gap - block.width,
                CaptionSide::Right => frame.left = left + object.width + own.gap,
            }
            self.inside(&owner, list, block, frame, HwpUnit::ZERO, 0..block.lines.len(), None);
        }
    }

    /// `owner`에 놓인 컨트롤의 목록 하나를 펼친다. `pieces`가 있으면 `Block::pieces`의 그 부분만이다.
    #[allow(clippy::too_many_arguments)]
    fn inside(
        &mut self,
        owner: &Position,
        list: usize,
        block: &Arc<Block>,
        frame: Frame,
        origin: HwpUnit,
        mut shown: std::ops::Range<usize>,
        pieces: Option<std::ops::Range<usize>>,
    ) {
        let outer = std::mem::replace(&mut self.path, ParagraphPath::inside(owner, list, 0));
        let mut objects = block.objects.clone();
        if let Some(pieces) = pieces {
            let own = &block.pieces;
            let own = &own[pieces.start.min(own.len())..pieces.end.min(own.len())];
            let mut lines = own.iter().filter_map(|(_, part)| match part {
                Part::Line(index) => Some(*index),
                _ => None,
            });
            let first = lines.next();
            shown = first.map_or(0..0, |first| first..lines.next_back().unwrap_or(first) + 1);
            objects.clear();
            let mut rows: BTreeMap<usize, std::ops::Range<usize>> = BTreeMap::new();
            for (_, part) in own {
                match part {
                    Part::Line(_) => {}
                    Part::Object(index) => objects.push(block.objects[*index].clone()),
                    Part::Rows(index, own) => rows.entry(*index).or_insert(own.clone()).end = own.end,
                }
            }
            for (index, rows) in rows {
                let hung = &block.objects[index];
                let Inside::Table { grid, .. } = &hung.object.inside else {
                    continue;
                };
                objects.push(Hung {
                    top: hung.top + grid.rows()[rows.start] - grid.table().spacing,
                    continued: rows.start > 0,
                    fragment: Some(grid.part(rows)),
                    ..hung.clone()
                });
            }
            if shown.start == 0 {
                // 칸 밖에 놓이는 개체는 칸의 첫 조각과 함께 간다.
                objects.extend(block.objects.iter().filter(|hung| !hung.object.fills_cell()).cloned());
            }
        }
        self.list(&block.items, &block.lines, &objects, frame, origin, shown);
        self.settle(&block.items, block.lines.iter(), &block.cuts);
        self.path = outer;
    }

    /// 파일에 적을 줄 배치. 연 순간에 놓은 자리에서 움직이지 않은 문단은 파일의 것을 그대로 두고, 손대지 않은 문단에 없던 줄 정보를 지어내지 않는다.
    fn settle<'p>(&mut self, items: &[Item], lines: impl Iterator<Item = &'p Placed>, cuts: &[usize]) {
        let own = by_item(items, lines);
        let unmoved = |item: &Item, lines: &[Line]| match &item.known {
            Known::Learned { placed, .. } => placed[..] == *lines,
            _ => self.was_open(item),
        };
        let still: Vec<bool> = items
            .iter()
            .zip(&own)
            .map(|(item, lines)| unmoved(item, lines))
            .collect();
        let changed = still.contains(&false);
        for ((index, lines), still) in own.into_iter().enumerate().zip(still) {
            let item = &items[index];
            // 자리를 믿지 않은 목록을 고쳤으면 모두 새로 적는다. 옛 자리와 새 자리가 섞이면 다시 열 때 쪽이 달라진다.
            let (from_file, redone) = match item.known {
                Known::Learned { redone, .. } => (true, redone),
                _ => (false, false),
            };
            if lines.is_empty() || !from_file && still || from_file && !cuts.is_empty() {
                continue;
            }
            let lines = match still && !(changed && redone) {
                true => item.lines.clone(),
                false => lines.into(),
            };
            self.settled.lines.insert(self.path_of(items, index), lines);
        }
    }

    /// 연 순간부터 있던, 고치지 않은 문단인데 저장된 줄이 없었는가
    fn was_open(&self, item: &Item) -> bool {
        let token = item.paragraph.source;
        token.is_some_and(|token| {
            self.layouter
                .untouched
                .get(&token)
                .is_some_and(|own| Arc::ptr_eq(own, &item.paragraph))
        })
    }
}
