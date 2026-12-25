//! 개체의 내용: 모든 개체가 함께 갖는 크기·행렬·선·채우기·그림자·글상자의 틀. 종류마다의 것은 아래 모듈에 있다.

mod embedded;
mod figure;
mod picture;

use crate::{
    frame::{self, sides, write_sides},
    header::{LINE_KINDS, Names, ResourceNames, alpha, bit, color_or_black, color_text, fill, value, write_fill},
    shell::{Shell, named},
    sub_list::{self, TextFrame},
    xml::{Attributes, Element, wrapped},
};
use doocom_geom::{color::Color, drawing::Transform, unit::HwpUnit};
use doocom_model::{
    frame::Frame,
    object::{
        Arrow, ArrowKind, ArrowSize, Corner, Flip, Line, LineAlignment, LineCap, Matrix, Placing, Point, Rotation,
        Shadow, ShadowKind, Shape, ShapeKind, Size, Step, TextBox,
    },
    paragraph::DEEPEST,
    style::Fill,
};

const CAPS: &Names<LineCap> = &[("ROUND", LineCap::Round), ("FLAT", LineCap::Flat)];

const ALIGNMENTS: &Names<LineAlignment> = &[
    ("NORMAL", LineAlignment::Center),
    ("OUTER", LineAlignment::Outside),
    ("INNER", LineAlignment::Inside),
];

/// `EMPTY`가 붙어 있어도 속을 채우는지는 `headfill`과 `tailfill`이 말한다. `NORMAL`은 화살표가 없는 것이다.
const ARROWS: &Names<ArrowKind> = &[
    ("ARROW", ArrowKind::Arrow),
    ("SPEAR", ArrowKind::Spear),
    ("CONCAVE_ARROW", ArrowKind::ConcaveArrow),
    ("EMPTY_DIAMOND", ArrowKind::Diamond),
    ("EMPTY_CIRCLE", ArrowKind::Circle),
    ("EMPTY_BOX", ArrowKind::Square),
];

const ARROW_SIZES: &Names<(ArrowSize, ArrowSize)> = &[
    ("SMALL_SMALL", (ArrowSize::Small, ArrowSize::Small)),
    ("SMALL_MEDIUM", (ArrowSize::Small, ArrowSize::Medium)),
    ("SMALL_LARGE", (ArrowSize::Small, ArrowSize::Large)),
    ("MEDIUM_SMALL", (ArrowSize::Medium, ArrowSize::Small)),
    ("MEDIUM_MEDIUM", (ArrowSize::Medium, ArrowSize::Medium)),
    ("MEDIUM_LARGE", (ArrowSize::Medium, ArrowSize::Large)),
    ("LARGE_SMALL", (ArrowSize::Large, ArrowSize::Small)),
    ("LARGE_MEDIUM", (ArrowSize::Large, ArrowSize::Medium)),
    ("LARGE_LARGE", (ArrowSize::Large, ArrowSize::Large)),
];

/// `PARELLEL`은 한글이 적는 그대로다. 끝의 둘은 옛 이름이다.
const SHADOWS: &Names<ShadowKind> = &[
    ("PARELLEL_LEFTTOP", ShadowKind::Parallel(Corner::LeftTop)),
    ("PARELLEL_RIGHTTOP", ShadowKind::Parallel(Corner::RightTop)),
    ("PARELLEL_LEFTBOTTOM", ShadowKind::Parallel(Corner::LeftBottom)),
    ("PARELLEL_RIGHTBOTTOM", ShadowKind::Parallel(Corner::RightBottom)),
    ("SHEAR_LEFTTOP", ShadowKind::Shear(Corner::LeftTop)),
    ("SHEAR_RIGHTTOP", ShadowKind::Shear(Corner::RightTop)),
    ("SHEAR_LEFTBOTTOM", ShadowKind::Shear(Corner::LeftBottom)),
    ("SHEAR_RIGHTBOTTOM", ShadowKind::Shear(Corner::RightBottom)),
    ("PERS_LEFTTOP", ShadowKind::Perspective(Corner::LeftTop)),
    ("PERS_RIGHTTOP", ShadowKind::Perspective(Corner::RightTop)),
    ("PERS_LEFTBOTTOM", ShadowKind::Perspective(Corner::LeftBottom)),
    ("PERS_RIGHTBOTTOM", ShadowKind::Perspective(Corner::RightBottom)),
    ("SCALE_NARROW", ShadowKind::Smaller),
    ("SCALE_ENLARGE", ShadowKind::Larger),
    ("DROP", ShadowKind::Parallel(Corner::LeftTop)),
    ("CONTINUOUS", ShadowKind::Parallel(Corner::RightTop)),
];

/// 본문에 놓인 개체의 요소. 갈래(`switch`)로 적은 차트면 그 갈래 전체다. `lists`는 `Control::lists`마다 첫 문단이 시작하는 자리다.
pub fn read(element: &Element, names: &ResourceNames, lists: &[usize]) -> Option<Shape> {
    Reader { names, lists }.component(element, 0)
}

struct Reader<'a> {
    names: &'a ResourceNames,
    lists: &'a [usize],
}

impl Reader<'_> {
    /// 개체의 요소가 아니면 `None`이다. `depth`는 이것을 품은 묶음의 수다.
    fn component(&self, element: &Element, depth: usize) -> Option<Shape> {
        let kind = match element.name.as_str() {
            "switch" => return embedded::read_chart(element, |own| self.component(own, depth)),
            "container" if depth < DEEPEST => {
                let children = element.elements().filter_map(|own| self.component(own, depth + 1));
                Some(ShapeKind::Group(children.collect()))
            }
            "pic" => Some(ShapeKind::Picture(Box::new(picture::read(element, self.names)))),
            "ole" | "chart" => Some(ShapeKind::Embedded(Box::new(embedded::read(element, self.names)))),
            "container" | "textart" | "video" | "unknownObject" => None,
            _ => Some(figure::read(element)?),
        };
        let original = element
            .child("orgSz")
            .map_or(Size::default(), |own| size(own, "width", "height"));
        let current = element
            .child("curSz")
            .map_or(Size::default(), |own| size(own, "width", "height"));
        let placing = element.child("renderingInfo").and_then(placing).unwrap_or_default();
        // 한글은 지금 크기가 만들 때와 같은 쪽을 0으로 적는다. 0으로 줄인 것(수평선의 높이)이면 정말 0이다.
        let own = placing
            .steps()
            .last()
            .map_or(Transform::IDENTITY, |own| own.scale.transform());
        let known = |now: HwpUnit, first: HwpUnit, scale: f64| {
            let same = now == HwpUnit::ZERO && scale != 0.0;
            if same { first } else { now }
        };
        Some(Shape {
            kind: kind.unwrap_or_default(),
            id: element.number("instid"),
            original,
            current: Size {
                width: known(current.width, original.width, own.a),
                height: known(current.height, original.height, own.d),
            },
            flip: element.child("flip").map_or(Flip::default(), |own| Flip {
                horizontal: own.flag("horizontal"),
                vertical: own.flag("vertical"),
            }),
            rotation: element
                .child("rotationInfo")
                .map_or(Rotation::default(), |own| Rotation {
                    degrees: own.number("angle"),
                    center: at(own, "centerX", "centerY"),
                }),
            placing,
            line: element.child("lineShape").and_then(line),
            fill: element
                .child("fillBrush")
                .map_or(Fill::default(), |own| fill(own, self.names)),
            shadow: element.child("shadow").and_then(shadow),
            text: element.child("drawText").map(|own| self.text_box(own)),
            link: link(element),
        })
    }

    fn text_box(&self, element: &Element) -> TextBox {
        let list = element.child("subList");
        let first = list.and_then(|own| own.child("p")).map(|own| own.range.start);
        let text = sub_list::read(list);
        TextBox {
            list: self.lists.iter().position(|start| Some(*start) == first),
            margin: element.child("textMargin").map_or(TextBox::MARGIN, sides),
            width: element.length("lastWidth"),
            vertical_alignment: text.alignment,
            direction: text.direction,
            wrap: text.wrap,
        }
    }
}

/// 옮기기 다음에 늘이기와 돌리기의 짝이 바깥 묶음의 것부터 적혀 있다.
fn placing(element: &Element) -> Option<Placing> {
    let named = |name: &'static str| element.elements().filter(move |own| own.name == name).map(transform);
    let steps = named("scaMatrix").zip(named("rotMatrix")).map(|(scale, turn)| {
        Some(Step {
            scale: scale?,
            turn: turn?,
        })
    });
    let shift = named("transMatrix").next().unwrap_or(Some(Matrix::default()));
    Placing::new(shift?, steps.collect::<Option<_>>()?)
}

fn transform(element: &Element) -> Option<Matrix> {
    let of = |name: &str, missing: f64| {
        let text = element.attribute(name);
        text.and_then(|text| text.parse().ok()).unwrap_or(missing)
    };
    Matrix::new(Transform {
        a: of("e1", 1.0),
        c: of("e2", 0.0),
        tx: of("e3", 0.0),
        b: of("e4", 0.0),
        d: of("e5", 1.0),
        ty: of("e6", 0.0),
    })
}

fn line(element: &Element) -> Option<Line> {
    let arrow = |style: &str, filled: &str, size: &str| {
        let (width, length) = value(ARROW_SIZES, element, size).unwrap_or_default();
        Some(Arrow {
            kind: value(ARROWS, element, style)?,
            filled: element.flag(filled),
            width,
            length,
        })
    };
    Some(Line {
        kind: value(LINE_KINDS, element, "style")?,
        width: element.length("width").max(HwpUnit::ZERO),
        color: color_or_black(element, "color"),
        cap: value(CAPS, element, "endCap").unwrap_or_default(),
        alignment: value(ALIGNMENTS, element, "outlineStyle").unwrap_or_default(),
        start: arrow("headStyle", "headfill", "headSz"),
        end: arrow("tailStyle", "tailfill", "tailSz"),
        alpha: alpha(element),
    })
}

fn shadow(element: &Element) -> Option<Shadow> {
    Some(Shadow {
        kind: value(SHADOWS, element, "type")?,
        color: color_or_black(element, "color"),
        x: element.length("offsetX"),
        y: element.length("offsetY"),
        alpha: alpha(element),
    })
}

pub fn corners(element: &Element) -> [Point; 4] {
    ["pt0", "pt1", "pt2", "pt3"].map(|name| point(element, name))
}

pub fn point(element: &Element, name: &str) -> Point {
    element.child(name).map_or(Point::default(), |own| at(own, "x", "y"))
}

pub fn at(element: &Element, x: &str, y: &str) -> Point {
    Point {
        x: element.length(x),
        y: element.length(y),
    }
}

pub fn size(element: &Element, width: &str, height: &str) -> Size {
    Size {
        width: element.length(width),
        height: element.length(height),
    }
}

/// 개체 하나. 묶음 안의 것이면 `frame`이 없고 `depth`가 1부터다.
pub fn write(shell: &mut Shell, shape: &Shape, frame: Option<&Frame>, depth: usize) {
    match &shape.kind {
        ShapeKind::Embedded(own) if own.chart.is_some() => embedded::write_chart(shell, shape, own, frame, depth),
        _ => write_component(shell, shape, frame, depth, 0),
    }
}

/// `nth`번째 캡션 글을 쓴다.
fn write_component(shell: &mut Shell, shape: &Shape, frame: Option<&Frame>, depth: usize, nth: usize) {
    let id = if depth == 0 { shell.id } else { 0 };
    let counted = if depth == 0 { "PICTURE" } else { "NONE" };
    let mut attributes = frame::attributes(frame, id, counted);
    attributes.extend([
        ("href", shape.link.clone().unwrap_or_default()),
        ("groupLevel", depth.to_string()),
        ("instid", shape.id.to_string()),
    ]);
    let tag = match &shape.kind {
        ShapeKind::Group(_) => "hp:container",
        ShapeKind::Picture(_) => {
            attributes.push(("reverse", "0".into()));
            "hp:pic"
        }
        ShapeKind::Embedded(own) => {
            attributes.extend(embedded::attributes(shell, own));
            "hp:ole"
        }
        ShapeKind::Unknown => {
            shell.lost.push("읽지 못한 개체");
            "hp:unknownObject"
        }
        kind => {
            attributes.extend(figure::attributes(kind, shape.line.as_ref()));
            figure::tag(kind)
        }
    };
    shell.element_of(tag, &attributes, |shell| {
        write_placing(shell, shape);
        match &shape.kind {
            ShapeKind::Group(children) => children.iter().for_each(|own| write(shell, own, None, depth + 1)),
            ShapeKind::Picture(own) => picture::write(shell, own, shape.line),
            ShapeKind::Embedded(own) => {
                write_size(shell, "hc:extent", ["x", "y"], own.extent);
                write_line(shell, shape.line);
            }
            kind => {
                write_line(shell, shape.line);
                write_fill(&mut shell.writer, &shape.fill, shell.names);
                write_shadow(shell, shape.shadow);
                if let Some(text) = shape.text {
                    write_text_box(shell, text);
                }
                figure::write(shell, kind);
            }
        }
        if let Some(frame) = frame {
            frame::write_place(shell, frame);
            frame::write_caption(shell, frame, nth);
        }
    });
}

/// 한글이 모든 개체에 적는 크기와 놓는 차례
fn write_placing(shell: &mut Shell, shape: &Shape) {
    let shift = shape.placing.shift().transform();
    let whole = |length: f64| wrapped(HwpUnit(length.round() as i32));
    shell.leaf("hp:offset", &[("x", &whole(shift.tx)), ("y", &whole(shift.ty))]);
    write_size(shell, "hp:orgSz", ["width", "height"], shape.original);
    // 한글은 지금 크기가 만들 때와 같은 쪽을 0으로 적는다. 배율이 0이면 0은 정말 0이므로 크기를 그대로 적는다.
    let own = shape.placing.steps().last();
    let own = own.map_or(Transform::IDENTITY, |own| own.scale.transform());
    let known = |now: HwpUnit, first: HwpUnit, scale: f64| {
        let same = now == first && scale != 0.0;
        if same { HwpUnit::ZERO } else { now }
    };
    let current = Size {
        width: known(shape.current.width, shape.original.width, own.a),
        height: known(shape.current.height, shape.original.height, own.d),
    };
    write_size(shell, "hp:curSz", ["width", "height"], current);
    let flip: Attributes<'_> = &[
        ("horizontal", &bit(shape.flip.horizontal)),
        ("vertical", &bit(shape.flip.vertical)),
    ];
    shell.leaf("hp:flip", flip);
    // 한글은 돌린 개체 56개 가운데 49개에 0을, 돌리지 않은 것에는 대부분 1을 적는다.
    let turned = shape.rotation.degrees != 0;
    let rotation: Attributes<'_> = &[
        ("angle", &shape.rotation.degrees),
        ("centerX", &shape.rotation.center.x.0),
        ("centerY", &shape.rotation.center.y.0),
        ("rotateimage", &bit(!turned)),
    ];
    shell.leaf("hp:rotationInfo", rotation);
    shell.element("hp:renderingInfo", &[], |shell| {
        write_matrix(shell, "hc:transMatrix", shape.placing.shift());
        for step in shape.placing.steps() {
            write_matrix(shell, "hc:scaMatrix", step.scale);
            write_matrix(shell, "hc:rotMatrix", step.turn);
        }
    });
}

fn write_matrix(shell: &mut Shell, tag: &str, matrix: Matrix) {
    let Transform { a, b, c, d, tx, ty } = matrix.transform();
    let attributes: Attributes<'_> = &[("e1", &a), ("e2", &c), ("e3", &tx), ("e4", &b), ("e5", &d), ("e6", &ty)];
    shell.leaf(tag, attributes);
}

/// 선이 없으면 한글이 새 개체에 적는 값을 쓴다.
fn write_line(shell: &mut Shell, line: Option<Line>) {
    let own = line.unwrap_or(Line {
        kind: Default::default(),
        width: HwpUnit::ZERO,
        color: Color::BLACK,
        cap: LineCap::Flat,
        alignment: LineAlignment::Center,
        start: None,
        end: None,
        alpha: 0,
    });
    let kind = |arrow: Option<Arrow>| arrow.map_or("NORMAL", |own| named(ARROWS, &own.kind, "NORMAL"));
    let filled = |arrow: Option<Arrow>| bit(arrow.is_none_or(|own| own.filled));
    let size = |arrow: Option<Arrow>| {
        let own = arrow.map_or((ArrowSize::Small, ArrowSize::Small), |own| (own.width, own.length));
        named(ARROW_SIZES, &own, "SMALL_SMALL")
    };
    let attributes: Attributes<'_> = &[
        ("color", &color_text(own.color)),
        ("width", &wrapped(own.width)),
        (
            "style",
            &line.map_or("NONE", |own| named(LINE_KINDS, &own.kind, "SOLID")),
        ),
        ("endCap", &named(CAPS, &own.cap, "FLAT")),
        ("headStyle", &kind(own.start)),
        ("tailStyle", &kind(own.end)),
        ("headfill", &filled(own.start)),
        ("tailfill", &filled(own.end)),
        ("headSz", &size(own.start)),
        ("tailSz", &size(own.end)),
        ("outlineStyle", &named(ALIGNMENTS, &own.alignment, "NORMAL")),
        ("alpha", &own.alpha),
    ];
    shell.leaf("hp:lineShape", attributes);
}

fn write_shadow(shell: &mut Shell, shadow: Option<Shadow>) {
    const GRAY: Color = Color {
        red: 0xB2,
        green: 0xB2,
        blue: 0xB2,
    };
    let zero = HwpUnit::ZERO;
    let (color, x, y, alpha) = shadow.map_or((GRAY, zero, zero, 0), |own| (own.color, own.x, own.y, own.alpha));
    let attributes: Attributes<'_> = &[
        ("type", &shadow.map_or("NONE", |own| named(SHADOWS, &own.kind, "NONE"))),
        ("color", &color_text(color)),
        ("offsetX", &x.0),
        ("offsetY", &y.0),
        ("alpha", &alpha),
    ];
    shell.leaf("hp:shadow", attributes);
}

fn write_text_box(shell: &mut Shell, own: TextBox) {
    let attributes: Attributes<'_> = &[("lastWidth", &wrapped(own.width)), ("name", &""), ("editable", &0)];
    let text = TextFrame {
        alignment: own.vertical_alignment,
        wrap: own.wrap,
        direction: own.direction,
        ..TextFrame::default()
    };
    shell.element("hp:drawText", attributes, |shell| {
        shell.list(text, own.list);
        write_sides(shell, "hp:textMargin", own.margin);
    });
}

fn write_size(shell: &mut Shell, tag: &str, [width, height]: [&str; 2], size: Size) {
    shell.leaf(tag, &[(width, &wrapped(size.width)), (height, &wrapped(size.height))]);
}

fn write_point(shell: &mut Shell, tag: &str, point: Point) {
    shell.leaf(tag, &[("x", &point.x.0), ("y", &point.y.0)]);
}

/// 개체에 건 하이퍼링크의 명령 글. 묶음에는 HWP의 매개변수를 십진수로 옮긴 꼴로 적기도 한다.
pub fn link(element: &Element) -> Option<String> {
    const OBJECT: &str = "623";
    const LINK: &str = "613";
    let of = |parent: &Element, name: &str| {
        parent
            .elements()
            .find(|own| own.attribute("name") == Some(name))
            .cloned()
    };
    let own = element
        .attribute("href")
        .filter(|own| !own.is_empty())
        .map(str::to_owned);
    own.or_else(|| Some(of(&of(element.child("parameterset")?, OBJECT)?, LINK)?.own_text()))
        .filter(|own| !own.is_empty())
}

/// 모델에 담지 않는 것. 묶음 안의 개체까지 본다.
pub fn unmodeled(element: &Element) -> Vec<&'static str> {
    // 갈래로 적은 차트는 두 갈래가 같은 값을 되풀이한다.
    if element.name == "switch" {
        let first = element.elements().find_map(|branch| branch.elements().next());
        return first.map(unmodeled).unwrap_or_default();
    }
    let mut found = frame::unmodeled(element);
    if let Some(text) = element.child("drawText")
        && (text.attribute("name").is_some_and(|name| !name.is_empty()) || text.flag("editable"))
    {
        found.push("글상자의 필드 이름");
    }
    if element.name == "container" {
        let children = element.elements().filter(|own| own.child("renderingInfo").is_some());
        for child in children {
            found.extend(unmodeled(child));
            found.extend(frame::inner_description(child));
        }
    }
    found
}
