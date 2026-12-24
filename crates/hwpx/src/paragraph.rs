use crate::xml::{Element, Node, escape_text, with_attribute};
use doocom_geom::unit::HwpUnit;
use doocom_model::{
    paragraph::{
        Breaks, Control, ControlKind, FIXED_SPACE, HYPHEN, Inline, LINE_BREAK, NO_BREAK_SPACE, OBJECT, Paragraph, TAB,
        Tab,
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
}

/// 컨트롤 하나의 원본
#[derive(Debug)]
pub struct InlineSource {
    pub range: Range<usize>,
    pub name: String,
    place: Place,
}

/// 컨트롤이 `run` 안에서 놓이는 자리
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Run,
    /// `<hp:ctrl>` 안
    Ctrl,
    /// `<hp:t>` 안. 글의 흐름을 끊지 않는다.
    Text,
}

pub type InlineSources = HashMap<SourceToken, InlineSource>;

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

struct Building<'a> {
    paragraph: Paragraph,
    shape: CharShapeId,
    tokens: &'a mut SourceTokens,
    inlines: &'a mut InlineSources,
    open: &'a mut OpenPairs,
}

/// 아직 끝나지 않은 짝의 시작. 짝은 문단을 넘기도 하므로 구역 하나를 읽는 동안 들고 있다.
#[derive(Default)]
pub struct OpenPairs(Vec<(&'static str, Option<String>, SourceToken)>);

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

impl Building<'_> {
    fn text(&mut self, text: &str) {
        let end = self.paragraph.len();
        self.paragraph.insert_text(end, text, Some(self.shape));
    }

    fn inline(&mut self, inline: Inline) {
        let end = self.paragraph.len();
        self.paragraph.insert_inline(end, inline, Some(self.shape));
    }

    fn control(&mut self, element: &Element, place: Place) {
        let token = self.tokens.issue();
        self.inlines.insert(
            token,
            InlineSource {
                range: element.range.clone(),
                name: element.name.clone(),
                place,
            },
        );
        let pair = self.open.pair(element, token);
        self.inline(Inline::Control(Arc::new(Control {
            kind: kind(&element.name),
            pair,
            source: Some(token),
        })));
    }

    fn run(&mut self, run: &Element) {
        for element in run.elements() {
            match element.name.as_str() {
                "t" => self.text_run(element),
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
                "tab" => self.inline(Inline::Tab(Tab {
                    width: HwpUnit(element.number("width")),
                    leader: element.number("leader"),
                    kind: element.number("type"),
                    source: None,
                })),
                _ => self.control(element, Place::Text),
            }
        }
    }
}

pub fn read(
    element: &Element,
    tokens: &mut SourceTokens,
    inlines: &mut InlineSources,
    open: &mut OpenPairs,
) -> ParagraphSource {
    let runs: Vec<&Element> = element.elements().filter(|e| e.name == "run").collect();
    let shape = |run: &&Element| CharShapeId(run.number("charPrIDRef"));
    let paragraph = Paragraph::new(
        ParaShapeId(element.number("paraPrIDRef")),
        StyleId(element.number("styleIDRef")),
        runs.first().map_or(CharShapeId(0), shape),
    );
    let mut building = Building {
        paragraph,
        shape: CharShapeId(0),
        tokens,
        inlines,
        open,
    };
    for run in &runs {
        building.shape = shape(run);
        building.run(run);
    }
    let mut paragraph = building.paragraph;
    // 마지막 run의 모양이 문단 끝 표시의 모양이다. 빈 run도 이 때문에 있다.
    if let Some(last) = runs.last() {
        paragraph.set_end_shape(shape(last));
    }
    paragraph.breaks = Breaks {
        page: element.flag("pageBreak"),
        column: element.flag("columnBreak"),
        ..Breaks::default()
    };
    paragraph.source = Some(tokens.issue());

    let mut unmovable = vec![];
    for run in &runs {
        let unknown = run.attributes.iter().filter(|(name, _)| name != "charPrIDRef");
        unmovable.extend(unknown.map(|(name, value)| format!("run의 {name}=\"{value}\"")));
        let texts = run.elements().filter(|e| e.name == "t");
        unmovable.extend(
            texts
                .flat_map(|t| &t.attributes)
                .map(|(name, value)| format!("t의 {name}=\"{value}\"")),
        );
    }
    let known = |name: &str| name == "run" || name == "linesegarray";
    let lines = element.child("linesegarray");
    ParagraphSource {
        lines: lines.and_then(|lines| read_lines(lines, &paragraph)),
        paragraph: Arc::new(paragraph),
        range: element.range.clone(),
        open: element.open.clone(),
        lines_range: lines.map(|lines| lines.range.clone()),
        unmovable,
        extras: element
            .elements()
            .filter(|e| !known(&e.name))
            .map(|e| e.range.clone())
            .collect(),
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
}

/// 본문의 뜻이 바뀐 문단. `text`는 이 문단이 온 구역의 원본이다.
pub fn rewrite(
    paragraph: &Paragraph,
    lines: Option<&[Line]>,
    source: Option<(&ParagraphSource, &str)>,
    fragment: &dyn Fn(SourceToken) -> Option<(InlineSourceRef, String)>,
    prefix: &str,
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
    write_runs(paragraph, fragment, prefix, &mut out);
    if let Some((source, text)) = source {
        source
            .extras
            .iter()
            .for_each(|extra| out.xml.push_str(&text[extra.clone()]));
    }
    out.xml.push_str(&lines_xml(paragraph, lines, prefix));
    let _ = write!(out.xml, "</{prefix}p>");
    out
}

/// 글은 그대로이고 줄 배치만 달라진 문단
pub fn replace_lines(source: &ParagraphSource, text: &str, lines: Option<&[Line]>, prefix: &str) -> String {
    let xml = lines_xml(&source.paragraph, lines, prefix);
    let whole = &text[source.range.clone()];
    let local = |at: usize| at - source.range.start;
    match &source.lines_range {
        Some(old) => format!("{}{xml}{}", &whole[..local(old.start)], &whole[local(old.end)..]),
        None => match whole.rfind("</") {
            Some(close) => format!("{}{xml}{}", &whole[..close], &whole[close..]),
            None => format!("{}>{xml}</{prefix}p>", whole.trim_end_matches("/>")),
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
    pub fn place(&self) -> InlineSourceRef {
        InlineSourceRef(self.place)
    }
}

fn write_runs(
    paragraph: &Paragraph,
    fragment: &dyn Fn(SourceToken) -> Option<(InlineSourceRef, String)>,
    prefix: &str,
    out: &mut Written,
) {
    let mut inlines = paragraph.inlines().iter();
    for (index, run) in paragraph.shapes().iter().enumerate() {
        let end = paragraph
            .shapes()
            .get(index + 1)
            .map_or(paragraph.len(), |next| next.start);
        let _ = write!(out.xml, r#"<{prefix}run charPrIDRef="{}">"#, run.shape.0);
        let mut in_text = false;
        let mut text_mode = |on: bool, xml: &mut String| {
            if on != in_text {
                let _ = write!(xml, "<{}{prefix}t>", if on { "" } else { "/" });
                in_text = on;
            }
        };
        let units = &paragraph.units()[run.start..end];
        let mut at = 0;
        while at < units.len() {
            let plain = units[at..].iter().take_while(|unit| !is_special(**unit)).count();
            if plain > 0 {
                text_mode(true, &mut out.xml);
                escape_text(&String::from_utf16_lossy(&units[at..at + plain]), &mut out.xml);
                at += plain;
                continue;
            }
            let unit = units[at];
            at += 1;
            if unit != OBJECT {
                text_mode(true, &mut out.xml);
            }
            match unit {
                LINE_BREAK => _ = write!(out.xml, "<{prefix}lineBreak/>"),
                NO_BREAK_SPACE => _ = write!(out.xml, "<{prefix}nbSpace/>"),
                FIXED_SPACE => _ = write!(out.xml, "<{prefix}fwSpace/>"),
                HYPHEN => _ = write!(out.xml, "<{prefix}hypen/>"),
                _ => match inlines.next() {
                    Some(Inline::Tab(tab)) => {
                        let (width, leader, kind) = (tab.width.0, tab.leader, tab.kind);
                        let _ = write!(
                            out.xml,
                            r#"<{prefix}tab width="{width}" leader="{leader}" type="{kind}"/>"#
                        );
                    }
                    Some(Inline::Control(control)) => match control.source.and_then(fragment) {
                        Some((InlineSourceRef(place), xml)) => {
                            text_mode(place == Place::Text, &mut out.xml);
                            match place {
                                Place::Ctrl => _ = write!(out.xml, "<{prefix}ctrl>{xml}</{prefix}ctrl>"),
                                Place::Run | Place::Text => out.xml.push_str(&xml),
                            }
                        }
                        None => out.lost.push(format!("원본이 없는 컨트롤 {:?}", control.kind)),
                    },
                    None => {}
                },
            }
        }
        text_mode(false, &mut out.xml);
        let _ = write!(out.xml, "</{prefix}run>");
    }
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
