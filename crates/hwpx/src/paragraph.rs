use crate::xml::{Element, Node, escape_text, other_attributes, with_attribute};
use crate::{frame, header::ResourceNames, setting, shape, table};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    number::MasterPage,
    paragraph::{
        Breaks, Control, ControlKind, DEEPEST, FIXED_SPACE, HYPHEN, Inline, LINE_BREAK, List, ListRole, NO_BREAK_SPACE,
        OBJECT, Paragraph, Setting, TAB, Tab,
    },
    source_token::{SourceToken, SourceTokens},
    stored_layout::Line,
    style::{CharShapeId, ParaShapeId, StyleId},
};
use std::{collections::HashMap, fmt::Write, ops::Range, sync::Arc};

/// 줄 위치(`textpos`)에서 컨트롤과 탭이 차지하는 칸. 다른 글자는 한 칸이다.
const CONTROL_CELLS: usize = 8;

/// 문단 하나의 원본
#[derive(Debug)]
pub struct ParagraphSource {
    /// 읽은 그대로의 문단. 지금 문단과 같으면 원본 바이트를 쓴다.
    pub paragraph: Arc<Paragraph>,
    pub lines: Option<Arc<[Line]>>,
    pub range: Range<usize>,
    open: Range<usize>,
    lines_range: Option<Range<usize>>,
    /// 문단을 새로 쓰면 옮기지 못하는 것
    unmovable: Vec<String>,
    /// `run`과 줄 정보가 아닌 자식. 새로 쓸 때 줄 정보 앞에 그대로 둔다.
    extras: Vec<Range<usize>>,
    pub extra_names: Vec<String>,
}

/// 컨트롤 하나의 원본
#[derive(Debug)]
pub struct InlineSource {
    pub name: String,
    place: Place,
    range: Range<usize>,
    /// `RunSpan`과 `TextSpan`이 덧붙이는 속성. 적힌 그대로다.
    attributes: String,
    pub lists: Vec<ListSource>,
    /// 읽은 그대로의 컨트롤. 틀이나 설정이 바뀌었는지 견주는 데 쓴다. 표시와 탭에는 없다.
    pub control: Option<Arc<Control>>,
}

/// 컨트롤 안의 문단 목록 하나의 원본
#[derive(Debug)]
pub struct ListSource {
    /// 첫 문단의 처음부터 마지막 문단의 끝까지
    pub body: Range<usize>,
    /// 다른 파트에 적힌 것이면 그 파트의 이름표. 바탕쪽이 그렇다.
    pub home: Option<SourceToken>,
    pub list: List,
}

/// 구역 하나를 읽으면서 채우는 것들
pub struct Reading<'a> {
    /// 구역 파트의 글
    pub xml: &'a str,
    /// 그림과 OLE 개체와 차트의 이름
    pub names: &'a ResourceNames,
    pub tokens: &'a mut SourceTokens,
    pub paragraphs: HashMap<SourceToken, ParagraphSource>,
    pub inlines: InlineSources,
    /// 문단 뒤에서 다음 문단까지 있던 것. 한글은 붙여 쓰지만 다른 프로그램은 줄을 바꾸기도 한다.
    pub gaps: HashMap<SourceToken, String>,
    /// 다른 파트에서 미리 읽어 둔 바탕쪽. 첫 구역 정의가 가져간다.
    pub masters: Vec<ListSource>,
    /// 그 바탕쪽들이 쓰이는 곳
    pub master_pages: Vec<MasterPage>,
    /// 지금 컨트롤 안으로 몇 겹 들어와 있는가
    pub depth: usize,
}

impl<'a> Reading<'a> {
    pub fn new(xml: &'a str, names: &'a ResourceNames, tokens: &'a mut SourceTokens) -> Self {
        Reading {
            xml,
            names,
            tokens,
            paragraphs: HashMap::new(),
            inlines: InlineSources::new(),
            gaps: HashMap::new(),
            masters: vec![],
            master_pages: vec![],
            depth: 0,
        }
    }
}

/// 컨트롤이 `run` 안에서 놓이는 자리
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Run,
    /// `<hp:ctrl>` 안
    Ctrl,
    /// `<hp:t>` 안. 글의 흐름을 끊지 않는다.
    Text,
    /// 우리가 모르는 속성이 붙은 `run`(변경 추적 번호 등)의 처음과 끝. 요소가 아니라 속성이지만, 영역처럼 다루어야 글을 고치고 나누어도 따라간다.
    RunSpan,
    /// 속성이 붙은 `<hp:t>`(글자 스타일 등)의 처음과 끝
    TextSpan,
}

pub type InlineSources = HashMap<SourceToken, InlineSource>;

/// 갈래(`switch`)는 앞의 갈래가 말하는 것이다. 한글은 차트를 새 형식과 옛 형식의 두 갈래로 적는다.
///
/// 성진: 두 갈래의 캡션을 따로 읽는다. 차트의 캡션을 고치면 옛 갈래는 옛 글로 남는다. 차트를 고치는 명령이 생기면 함께 맞춘다.
fn chosen(element: &Element) -> &Element {
    let mut branches = element.elements().filter(|_| element.name == "switch");
    let chosen = branches.find_map(|branch| branch.elements().next());
    chosen.unwrap_or(element)
}

fn kind(name: &str) -> ControlKind {
    match name {
        "secPr" => ControlKind::SectionStart,
        "colPr" => ControlKind::Columns,
        "tbl" => ControlKind::Table,
        "pic" | "container" | "ole" | "line" | "rect" | "ellipse" | "arc" | "polygon" | "curve" | "connectLine"
        | "textart" | "video" | "chart" | "unknownObject" => ControlKind::Shape,
        "equation" => ControlKind::Equation,
        "header" | "footer" => ControlKind::HeaderFooter,
        "footNote" | "endNote" => ControlKind::Note,
        "autoNum" | "newNum" => ControlKind::Number,
        "pageNum" | "pageNumCtrl" | "pageHiding" => ControlKind::PageNumber,
        "bookmark" | "indexmark" => ControlKind::Bookmark,
        "fieldBegin" => ControlKind::FieldBegin,
        "fieldEnd" => ControlKind::FieldEnd,
        "btn" | "radioBtn" | "checkBtn" | "comboBox" | "listBox" | "edit" | "scrollBar" => ControlKind::Form,
        "markpenBegin" | "markpenEnd" | "insertBegin" | "insertEnd" | "deleteBegin" | "deleteEnd" => ControlKind::Mark,
        _ => ControlKind::Other,
    }
}

/// 글자 자리 하나가 줄 위치에서 차지하는 칸
fn cells(unit: u16, inline: Option<&Inline>) -> usize {
    match inline {
        // 형광펜과 변경 추적 표시는 글의 한 지점을 가리킬 뿐 자리를 차지하지 않는다.
        Some(Inline::Control(control)) if control.kind == ControlKind::Mark => 0,
        _ if unit == OBJECT || unit == TAB => CONTROL_CELLS,
        _ => 1,
    }
}

/// 글자 자리마다의 칸 위치. 마지막은 문단 끝의 위치다.
fn cell_positions(paragraph: &Paragraph) -> Vec<usize> {
    let mut inlines = paragraph.inlines().iter();
    let mut at = 0;
    let mut out = Vec::with_capacity(paragraph.len() + 1);
    for unit in paragraph.units() {
        out.push(at);
        let inline = if *unit == OBJECT || *unit == TAB {
            inlines.next()
        } else {
            None
        };
        at += cells(*unit, inline);
    }
    out.push(at);
    out
}

struct Building<'a, 'b> {
    unmovable: Vec<String>,
    paragraph: Paragraph,
    shape: CharShapeId,
    reading: &'a mut Reading<'b>,
    open: &'a mut OpenPairs,
}

/// 아직 끝나지 않은 짝의 시작. 짝은 문단을 넘기도 하므로 문단 목록 하나를 읽는 동안 들고 있다.
#[derive(Default)]
struct OpenPairs(Vec<(&'static str, Option<String>, SourceToken)>);

impl OpenPairs {
    /// 시작이면 자기 이름표, 끝이면 그 시작의 이름표
    fn pair(&mut self, element: &Element, own: SourceToken) -> Option<SourceToken> {
        const PAIRS: [(&str, &str, &str, &str); 4] = [
            ("fieldBegin", "id", "fieldEnd", "beginIDRef"),
            ("markpenBegin", "", "markpenEnd", ""),
            ("insertBegin", "Id", "insertEnd", "Id"),
            ("deleteBegin", "Id", "deleteEnd", "Id"),
        ];
        let name = element.name.as_str();
        let id = |attribute: &str| element.attribute(attribute).map(str::to_owned);
        if let Some((begin, attribute, ..)) = PAIRS.iter().find(|pair| pair.0 == name) {
            self.0.push((begin, id(attribute), own));
            return Some(own);
        }
        let (begin, _, _, attribute) = PAIRS.iter().find(|pair| pair.2 == name)?;
        let id = id(attribute);
        let at = self
            .0
            .iter()
            .rposition(|(open, known, _)| open == begin && *known == id)?;
        Some(self.0.remove(at).2)
    }
}

impl Building<'_, '_> {
    fn text(&mut self, text: &str) {
        let end = self.paragraph.len();
        let inserted = self.paragraph.insert_text(end, text, Some(self.shape));
        if inserted < text.encode_utf16().count() {
            self.unmovable.push("글에 담을 수 없는 글자".into());
        }
    }

    fn inline(&mut self, inline: Inline) {
        let end = self.paragraph.len();
        self.paragraph.insert_inline(end, inline, Some(self.shape));
    }

    fn source(&mut self, element: &Element, place: Place) -> SourceToken {
        let token = self.reading.tokens.issue();
        let source = InlineSource {
            name: element.name.clone(),
            place,
            range: element.range.clone(),
            attributes: String::new(),
            lists: vec![],
            control: None,
        };
        self.reading.inlines.insert(token, source);
        token
    }

    /// 요소 안의 `subList`들. 더 안쪽의 것은 그 문단이 읽는다.
    fn lists(&mut self, element: &Element) -> Vec<ListSource> {
        // 너무 깊은 것은 속을 모르는 것으로 둔다. 원본 조각은 저장할 때 그대로 남는다.
        if self.reading.depth >= DEEPEST {
            return vec![];
        }
        let mut found = vec![];
        let mut pending = vec![element];
        while let Some(parent) = pending.pop() {
            for child in parent.elements() {
                if child.name != "subList" {
                    pending.push(child);
                    continue;
                }
                let own: Vec<&Element> = child.elements().filter(|e| e.name == "p").collect();
                if let (Some(first), Some(last)) = (own.first(), own.last()) {
                    found.push((first.range.start..last.range.end, role(&parent.name), own));
                }
            }
        }
        // 칸과 글상자를 앞에, 캡션을 맨 뒤에 둔다. 캡션이 있고 없음에 칸의 순번이 밀리지 않는다.
        found.sort_by_key(|(body, role, _)| (*role == ListRole::Caption, body.start));
        let read = |(body, role, own): (Range<usize>, ListRole, Vec<&Element>), reading: &mut Reading| {
            let paragraphs = read_list(&own, reading);
            ListSource {
                body,
                home: None,
                list: List { role, paragraphs },
            }
        };
        self.reading.depth += 1;
        let lists = found.into_iter().map(|own| read(own, self.reading)).collect();
        self.reading.depth -= 1;
        lists
    }

    fn control(&mut self, element: &Element, place: Place) {
        let token = self.source(element, place);
        let pair = self.open.pair(element, token);
        let mut sources = self.lists(element);
        let mut pages = vec![];
        if element.name == "secPr" && self.reading.depth == 0 {
            sources.append(&mut self.reading.masters);
            pages.append(&mut self.reading.master_pages);
        }
        let lists: Vec<List> = sources.iter().map(|source| source.list.clone()).collect();
        // 칸과 글 목록의 짝이 앞에서부터 하나씩 맞지 않는 깨진 표는 글만 다룬다.
        let cells = lists.iter().take_while(|list| list.role == ListRole::Cell).count();
        let table = (element.name == "tbl").then(|| Box::new(table::read(element)));
        let texts = lists.iter().filter(|list| list.role == ListRole::Cell).count();
        let table = table.filter(|table| table.cells.len() == cells && cells == texts);
        let chosen = chosen(element);
        let kind = kind(&chosen.name);
        let frame = if kind.is_object() { frame::read(chosen) } else { None };
        let object = matches!(kind, ControlKind::Shape | ControlKind::Equation).then(|| {
            let starts: Vec<usize> = sources.iter().map(|source| source.body.start).collect();
            shape::read(element, self.reading.names, &starts)
        });
        let object = object.flatten();
        let control = Arc::new(Control {
            kind,
            pair,
            source: Some(token),
            lists,
            table,
            frame: frame.map(Box::new),
            object: object.map(Box::new),
            setting: setting::read(chosen).or((!pages.is_empty()).then_some(Setting::MasterPages(pages))),
        });
        if let Some(own) = self.reading.inlines.get_mut(&token) {
            own.lists = sources;
            own.control = Some(control.clone());
        }
        self.inline(Inline::Control(control));
    }

    /// `known`이 아닌 속성이 붙은 요소면 `inside`가 읽는 내용의 앞뒤에 표시 한 쌍을 둔다.
    fn span(&mut self, element: &Element, place: Place, known: &str, inside: impl FnOnce(&mut Self)) {
        let (names, attributes) = other_attributes(&self.reading.xml[element.open.clone()], known);
        if names.is_empty() {
            return inside(self);
        }
        let (begin, end) = (self.reading.tokens.issue(), self.reading.tokens.issue());
        let mut mark = |own| {
            let source = InlineSource {
                name: format!("{}의 {}", element.name, names.join(", ")),
                place,
                range: element.range.clone(),
                attributes: attributes.clone(),
                lists: vec![],
                control: None,
            };
            self.reading.inlines.insert(own, source);
            Inline::Control(Arc::new(Control {
                kind: ControlKind::Mark,
                pair: Some(begin),
                source: Some(own),
                lists: vec![],
                table: None,
                frame: None,
                object: None,
                setting: None,
            }))
        };
        let (first, last) = (mark(begin), mark(end));
        self.inline(first);
        inside(self);
        self.inline(last);
    }

    fn run(&mut self, run: &Element) {
        for element in run.elements() {
            match element.name.as_str() {
                "t" => self.span(element, Place::TextSpan, "", |building| building.text_run(element)),
                "ctrl" => element.elements().for_each(|child| self.control(child, Place::Ctrl)),
                _ => self.control(element, Place::Run),
            }
        }
    }

    fn text_run(&mut self, run: &Element) {
        for node in &run.children {
            let element = match node {
                Node::Text(text) => {
                    self.text(text);
                    continue;
                }
                Node::Element(element) => element,
            };
            match element.name.as_str() {
                "lineBreak" => self.text("\n"),
                "nbSpace" => self.text("\u{a0}"),
                "fwSpace" => self.text("\u{2007}"),
                // 한글은 하이픈의 이름을 이렇게 적는다.
                "hypen" | "hyphen" => self.text("\u{ad}"),
                "tab" => {
                    let plain = element.children.is_empty()
                        && element
                            .attributes
                            .iter()
                            .all(|(name, _)| matches!(&name[..], "width" | "leader" | "type"));
                    let source = (!plain).then(|| self.source(element, Place::Text));
                    self.inline(Inline::Tab(Tab {
                        width: HwpUnit(element.number("width")),
                        leader: element.number("leader"),
                        kind: element.number("type"),
                        source,
                    }));
                }
                _ => self.control(element, Place::Text),
            }
        }
    }
}

/// 이어진 문단들. 구역의 본문도 컨트롤 안의 목록도 이렇게 읽는다.
pub fn read_list(elements: &[&Element], reading: &mut Reading) -> Vec<Arc<Paragraph>> {
    let mut open = OpenPairs::default();
    let mut paragraphs = Vec::with_capacity(elements.len());
    for (at, element) in elements.iter().enumerate() {
        let read = read(element, reading, &mut open);
        paragraphs.push(read.paragraph.clone());
        let Some(own) = read.paragraph.source else { continue };
        if let Some(next) = elements.get(at + 1)
            && next.range.start > element.range.end
        {
            let gap = reading.xml[element.range.end..next.range.start].to_owned();
            reading.gaps.insert(own, gap);
        }
        reading.paragraphs.insert(own, read);
    }
    paragraphs
}

fn role(parent: &str) -> ListRole {
    match parent {
        "tc" => ListRole::Cell,
        "caption" => ListRole::Caption,
        "drawText" => ListRole::TextBox,
        "header" | "footer" => ListRole::HeaderFooter,
        "footNote" | "endNote" => ListRole::Note,
        _ => ListRole::Other,
    }
}

fn read(element: &Element, reading: &mut Reading, open: &mut OpenPairs) -> ParagraphSource {
    let runs: Vec<&Element> = element.elements().filter(|e| e.name == "run").collect();
    let shape = |run: &&Element| CharShapeId(run.number("charPrIDRef"));
    let paragraph = Paragraph::new(
        ParaShapeId(element.number("paraPrIDRef")),
        StyleId(element.number("styleIDRef")),
        runs.first().map_or(CharShapeId(0), shape),
    );
    let mut building = Building {
        unmovable: vec![],
        paragraph,
        shape: CharShapeId(0),
        reading,
        open,
    };
    for run in &runs {
        building.shape = shape(run);
        building.span(run, Place::RunSpan, "charPrIDRef", |building| building.run(run));
    }
    let Building {
        mut paragraph,
        unmovable,
        ..
    } = building;
    // 마지막 run의 모양이 문단 끝 표시의 모양이다. 빈 run도 이 때문에 있다.
    if let Some(last) = runs.last() {
        paragraph.set_end_shape(shape(last));
    }
    paragraph.breaks = Breaks {
        page: element.flag("pageBreak"),
        column: element.flag("columnBreak"),
        ..Breaks::default()
    };
    paragraph.source = Some(reading.tokens.issue());

    let known = |name: &str| name == "run" || name == "linesegarray";
    let lines = element.child("linesegarray");
    let extras = element.elements().filter(|e| !known(&e.name));
    let (extra_names, extras) = extras.map(|e| (e.name.clone(), e.range.clone())).unzip();
    ParagraphSource {
        lines: lines.and_then(|lines| read_lines(lines, &paragraph)),
        paragraph: Arc::new(paragraph),
        range: element.range.clone(),
        open: element.open.clone(),
        lines_range: lines.map(|lines| lines.range.clone()),
        unmovable,
        extras,
        extra_names,
    }
}

/// 칸 위치가 `cell`인 첫 글자 자리. 자리를 차지하지 않는 표시와 그 뒤의 글자는 위치가 같은데, 줄은 앞의 것부터 시작한다.
fn first_at(positions: &[usize], cell: usize) -> Option<usize> {
    let at = positions.partition_point(|position| *position < cell);
    (positions.get(at) == Some(&cell)).then_some(at)
}

/// 줄 위치가 글자 경계와 맞지 않으면 그 문단의 줄 정보는 믿을 수 없으므로 통째로 버린다.
fn read_lines(array: &Element, paragraph: &Paragraph) -> Option<Arc<[Line]>> {
    let positions = cell_positions(paragraph);
    let mut lines = vec![];
    for line in array.elements().filter(|e| e.name == "lineseg") {
        let cell: usize = line.attribute("textpos")?.parse().ok()?;
        let length = |name| HwpUnit(line.number(name));
        lines.push(Line {
            start: first_at(&positions, cell)?,
            top: length("vertpos"),
            height: length("vertsize"),
            text_height: length("textheight"),
            baseline: length("baseline"),
            spacing: length("spacing"),
            left: length("horzpos"),
            width: length("horzsize"),
            flags: line.number("flags"),
        });
    }
    let in_order = lines.windows(2).all(|pair| pair[0].start <= pair[1].start);
    (!lines.is_empty() && lines[0].start == 0 && in_order).then(|| lines.into())
}

/// 문단을 쓰면서 원본에 대해 알게 된 것
#[derive(Default)]
pub struct Written {
    pub xml: String,
    pub lost: Vec<String>,
    /// 옮기지 못해 빠진 컨트롤이 있는가
    dropped: bool,
}

/// 본문의 뜻이 바뀐 문단. `text`는 이 문단이 온 구역의 원본이다.
pub fn rewrite(
    paragraph: &Paragraph,
    lines: Option<&[Line]>,
    source: Option<(&ParagraphSource, &str)>,
    fragment: Fragments<'_>,
    prefix: &str,
    open: &mut OpenSpans,
) -> Written {
    let mut out = Written::default();
    match source {
        Some((source, text)) => {
            out.lost.clone_from(&source.unmovable);
            out.xml
                .push_str(&open_tag(paragraph, source, &text[source.open.clone()]));
        }
        None => {
            let breaks = paragraph.breaks;
            // 이 형식은 다단 나누기를 그 자리의 단 설정으로 나타낸다.
            let has_columns = |inline: &Inline| matches!(inline, Inline::Control(c) if c.kind == ControlKind::Columns);
            if breaks.columns && !paragraph.inlines().iter().any(has_columns) {
                out.lost.push("다단 나누기".into());
            }
            let _ = write!(
                out.xml,
                r#"<{prefix}p id="0" paraPrIDRef="{}" styleIDRef="{}" pageBreak="{}" columnBreak="{}" merged="0">"#,
                paragraph.para_shape.0,
                paragraph.style.0,
                u8::from(breaks.page),
                u8::from(breaks.column)
            );
        }
    }
    write_runs(paragraph, fragment, prefix, open, &mut out);
    if let Some((source, text)) = source {
        source
            .extras
            .iter()
            .for_each(|extra| out.xml.push_str(&text[extra.clone()]));
    }
    // 컨트롤이 빠졌으면 줄의 자리가 글과 어긋난다. 한글은 줄 배치가 없는 문단을 다시 조판한다.
    if !out.dropped {
        out.xml.push_str(&lines_xml(paragraph, lines, prefix));
    }
    let _ = write!(out.xml, "</{prefix}p>");
    out
}

/// 줄 배치만 바꾸는 자리와 새 글. 자리는 `text`에서 센다.
pub fn line_edit(source: &ParagraphSource, text: &str, lines: Option<&[Line]>, prefix: &str) -> (Range<usize>, String) {
    let xml = lines_xml(&source.paragraph, lines, prefix);
    let whole = &text[source.range.clone()];
    match &source.lines_range {
        Some(old) => (old.clone(), xml),
        None => match whole.rfind("</") {
            Some(close) => (source.range.start + close..source.range.start + close, xml),
            // 자식이 없는 문단
            None => {
                let end = source.range.start + whole.trim_end_matches("/>").len();
                (end..source.range.end, format!(">{xml}</{prefix}p>"))
            }
        },
    }
}

fn open_tag(paragraph: &Paragraph, source: &ParagraphSource, tag: &str) -> String {
    let old = &source.paragraph;
    let mut tag = tag.to_owned();
    let mut set = |name: &str, old: u32, new: u32| {
        if old != new {
            tag = with_attribute(&tag, name, &new.to_string());
        }
    };
    set("paraPrIDRef", old.para_shape.0, paragraph.para_shape.0);
    set("styleIDRef", old.style.0, paragraph.style.0);
    set("pageBreak", old.breaks.page.into(), paragraph.breaks.page.into());
    set("columnBreak", old.breaks.column.into(), paragraph.breaks.column.into());
    match tag.strip_suffix("/>") {
        Some(empty) => format!("{empty}>"),
        None => tag,
    }
}

/// 컨트롤 원본의 자리. `Place`를 밖으로 내보내지 않으려고 감싼다.
pub struct InlineSourceRef(Place);

impl InlineSource {
    /// 원본에서의 자리. 안의 목록도 이 안에 있다.
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    pub fn place(&self) -> InlineSourceRef {
        InlineSourceRef(self.place)
    }

    /// 새로 쓰는 문단에 옮겨 적을 글. `text`는 이것이 온 구역의 원본이다.
    pub fn fragment(&self, text: &str) -> String {
        match self.place {
            Place::RunSpan | Place::TextSpan => self.attributes.clone(),
            Place::Run | Place::Ctrl | Place::Text => text[self.range.clone()].to_owned(),
        }
    }
}

/// 시작했지만 아직 끝나지 않은 영역들의 이름표와 자리와 속성. 영역 가운데서 문단을 나누면 다음 문단으로 이어진다.
#[derive(Default)]
pub struct OpenSpans(Vec<(SourceToken, Place, String)>);

impl OpenSpans {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// `run`과 `t`를 필요할 때만 열고 닫는다. 열려 있는 영역의 속성이 달라지면 새로 연다.
struct Runs<'a> {
    xml: &'a mut String,
    prefix: &'a str,
    spans: &'a mut OpenSpans,
    shape: u32,
    /// 열려 있는 `run`과 `t`의 덧붙은 속성
    run: Option<String>,
    text: Option<String>,
    /// 지금 글자 모양으로 `run`을 하나라도 적었는가
    written: bool,
}

impl Runs<'_> {
    fn attributes(&self, place: Place) -> String {
        let own = self.spans.0.iter().filter(|span| span.1 == place);
        own.map(|span| &span.2[..]).collect()
    }

    fn enter_run(&mut self) {
        let attributes = self.attributes(Place::RunSpan);
        if self.run.as_ref() != Some(&attributes) {
            self.leave_run();
            let _ = write!(
                self.xml,
                r#"<{}run charPrIDRef="{}"{attributes}>"#,
                self.prefix, self.shape
            );
            self.run = Some(attributes);
            self.written = true;
        }
    }

    fn enter_text(&mut self) {
        self.enter_run();
        let attributes = self.attributes(Place::TextSpan);
        if self.text.as_ref() != Some(&attributes) {
            self.leave_text();
            let _ = write!(self.xml, "<{}t{attributes}>", self.prefix);
            self.text = Some(attributes);
        }
    }

    fn leave_text(&mut self) {
        if self.text.take().is_some() {
            let _ = write!(self.xml, "</{}t>", self.prefix);
        }
    }

    fn leave_run(&mut self) {
        self.leave_text();
        if self.run.take().is_some() {
            let _ = write!(self.xml, "</{}run>", self.prefix);
        }
    }

    /// 영역의 처음이나 끝. 글이 없는 영역도 사라지지 않게, 끝날 때는 한 번이라도 연다.
    fn mark(&mut self, control: &Control, place: Place, attributes: String) {
        let Some(pair) = control.pair else { return };
        if control.source == Some(pair) {
            self.spans.0.push((pair, place, attributes));
        } else if let Some(at) = self.spans.0.iter().rposition(|span| span.0 == pair) {
            let on_run = place == Place::RunSpan;
            if on_run {
                self.enter_run()
            } else {
                self.enter_text()
            }
            self.spans.0.remove(at);
            if on_run { self.leave_run() } else { self.leave_text() }
        }
    }
}

/// 컨트롤이나 탭과 그것이 놓인 글자 자리를 받아, 원본의 자리와 옮겨 적을 글을 준다. 원본이 없으면 `None`이다.
pub type Fragments<'a> = &'a mut dyn FnMut(&Inline, usize) -> Option<(InlineSourceRef, String)>;

fn write_runs(paragraph: &Paragraph, fragment: Fragments<'_>, prefix: &str, open: &mut OpenSpans, out: &mut Written) {
    let mut inlines = paragraph.inlines().iter();
    let mut runs = Runs {
        xml: &mut out.xml,
        prefix,
        spans: open,
        shape: 0,
        run: None,
        text: None,
        written: false,
    };
    for (index, run) in paragraph.shapes().iter().enumerate() {
        let next = paragraph.shapes().get(index + 1);
        let end = next.map_or(paragraph.len(), |next| next.start);
        runs.leave_run();
        (runs.shape, runs.written) = (run.shape.0, false);
        let units = &paragraph.units()[run.start..end];
        let mut at = 0;
        while at < units.len() {
            let plain = units[at..].iter().take_while(|unit| !is_special(**unit)).count();
            if plain > 0 {
                runs.enter_text();
                escape_text(&String::from_utf16_lossy(&units[at..at + plain]), runs.xml);
                at += plain;
                continue;
            }
            let unit = units[at];
            at += 1;
            let element = match unit {
                LINE_BREAK => Some("lineBreak"),
                NO_BREAK_SPACE => Some("nbSpace"),
                FIXED_SPACE => Some("fwSpace"),
                HYPHEN => Some("hypen"),
                _ => None,
            };
            if let Some(name) = element {
                runs.enter_text();
                let _ = write!(runs.xml, "<{prefix}{name}/>");
                continue;
            }
            let inline = inlines.next();
            let own = inline.and_then(|inline| fragment(inline, run.start + at - 1));
            match inline {
                Some(Inline::Tab(tab)) => {
                    runs.enter_text();
                    let (width, leader, kind) = (tab.width.0, tab.leader, tab.kind);
                    match own {
                        Some((_, own)) => runs.xml.push_str(&own),
                        None => {
                            _ = write!(
                                runs.xml,
                                r#"<{prefix}tab width="{width}" leader="{leader}" type="{kind}"/>"#
                            )
                        }
                    }
                }
                Some(Inline::Control(control)) => match own {
                    Some((InlineSourceRef(place), own)) => match place {
                        Place::RunSpan | Place::TextSpan => runs.mark(control, place, own),
                        Place::Text => {
                            runs.enter_text();
                            runs.xml.push_str(&own);
                        }
                        Place::Run | Place::Ctrl => {
                            runs.enter_run();
                            runs.leave_text();
                            if place == Place::Ctrl {
                                let _ = write!(runs.xml, "<{prefix}ctrl>{own}</{prefix}ctrl>");
                            } else {
                                runs.xml.push_str(&own);
                            }
                        }
                    },
                    None => {
                        out.dropped = true;
                        out.lost.push(format!("원본이 없는 컨트롤 {:?}", control.kind));
                    }
                },
                None => {}
            }
        }
        // 글자가 없는 모양도 문단 끝 표시의 모양이라 빈 `run`으로 남긴다.
        if !runs.written {
            runs.enter_run();
        }
    }
    runs.leave_run();
}

fn is_special(unit: u16) -> bool {
    matches!(unit, OBJECT | TAB | LINE_BREAK | NO_BREAK_SPACE | FIXED_SPACE | HYPHEN)
}

fn lines_xml(paragraph: &Paragraph, lines: Option<&[Line]>, prefix: &str) -> String {
    let Some(lines) = lines else { return String::new() };
    let positions = cell_positions(paragraph);
    let mut out = format!("<{prefix}linesegarray>");
    for line in lines {
        let _ = write!(
            out,
            r#"<{prefix}lineseg textpos="{}" vertpos="{}" vertsize="{}" textheight="{}" baseline="{}" spacing="{}" horzpos="{}" horzsize="{}" flags="{}"/>"#,
            positions[line.start.min(paragraph.len())],
            line.top.0,
            line.height.0,
            line.text_height.0,
            line.baseline.0,
            line.spacing.0,
            line.left.0,
            line.width.0,
            line.flags
        );
    }
    let _ = write!(out, "</{prefix}linesegarray>");
    out
}
