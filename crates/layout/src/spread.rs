//! 놓인 결과를 쪽마다의 틀과 줄로 펼친다. 머리말과 쪽 번호처럼 쪽을 나눈 뒤에야 정해지는 것도 여기서 붙인다.

use crate::{
    content::{Block, Column, Hung, Item, Known, Note, Part, Placed, Sheet},
    labels::{Label, formatted},
    layouter::{Around, Layouter, body_frame, by_item, field, is_mirrored},
    measure::Cell,
    object::{Inside, Margins, Span},
    page_ground::page_ground,
    pages::{Frame, Page, PageLine, PageObject, boundaries},
    paragraph_box::share_box,
    running::{Face, Running, column_lines, note_line, page_number_text, plain_page_number},
    table::{Grid, Slice, grows, padding},
    text_room::TextRoom,
};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    document::{Document, Section},
    frame::{Align, Area, CaptionSide},
    number::{NumberKind, PageEdge, PageNumber},
    paragraph::{Control, List, ListRole, Paragraph, Setting},
    position::{ParagraphPath, Position},
    stored_layout::{Line, SettledLayout},
    style::{CharShapeId, ParaShapeId, StyleId, Styles, Wrap},
    table::{CellAlignment, TextDirection},
};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

/// 놓인 결과를 쪽마다의 틀과 줄로 펼친다.
pub(crate) struct Spread<'a> {
    layouter: &'a mut Layouter,
    styles: &'a Arc<Styles>,
    section: &'a Section,
    /// 구역의 순번
    index: usize,
    /// 연 뒤에 고친 구역이다.
    is_edited: bool,
    /// 지금 펼치는 목록의 첫 문단
    path: ParagraphPath,
    settled: &'a mut SettledLayout,
    frames: Vec<Frame>,
    lines: Vec<PageLine>,
    objects: Vec<PageObject>,
    /// 본문이 아니라 머리말이나 바탕쪽을 펼치고 있다.
    is_apart: bool,
    /// 이 구역에서 이미 놓아 본 머리말과 바탕쪽: 목록의 주소와 쪽 번호의 자릿수
    apart: HashMap<(usize, u32), Arc<Block>>,
    /// 세로로 쓰는 틀
    vertical: Vec<(usize, TextDirection)>,
    /// 글이 놓이는 네모보다 넓은 틀의, 칸이나 글상자의 네모
    reach: Vec<(usize, Frame)>,
}

impl<'a> Spread<'a> {
    /// 구역 하나를 펼칠 준비를 한다.
    pub(crate) fn of_section(
        layouter: &'a mut Layouter,
        document: &'a Document,
        index: usize,
        settled: &'a mut SettledLayout,
    ) -> Self {
        let is_edited = layouter.is_edited(&document.sections[index]);
        Spread {
            layouter,
            is_edited,
            styles: &document.styles,
            section: &document.sections[index],
            index,
            path: ParagraphPath::body(index, 0),
            settled,
            frames: vec![],
            lines: vec![],
            objects: vec![],
            is_apart: false,
            apart: HashMap::new(),
            vertical: vec![],
            reach: vec![],
        }
    }

    pub(crate) fn pages(
        &mut self,
        items: &[Item],
        sheet: &Sheet,
        running: &mut Running,
        total: usize,
    ) -> Vec<Arc<Page>> {
        let count = sheet.columns.last().map_or(0, |column| column.page + 1);
        let mut out = Vec::with_capacity(count);
        let mut columns = sheet.columns.iter().peekable();
        let labels = self.layouter.measure.labels.clone();
        // 첫 줄이 놓이기 전의 쪽에서 이미 센 것
        let mut ahead: Vec<Position> = vec![];
        let nested = items.iter().any(|item| {
            let controls = item.paragraph.controls();
            controls.into_iter().any(|(_, control)| holds_turning(control))
        });
        for page in 0..count {
            let own: Vec<_> = std::iter::from_fn(|| columns.next_if(|column| column.page == page)).collect();
            let mut controls = match nested {
                true => self.controls_with_nested(items, &own),
                false => self.controls(items, &own),
            };
            controls.retain(|(at, _)| !ahead.contains(at));
            let early = self.controls_ahead(items, &own);
            ahead.extend(early.iter().map(|(at, _)| at.clone()));
            controls.extend(early);
            let face = running.turn(self.section, (page, count), &controls);
            let body = body_frame(&self.section.page, &self.section.setup, face.is_even());
            self.layouter.measure.labels = labels.clone();
            self.number_notes(&own);
            for (_, control) in &controls {
                self.number_pages(control, &face, total);
            }
            let mut rules = column_lines(sheet, page, body);
            for column in own {
                let frame = self.column(items, column, body);
                if let Some(top) = self.notes(items, &column.notes, frame) {
                    rules.extend(note_line(&self.section.setup.footnotes, frame, top));
                }
            }
            let main = self.page();
            let (mut around, mut overlays) = (vec![], vec![]);
            for own in &face.masters {
                self.number_pages(&own.placed.1, &face, total);
                self.master(&own.placed, own.list, body, face.number);
                let place = if own.in_front { &mut overlays } else { &mut around };
                place.push(self.page());
            }
            for (edge, own) in [(PageEdge::Top, &face.header), (PageEdge::Bottom, &face.footer)] {
                if let Some(own) = own {
                    self.number_pages(&own.1, &face, total);
                    self.margin(edge, own, body, face.number);
                    around.push(self.page());
                }
            }
            if let Some(own) = &face.page_number
                && self.page_number(own, &face, body)
            {
                around.push(self.page());
            }
            let ground = page_ground(self.section, &face, body, self.styles);
            let main = main.with_running(body, ground, around, overlays, rules);
            out.push(Arc::new(main.with_face(
                is_mirrored(&self.section.setup, face.is_even()),
                self.printed(&face),
            )));
        }
        self.layouter.measure.labels = labels;
        self.settle(items, sheet.columns.iter().flat_map(|column| &column.lines), &[]);
        out
    }

    /// 지금까지 펼친 것으로 쪽 하나를 만든다.
    fn page(&mut self) -> Page {
        Page::new(
            self.section.page,
            std::mem::take(&mut self.frames),
            std::mem::take(&mut self.lines),
            std::mem::take(&mut self.objects),
            self.styles,
            &self.layouter.measure,
        )
        .with_frames_of_text(std::mem::take(&mut self.vertical), std::mem::take(&mut self.reach))
    }

    /// 단 하나의 본문을 펼친다. 단의 틀을 돌려준다.
    fn column(&mut self, items: &[Item], column: &Column, body: Frame) -> Frame {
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
        frame
    }

    /// 이 쪽의 본문 문단에 바로 달린 컨트롤들
    fn controls(&self, items: &[Item], columns: &[&Column]) -> Vec<(Position, Arc<Control>)> {
        let mut out = vec![];
        for placed in columns.iter().flat_map(|column| &column.lines) {
            let paragraph = &items[placed.item].paragraph;
            let (start, end) = (placed.line.start, placed.end);
            let own = controls_in(paragraph, start, end, placed.first, placed.last);
            out.extend(own.map(|(offset, control)| {
                let path = self.path_of(items, placed.item);
                (Position { path, offset }, control)
            }));
        }
        out
    }

    /// 표는 이 쪽에서 시작하고 첫 줄은 뒤의 쪽에 있는 문단의, 첫 줄에 든 컨트롤들. 문단이 이 쪽에서 시작하므로 이 쪽의 것이다.
    fn controls_ahead(&self, items: &[Item], columns: &[&Column]) -> Vec<(Position, Arc<Control>)> {
        let mut out = vec![];
        let mut previous = None;
        for hung in columns.iter().flat_map(|column| &column.objects) {
            let index = hung.item;
            let here = |column: &&Column| column.lines.iter().any(|placed| placed.item == index && placed.first);
            if hung.continued || previous == Some(index) || columns.iter().any(here) {
                continue;
            }
            previous = Some(index);
            let item = &items[index];
            let end = item.lines.get(1).map_or(item.paragraph.len(), |line| line.start);
            let own = controls_in(&item.paragraph, 0, end, true, item.lines.len() < 2);
            out.extend(own.map(|(offset, control)| {
                let path = self.path_of(items, index);
                (Position { path, offset }, control)
            }));
        }
        out
    }

    /// 이 쪽에 보이는 모든 컨트롤들. 표가 쪽에서 나뉘면 안의 것이 어느 쪽에 놓이는지는 펼쳐 보아야 안다.
    fn controls_with_nested(&mut self, items: &[Item], columns: &[&Column]) -> Vec<(Position, Arc<Control>)> {
        for column in columns {
            self.column(items, column, Frame::default());
        }
        self.frames.clear();
        self.objects.clear();
        self.vertical.clear();
        self.reach.clear();
        let mut out = vec![];
        for own in std::mem::take(&mut self.lines) {
            let controls = controls_in(&own.paragraph, own.line.start, own.end, own.first, own.last);
            out.extend(controls.map(|(offset, control)| {
                let path = own.path.clone();
                (Position { path, offset }, control)
            }));
        }
        // 떠 있는 개체는 줄보다 나중에 펼치므로 문서의 차례로 되돌린다. 머리말은 뒤의 것이 앞의 것을 대신한다.
        out.sort_by(|(a, _), (b, _): &(Position, Arc<Control>)| a.cmp(b));
        out
    }

    /// 규칙 "쪽마다 새로 세는 각주": 이 쪽의 각주를 처음부터 다시 센다.
    fn number_notes(&mut self, columns: &[&Column]) {
        let notes = columns.iter().flat_map(|column| &column.notes);
        for (count, note) in notes.filter(|note| note.lines.start == 0).enumerate() {
            let number = count as u32 + 1;
            let content = note.remark.block.items.first().map(|item| item.paragraph.clone());
            for paragraph in [Some(note.remark.paragraph.clone()), content].into_iter().flatten() {
                let Some(label) = self.layouter.measure.labels.of(&paragraph) else {
                    continue;
                };
                let mut label = Label::clone(label);
                let is_content = !Arc::ptr_eq(&paragraph, &note.remark.paragraph);
                for (offset, own) in &mut label.inline {
                    if let Some(format) = own.each_page.filter(|_| is_content || *offset == note.remark.offset) {
                        own.text = formatted(&format, number);
                    }
                }
                self.layouter.measure.labels.set_on_page(&paragraph, label);
            }
        }
    }

    /// 컨트롤 안의 쪽 번호와 전체 쪽수를 이 쪽의 것으로 바꾼다.
    fn number_pages(&mut self, control: &Control, face: &Face, total: usize) {
        for paragraph in control.lists.iter().flat_map(|list| &list.paragraphs) {
            if let Some(label) = self.layouter.measure.labels.of(paragraph)
                && label.inline.iter().any(|(_, own)| own.page.is_some())
            {
                let mut label = Label::clone(label);
                for (_, own) in &mut label.inline {
                    if let Some((kind, format)) = own.page {
                        let number = match kind {
                            NumberKind::TotalPages => total as u32,
                            _ => face.number,
                        };
                        own.text = formatted(&format, number);
                    }
                }
                self.layouter.measure.labels.set_on_page(paragraph, label);
            }
            for (_, control) in paragraph.controls() {
                self.number_pages(control, face, total);
            }
        }
    }

    /// 이 쪽에 찍히는 쪽 번호. 쪽 번호 매기기로 넣은 것이 먼저이고, 없으면 머리말·꼬리말·바탕쪽에 넣은 번호다.
    fn printed(&self, face: &Face) -> Option<String> {
        if let Some(own) = &face.page_number {
            return Some(plain_page_number(own, face.number));
        }
        let repeated = [&face.header, &face.footer].into_iter().flatten().map(|own| &*own.1);
        let masters = face.masters.iter().map(|own| &*own.placed.1);
        let mut every = repeated.chain(masters);
        every.find_map(|own| self.printed_in(own, face.number))
    }

    fn printed_in(&self, control: &Control, number: u32) -> Option<String> {
        let mut paragraphs = control.lists.iter().flat_map(|list| &list.paragraphs);
        paragraphs.find_map(|paragraph| {
            let label = self.layouter.measure.labels.of(paragraph);
            let mut pages = label
                .iter()
                .flat_map(|own| &own.inline)
                .filter_map(|(_, own)| own.page.as_ref());
            let own = pages.find(|(kind, _)| *kind != NumberKind::TotalPages);
            own.map(|(_, format)| formatted(format, number))
                .or_else(|| paragraph.controls().find_map(|(_, own)| self.printed_in(own, number)))
        })
    }

    /// 본문과 따로 놓는 목록. 너비는 본문의 것이다. 쪽마다 되풀이하므로, 쪽 번호의 자릿수가 같아 줄이 달라질 수 없으면 앞 쪽에서 놓은 것을 쓴다.
    fn apart(&mut self, list: &List, number: u32) -> Arc<Block> {
        let key = (std::ptr::from_ref(list) as usize, number.checked_ilog10().unwrap_or(0));
        if let Some(own) = self.apart.get(&key) {
            return own.clone();
        }
        let field = field(self.section);
        let around = Around {
            styles: self.styles,
            field: &field,
            column: field.width,
            page_column: field.width,
            wrap: Wrap::Break,
            body: false,
            stored: None,
        };
        let block = self.layouter.block(list, &around, field.width, Wrap::Break);
        self.apart.insert(key, block.clone());
        block
    }

    /// 규칙 "바탕쪽의 자리": 글은 종이가 아니라 본문 영역의 왼쪽 위 끝에서 시작하고, 개체는 저마다의 기준을 따른다.
    fn master(&mut self, (at, control): &(Position, Arc<Control>), index: usize, body: Frame, number: u32) {
        let lists = control.lists.iter().enumerate();
        let mut lists = lists.filter(|(_, list)| list.role == ListRole::MasterPage);
        let Some((place, list)) = lists.nth(index) else { return };
        let block = self.apart(list, number);
        self.is_apart = true;
        self.inside(at, place, &block, body, HwpUnit::ZERO, 0..block.lines.len(), None);
        self.is_apart = false;
    }

    /// 머리말이나 꼬리말. 머리말 영역은 위 여백의 바로 아래이고 꼬리말 영역은 아래 여백의 바로 위다.
    fn margin(&mut self, edge: PageEdge, (at, control): &(Position, Arc<Control>), body: Frame, number: u32) {
        let (Some(list), Some(Setting::HeaderFooter(own))) = (control.lists.first(), &control.setting) else {
            return;
        };
        let page = &self.section.page;
        let block = self.apart(list, number);
        let (top, height) = match edge {
            PageEdge::Top => (page.top, page.header),
            PageEdge::Bottom => (page.height - page.bottom - page.footer, page.footer),
        };
        let free = height - block.height;
        let down = match own.vertical_alignment {
            CellAlignment::Top => HwpUnit::ZERO,
            CellAlignment::Center => HwpUnit(free.0 / 2),
            CellAlignment::Bottom => free,
        };
        let frame = Frame {
            left: body.left,
            top: top + down,
            width: body.width,
            height,
        };
        self.is_apart = true;
        self.inside(at, 0, &block, frame, HwpUnit::ZERO, 0..block.lines.len(), None);
        self.is_apart = false;
    }

    /// 규칙 "쪽 번호의 자리": 글자 상자의 아래 끝이 꼬리말 영역의 아래 끝에 닿는다. 가로는 종이가 아니라 본문에 맞춘다. 꼬리말 영역이 없으면 아래 여백의 가운데로 내려간다.
    fn page_number(&mut self, own: &PageNumber, face: &Face, body: Frame) -> bool {
        let Some(place) = own.place else { return false };
        let named = self.styles.named.as_slice().iter();
        let mut named = named.filter(|own| own.name == "쪽 번호" || own.english_name == "Page Number");
        let shape = named.next().map_or(CharShapeId(0), |own| own.char_shape);
        // 문단 모양이 없는 문단이라 여백도 들여쓰기도 없다.
        let mut paragraph = Paragraph::new(ParaShapeId(u32::MAX), StyleId(0), shape);
        paragraph.insert_text(0, &page_number_text(own, face.number), None);
        let cells = self.layouter.measure.cells(&paragraph, self.styles);
        let width = HwpUnit(cells.iter().map(Cell::advance).sum());
        let size = self.styles.char_shape(shape).map_or(HwpUnit(1000), |own| own.size);
        let free = body.width - width;
        let right = match place.align {
            Align::Start => false,
            Align::End => true,
            Align::Outside => !face.is_even(),
            Align::Inside => face.is_even(),
            Align::Center => false,
        };
        let left = match place.align {
            Align::Center => HwpUnit(free.0 / 2),
            _ if right => free,
            _ => HwpUnit::ZERO,
        };
        let page = &self.section.page;
        let top = match place.edge {
            PageEdge::Top => page.top,
            PageEdge::Bottom if page.footer > HwpUnit::ZERO => page.height - page.bottom - size,
            PageEdge::Bottom => page.height - HwpUnit(page.bottom.0 / 2) - size,
        };
        self.frames.push(Frame {
            left: body.left + left,
            top,
            width,
            height: size,
        });
        self.lines.push(PageLine {
            frame: 0,
            path: self.path.clone(),
            line: Line {
                height: size,
                text_height: size,
                baseline: HwpUnit((f64::from(size.0) * crate::line_break::BASELINE) as i32),
                width,
                ..Line::default()
            },
            end: paragraph.len(),
            paragraph: Arc::new(paragraph),
            first: true,
            last: true,
            joined: (false, false),
        });
        true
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
        let styles = self.styles;
        let joined = |index: usize, next: isize| {
            let other = index.checked_add_signed(next).and_then(|other| items.get(other));
            other.is_some_and(|other| share_box(&items[index].paragraph, &other.paragraph, styles))
        };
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
                joined: (joined(placed.item, -1), joined(placed.item, 1)),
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
                    // 규칙 "기준선": 개체도 글자처럼, 높이에 대한 비율이 같은 자리가 기준선에 온다. 보통은 85%이고 세로 정렬이 가운데인 문단에서는 50%다.
                    let shape = self.styles.para_shape(item.paragraph.para_shape);
                    let height = f64::from(object.outer_height().0);
                    let above = HwpUnit((height * crate::line_break::baseline_of(shape)).round() as i32);
                    let hung = Hung {
                        item: placed.item,
                        offset,
                        left: x - frame.left + object.frame.margin.left,
                        top: line.line.top + line.line.baseline - above + object.body_top(),
                        object,
                        fragment: None,
                        continued: false,
                        goes_on: false,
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

    /// 단의 아래에 붙인 각주들. 첫 각주의 위 끝을 돌려준다.
    fn notes(&mut self, items: &[Item], notes: &[Note], column: Frame) -> Option<HwpUnit> {
        let shape = &self.section.setup.footnotes;
        let heights: HwpUnit = notes.iter().map(|note| note.height).sum();
        let gaps: HwpUnit = notes.iter().skip(1).map(|_| shape.between_notes).sum();
        let mut top = column.top + column.height - heights - gaps;
        let first = notes.first().map(|_| top);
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
        first
    }

    /// 개체와 그 안의 글. `column`은 개체의 자리를 잰 틀이다.
    fn object(&mut self, items: &[Item], hung: &Hung, column: Frame) {
        let object = &hung.object;
        let (mut left, mut top) = (column.left + hung.left, column.top + hung.top);
        // 머리말이나 바탕쪽에 바로 달린 개체는 본문 안으로 제한할 수 없다.
        let is_outside = self.is_apart && self.path.owner().is_some_and(|(at, _)| at.path.is_body());
        if (object.is_on_paper() || is_outside && object.is_fixed()) && !self.path.is_body() {
            // 칸 안에 달렸어도 종이 위 제자리에 놓인다. 가로의 기준이 단이나 문단이면 가로는 품은 글에서 잰 자리다.
            let field = field(self.section);
            if matches!(object.frame.horizontal.area, Area::Paper | Area::Page) {
                let span = object.span(&field, Span::default(), Margins::default());
                left = field.paper_left + span.left + object.frame.margin.left;
            }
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
                let fragment = hung.fragment.as_ref().unwrap_or_else(|| grid.whole());
                for part in &fragment.cells {
                    let cell = &grid.table().cells[part.cell];
                    let across = Grid::span(grid.own_columns(), cell.column, cell.column_span, grid.table().spacing);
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
                    let inner = match grows(cell) {
                        true => inner,
                        false => {
                            let own = TextRoom {
                                area: Frame {
                                    top: area.top + padding.top,
                                    height: (area.height - padding.top - padding.bottom).max(HwpUnit::ZERO),
                                    ..inner
                                },
                                alignment: cell.vertical_alignment,
                                wrap: cell.wrap,
                                direction: cell.direction,
                            };
                            self.vertical.push((self.frames.len(), cell.direction));
                            own.aligned(block.height)
                        }
                    };
                    let pieces = grows(cell).then(|| part.pieces.clone());
                    self.reach.push((self.frames.len(), area));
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
                    let room = TextRoom::of(&object.control, *list, object.width, height);
                    if room.direction != TextDirection::Horizontal {
                        self.vertical.push((self.frames.len(), room.direction));
                    }
                    let room = room.aligned(block.height);
                    // 묶음에는 글상자가 여럿일 수 있다. 묶음의 네모를 저마다의 것으로 보면 마지막 것만 눌린다.
                    if texts.len() == 1 {
                        self.reach.push((self.frames.len(), area));
                    }
                    let frame = Frame {
                        left: left + room.left,
                        top: top + room.top,
                        ..room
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
            && match own.side {
                CaptionSide::Bottom => !hung.goes_on,
                _ => !hung.continued,
            }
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
        let (mut objects, is_part) = (vec![], pieces.is_some());
        if let Some(pieces) = pieces {
            let own = &block.pieces;
            let own = &own[pieces.start.min(own.len())..pieces.end.min(own.len())];
            let mut lines = own.iter().filter_map(|(_, part)| match part {
                Part::Line(index) => Some(*index),
                _ => None,
            });
            let first = lines.next();
            shown = first.map_or(0..0, |first| first..lines.next_back().unwrap_or(first) + 1);
            let mut slices: BTreeMap<usize, Slice> = BTreeMap::new();
            for (_, part) in own {
                match part {
                    Part::Line(_) => {}
                    Part::Object(index) => objects.push(block.objects[*index].clone()),
                    Part::Slice(index, own) => {
                        let whole = slices.entry(*index).or_insert(*own);
                        (whole.bottom, whole.tail, whole.hangs) = (own.bottom, own.tail, own.hangs);
                    }
                }
            }
            for (index, mut own) in slices {
                let hung = &block.objects[index];
                // 글 아래에 남은 높이가 쪽을 넘치면 넘친 만큼 버린다.
                let over = hung.top + own.area().end - origin - frame.height;
                own.bottom -= over.max(HwpUnit::ZERO).min(own.hangs);
                let Inside::Table { grid, .. } = &hung.object.inside else {
                    continue;
                };
                let edges = grid.rows();
                let area = own.area();
                objects.push(Hung {
                    top: hung.top + area.start,
                    continued: area.start > HwpUnit::ZERO,
                    goes_on: edges.last().is_some_and(|end| area.end < *end),
                    fragment: Some(grid.part(own)),
                    ..hung.clone()
                });
            }
            if shown.start == 0 {
                // 칸 밖에 놓이는 개체는 칸의 첫 조각과 함께 간다.
                objects.extend(block.objects.iter().filter(|hung| !hung.object.fills_cell()).cloned());
            }
        }
        let objects = if is_part { &objects } else { &block.objects };
        self.list(&block.items, &block.lines, objects, frame, origin, shown);
        // 앞 구역의 머리말이나 바탕쪽을 이어 쓰면 이 구역의 너비로 놓는다. 파일의 줄은 그것이 든 구역의 것이다.
        if !self.is_apart || self.path.section() == self.index {
            self.settle(&block.items, block.lines.iter(), &block.cuts);
        }
        self.path = outer;
    }

    /// 파일에 적을 줄 배치. 연 순간에 놓은 자리에서 움직이지 않은 문단은 파일의 것을 그대로 두고, 손대지 않은 문단에 없던 줄 정보를 지어내지 않는다.
    fn settle<'p>(&mut self, items: &[Item], lines: impl Iterator<Item = &'p Placed> + Clone, cuts: &[usize]) {
        let own = by_item(items, lines);
        let unmoved = |item: &Item, lines: &[Line]| match &item.known {
            Known::Learned { placed, .. } => placed[..] == *lines,
            _ => self.was_open(item),
        };
        let still: Vec<bool> = items
            .iter()
            .zip(own.iter())
            .map(|(item, lines)| unmoved(item, lines))
            .collect();
        let changed = still.contains(&false);
        for ((index, lines), still) in own.iter().enumerate().zip(still) {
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
            // 쪽 번호처럼 쪽마다 다른 번호는 고치지 않아도 달라진다.
            let label = self.layouter.measure.labels.of(&item.paragraph);
            let of_page = |label: &Label| {
                let mut own = label.inline.iter();
                own.any(|(_, own)| own.page.is_some() || own.each_page.is_some())
            };
            // 칸이나 단의 너비가 바뀌어 다시 나눈 줄도 새로 적는다. 적지 않으면 파일에 옛 줄이 남는다.
            let rebroken = self
                .layouter
                .is_rebroken(item, label.is_some_and(|label| of_page(label)));
            let untouched = self.layouter.untouched.get(&token);
            let replaced = self.is_edited && self.layouter.foreign.contains(&token);
            !rebroken && !replaced && untouched.is_some_and(|own| Arc::ptr_eq(own, &item.paragraph))
        })
    }
}

/// 문단의 줄 하나에 든 컨트롤들
fn controls_in(
    paragraph: &Paragraph,
    start: usize,
    end: usize,
    first: bool,
    last: bool,
) -> impl Iterator<Item = (usize, Arc<Control>)> {
    let own = paragraph
        .controls()
        .filter(move |(offset, _)| (first || *offset >= start) && (last || *offset < end));
    own.map(|(offset, control)| (offset, control.clone()))
}

/// 표 칸이나 글상자 안에 쪽마다의 것(쪽 번호, 머리말, 감추기)을 정하는 컨트롤이 있는가
fn holds_turning(control: &Control) -> bool {
    let paragraphs = control.lists.iter().flat_map(|list| &list.paragraphs);
    let mut own = paragraphs.flat_map(|paragraph| paragraph.controls());
    own.any(|(_, control)| {
        matches!(
            &control.setting,
            Some(
                Setting::NewNumber(_)
                    | Setting::PageNumber(_)
                    | Setting::Hidden(_)
                    | Setting::HeaderFooter(_)
                    | Setting::MasterPages(_)
            )
        ) || holds_turning(control)
    })
}
