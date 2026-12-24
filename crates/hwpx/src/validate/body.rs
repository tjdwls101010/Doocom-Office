//! 본문과 바탕쪽: 문단과 줄 정보, 문단 목록, 표, 구역 정의

use super::{
    Known,
    header::{border, counts, number},
};
use crate::xml::{Element, Node};
use doocom_model::validate::{CellPlace, Findings, tiling_problem};

const MASTER_PAGES: [&str; 5] = ["BOTH", "EVEN", "ODD", "LAST_PAGE", "OPTIONAL_PAGE"];
/// 크기와 행렬을 갖는 그리기 개체. 차트의 새 갈래에는 그것이 없다.
const SHAPES: [&str; 10] = [
    "pic",
    "container",
    "ole",
    "line",
    "rect",
    "ellipse",
    "arc",
    "polygon",
    "curve",
    "connectLine",
];
/// 겹친 글자의 모양을 정하지 않았다는 표시
const NO_SHAPE: u32 = u32::MAX;

pub fn check(part: &str, root: &Element, known: &Known, findings: &mut Findings) {
    let mut checking = Checking {
        part,
        known,
        findings,
        paragraphs: 0,
    };
    if root.name == "sec" {
        checking.section(root);
        checking.list(root);
    } else {
        let is_known = |name: &&str| root.attribute("type") == Some(name);
        let numbers = ["pageNumber", "pageDuplicate", "pageFront"].map(|name| number(root, name));
        let ok = MASTER_PAGES.iter().any(is_known) && numbers.iter().all(Option::is_some);
        checking.report(ok, "바탕쪽의 갈래", || {
            format!("{:?}, {numbers:?}", root.attribute("type"))
        });
        let found = root.child("subList").is_some();
        checking.report(found, "문단의 목록", || "바탕쪽에 <subList>가 없다".into());
        checking.stray(root);
    }
    for element in root.descendants() {
        checking.element(element);
    }
}

/// 그림이 목차의 항목을 가리키는가. 비워 둔 것은 그림을 정하지 않은 것이지만, 속성은 있어야 한다.
pub fn image(place: &str, element: &Element, known: &Known, findings: &mut Findings) {
    let id = element.attribute("binaryItemIDRef");
    let needed = matches!(&element.name[..], "img" | "ole");
    let ok = id.map_or(!needed, |id| id.is_empty() || known.items.contains_key(id));
    findings.check(ok, "가리키는 그림", place, || {
        format!("<{}>이 {id:?}를 가리킨다", element.name)
    });
}

struct Checking<'a> {
    part: &'a str,
    known: &'a Known,
    findings: &'a mut Findings,
    /// 지금까지 본 문단의 수. 찾아갈 자리로 적는다.
    paragraphs: usize,
}

impl Checking<'_> {
    fn report(&mut self, ok: bool, rule: &'static str, detail: impl FnOnce() -> String) -> bool {
        if ok {
            return true;
        }
        let place = format!("{}의 {}번째 문단", self.part, self.paragraphs);
        self.findings.check(false, rule, &place, detail)
    }

    fn refers(&mut self, rule: &'static str, table: &str, id: Option<u32>) {
        self.report(self.known.has(table, id), rule, || format!("{table} {id:?}"));
    }

    fn section(&mut self, root: &Element) {
        let first = root.elements().next();
        let inside = |name: &str| {
            let runs = first
                .into_iter()
                .flat_map(Element::elements)
                .flat_map(Element::elements);
            let own = runs.flat_map(|own| std::iter::once(own).chain(own.elements()));
            own.filter(|own| own.name == name).count()
        };
        let (sections, columns) = (inside("secPr"), inside("colPr"));
        self.report(sections > 0 && columns > 0, "첫 문단의 구역 정의", || {
            format!("구역 정의 {sections}개, 단 정의 {columns}개")
        });
    }

    fn element(&mut self, element: &Element) {
        counts(self.part, element, self.findings);
        let bordered = matches!(&element.name[..], "tbl" | "tc" | "cellzone" | "pageBorderFill");
        if bordered || element.attribute("borderFillIDRef").is_some() {
            border(self.part, element, self.known, self.findings);
        }
        image(self.part, element, self.known, self.findings);
        if element.attribute("charStyleIDRef").is_some() {
            self.refers("가리키는 글자 스타일", "style", number(element, "charStyleIDRef"));
        }
        if element.name != "subList" {
            self.stray(element);
        }
        match &element.name[..] {
            "subList" => self.list(element),
            "tbl" => self.table(element),
            "secPr" => self.section_definition(element),
            "autoNum" => {
                let found = element.child("autoNumFormat").is_some();
                self.report(found, "번호의 꼴", || "<autoNum>에 꼴이 없다".into());
            }
            "chart" => {
                let name = element.attribute("chartIDRef");
                let ok = name.is_some_and(|name| self.known.parts.contains(name));
                self.report(ok, "가리키는 차트", || format!("{name:?}의 파트가 없다"));
            }
            "masterPage" => {
                let id = element.attribute("idRef").unwrap_or_default();
                let part = self.known.items.get(id);
                let ok = part.is_some_and(|part| part.starts_with("Contents/masterpage"));
                self.report(ok, "가리키는 바탕쪽", || format!("{id}가 목차에 없다"));
            }
            "compose" => {
                for own in element.elements().filter(|own| own.name == "charPr") {
                    let id = number(own, "prIDRef");
                    if id != Some(NO_SHAPE) {
                        self.refers("가리키는 글자 모양", "charPr", id);
                    }
                }
            }
            _ => {}
        }
    }

    /// 문단은 구역과 `subList`에만 바로 든다. 다른 곳의 문단은 `list`가 보지 못한다.
    fn stray(&mut self, element: &Element) {
        let found = element.elements().any(|own| own.name == "p");
        self.report(!found, "문단의 목록", || {
            format!("<{}>에 <subList> 없이 문단이 있다", element.name)
        });
    }

    fn list(&mut self, list: &Element) {
        let whole = list.elements().next().is_some() && list.elements().all(|own| own.name == "p");
        self.report(whole, "문단의 목록", || {
            format!("<{}>이 비었거나 문단이 아닌 것이 있다", list.name)
        });
        // 필드는 문단을 넘지만 목록을 넘지는 않는다. 끝나지 않은 필드는 한글이 저장한 문서에도 있다.
        let mut fields = vec![];
        for paragraph in list.elements().filter(|own| own.name == "p") {
            self.paragraph(paragraph, &mut fields);
        }
    }

    fn paragraph<'a>(&mut self, paragraph: &'a Element, fields: &mut Vec<Option<&'a str>>) {
        const ATTRIBUTES: [&str; 6] = ["id", "paraPrIDRef", "styleIDRef", "pageBreak", "columnBreak", "merged"];
        self.paragraphs += 1;
        let missing = ATTRIBUTES.iter().find(|name| paragraph.attribute(name).is_none());
        self.report(missing.is_none(), "문단의 속성", || {
            format!("{}가 없다", missing.map_or("", |name| name))
        });
        self.refers("가리키는 문단 모양", "paraPr", number(paragraph, "paraPrIDRef"));
        self.refers("가리키는 스타일", "style", number(paragraph, "styleIDRef"));
        // 줄 정보는 있으면 맨 뒤에 하나다.
        let mut before = paragraph.elements().map(|own| own.name.as_str()).collect::<Vec<_>>();
        before.pop_if(|last| *last == "linesegarray");
        let ok = before.iter().all(|name| *name == "run");
        self.report(ok, "문단의 자식", || format!("줄 정보 앞에 {before:?}"));
        let mut text = Text::default();
        for run in paragraph.elements().filter(|own| own.name == "run") {
            self.refers("가리키는 글자 모양", "charPr", number(run, "charPrIDRef"));
            for own in run.elements() {
                match &own.name[..] {
                    "t" => text.read(own),
                    "ctrl" => self.control(own, &mut text, fields),
                    _ => {
                        self.object(own);
                        text.cells(8);
                    }
                }
            }
        }
        self.report(!text.has_control, "글의 제어 문자", || {
            "XML 요소로 적어야 할 글자가 그대로 있다".into()
        });
        for lines in paragraph.elements().filter(|own| own.name == "linesegarray") {
            self.lines(lines, &text);
        }
    }

    /// `run`에 바로 놓인 개체. 갈래(`switch`)면 갈래마다의 개체를 본다.
    fn object(&mut self, own: &Element) {
        let branches = own.elements().flat_map(Element::elements);
        let objects = if own.name == "switch" {
            branches.collect()
        } else {
            vec![own]
        };
        for own in objects {
            if matches!(&own.name[..], "tbl" | "equation" | "chart") {
                self.frame(own, true);
            } else if SHAPES.contains(&&own.name[..]) {
                self.shape(own, 0);
            }
        }
    }

    fn frame(&mut self, own: &Element, is_outermost: bool) {
        let found = ["sz", "pos", "outMargin"].map(|name| own.child(name).is_some());
        self.report(found == [is_outermost; 3], "개체의 틀", || {
            format!("<{}>에 크기·자리·바깥 여백이 있는가: {found:?}", own.name)
        });
    }

    /// `depth`는 이것을 품은 묶음의 수다.
    fn shape(&mut self, own: &Element, depth: u32) {
        const PARTS: [&str; 6] = ["offset", "orgSz", "curSz", "flip", "rotationInfo", "renderingInfo"];
        self.frame(own, depth == 0);
        let level = number(own, "groupLevel");
        self.report(level == Some(depth), "묶음의 깊이", || {
            format!("묶음 {depth}겹 안의 <{}>에 {level:?}라 적혀 있다", own.name)
        });
        let missing = PARTS.iter().find(|name| own.child(name).is_none());
        let matrices = own.child("renderingInfo").into_iter().flat_map(Element::elements);
        let matrices: Vec<&str> = matrices.map(|own| own.name.as_str()).collect();
        let pairs = matrices.get(1..).unwrap_or_default();
        let paired = !pairs.is_empty() && pairs.chunks(2).all(|pair| pair == ["scaMatrix", "rotMatrix"]);
        let ok = missing.is_none() && matrices.first() == Some(&"transMatrix") && paired;
        self.report(ok, "개체의 자식", || {
            format!("<{}>에 없는 것 {missing:?}, 행렬 {matrices:?}", own.name)
        });
        for child in own.elements().filter(|own| SHAPES.contains(&&own.name[..])) {
            self.shape(child, depth + 1);
        }
    }

    fn control<'a>(&mut self, control: &'a Element, text: &mut Text, fields: &mut Vec<Option<&'a str>>) {
        let count = control.elements().count();
        self.report(count == 1, "ctrl에 든 컨트롤", || format!("{count}개"));
        for own in control.elements() {
            text.cells(8);
            if own.name == "fieldBegin" {
                fields.push(own.attribute("id"));
            } else if own.name == "fieldEnd" {
                let id = own.attribute("beginIDRef");
                let at = id.and_then(|_| fields.iter().rposition(|open| *open == id));
                self.report(at.is_some(), "필드의 끝", || {
                    format!("시작하지 않은 필드 {id:?}가 끝난다")
                });
                at.map(|at| fields.remove(at));
            }
        }
    }

    fn lines(&mut self, lines: &Element, text: &Text) {
        const ATTRIBUTES: [&str; 9] = [
            "textpos",
            "vertpos",
            "vertsize",
            "textheight",
            "baseline",
            "spacing",
            "horzpos",
            "horzsize",
            "flags",
        ];
        let is_number = |value: Option<&str>| value.is_some_and(|value| value.parse::<i64>().is_ok());
        let whole =
            |line: &Element| line.name == "lineseg" && ATTRIBUTES.iter().all(|name| is_number(line.attribute(name)));
        let starts: Vec<Option<u32>> = lines.elements().map(|line| number(line, "textpos")).collect();
        // 한 자리에서 시작하는 줄이 둘이거나 글이 끝난 뒤에서 시작하는 줄이 남은 문서가 있다.
        let ok = starts.first() == Some(&Some(0)) && starts.is_sorted() && lines.elements().all(whole);
        let split = starts
            .iter()
            .flatten()
            .find(|start| text.inside.binary_search(&(**start as usize)).is_ok());
        self.report(ok && split.is_none(), "줄 정보", || {
            format!("시작 {starts:?}, 글자 {}", text.length)
        });
    }

    fn section_definition(&mut self, element: &Element) {
        const SETTINGS: [&str; 4] = ["pagePr", "footNotePr", "endNotePr", "pageBorderFill"];
        let own: Vec<&Element> = element
            .elements()
            .filter(|own| SETTINGS.contains(&&own.name[..]))
            .collect();
        let kinds: Vec<&str> = own
            .iter()
            .map(|own| own.attribute("type").unwrap_or(&own.name))
            .collect();
        let ok = kinds == ["pagePr", "footNotePr", "endNotePr", "BOTH", "EVEN", "ODD"];
        self.report(ok, "구역 정의의 자식", || format!("{kinds:?}"));
        for (attribute, table) in [("outlineShapeIDRef", "numbering"), ("memoShapeIDRef", "memoPr")] {
            let id = number(element, attribute);
            if id != Some(0) {
                self.refers("구역이 가리키는 번호와 메모", table, id);
            }
        }
    }

    fn table(&mut self, table: &Element) {
        let [Some(rows), Some(columns)] = ["rowCnt", "colCnt"].map(|name| number(table, name)) else {
            self.report(false, "표의 줄 수", || "rowCnt나 colCnt가 없다".into());
            return;
        };
        let lines: Vec<&Element> = table.elements().filter(|own| own.name == "tr").collect();
        self.report(lines.len() == rows as usize && rows > 0, "표의 줄 수", || {
            format!("rowCnt가 {rows}인데 줄은 {}개다", lines.len())
        });
        let mut cells = vec![];
        for (index, line) in lines.iter().enumerate() {
            for cell in line.elements() {
                let place = cell_place(cell).filter(|place| place.row == index);
                let Some(place) = place else {
                    self.report(false, "칸의 자식", || {
                        format!(
                            "{index}번째 줄의 <{}>에 자리·합침·크기·여백·글이 없거나 다른 줄이라 적혀 있다",
                            cell.name
                        )
                    });
                    return;
                };
                cells.push(place);
            }
        }
        let (rows, columns) = (rows as usize, columns as usize);
        let problem = tiling_problem(rows, columns, &cells);
        self.report(problem.is_none(), "표를 덮는 칸", || problem.unwrap_or_default());
        for zone in table
            .elements()
            .filter(|own| own.name == "cellzoneList")
            .flat_map(Element::elements)
        {
            let ends = |from: &str, to: &str, limit: usize| {
                let (from, to) = (number(zone, from), number(zone, to));
                from.is_some() && from <= to && to.is_some_and(|to| (to as usize) < limit)
            };
            let ok = ends("startRowAddr", "endRowAddr", rows) && ends("startColAddr", "endColAddr", columns);
            self.report(ok, "표의 영역", || {
                format!("{:?}, 표는 {rows}×{columns}", zone.attributes)
            });
        }
    }
}

fn cell_place(cell: &Element) -> Option<CellPlace> {
    for name in ["subList", "cellSz", "cellMargin"] {
        cell.child(name)?;
    }
    let value = |child: &str, name: &str| number(cell.child(child)?, name).map(|value| value as usize);
    Some(CellPlace {
        row: value("cellAddr", "rowAddr")?,
        column: value("cellAddr", "colAddr")?,
        row_span: value("cellSpan", "rowSpan")?,
        column_span: value("cellSpan", "colSpan")?,
    })
}

/// 줄 위치(`textpos`)로 센 글의 길이
#[derive(Default)]
struct Text {
    length: usize,
    /// 여덟 칸짜리 컨트롤과 탭의 안쪽 칸
    inside: Vec<usize>,
    has_control: bool,
}

impl Text {
    fn cells(&mut self, count: usize) {
        self.inside.extend(self.length + 1..self.length + count);
        self.length += count;
    }

    fn read(&mut self, element: &Element) {
        for node in &element.children {
            match node {
                Node::Text(text) => {
                    self.length += text.encode_utf16().count();
                    self.has_control |= text.contains(|c: char| c < ' ');
                }
                Node::Element(own) => self.cells(match &own.name[..] {
                    "lineBreak" | "nbSpace" | "fwSpace" | "hypen" | "hyphen" => 1,
                    // 형광펜과 변경 추적 표시는 글의 한 지점을 가리킬 뿐이다.
                    "markpenBegin" | "markpenEnd" | "insertBegin" | "insertEnd" | "deleteBegin" | "deleteEnd" => 0,
                    _ => 8,
                }),
            }
        }
    }
}
