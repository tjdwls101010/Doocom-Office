use crate::{
    boxed_symbol::BoxedSymbol,
    line_break::{BASELINE, baseline_of},
    measure::{Cell, Measure, OBJECT_CHARACTER, number_shape, script_of},
    overlap::{Composed, composed},
    scene::Mark,
    tabs::TabRuler,
    text_marks::{Stretch, behind, changed, copies, dotted_leader, front, guide_shape, highlights, leader, placed},
};
use doocom_fonts::{Drawing, Fonts};
use doocom_geom::{color::Color, drawing::Item, unit::HwpUnit};
use doocom_model::{
    document::PageSetup,
    form::Form,
    paragraph::{Control, Inline, LINE_BREAK, OBJECT, Paragraph},
    position::{ParagraphPath, Position},
    shown::{Shown, shown},
    stored_layout::{Line, SettledLayout},
    style::{Alignment, CharShape, CharShapeId, LineKind, Styles},
    table::TextDirection,
};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::{Arc, OnceLock},
};

/// 조판한 문서. 만들어진 뒤에는 바뀌지 않아서 그리는 스레드가 잠금 없이 읽는다.
///
/// 좌표는 쪽의 왼쪽 위에서 잰 HWPUNIT이고 아래로 커진다. 커서를 옮길 때마다 복제하므로 쪽들도 파일에 적을 줄도 나누어 갖는다.
#[derive(Clone)]
pub struct Pages {
    pages: Arc<Vec<Arc<Page>>>,
    settled: Arc<SettledLayout>,
}

pub struct Page {
    setup: PageSetup,
    /// 본문이 놓이는 네모. 맞쪽 편집의 짝수 쪽과 제본 여백까지 셈한 것이라 `setup`의 여백과 다를 수 있다.
    body: Frame,
    /// 맞쪽 편집의 짝수 쪽이라 왼쪽과 오른쪽 여백이 바뀌었는가. 두 여백이 같으면 `body`로는 알 수 없다.
    mirrored: bool,
    /// 이 쪽에 실제로 찍히는 쪽 번호
    printed: Option<String>,
    frames: Vec<Frame>,
    lines: Vec<PageLine>,
    objects: Vec<PageObject>,
    /// 세로로 쓰는 틀. 그런 틀은 눕힌 네모라서 그릴 때 돌린다.
    ///
    /// 성진: 커서와 고른 자리는 눕힌 좌표 그대로여서 글과 맞지 않는다. 세로로 쓴 글을 화면에서 고치게 되면 함께 돌린다.
    vertical: Vec<(usize, TextDirection)>,
    /// 글이 놓이는 네모보다 넓은 틀과, 누르면 그 틀의 글이 받는 네모: 칸과 글상자의 바깥 끝까지
    reach: Vec<(usize, Frame)>,
    /// 쪽의 배경과 테두리
    ground: Vec<Mark>,
    running: Vec<Arc<Page>>,
    /// 본문보다 앞에 그리는 바탕쪽
    overlays: Vec<Arc<Page>>,
    rules: Vec<Item>,
    styles: Arc<Styles>,
    measure: Measure,
    /// 줄들의 문단 가운데 문서의 차례로 처음과 마지막인 것의 줄. 처음 물을 때 구한다.
    span: OnceLock<Option<(usize, usize)>>,
}

/// 쪽에 놓인 개체 하나. 품은 개체가 안의 개체보다 앞에 온다.
#[derive(Clone, Debug)]
pub struct PageObject {
    /// 개체가 놓인 글자 자리
    pub owner: Position,
    pub control: Arc<Control>,
    /// 캡션과 바깥 여백을 뺀 개체의 네모. 쪽에서 나뉜 표면 이 쪽에 놓인 조각이다.
    pub area: Frame,
    /// 표면 이 쪽에 보이는 칸(`Table::cells`의 순번)과 그 네모
    pub cells: Vec<(usize, Frame)>,
}

/// 글이 놓이는 네모 하나: 본문의 단, 표의 칸, 글상자, 각주. 안에 든 틀이 바깥 틀보다 뒤에 온다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub left: HwpUnit,
    pub top: HwpUnit,
    pub width: HwpUnit,
    pub height: HwpUnit,
}

/// 쪽에 놓인 줄 하나. `line`의 자리는 틀의 왼쪽 위에서 잰 것이다.
#[derive(Clone, Debug)]
pub struct PageLine {
    /// `Page::frames`에서 몇 번째 틀에 있는가
    pub frame: usize,
    pub path: ParagraphPath,
    pub paragraph: Arc<Paragraph>,
    pub line: Line,
    /// 이 줄이 끝나는 글자 자리
    pub end: usize,
    /// 문단의 첫 줄, 마지막 줄인가
    pub first: bool,
    pub last: bool,
    /// 앞과 뒤의 문단과 테두리를 함께 두르는가. 이웃한 문단이 다른 쪽에 있어도 안다.
    pub(crate) joined: (bool, bool),
}

/// 그릴 글자 하나
#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub character: char,
    /// 글꼴에 없는 글자면 `None`이다.
    pub drawing: Option<Drawing>,
    pub x: f64,
    /// 기준선
    pub y: f64,
    pub size: f64,
    /// 가로로 늘이는 비율(장평)
    pub stretch: f64,
    pub bold: bool,
    pub italic: bool,
    pub color: Color,
    /// 시계 방향으로 90도 눕힌다. 세로로 쓴 글의 영문이 그렇다. 기준선의 왼쪽 끝이 `x`, `y`인 것은 같다.
    pub sideways: bool,
}

/// 줄들의 글자와, 글자의 뒤와 앞에 그리는 것
#[derive(Default)]
pub(crate) struct TextLayer {
    /// 음영과 글자 테두리
    pub behind: Vec<Mark>,
    pub glyphs: Vec<Glyph>,
    /// 밑줄과 취소선
    pub front: Vec<Item>,
}

/// 커서가 서는 곳. 문단 안에서 줄이 나뉘면 같은 글자 자리가 앞줄의 끝이면서 다음 줄의 처음이다. 그래서 어느 쪽에 보일지를 함께 적는다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    pub position: Position,
    /// 앞줄의 끝에 보인다.
    pub line_end: bool,
}

/// 커서를 그릴 자리
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    pub page: usize,
    pub x: f64,
    pub top: f64,
    pub height: f64,
    /// 커서가 든 단이나 칸이나 글상자. 문단의 여백과 탭은 여기서 잰다.
    pub column: Frame,
}

/// 줄 하나에서 범위가 덮는 네모
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub page: usize,
    pub x: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl Pages {
    pub(crate) fn new(pages: Vec<Arc<Page>>, settled: SettledLayout) -> Self {
        Pages {
            pages: Arc::new(pages),
            settled: Arc::new(settled),
        }
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Arc<Page>> {
        self.pages.iter()
    }

    /// 파일에 적을 줄 배치
    pub fn settled(&self) -> &SettledLayout {
        &self.settled
    }

    /// 커서가 있는 쪽과, 그 쪽에서 몇 번째 줄인지
    pub fn line_of(&self, at: &Spot) -> Option<(usize, usize)> {
        let offset = at.position.offset;
        let find = |holds: &dyn Fn(&PageLine) -> bool| {
            let shown = self.pages.iter().enumerate();
            let mut shown = shown.filter(|(_, page)| page.may_hold(&at.position.path));
            shown.find_map(|(page, content)| {
                let here = |line: &PageLine| line.path == at.position.path && holds(line);
                Some((page, content.lines.iter().position(here)?))
            })
        };
        let ends_here = |line: &PageLine| line.end == offset && line.wraps();
        let holds =
            |line: &PageLine| offset >= line.line.start && (offset < line.end || line.last && offset == line.end);
        // 고친 뒤라 거기서 더는 줄이 나뉘지 않으면 보통 자리로 본다.
        let ended = if at.line_end { find(&ends_here) } else { None };
        ended.or_else(|| find(&holds))
    }

    pub fn caret(&self, at: &Spot) -> Option<Caret> {
        let (page, line) = self.line_of(at)?;
        let content = &self.pages[page];
        let line = &content.lines[line];
        let x = content.boundaries(line, None)[at.position.offset - line.line.start];
        Some(Caret {
            page,
            x,
            top: content.top_of(line),
            height: f64::from(line.line.height.0),
            column: content.frame_of(line),
        })
    }

    /// 범위를 덮는 네모들. 줄마다 하나다. 글이 없는 줄도 문단이 이어지면 좁은 네모로 보여 준다.
    pub fn areas(&self, range: &Range<Position>) -> Vec<Area> {
        self.areas_on(range, 0..self.pages.len())
    }

    /// `pages`에 있는 것만 구한다. 긴 문서를 모두 골랐을 때 보이는 쪽만 그릴 수 있게 한다.
    pub fn areas_on(&self, range: &Range<Position>, pages: Range<usize>) -> Vec<Area> {
        let mut out = vec![];
        for (page, content) in self.pages.iter().enumerate().take(pages.end).skip(pages.start) {
            for line in &content.lines {
                let at = |offset| Position {
                    path: line.path.clone(),
                    offset,
                };
                if at(line.end) < range.start || at(line.line.start) >= range.end {
                    continue;
                }
                // 범위의 끝이 이 줄에 놓인 표나 글상자의 안이면, 그 컨트롤의 글자는 고른 것이 아니다.
                let mut offsets = line.line.start..=line.end;
                let start = if range.start.path == line.path {
                    range.start.offset.max(line.line.start)
                } else {
                    offsets.clone().find(|&own| at(own) >= range.start).unwrap_or(line.end)
                };
                let end = if range.end.path == line.path {
                    range.end.offset.min(line.end)
                } else {
                    offsets.rfind(|&own| at(own) <= range.end).unwrap_or(line.line.start)
                };
                if start > end {
                    continue;
                }
                let boundaries = content.boundaries(line, None);
                let (left, right) = (boundaries[start - line.line.start], boundaries[end - line.line.start]);
                let height = f64::from(line.line.height.0);
                // 문단 끝까지 고르고 다음 문단으로 이어지면 끝 표시도 고른 것이다.
                let mark = if line.last && range.end.path > line.path && range.end > at(line.end) {
                    height * 0.25
                } else {
                    0.0
                };
                if right - left + mark > 0.0 {
                    out.push(Area {
                        page,
                        x: left,
                        top: content.top_of(line),
                        width: right - left + mark,
                        height,
                    });
                }
            }
        }
        out
    }

    /// 이 문단들의 줄과, 거기 달린 표와 그림이 놓인 네모들. 문단이 여럿이어도 쪽을 한 번만 훑는다.
    pub fn areas_of(&self, paragraphs: &HashSet<ParagraphPath>) -> Vec<Area> {
        let mut out = vec![];
        for (page, content) in self.pages.iter().enumerate() {
            let lines = content.lines.iter().filter(|line| paragraphs.contains(&line.path));
            out.extend(lines.map(|line| {
                let boundaries = content.boundaries(line, None);
                let (left, right) = (boundaries[0], boundaries[boundaries.len() - 1]);
                Area {
                    page,
                    x: left,
                    top: content.top_of(line),
                    width: right - left,
                    height: f64::from(line.line.height.0),
                }
            }));
            let objects = content
                .objects
                .iter()
                .filter(|own| paragraphs.contains(&own.owner.path));
            out.extend(objects.map(|own| Area {
                page,
                x: f64::from(own.area.left.0),
                top: f64::from(own.area.top.0),
                width: f64::from(own.area.width.0),
                height: f64::from(own.area.height.0),
            }));
        }
        out
    }

    /// 이 문단들마다의 줄 수. 쪽마다 되풀이해 그린 표의 제목 줄은 한 번만 센다.
    pub fn line_counts(&self, paragraphs: &HashSet<ParagraphPath>) -> HashMap<ParagraphPath, usize> {
        let lines = self.pages.iter().flat_map(|page| &page.lines);
        let own = lines.filter(|line| paragraphs.contains(&line.path));
        let every: HashSet<(&ParagraphPath, usize, usize)> =
            own.map(|line| (&line.path, line.line.start, line.end)).collect();
        let mut out = HashMap::new();
        for (path, _, _) in every {
            *out.entry(path.clone()).or_default() += 1;
        }
        out
    }

    /// 좌표에서 가장 가까운 글자 사이. 빈 쪽이나 없는 쪽이면 `None`이다.
    pub fn hit(&self, page: usize, x: f64, y: f64) -> Option<Spot> {
        let page = self.pages.get(page)?;
        let frame = page.frame_at(x, y)?;
        let lines = || page.lines.iter().filter(|line| line.frame == frame);
        let above = lines().rfind(|line| page.top_of(line) <= y);
        let top = above.or(lines().next())?.line.top;
        // 그림 양옆으로 나뉜 줄은 높이가 같다. 그 가운데 좌표에 가장 가까운 것을 고른다.
        let away = |line: &PageLine| {
            let left = page.left_of(line);
            (left - x).max(x - left - f64::from(line.line.width.0)).max(0.0)
        };
        let level = lines().filter(|line| line.line.top == top);
        let line = level.min_by(|a, b| away(a).total_cmp(&away(b)))?;
        let boundaries = page.boundaries(line, None);
        let mut best = (f64::INFINITY, line.line.start);
        for (index, boundary) in boundaries.iter().enumerate() {
            let offset = line.line.start + index;
            // 줄 나눔 글자의 뒤는 다음 줄이다.
            let on_line = offset < line.end || line.last || line.wraps();
            let distance = (boundary - x).abs();
            if on_line && line.paragraph.is_boundary(offset) && distance < best.0 {
                best = (distance, offset);
            }
        }
        let position = Position {
            path: line.path.clone(),
            offset: best.1,
        };
        let line_end = best.1 == line.end && line.wraps();
        Some(Spot { position, line_end })
    }
}

impl PageLine {
    /// 문단이 끝나거나 줄 나눔 글자가 있어서가 아니라, 너비가 차서 다음 줄로 이어지는가
    pub fn wraps(&self) -> bool {
        !self.last && self.end > self.line.start && self.paragraph.units()[self.end - 1] != LINE_BREAK
    }
}

impl Page {
    pub(crate) fn new(
        setup: PageSetup,
        frames: Vec<Frame>,
        lines: Vec<PageLine>,
        objects: Vec<PageObject>,
        styles: &Arc<Styles>,
        measure: &Measure,
    ) -> Self {
        Page {
            setup,
            body: Frame::default(),
            mirrored: false,
            printed: None,
            frames,
            lines,
            objects,
            vertical: vec![],
            reach: vec![],
            ground: vec![],
            running: vec![],
            overlays: vec![],
            rules: vec![],
            styles: styles.clone(),
            measure: measure.sharing(),
            span: OnceLock::new(),
        }
    }

    /// 이 문단의 줄이 여기 있을 수 있는가. 거짓이면 없다. 긴 문서에서 줄 하나를 찾을 때 쪽마다 모든 줄을 보지 않게 한다.
    fn may_hold(&self, path: &ParagraphPath) -> bool {
        let span = self.span.get_or_init(|| {
            let lines = || self.lines.iter().enumerate();
            let first = lines().min_by(|a, b| a.1.path.cmp(&b.1.path))?.0;
            Some((first, lines().max_by(|a, b| a.1.path.cmp(&b.1.path))?.0))
        });
        span.is_some_and(|(first, last)| self.lines[first].path <= *path && *path <= self.lines[last].path)
    }

    pub(crate) fn with_frames_of_text(
        mut self,
        vertical: Vec<(usize, TextDirection)>,
        reach: Vec<(usize, Frame)>,
    ) -> Self {
        (self.vertical, self.reach) = (vertical, reach);
        self
    }

    /// 이 틀에서 세로로 쓰는 방식. 가로로 쓰면 `None`이다.
    pub(crate) fn vertical(&self, frame: usize) -> Option<TextDirection> {
        let own = self.vertical.iter().find(|(own, _)| *own == frame);
        own.map(|(_, direction)| *direction)
    }

    /// 쪽의 배경과 테두리, 바탕쪽·머리말·꼬리말·쪽 번호, 구분선을 더한다. `overlays`는 본문보다 앞에 온다.
    pub(crate) fn with_running(
        mut self,
        body: Frame,
        ground: Vec<Mark>,
        running: Vec<Page>,
        overlays: Vec<Page>,
        rules: Vec<Item>,
    ) -> Self {
        let shared = |own: Vec<Page>| own.into_iter().map(Arc::new).collect();
        (self.body, self.ground, self.rules) = (body, ground, rules);
        (self.running, self.overlays) = (shared(running), shared(overlays));
        self
    }

    /// 아무것도 놓이지 않은 같은 크기의 쪽
    pub(crate) fn blank(&self) -> Self {
        Page {
            body: self.body,
            ..Page::new(self.setup, vec![], vec![], vec![], &self.styles, &self.measure)
        }
    }

    pub(crate) fn styles(&self) -> &Styles {
        &self.styles
    }

    pub fn setup(&self) -> &PageSetup {
        &self.setup
    }

    pub fn body(&self) -> Frame {
        self.body
    }

    /// 이 쪽에 실제로 찍히는 쪽 번호. 줄표는 뺀다. 번호를 넣지 않았거나 감춘 쪽이면 없다.
    pub fn printed_number(&self) -> Option<&str> {
        self.printed.as_deref()
    }

    pub fn is_mirrored(&self) -> bool {
        self.mirrored
    }

    pub(crate) fn with_face(mut self, mirrored: bool, printed: Option<String>) -> Self {
        (self.mirrored, self.printed) = (mirrored, printed);
        self
    }

    pub fn lines(&self) -> &[PageLine] {
        &self.lines
    }

    /// 줄들의 글자와 그 꾸밈. 한 문단의 줄이 이어져 있으면 문단을 한 번만 잰다.
    pub(crate) fn text_of(&self, lines: &[&PageLine]) -> TextLayer {
        let mut measure = self.measure.sharing();
        let mut measured: Option<(&Arc<Paragraph>, Vec<Cell>)> = None;
        let mut out = TextLayer::default();
        for line in lines {
            let started = [out.behind.len(), out.glyphs.len(), out.front.len()];
            let cells = match measured.take() {
                Some((paragraph, cells)) if Arc::ptr_eq(paragraph, &line.paragraph) => cells,
                _ => measure.cells(&line.paragraph, &self.styles),
            };
            let boundaries = self.boundaries(line, Some(&cells));
            let para_shape = self.styles.para_shape(line.paragraph.para_shape);
            let anchor = self.top_of(line) + f64::from(line.line.baseline.0);
            // 세로 정렬이 가운데면 글자의 가운데가 줄의 가운데에 온다. 거기서 글자의 기준선까지 내려간다.
            let below = BASELINE - baseline_of(para_shape);
            let shown = shown(&line.paragraph, measure.printing);
            // 안내문을 쓸 모양들. 글자마다 만들지 않게 문단의 모양마다 하나씩 둔다.
            let mut guides: Vec<(CharShapeId, CharShape)> = vec![];
            if shown.contains(&Shown::Guide) {
                let own = line.paragraph.shapes().iter();
                let own = own.filter_map(|run| Some((run.shape, guide_shape(self.styles.char_shape(run.shape)?))));
                guides.extend(own);
            }
            let mut stretches: Vec<Stretch<'_>> = vec![];
            let mut changes: Vec<(Shown, Stretch<'_>)> = vec![];
            if line.first
                && let Some(head) = measure.head(&line.paragraph, &self.styles)
                && let Some(shape) = self.styles.char_shape(head.shape)
            {
                // 글이 가운데나 오른쪽에 모이면 번호도 글의 바로 앞에 온다.
                let x = boundaries[0] - f64::from(head.room.0);
                self.write(&mut measure, &head.text, shape, x, anchor, below, &mut out);
            }
            let label = measure.labels.of(&line.paragraph).cloned();
            let highlights = highlights(&line.paragraph, measure.printing);
            let edge = self.right_of(line);
            for (index, offset) in (line.line.start..line.end).enumerate() {
                let (x, after) = (boundaries[index], boundaries[index + 1]);
                let (cell, shape) = (cells[offset], self.styles.char_shape(line.paragraph.shape_at(offset)));
                if let (Some(number), Some(shape)) = (label.as_ref().and_then(|own| own.at(offset)), shape) {
                    let own = match number.guide {
                        true => guide_shape(shape),
                        false => number_shape(number, shape),
                    };
                    // 가리키는 번호는 글자 상자의 위 끝을 본문의 것에 맞춘다.
                    let up = f64::from(shape.size.0 - own.size.0) * BASELINE;
                    self.write(&mut measure, &number.text, &own, x, anchor - up, below, &mut out);
                    continue;
                }
                let (Some(character), Some(shape)) = (cell.character, shape) else {
                    continue;
                };
                if character == OBJECT_CHARACTER {
                    let inline = line.paragraph.inlines().get(line.paragraph.inline_index(offset));
                    if let Some(Inline::Control(control)) = inline
                        && let Some(own) = composed(&mut measure, control, shape, &self.styles)
                    {
                        self.compose(&mut measure, &own, [x, anchor, below], &mut out);
                    }
                    continue;
                }
                if character == '\n' {
                    continue;
                }
                let look = shown.get(offset).copied().unwrap_or_default();
                let id = line.paragraph.shape_at(offset);
                let guide = guides.iter().find(|(own, _)| look == Shown::Guide && *own == id);
                let shape = guide.map_or(shape, |(_, own)| own);
                let script = script_of(character);
                let size = f64::from(shape.size.0) * f64::from(shape.relative_size[script]) / 100.0;
                let base = anchor + size * below;
                let highlight = highlights.get(offset).copied().flatten();
                // 규칙 "줄 끝에 매달린 빈칸": 너비가 차서 넘친 빈칸에는 밑줄도 음영도 없다.
                let right = if character == ' ' {
                    after.min(edge.max(x))
                } else {
                    after
                };
                match stretches.last_mut() {
                    Some(last)
                        if std::ptr::eq(last.shape, shape)
                            && last.size == size
                            && last.right == x
                            && last.highlight == highlight =>
                    {
                        last.right = right;
                    }
                    _ => stretches.push(Stretch {
                        left: x,
                        right,
                        base,
                        size,
                        shape,
                        highlight,
                    }),
                }
                if matches!(look, Shown::Inserted | Shown::Deleted) {
                    match changes.last_mut() {
                        Some((last, own)) if *last == look && own.right == x && own.size == size => own.right = right,
                        _ => changes.push((
                            look,
                            Stretch {
                                left: x,
                                right,
                                base,
                                size,
                                shape,
                                highlight: None,
                            },
                        )),
                    }
                }
                if character == '\t' {
                    let (tabs, ..) = ruler(&mut measure, &self.styles, line, self.frame_of(line).width);
                    match tabs.leader((x - boundaries[0]).round() as i64) {
                        // 규칙 "탭 채움": 점선은 가운뎃점을 글자 크기의 1/4마다, 탭이 끝나는 자리에 맞춰 놓는다.
                        Some(LineKind::Dash | LineKind::Dot) => {
                            let step = f64::from(shape.size.0) / 4.0;
                            let count = ((after - x) / step).floor().max(0.0) as usize;
                            for dot in (1..=count).rev() {
                                let x = after - step * dot as f64;
                                self.write(&mut measure, "·", shape, x, anchor, below, &mut out);
                            }
                        }
                        Some(LineKind::Circle) => {
                            out.front.extend(dotted_leader(shape.color, size, x, after, base));
                        }
                        Some(kind) => out.front.extend(leader(kind, shape.color, size, x, after, base)),
                        None => {}
                    }
                    continue;
                }
                let ratio = f64::from(shape.ratio[script]) / 100.0;
                let (size, down) = placed(shape, script, size);
                if let Some(own) = BoxedSymbol::of(character) {
                    let spot = [x, x + f64::from(cell.width), base + down];
                    self.boxed(&mut measure, &own, shape, spot, size, &mut out);
                    continue;
                }
                let (drawing, em) = measure.drawing(character, shape, &self.styles);
                let (fit, aside) = drawing.map_or((1.0, 0.0), |own| fitted(&own, em, &measure.fonts));
                let glyph = Glyph {
                    character,
                    drawing,
                    x: x + size * ratio * aside,
                    y: base + down,
                    size,
                    stretch: ratio * fit,
                    bold: shape.bold,
                    italic: shape.italic,
                    color: shape.color,
                    sideways: false,
                };
                out.glyphs.extend(copies(&glyph, shape));
                out.glyphs.push(glyph);
            }
            out.behind.extend(behind(&stretches, &self.styles));
            out.front.extend(front(&stretches));
            out.front.extend(
                changes
                    .iter()
                    .flat_map(|(look, own)| changed(*look == Shown::Deleted, own)),
            );
            if let Some(direction) = self.vertical(line.frame) {
                out.stand_up(started, self.frame_of(line), direction);
            }
            measured = Some((&line.paragraph, cells));
        }
        out
    }

    /// 양식 개체 하나
    pub(crate) fn form(&self, form: &Form, object: &PageObject, out: &mut Vec<Mark>) {
        let Some(shape) = self.styles.char_shape(form.char_shape) else {
            return;
        };
        let shape = CharShape {
            color: form.color,
            ..shape.clone()
        };
        let mut measure = self.measure.sharing();
        let mut width = |text: &str| -> f64 {
            let own = text
                .chars()
                .map(|c| measure.character(c, Some(&shape), &self.styles).advance());
            own.map(f64::from).sum()
        };
        let words = crate::form::draw(form, object.area, &shape, &mut width, out);
        let mut text = TextLayer::default();
        for own in words {
            self.write(&mut measure, &own.text, &shape, own.x, own.base, 0.0, &mut text);
        }
        out.extend(text.glyphs.into_iter().map(Mark::Glyph));
        out.extend(text.front.into_iter().map(Mark::Item));
    }

    /// 겹친 글자나 덧말. `x`는 자리의 왼쪽 끝이고, 기준선은 `anchor`에 글자 크기의 `below`를 더한 곳이다.
    fn compose(&self, measure: &mut Measure, own: &Composed, [x, anchor, below]: [f64; 3], out: &mut TextLayer) {
        for run in &own.runs {
            let from = out.glyphs.len();
            let left = x + run.x;
            self.write(measure, &run.text, &run.shape, left, anchor + run.down, below, out);
            for glyph in &mut out.glyphs[from..] {
                glyph.x = left + (glyph.x - left) * run.stretch;
                glyph.stretch *= run.stretch;
            }
        }
    }

    /// 문서의 글이 아니라 저절로 매긴 번호의 글자들. `x`부터 이어 놓고, 기준선은 `anchor`에 글자 크기의 `below`를 더한 곳이다.
    #[allow(clippy::too_many_arguments)]
    fn write(
        &self,
        measure: &mut Measure,
        text: &str,
        shape: &CharShape,
        mut x: f64,
        anchor: f64,
        below: f64,
        out: &mut TextLayer,
    ) {
        for character in text.chars() {
            let script = script_of(character);
            let size = f64::from(shape.size.0) * f64::from(shape.relative_size[script]) / 100.0;
            let ratio = f64::from(shape.ratio[script]) / 100.0;
            let advance = f64::from(measure.character(character, Some(shape), &self.styles).advance());
            if let Some(own) = BoxedSymbol::of(character) {
                let spot = [x, x + advance, anchor + size * below];
                self.boxed(measure, &own, shape, spot, size, out);
            } else if !character.is_whitespace() {
                let (drawing, em) = measure.drawing(character, shape, &self.styles);
                let (fit, aside) = drawing.map_or((1.0, 0.0), |own| fitted(&own, em, &measure.fonts));
                out.glyphs.push(Glyph {
                    character,
                    drawing,
                    x: x + size * ratio * aside,
                    y: anchor + size * below,
                    size,
                    stretch: ratio * fit,
                    bold: shape.bold,
                    italic: shape.italic,
                    color: shape.color,
                    sideways: false,
                });
            }
            x += advance;
        }
    }

    /// 틀 안에 글이 든 문자 하나. `spot`은 차지하는 자리의 왼쪽과 오른쪽, 기준선이다.
    fn boxed(
        &self,
        measure: &mut Measure,
        own: &BoxedSymbol,
        shape: &CharShape,
        [left, right, base]: [f64; 3],
        size: f64,
        out: &mut TextLayer,
    ) {
        out.front.extend(own.frame([left, right, base], size, shape.color));
        let size = size * own.scale();
        let natural = |own: &Drawing| own.em * size;
        let drawn: Vec<_> = own
            .text()
            .chars()
            .map(|c| measure.drawing(c, shape, &self.styles).0)
            .collect();
        let whole: f64 = drawn.iter().filter_map(|own| own.as_ref().map(natural)).sum();
        // 자리가 틀보다 좁으면 글도 좁혀 틀 안에 둔다.
        let fit = ((right - left) * 0.85 / whole.max(1.0)).min(1.0);
        let mut x = (left + right - whole * fit) / 2.0;
        for drawing in drawn {
            out.glyphs.push(Glyph {
                // 글을 모으는 쪽에는 문서의 글자를 내준다.
                character: own.character,
                drawing,
                x,
                y: base + own.drop() * size / own.scale(),
                size,
                stretch: fit,
                bold: shape.bold,
                italic: shape.italic,
                color: shape.color,
                sideways: false,
            });
            x += drawing.as_ref().map_or(0.0, natural) * fit;
        }
    }

    /// 이 쪽에 그릴 글자들. 머리말과 쪽 번호도 든다.
    pub fn glyphs(&self) -> Vec<Glyph> {
        let glyph = |mark| match mark {
            Mark::Glyph(glyph) => Some(glyph),
            _ => None,
        };
        self.scene().into_iter().filter_map(glyph).collect()
    }

    /// 쪽마다 되풀이하는 것들. 저마다 줄과 개체를 갖지만 본문이 아니라서, 그 안에 커서를 두려면 `Pages::repeated_on`으로 따로 꺼낸다.
    pub(crate) fn running(&self) -> &[Arc<Page>] {
        &self.running
    }

    pub(crate) fn overlays(&self) -> &[Arc<Page>] {
        &self.overlays
    }

    pub(crate) fn ground(&self) -> &[Mark] {
        &self.ground
    }

    /// 각주와 단을 나누는 선
    pub(crate) fn rules(&self) -> &[Item] {
        &self.rules
    }

    pub fn objects(&self) -> &[PageObject] {
        &self.objects
    }

    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }

    /// 쪽의 맨 위에서 줄의 위까지
    pub fn top_of(&self, line: &PageLine) -> f64 {
        f64::from((self.frame_of(line).top + line.line.top).0)
    }

    /// 줄이 놓일 수 있는 자리의 왼쪽 끝
    fn left_of(&self, line: &PageLine) -> f64 {
        f64::from((self.frame_of(line).left + line.line.left).0)
    }

    fn right_of(&self, line: &PageLine) -> f64 {
        let width = match line.line.width {
            HwpUnit::ZERO => self.frame_of(line).width,
            own => own,
        };
        self.left_of(line) + f64::from(width.0)
    }

    pub(crate) fn frame_of(&self, line: &PageLine) -> Frame {
        self.frames.get(line.frame).copied().unwrap_or_default()
    }

    /// 좌표를 품은 틀 가운데 가장 안쪽 것. 어느 틀에도 들지 않으면 가장 가까운 것이다. 글이 없는 틀은 고르지 않는다. 칸은 글의 위아래에 남은 자리와 안 여백까지 그 칸이다.
    fn frame_at(&self, x: f64, y: f64) -> Option<usize> {
        let away = |frame: &Frame| {
            let outside = |at: f64, start: HwpUnit, size: HwpUnit| {
                let start = f64::from(start.0);
                (start - at).max(at - start - f64::from(size.0)).max(0.0)
            };
            outside(x, frame.left, frame.width).hypot(outside(y, frame.top, frame.height))
        };
        // 넓힌 네모는 그 안을 눌렀을 때만 쓴다. 밖에서 재면 쪽의 맨 위에 있는 표가 쪽 여백을 누른 것까지 받는다.
        let far = |index: usize| {
            let inside = self.reach.iter().any(|(own, area)| *own == index && away(area) == 0.0);
            if inside { 0.0 } else { away(&self.frames[index]) }
        };
        let holds_text = |index: &usize| self.lines.iter().any(|line| line.frame == *index);
        let with_text = (0..self.frames.len()).filter(holds_text);
        // 거리가 같으면 뒤의 것, 곧 안쪽 틀이다.
        with_text.min_by(|a, b| far(*a).total_cmp(&far(*b)).then(b.cmp(a)))
    }

    /// 표의 가까이에 놓인 줄마다 글이 덮는 네모. 칸 안의 줄도, 표에 붙거나 표 옆으로 흐르는 본문의 줄도 든다. `near`는 가깝다고 보는 거리다. 글이 없는 줄은 너비가 0이다. 세로로 쓴 글은 줄이 서 있지 않아 뺀다.
    pub fn text_by_tables(&self, near: HwpUnit) -> Vec<Frame> {
        let tables: Vec<Frame> = self
            .objects
            .iter()
            .filter(|own| own.control.table.is_some())
            .map(|own| own.area)
            .collect();
        let beside = |line: &PageLine| {
            let (top, bottom) = (self.top_of(line), self.top_of(line) + f64::from(line.line.height.0));
            let near = f64::from(near.0);
            tables
                .iter()
                .any(|own| bottom >= f64::from(own.top.0) - near && top <= f64::from((own.top + own.height).0) + near)
        };
        let mut out = vec![];
        for line in self
            .lines
            .iter()
            .filter(|line| self.vertical(line.frame).is_none() && beside(line))
        {
            let edges = self.edges(line);
            let mut tell = |from: f64, to: f64| {
                out.push(Frame {
                    left: HwpUnit(from.round() as i32),
                    top: HwpUnit(self.top_of(line).round() as i32),
                    width: HwpUnit((to - from).round() as i32),
                    height: line.line.height,
                });
            };
            // 글자처럼 취급하는 표와 그림도 줄에서는 글자 하나다. 그 자리를 글이라고 하면 표가 통째로 글이 된다.
            let units = &line.paragraph.units()[line.line.start..line.end];
            let mut at = 0;
            for run in units.chunk_by(|a, b| (*a == OBJECT) == (*b == OBJECT)) {
                if run[0] != OBJECT {
                    tell(edges[at], edges[at + run.len()]);
                }
                at += run.len();
            }
            if units.is_empty() {
                tell(edges[0], edges[0]);
            }
        }
        out
    }

    /// 글 뒤에 깔린 개체(`behind`)의 이 점을 글이 덮고 있는가. 덮은 글을 누르려던 것인지 개체를 누르려던 것인지 가른다.
    ///
    /// 글자가 놓인 곳과 표의 칸은 덮은 것이다. 개체가 단을 거의 채운 바탕이면 줄의 빈 곳까지 덮은 것으로 본다. 그렇지 않으면 바탕을 깐 문서에서는 줄 끝을 눌러 커서를 둘 수 없다.
    pub fn text_covers(&self, behind: &Frame, x: f64, y: f64) -> bool {
        let within = |from: f64, size: f64, at: f64| from <= at && at <= from + size;
        let holds = |own: &Frame| {
            within(own.left.0.into(), own.width.0.into(), x) && within(own.top.0.into(), own.height.0.into(), y)
        };
        if self
            .objects
            .iter()
            .flat_map(|own| &own.cells)
            .any(|(_, area)| holds(area))
        {
            return true;
        }
        self.lines.iter().any(|line| {
            let frame = self.frame_of(line);
            let (top, height) = (self.top_of(line), f64::from((line.line.height + line.line.spacing).0));
            let is_ground = i64::from(behind.width.0) * 10 >= i64::from(frame.width.0) * 9;
            if is_ground || self.vertical(line.frame).is_some() {
                return holds(&frame) && (self.vertical(line.frame).is_some() || within(top, height, y));
            }
            let edges = self.edges(line);
            let units = &line.paragraph.units()[line.line.start..line.end];
            let letters = units.iter().zip(edges.windows(2)).filter(|(unit, _)| **unit != OBJECT);
            within(top, f64::from(line.line.height.0), y)
                && letters
                    .into_iter()
                    .any(|(_, sides)| within(sides[0], sides[1] - sides[0], x))
        })
    }

    /// 줄 안의 글자 사이마다의 x. 글자 수보다 하나 많다. 한 줄의 여러 자리를 볼 때는 자리마다 `Pages::caret`을 묻지 않고 이것을 한 번 부른다.
    pub fn edges(&self, line: &PageLine) -> Vec<f64> {
        self.boundaries(line, None)
    }

    /// 줄 안의 글자 사이마다의 x. 글자 수보다 하나 많다.
    pub fn edges_of(&self, line: &PageLine) -> Vec<f64> {
        self.boundaries(line, None)
    }

    pub(crate) fn boundaries(&self, line: &PageLine, cells: Option<&[Cell]>) -> Vec<f64> {
        let mut measure = self.measure.sharing();
        let column = self.frame_of(line).width;
        boundaries(&mut measure, &self.styles, line, cells, column, self.left_of(line))
    }
}

/// 줄 안의 글자 사이마다의 x. 글자 수보다 하나 많다. `left`는 줄의 왼쪽 끝이고, `column`은 너비가 적히지 않은 줄에 쓴다.
pub(crate) fn boundaries(
    measure: &mut Measure,
    styles: &Styles,
    line: &PageLine,
    cells: Option<&[Cell]>,
    column: HwpUnit,
    left: f64,
) -> Vec<f64> {
    let mut cells = match cells {
        Some(cells) => cells[line.line.start..line.end].to_vec(),
        None => measure.cells(&line.paragraph, styles)[line.line.start..line.end].to_vec(),
    };
    let (tabs, indent, width) = ruler(measure, styles, line, column);
    tabs.fill(&mut cells);
    let shape = styles.para_shape(line.paragraph.para_shape);
    let alignment = shape.map_or(Alignment::Justify, |shape| shape.alignment);
    let ends_paragraph = line.last || cells.last().is_some_and(|cell| cell.character == Some('\n'));
    let slack = Slack::new(&cells, f64::from((width - indent).0), alignment, ends_paragraph);
    let mut x = left + f64::from(indent.0) + slack.before;
    let mut out = Vec::with_capacity(cells.len() + 1);
    for (index, cell) in cells.iter().enumerate() {
        out.push(x);
        x += f64::from(cell.advance()) + slack.after(index, cell);
    }
    out.push(x);
    out
}

/// 줄의 탭 자리들과, 첫 글자가 들어간 폭과 줄의 너비
fn ruler(measure: &mut Measure, styles: &Styles, line: &PageLine, column: HwpUnit) -> (TabRuler, HwpUnit, HwpUnit) {
    let shape = styles.para_shape(line.paragraph.para_shape);
    let width = if line.line.width > HwpUnit::ZERO {
        line.line.width
    } else {
        column
    };
    let indent = measure.indents(&line.paragraph, styles, width)[usize::from(!line.first)];
    let margin = shape.map_or(HwpUnit::ZERO, |shape| styles.length(shape.margin_left));
    let tabs = TabRuler::new(shape, styles, margin, margin + indent, width - indent);
    (tabs, indent, width)
}

/// 글자를 폭이 `room`(em에 대한 비율)인 자리에 놓을 때 늘이는 비율과 왼쪽에 비울 폭. 문서의 글꼴로 그리면 폭이 같아 그대로다. 대신 쓰는 글꼴이 넓으면 좁혀서 겹치지 않게 하고, 좁으면 모양이 뭉개지지 않을 만큼만 늘이고 가운데에 놓는다.
fn fitted(own: &Drawing, room: f64, fonts: &Fonts) -> (f64, f64) {
    const WIDEST: f64 = 1.1;
    /// 이보다 좁혀야 하면 폭이 아니라 잉크를 자리에 맞춘다. 전각으로 그려진 따옴표와 괄호는 폭의 대부분이 빈자리라, 폭을 맞추면 획만 짓눌린다.
    const CRUSHED: f64 = 0.8;
    /// 잉크의 양옆에 남길 자리
    const BESIDE: f64 = 0.04;
    if own.em <= 0.0 || room <= 0.0 {
        return (1.0, 0.0);
    }
    let fit = (room / own.em).min(WIDEST);
    if fit < CRUSHED
        && let Some((left, right)) = fonts.ink(own)
    {
        let ink = right - left;
        let fit = ((room * (1.0 - 2.0 * BESIDE)) / ink).min(1.0);
        return (fit, (room - ink * fit) / 2.0 - left * fit);
    }
    (fit, (room - own.em * fit) / 2.0)
}

/// 줄에 남거나 모자라는 너비를 나누는 방법
struct Slack {
    before: f64,
    per_space: f64,
    per_character: f64,
    /// 줄 끝의 빈칸은 정렬에 끼지 않는다.
    visible: usize,
}

impl Slack {
    fn new(cells: &[Cell], room: f64, alignment: Alignment, ends_paragraph: bool) -> Self {
        let blank = |cell: &Cell| matches!(cell.character, Some(' ' | '\n'));
        let visible = cells.iter().rposition(|cell| !blank(cell)).map_or(0, |last| last + 1);
        let natural: f64 = cells[..visible].iter().map(|cell| f64::from(cell.advance())).sum();
        let extra = room - natural;
        let spaces = cells[..visible]
            .iter()
            .filter(|cell| cell.character == Some(' '))
            .count();
        let mut out = Slack {
            before: 0.0,
            per_space: 0.0,
            per_character: 0.0,
            visible,
        };
        let spread_words = match alignment {
            // 양쪽 정렬의 마지막 줄은 그대로 두되, 넘치면 빈칸을 줄여 맞춘다.
            Alignment::Justify => !ends_paragraph || extra < 0.0,
            Alignment::DistributeWords => true,
            // 규칙 "넘치는 줄": 줄보다 넓은 것은 가운데나 오른쪽에 맞추지 않고 왼쪽 끝에서 시작한다.
            Alignment::Right => {
                out.before = extra.max(0.0);
                false
            }
            Alignment::Center => {
                out.before = extra.max(0.0) / 2.0;
                false
            }
            Alignment::Left => extra < 0.0,
            Alignment::Distribute => false,
        };
        if spread_words && spaces > 0 {
            out.per_space = extra / spaces as f64;
        } else if (spread_words || alignment == Alignment::Distribute) && visible > 1 {
            out.per_character = extra / (visible - 1) as f64;
        }
        out
    }

    fn after(&self, index: usize, cell: &Cell) -> f64 {
        if index + 1 >= self.visible {
            return 0.0;
        }
        self.per_character
            + if cell.character == Some(' ') {
                self.per_space
            } else {
                0.0
            }
    }
}
