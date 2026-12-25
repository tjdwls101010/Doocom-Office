//! 문서 하나를 거듭 조판한다. 개체 안의 글을 먼저 놓고 본문을 흘린 뒤 쪽마다 펼친다.

use crate::{
    content::{Block, Column, Item, Known, Placed, Remark, Rules, Sheet, Shift},
    flow::{Field, Flow, Pin, columns},
    labels::Labels,
    learned::learn,
    line_break::{Shaper, break_lines},
    measure::Measure,
    object::{Inside, Margins, Object, extent},
    pages::{Frame, Pages},
    running::Running,
    spread::Spread,
    table::{Grid, grows, padding},
    text_room::TextRoom,
};
use doocom_fonts::Fonts;
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::{Document, PageSetup, Section},
    frame::{Area, CaptionSide, Extent},
    object,
    paragraph::{Control, List, ListRole, NoteKind, Paragraph, Setting},
    position::{ParagraphPath, Position},
    section_setup::{Binding, NotePlace, SectionSetup},
    shown::{Shown, blanks, differs_in_print, shown, vanishes},
    source_token::SourceToken,
    stored_layout::{Line, SettledLayout, StoredLayout},
    style::{self, CharShapeId, Heading, ParaShape, Styles, Wrap},
    table::{Table, TextDirection},
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

const ONE_CHARACTER: style::Measure = style::Measure::Characters(100);

/// 저장된 자리가 본문 높이의 몇 배를 넘으면 쪽을 나누지 않은 구역으로 보는가
const UNPAGED: i32 = 2;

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
    pub(crate) measure: Measure,
    opened: HashMap<SourceToken, OpenedParagraph>,
    /// 연 순간의 모든 문단. 저장된 줄이 없던 것도 든다.
    pub(crate) untouched: HashMap<SourceToken, Arc<Paragraph>>,
    /// 저장된 줄이 있지만 한글이 조판한 것이 아니라 쓰지 않는 문단. 구역을 고치면 모두 새로 적어야 다시 열 때도 같은 줄이 된다.
    pub(crate) foreign: HashSet<SourceToken>,
    /// 연 순간에 구역마다 있던 문단의 수
    counts: HashMap<SourceToken, usize>,
    /// 연 순간에 고정된 개체가 놓인 쪽. 구역마다다.
    pins: HashMap<usize, Vec<Pin>>,
    /// 연 순간에 글자 수로 적은 길이 한 글자(`Measure::Characters(100)`)의 길이
    character: HwpUnit,
    broken: HashMap<usize, Broken>,
    objects: HashMap<usize, Composed>,
    /// 지난번에 쓴 것. 이번에도 쓰인 것만 옮겨 와서 지워진 문단의 것이 쌓이지 않는다.
    old_broken: HashMap<usize, Broken>,
    old_objects: HashMap<usize, Composed>,
}

/// 연 순간의 문단과 그 배치. 이것이 차이를 재는 기준이다.
#[derive(Clone)]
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
    /// 줄에 든 번호들의 폭
    numbers: Vec<i32>,
}

/// 우리가 나눈 줄. 주소를 열쇠로 쓰므로 문단을 함께 들고 있어 그 주소가 다시 쓰이지 않게 한다.
struct Broken {
    paragraph: Arc<Paragraph>,
    styles: Arc<Styles>,
    column: HwpUnit,
    wrap: Wrap,
    inlines: Vec<(usize, HwpUnit)>,
    numbers: Vec<i32>,
    lines: Arc<[Line]>,
}

struct Composed {
    control: Arc<Control>,
    /// 안에 든 번호들을 합친 값
    labels: u64,
    styles: Arc<Styles>,
    /// 개체가 놓인 단의 너비와 본문 단의 너비
    columns: (HwpUnit, HwpUnit),
    /// 종이와 본문의 크기. 개체의 크기를 그 비율로 정하기도 한다.
    paper: [HwpUnit; 4],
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
pub(crate) struct Around<'a> {
    pub(crate) styles: &'a Arc<Styles>,
    /// 본문의 영역. 크기를 쪽이나 종이에 대한 비율로 적은 개체가 쓴다.
    pub(crate) field: &'a Field,
    pub(crate) column: HwpUnit,
    /// 본문 단의 너비. 칸 안에 달린 각주도 쪽의 아래에 이 너비로 놓인다.
    pub(crate) page_column: HwpUnit,
    pub(crate) wrap: Wrap,
    /// 본문인가. 단 설정은 본문에서만 쓴다.
    pub(crate) body: bool,
    /// 연 순간의 배치를 배우는 중이면 저장된 줄
    pub(crate) stored: Option<&'a StoredLines>,
}

impl Layouter {
    /// 같은 순간에 연 것으로 치는 조판기. 연 순간의 배치에서 배운 것을 나눠 갖고, 스스로 나눈 줄은 새로 센다.
    pub fn twin(&self) -> Self {
        Layouter {
            measure: self.measure.sharing(),
            opened: self.opened.clone(),
            untouched: self.untouched.clone(),
            foreign: self.foreign.clone(),
            counts: self.counts.clone(),
            pins: self.pins.clone(),
            character: self.character,
            broken: HashMap::new(),
            objects: HashMap::new(),
            old_broken: HashMap::new(),
            old_objects: HashMap::new(),
        }
    }

    pub fn new(stored: StoredLayout, fonts: Fonts) -> Self {
        let mut layouter = Layouter {
            measure: Measure::new(fonts),
            opened: HashMap::new(),
            untouched: HashMap::new(),
            foreign: HashSet::new(),
            counts: HashMap::new(),
            pins: HashMap::new(),
            character: stored.opened.styles.length(ONE_CHARACTER),
            broken: HashMap::new(),
            objects: HashMap::new(),
            old_broken: HashMap::new(),
            old_objects: HashMap::new(),
        };
        let stored = match with_paper(&stored.opened) {
            Some(opened) => StoredLayout { opened, ..stored },
            None => stored,
        };
        let document = &stored.opened;
        layouter.learn(&stored);
        for section in 0..document.sections.len() {
            layouter.flow(document, section, Some(&stored.lines));
            layouter.learn_running(document, section, &stored.lines);
        }
        layouter
    }

    /// 저장된 줄로 글꼴마다 어느 폭으로 재야 하는지 알아낸다. 연 문서의 번호도 여기서 매긴다.
    pub fn learn(&mut self, stored: &StoredLayout) {
        self.measure.labels = Labels::of_document(&stored.opened, true);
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
        let papered = with_paper(document);
        let document = papered.as_ref().unwrap_or(document);
        self.old_broken = std::mem::take(&mut self.broken);
        self.old_objects = std::mem::take(&mut self.objects);
        self.measure.labels = Labels::of_document(document, !self.measure.printing);
        let mut pages = vec![];
        let mut settled = SettledLayout::default();
        // 전체 쪽수는 모든 구역을 놓아야 안다.
        let flows: Vec<_> = (0..document.sections.len())
            .map(|index| self.flow(document, index, None))
            .collect();
        let count = |sheet: &Sheet| sheet.columns.last().map_or(0, |column| column.page + 1);
        let total = flows.iter().map(|(_, sheet)| count(sheet)).sum();
        let mut running = Running::new(document.setup.first_numbers.page);
        for (index, (items, sheet)) in flows.into_iter().enumerate() {
            let mut spread = Spread::of_section(self, document, index, &mut settled);
            pages.extend(spread.pages(&items, &sheet, &mut running, total));
        }
        self.old_broken.clear();
        self.old_objects.clear();
        Pages::new(pages, settled)
    }

    /// 인쇄하거나 PDF로 내보낼 쪽들. 메모의 바탕과 넣은 글의 밑줄처럼 화면에만 보이는 표시가 빠진다.
    ///
    /// 규칙 "안내문은 인쇄하지 않는다": 채우지 않은 누름틀의 안내문은 빠지고, 그 문단은 안내문이 없는 것처럼 줄을 다시 나눈다.
    pub fn print(&mut self, document: &Document) -> Pages {
        let mut paragraphs = document.every_paragraph();
        // 화면과 줄이 다르면 섞이지 않게 기억을 따로 둔다.
        let kept = paragraphs
            .any(|(_, own)| differs_in_print(own))
            .then(|| (std::mem::take(&mut self.broken), std::mem::take(&mut self.objects)));
        self.measure.printing = true;
        let pages = self.layout(document, None);
        self.measure.printing = false;
        if let Some(kept) = kept {
            (self.broken, self.objects) = kept;
        }
        pages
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
        let nothing = StoredLines::new();
        if stored.is_some() {
            let count = section.source.map(|token| (token, section.paragraphs.len()));
            self.counts.extend(count);
        }
        let foreign = stored.filter(|stored| is_foreign(section, &document.styles, &field, stored));
        if let Some(stored) = foreign {
            let mut left: Vec<&Arc<Paragraph>> = section.paragraphs.iter().collect();
            while let Some(paragraph) = left.pop() {
                self.foreign
                    .extend(paragraph.source.filter(|token| stored.contains_key(token)));
                let lists = paragraph.controls().flat_map(|(_, control)| &control.lists);
                left.extend(lists.flat_map(|list| &list.paragraphs));
            }
        }
        let around = Around {
            styles: &document.styles,
            field: &field,
            column: field.width,
            page_column: field.width,
            wrap: Wrap::Break,
            body: true,
            stored: if foreign.is_some() { Some(&nothing) } else { stored },
        };
        let mut items = self.items(&section.paragraphs, &around);
        // 미주는 본문의 마지막 단에 이어지므로 그 너비로 나눈다.
        let column = items.last().map_or(around.column, |item| item.column);
        let around = Around {
            column,
            page_column: column,
            ..around
        };
        self.endnotes(document, index, &around, &mut items);
        let mut flow = Flow::new(&mut self.measure, &document.styles, field, &items);
        flow.followed = index + 1 < document.sections.len();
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
            self.remember(&document.styles, &items, &learned, lines, &[]);
        }
        (items, sheet)
    }

    /// 머리말과 꼬리말과 바탕쪽의 저장된 배치도 연 순간에 배운다.
    fn learn_running(&mut self, document: &Document, index: usize, stored: &StoredLines) {
        let section = &document.sections[index];
        let field = field(section);
        let around = Around {
            styles: &document.styles,
            field: &field,
            column: field.width,
            page_column: field.width,
            wrap: Wrap::Break,
            body: false,
            stored: Some(stored),
        };
        // 표의 칸 안에 든 머리말도 쪽의 머리말로 놓인다.
        let mut left: Vec<&Paragraph> = section.paragraphs.iter().map(|own| &**own).collect();
        while let Some(paragraph) = left.pop() {
            for (_, control) in paragraph.controls() {
                if matches!(
                    control.setting,
                    Some(Setting::HeaderFooter(_) | Setting::MasterPages(_))
                ) {
                    for list in &control.lists {
                        self.block(list, &around, field.width, Wrap::Break);
                    }
                }
                left.extend(control.lists.iter().flat_map(|list| &list.paragraphs).map(|own| &**own));
            }
        }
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
            let mut notes = vec![];
            for (at, paragraph) in own.paragraphs.iter().enumerate() {
                endnotes_of(
                    paragraph,
                    &ParagraphPath::body(section, at),
                    &self.measure.labels,
                    &mut notes,
                );
            }
            for (owner, control) in notes {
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

    /// 연 뒤에 고친 구역인가
    pub(crate) fn is_edited(&self, section: &Section) -> bool {
        let same = |paragraph: &Arc<Paragraph>| {
            let own = paragraph.source.and_then(|token| self.untouched.get(&token));
            own.is_some_and(|own| Arc::ptr_eq(own, paragraph))
        };
        let count = section.source.and_then(|token| self.counts.get(&token));
        count != Some(&section.paragraphs.len()) || !section.paragraphs.iter().all(same)
    }

    /// 저장된 줄이 있던 문단을 다시 나눴는가. `renumbers`면 번호의 폭만 바뀐 것은 세지 않는다.
    pub(crate) fn is_rebroken(&self, item: &Item, renumbers: bool) -> bool {
        let opened = item.paragraph.source.and_then(|token| self.opened.get(&token));
        let same = |own: &OpenedParagraph| own.column == item.column && own.inlines == item.inlines;
        matches!(item.known, Known::Ours(_)) && opened.is_some_and(|own| !(renumbers && same(own)))
    }

    /// 배운 차이를 문단마다 적어 둔다.
    fn remember<'p>(
        &mut self,
        styles: &Styles,
        items: &[Item],
        learned: &[Arc<[Shift]>],
        lines: impl Iterator<Item = &'p Placed> + Clone,
        cuts: &[usize],
    ) {
        let numbers: Vec<_> = items
            .iter()
            .map(|item| self.number_widths(&item.paragraph, styles))
            .collect();
        let placed = by_item(items, lines);
        let stored = |item: &Item| matches!(item.known, Known::Stored);
        let moved = |(item, placed): (&Item, &[Line])| stored(item) && *placed != item.lines[..];
        // 나뉜 칸의 저장된 자리는 조각마다 다시 잰 것이고 우리는 이어 놓는다.
        let redone = !cuts.is_empty() || items.iter().zip(placed.iter()).any(moved);
        let mut before = None;
        for (((item, shifts), placed), numbers) in items.iter().zip(learned).zip(placed.iter()).zip(numbers) {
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
                    numbers,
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
        let shown = shown(paragraph, self.measure.printing);
        let is_visible = |offset: &usize| shown.get(*offset) != Some(&Shown::Hidden);
        for (offset, control) in paragraph.controls().filter(|(offset, _)| is_visible(offset)) {
            if control.frame.is_some() {
                let object = self.object(control, around);
                if object.frame.as_character {
                    inlines.push((offset, object.outer_height()));
                    footnotes.extend(object.remarks(offset).into_iter().map(|remark| (offset, remark)));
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
                            paragraph: paragraph.clone(),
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
        if vanishes(paragraph) {
            // 앞 문단에 이어져 보이지 않는 문단. 높이가 없는 줄 하나로 두어 자리와 순번을 지킨다.
            item.rules = Rules {
                blank: true,
                empty: true,
                ..Rules::default()
            };
            item.lines = vec![Line::default()].into();
            return item;
        }
        let numbers = self.number_widths(paragraph, styles);
        let reflowed = self.measure.printing && differs_in_print(paragraph);
        if let Some(stored) = around.stored {
            let lines = paragraph.source.and_then(|token| stored.get(&token));
            if let Some(lines) = lines.filter(|lines| self.believable(paragraph, lines, styles)) {
                item.lines = lines.clone();
                item.known = Known::Stored;
                return item;
            }
        } else if let Some(opened) = paragraph.source.and_then(|token| self.opened.get(&token))
            && !reflowed
            && opened.column == around.column
            && opened.inlines == item.inlines
            && opened.numbers == numbers
            && (styles.length(ONE_CHARACTER) == self.character || !counts_characters(paragraph, styles))
            && (Arc::ptr_eq(&opened.paragraph, paragraph) || opened.paragraph.same_lines_outside(paragraph))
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

    /// 문단에 든 번호들의 폭. 번호의 글이 바뀌어도 폭이 같으면 줄은 그대로다.
    fn number_widths(&mut self, paragraph: &Paragraph, styles: &Styles) -> Vec<i32> {
        let Some(label) = self.measure.labels.of(paragraph).cloned() else {
            return vec![];
        };
        let head = self.measure.head(paragraph, styles).map_or(0, |head| head.room.0);
        let inline = label.inline.iter().map(|(offset, number)| {
            let shape = styles.char_shape(paragraph.shape_at(*offset));
            self.measure.number(number, shape, styles).width
        });
        [head].into_iter().chain(inline).collect()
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
        let numbers = self.number_widths(paragraph, around.styles);
        let same = |broken: &&Broken| {
            Arc::ptr_eq(&broken.paragraph, paragraph)
                && Arc::ptr_eq(&broken.styles, around.styles)
                && (broken.column, broken.wrap) == (around.column, around.wrap)
                && broken.inlines == item.inlines
                && broken.numbers == numbers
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
            numbers,
            lines: Arc::clone(&lines),
        };
        self.broken.insert(key, broken);
        lines
    }

    /// 한글이 만든 파일에도 높이가 0이거나 긴 문단이 한 줄로만 적힌 것이 있다. 한글은 이런 줄을 무시하고 다시 조판한다.
    fn believable(&mut self, paragraph: &Paragraph, lines: &[Line], styles: &Styles) -> bool {
        // 줄이 없거나 글을 처음부터 차례로 나누지 않은 것은 깨진 것이다. 뒤의 셈은 모두 이것을 믿고 글을 자른다.
        let in_order = lines.windows(2).all(|pair| pair[0].start <= pair[1].start);
        let covers = lines.first().is_some_and(|line| line.start == 0);
        let covers = covers && lines.last().is_some_and(|line| line.start <= paragraph.len());
        if !in_order || !covers {
            return false;
        }
        if lines.iter().any(|line| line.height <= HwpUnit::ZERO) {
            return false;
        }
        // 한글의 줄 높이에는 떠 있는 개체가 들어가지 않는다. 개체의 높이를 줄에 적은 것은 다른 프로그램이다.
        let framed = paragraph.controls().filter_map(|(_, control)| control.frame.as_deref());
        let (inline, floating): (Vec<_>, Vec<_>) = framed.partition(|own| own.as_character);
        let tall = |line: &Line| floating.iter().any(|own| own.height == Extent::Length(line.height));
        let size = || {
            paragraph
                .shapes()
                .iter()
                .filter_map(|run| Some(styles.char_shape(run.shape)?.size))
                .max()
        };
        if inline.is_empty()
            && lines
                .iter()
                .any(|line| tall(line) && size().is_some_and(|size| line.height > size))
        {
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
        // 탭에 적힌 폭은 줄을 놓은 결과라 단의 너비가 바뀌면 옛것이다.
        let text = drawn.filter(|cell| !matches!(cell.character, Some(crate::measure::OBJECT_CHARACTER | '\t')));
        // 우리가 재는 폭은 대체 글꼴의 것이라 조금 넘치는 것으로는 의심하지 않는다.
        let natural: i64 = text.map(|cell| i64::from(cell.advance())).sum();
        natural * 4 <= i64::from(only.width.0) * 5
    }

    /// 끝이 없는 단에 문단 목록 하나를 놓는다.
    pub(crate) fn block(&mut self, list: &List, around: &Around<'_>, column: HwpUnit, wrap: Wrap) -> Arc<Block> {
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
            self.remember(around.styles, &items, &learned, lines.iter(), &cuts);
        }
        let mut remarks = vec![];
        for placed in &lines {
            let own = items[placed.item].footnotes.iter();
            let own = own.filter(|(offset, _)| {
                (placed.first || *offset >= placed.line.start) && (placed.last || *offset < placed.end)
            });
            remarks.extend(own.map(|(_, remark)| (placed.item, remark.clone())));
        }
        for hung in objects.iter().filter(|hung| !hung.object.frame.as_character) {
            let own = hung.object.remarks(hung.offset).into_iter();
            remarks.extend(own.map(|remark| (hung.item, remark)));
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
        let labels = self.measure.labels.inside(control);
        let field = around.field;
        let paper = [field.paper_width, field.paper_height, field.width, field.height];
        let same = |own: &&Composed| {
            Arc::ptr_eq(&own.control, control)
                && Arc::ptr_eq(&own.styles, around.styles)
                && own.columns == (around.column, around.page_column)
                && own.paper == paper
                && own.labels == labels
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
            labels,
            styles: around.styles.clone(),
            columns: (around.column, around.page_column),
            paper,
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
                let last = |edges: &[HwpUnit]| edges.last().copied().unwrap_or_default();
                (width, height) = (last(grid.own_columns()), last(grid.rows()));
                Inside::Table { grid, cells }
            }
            None => {
                let texts = control.lists.iter().enumerate();
                let texts = texts.filter(|(_, list)| !matches!(list.role, ListRole::Caption | ListRole::Cell));
                let texts: Vec<_> = texts.collect();
                let texts = texts.into_iter().map(|(index, list)| {
                    let room = TextRoom::of(control, index, width, height);
                    (index, self.block(list, around, room.line_width(), room.wrap))
                });
                let texts: Vec<_> = texts.collect();
                // 규칙 "늘어난 글상자": 글이 틀보다 길면 상자가 글과 여백을 담을 만큼 늘어난다. 한글은 틀에 적힌 높이를 고치지 않는다.
                if let Some(object::Object::Shape(shape)) = control.object.as_deref()
                    && let Some(own) = shape
                        .text
                        .filter(|own| own.direction == TextDirection::Horizontal && shape.rotation.degrees == 0)
                {
                    let block = texts.iter().find(|(index, _)| Some(*index) == own.list);
                    let needed = block.map(|(_, block)| block.height + own.margin.top + own.margin.bottom);
                    height = height.max(needed.unwrap_or_default());
                }
                Inside::Texts(texts)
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

/// 여백이나 탭을 글자 수로 적은 문단인가. 바탕글의 글자 크기가 바뀌면 문단의 모양 번호가 그대로여도 줄이 달라진다.
fn counts_characters(paragraph: &Paragraph, styles: &Styles) -> bool {
    let Some(shape) = styles.para_shape(paragraph.para_shape) else {
        return false;
    };
    let own = [
        shape.indent,
        shape.margin_left,
        shape.margin_right,
        shape.space_before,
        shape.space_after,
    ];
    let tabs = styles
        .tab_stops(shape.tab_stops)
        .into_iter()
        .flat_map(|tabs| &tabs.stops);
    let mut lengths = own.into_iter().chain(tabs.map(|stop| stop.position));
    lengths.any(|length| matches!(length, style::Measure::Characters(_)))
}

/// 규칙 "한글이 조판하지 않은 구역": 쪽을 나누지 않고 자리를 이어 적었거나 줄의 너비가 대부분 본문의 너비와 다르면 다른 프로그램이 적은 줄이다. 한글은 줄까지 새로 나눈다.
fn is_foreign(section: &Section, styles: &Styles, field: &Field, stored: &StoredLines) -> bool {
    let own = section.paragraphs.iter();
    let own = own.filter_map(|own| Some((own, stored.get(&own.source?)?)));
    // 쪽을 나누지 않았으면 둘째 쪽이었을 곳에도 줄이 있다. 두 쪽보다 큰 표나 그림의 뒤에 적힌 줄은 그 사이가 비어 있다.
    let tops = own.clone().flat_map(|(_, lines)| lines.iter()).map(|line| line.top);
    let unpaged = HwpUnit(field.height.0.saturating_mul(UNPAGED));
    if tops.clone().any(|top| top > unpaged) && tops.clone().any(|top| field.height < top && top <= unpaged) {
        return true;
    }
    // 단이 여럿이면 줄의 너비는 단의 것이다.
    let mut controls = section.paragraphs.iter().flat_map(|own| own.controls());
    if controls.any(|(_, control)| matches!(&control.setting, Some(Setting::Columns(own)) if own.count > 1)) {
        return false;
    }
    let (mut whole, mut other) = (0, 0);
    for (paragraph, lines) in own {
        // 개체의 옆이면 줄이 좁다.
        let framed = paragraph.controls().any(|(_, control)| control.frame.is_some());
        let (Some(line), Some(shape)) = (lines.first(), styles.para_shape(paragraph.para_shape)) else {
            continue;
        };
        if framed || line.left != styles.length(shape.margin_left) {
            continue;
        }
        let right = line.left + line.width + styles.length(shape.margin_right);
        // 줄의 너비는 격자로 내린 것이라 조금 좁다.
        if (field.width - right).0.unsigned_abs() <= 8 {
            whole += 1;
        } else {
            other += 1;
        }
    }
    // 문단 한둘로는 그림 옆처럼 좁아진 까닭이 따로 있는지 알 수 없다.
    other > whole.max(2)
}

/// 용지를 쓸 수 있는 크기로 고친 문서. 고칠 것이 없으면 `None`이다. 크기가 0으로 적힌 문서도 한글은 연다. 그대로 놓으면 아무것도 보이지 않는다.
///
/// 이상한 방향만 A4로 본다. 저장하는 문서의 값은 바뀌지 않는다. 여백이 종이보다 넓은 문서는 그대로 둔다. 한글은 그런 문서에서 쪽마다 한 줄씩 놓는다(`issue9807/paper-shapes-before-conversion.hwp`).
fn with_paper(document: &Document) -> Option<Document> {
    /// 1cm. 이보다 좁으면 글 한 자를 놓기도 어렵다.
    const LEAST: HwpUnit = HwpUnit(2835);
    let sane = |own: &PageSetup| {
        let mut out = *own;
        if own.width < LEAST {
            out.width = PageSetup::A4.width;
        }
        if own.height < LEAST {
            out.height = PageSetup::A4.height;
        }
        out
    };
    let mut wrong = document.sections.iter().map(|own| (sane(&own.page), own.page));
    if wrong.all(|(sane, own)| sane == own) {
        return None;
    }
    let mut document = document.clone();
    for section in &mut document.sections {
        Arc::make_mut(section).page = sane(&section.page);
    }
    Some(document)
}

/// 조합 중인 글자를 넣은 문서. 채우지 않은 누름틀에서 조합하면 확정할 때처럼 안내문이 사라진다.
fn with_composing(document: &Document, composing: &Composing) -> Option<Document> {
    let mut document = document.clone();
    let path = &composing.at.path;
    let paragraph = Arc::make_mut(document.list_mut(path)?.get_mut(path.index())?);
    let mut offset = composing.at.offset.min(paragraph.len());
    if let Some(blank) = blanks(paragraph).into_iter().find(|own| own.holds(offset)) {
        offset = blank.begin + 1;
        paragraph.remove(offset..blank.end);
        // 이 표시가 없으면 안내문과 같은 글자를 조합할 때 안내문으로 보인다.
        if let Some(Setting::Field(own)) = paragraph.control_mut(blank.begin).and_then(|own| own.setting.as_mut()) {
            own.modified = true;
        }
    }
    paragraph.insert_text(offset, &composing.text, composing.shape);
    Some(document)
}

pub(crate) fn field(section: &Section) -> Field {
    let (page, setup) = (&section.page, &section.setup);
    let body = body_frame(page, setup, false);
    Field {
        width: body.width,
        height: body.height,
        paper_width: page.width,
        paper_height: page.height,
        paper_left: body.left,
        paper_top: body.top,
        endless: false,
        hide_empty_lines: setup.hide_empty_lines,
        column_gap: setup.column_gap,
        footnotes: setup.footnotes,
    }
}

/// 규칙 "맞쪽 편집": 왼쪽과 오른쪽 여백을 서로 바꾸는 쪽인가
pub(crate) fn is_mirrored(setup: &SectionSetup, even: bool) -> bool {
    even && setup.binding == Binding::Facing
}

/// 본문이 놓이는 네모
///
/// 규칙 "맞쪽 편집": 짝수 쪽에서는 왼쪽과 오른쪽 여백을 서로 바꾼다. 제본 여백은 안쪽에 있어 함께 옮겨 간다.
pub(crate) fn body_frame(page: &PageSetup, setup: &SectionSetup, even: bool) -> Frame {
    let on_top = setup.binding == Binding::Top;
    let (beside, above) = if on_top {
        (HwpUnit::ZERO, page.gutter)
    } else {
        (page.gutter, HwpUnit::ZERO)
    };
    let mirrored = is_mirrored(setup, even);
    Frame {
        left: if mirrored { page.right } else { page.left + beside },
        top: page.top + page.header + above,
        width: page.width - page.left - page.right - beside,
        height: page.height - page.top - page.header - page.bottom - page.footer - above,
    }
}

/// 놓인 줄을 문단마다 모은 것. 쪽을 펼칠 때 칸마다 만들므로 문단마다 메모리를 따로 잡지 않는다.
pub(crate) struct ByItem {
    lines: Vec<Line>,
    /// 문단마다 줄이 시작하는 곳. 마지막에 끝을 하나 더 둔다.
    starts: Vec<usize>,
}

impl ByItem {
    pub fn iter(&self) -> impl Iterator<Item = &[Line]> {
        self.starts.windows(2).map(|own| &self.lines[own[0]..own[1]])
    }
}

pub(crate) fn by_item<'p>(items: &[Item], lines: impl Iterator<Item = &'p Placed> + Clone) -> ByItem {
    let mut starts = vec![0; items.len() + 1];
    for placed in lines.clone() {
        starts[placed.item + 1] += 1;
    }
    for index in 1..starts.len() {
        starts[index] += starts[index - 1];
    }
    let mut next = starts.clone();
    let mut own = vec![Line::default(); starts[items.len()]];
    for placed in lines {
        own[next[placed.item]] = placed.line;
        next[placed.item] += 1;
    }
    ByItem { lines: own, starts }
}

/// 규칙 "칸과 글상자의 미주": 표의 칸과 글상자에서 단 미주도 본문의 것과 함께 문서 차례로 모은다.
///
/// 성진: 캡션, 머리말, 각주 안에서 단 미주는 모으지 않는다, 한글이 그런 미주를 어디에 놓는지 보이는 문서가 생기면 더한다.
fn endnotes_of<'a>(
    paragraph: &'a Paragraph,
    path: &ParagraphPath,
    labels: &Labels,
    out: &mut Vec<(Position, &'a Control)>,
) {
    for (offset, control) in paragraph.controls() {
        let owner = || Position {
            path: path.clone(),
            offset,
        };
        if matches!(control.setting, Some(Setting::Note(NoteKind::Endnote))) {
            out.push((owner(), control));
            continue;
        }
        // 안에 번호가 없으면 미주도 없다. 글자를 칠 때마다 모든 칸을 훑지 않는다.
        if labels.inside(control) == 0 {
            continue;
        }
        for (number, list) in control.lists.iter().enumerate() {
            if !matches!(list.role, ListRole::Cell | ListRole::TextBox) {
                continue;
            }
            for (at, paragraph) in list.paragraphs.iter().enumerate() {
                endnotes_of(paragraph, &ParagraphPath::inside(&owner(), number, at), labels, out);
            }
        }
    }
}
