//! 개체의 내용: 그리기 개체, 그림, OLE와 차트, 묶음, 글상자의 틀, 수식

use crate::{
    header::{LINE_KINDS, Names, ResourceNames, alpha, color_or_black, fill, image, value},
    table::{self, sides},
    xml::Element,
};
use doocom_geom::{drawing::Transform, unit::HwpUnit};
use doocom_model::{
    object::{
        ArcKind, ArcRange, Arrow, ArrowKind, ArrowSize, Aspect, ControlPoint, Corner, Crop, Embedded, EmbeddedKind,
        Equation, Flip, Joint, Line, LineAlignment, LineCap, Link, Matrix, Object, Picture, Placing, Point, Rotation,
        Route, Segment, Shadow, ShadowKind, Shape, ShapeKind, Size, Step, TextBox,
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

const ARCS: &Names<ArcKind> = &[
    ("NORMAL", ArcKind::Open),
    ("PIE", ArcKind::Pie),
    ("CHORD", ArcKind::Chord),
];

const EMBEDDED_KINDS: &Names<EmbeddedKind> = &[
    ("UNKNOWN", EmbeddedKind::Unknown),
    ("EMBEDDED", EmbeddedKind::Embedded),
    ("LINK", EmbeddedKind::Link),
    ("STATIC", EmbeddedKind::Static),
    ("EQUATION", EmbeddedKind::Equation),
];

const ASPECTS: &Names<Aspect> = &[
    ("CONTENT", Aspect::Content),
    ("THUMB_NAIL", Aspect::Thumbnail),
    ("ICON", Aspect::Icon),
    ("DOC_PRINT", Aspect::Print),
];

/// 본문에 놓인 개체의 요소. 갈래(`switch`)로 적은 차트면 그 갈래 전체다. `lists`는 `Control::lists`마다 첫 문단이 시작하는 자리다.
pub fn read(element: &Element, names: &ResourceNames, lists: &[usize]) -> Option<Object> {
    if element.name == "equation" {
        return Some(Object::Equation(equation(element)));
    }
    Reader { names, lists }.component(element, 0).map(Object::Shape)
}

struct Reader<'a> {
    names: &'a ResourceNames,
    lists: &'a [usize],
}

impl Reader<'_> {
    /// 개체의 요소가 아니면 `None`이다. `depth`는 이것을 품은 묶음의 수다.
    fn component(&self, element: &Element, depth: usize) -> Option<Shape> {
        let kind = match element.name.as_str() {
            "switch" => return self.chart(element, depth),
            "chart" => Some(ShapeKind::Embedded(Box::new(Embedded {
                chart: element.attribute("chartIDRef").and_then(|name| self.names.id(name)),
                ..Embedded::default()
            }))),
            "container" if depth < DEEPEST => {
                let children = element.elements().filter_map(|own| self.component(own, depth + 1));
                Some(ShapeKind::Group(children.collect()))
            }
            "pic" => Some(ShapeKind::Picture(Box::new(self.picture(element)))),
            "ole" => Some(ShapeKind::Embedded(Box::new(self.embedded(element)))),
            "line" => Some(ShapeKind::Line {
                start: point(element, "startPt"),
                end: point(element, "endPt"),
                reversed: element.flag("isReverseHV"),
            }),
            "connectLine" => Some(connector(element)),
            "rect" => Some(ShapeKind::Rectangle {
                corners: corners(element),
                roundness: element.number("ratio"),
            }),
            "ellipse" => Some(ShapeKind::Ellipse {
                center: point(element, "center"),
                axes: [point(element, "ax1"), point(element, "ax2")],
                arc: element.flag("hasArcPr").then(|| ArcRange {
                    kind: value(ARCS, element, "arcType").unwrap_or_default(),
                    start: point(element, "start1"),
                    end: point(element, "end1"),
                }),
            }),
            "arc" => Some(ShapeKind::Arc {
                kind: value(ARCS, element, "type").unwrap_or_default(),
                center: point(element, "center"),
                axes: [point(element, "ax1"), point(element, "ax2")],
            }),
            "polygon" => {
                let points = element.elements().filter(|own| own.name == "pt");
                Some(ShapeKind::Polygon(points.map(|own| at(own, "x", "y")).collect()))
            }
            "curve" => curve(element),
            "container" | "textart" | "video" | "unknownObject" => None,
            _ => return None,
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
        })
    }

    /// 한글은 차트를 새 자료를 가리키는 갈래와, 옛 한글이 읽을 OLE 개체의 갈래로 적는다. 자료만 앞의 것이고 나머지는 OLE 개체와 같다.
    fn chart(&self, switch: &Element, depth: usize) -> Option<Shape> {
        let mut branches = switch.elements().filter_map(|branch| branch.elements().next());
        let mut chosen = self.component(branches.next()?, depth)?;
        let ShapeKind::Embedded(own) = &mut chosen.kind else {
            return Some(chosen);
        };
        let Some(chart) = own.chart else { return Some(chosen) };
        let old = branches.find(|own| own.name == "ole");
        let Some(mut old) = old.and_then(|own| self.component(own, depth)) else {
            return Some(chosen);
        };
        if let ShapeKind::Embedded(own) = &mut old.kind {
            own.chart = Some(chart);
        }
        Some(old)
    }

    fn picture(&self, element: &Element) -> Picture {
        let picture = element.child("img");
        let crop = element.child("imgClip").and_then(|own| {
            let side = |name: &str| own.length(name);
            Crop::new(side("left"), side("top"), side("right"), side("bottom"))
        });
        let source = element.child("imgDim").map(|own| size(own, "dimwidth", "dimheight"));
        Picture {
            image: picture.and_then(|own| image(own, self.names)),
            corners: element.child("imgRect").map(corners).unwrap_or_default(),
            crop,
            source: source.filter(|size| *size != Size::default()),
            padding: element.child("inMargin").map(sides).unwrap_or_default(),
            alpha: picture.map_or(0, alpha),
            has_effects: element
                .child("effects")
                .is_some_and(|own| own.elements().next().is_some()),
        }
    }

    fn embedded(&self, element: &Element) -> Embedded {
        let resource = element.attribute("binaryItemIDRef");
        Embedded {
            resource: resource.and_then(|name| self.names.id(name)),
            chart: None,
            extent: element
                .child("extent")
                .map_or(Size::default(), |own| size(own, "x", "y")),
            kind: value(EMBEDDED_KINDS, element, "objectType").unwrap_or_default(),
            aspect: value(ASPECTS, element, "drawAspect").unwrap_or_default(),
            linked: element.flag("hasMoniker"),
            // 0은 정하지 않은 것이고 1부터 101까지가 0%부터 100%다.
            baseline: element.number::<u8>("eqBaseLine").checked_sub(1),
        }
    }

    fn text_box(&self, element: &Element) -> TextBox {
        let list = element.child("subList");
        let first = list.and_then(|own| own.child("p")).map(|own| own.range.start);
        TextBox {
            list: self.lists.iter().position(|start| Some(*start) == first),
            margin: element.child("textMargin").map_or(TextBox::MARGIN, sides),
            width: element.length("lastWidth"),
            vertical_alignment: table::vertical_alignment(list),
            direction: table::direction(list),
            wrap: table::wrap(list),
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

fn connector(element: &Element) -> ShapeKind {
    let points = element.child("controlPoints").into_iter().flat_map(Element::elements);
    // 이름의 뒤쪽은 화살표의 수다. 화살표는 `lineShape`에도 있다.
    let route = element.attribute("type").unwrap_or_default();
    let joint = |name: &str| {
        let own = element.child(name)?;
        let link = Link {
            shape: own.number("subjectIDRef"),
            site: own.number("subjectIdx"),
        };
        Some(Joint {
            at: at(own, "x", "y"),
            to: (link.shape != 0).then_some(link),
        })
    };
    let control = |own: &Element| ControlPoint {
        at: at(own, "x", "y"),
        kind: own.number("type"),
    };
    ShapeKind::Connector {
        start: joint("startPt").unwrap_or_default(),
        end: joint("endPt").unwrap_or_default(),
        route: if route.starts_with("STROKE_") {
            Route::Bent
        } else if route.starts_with("ARC_") {
            Route::Curved
        } else {
            Route::Straight
        },
        points: points.map(control).collect(),
    }
}

/// 조각마다 처음과 끝을 적는다. 앞 조각의 끝이 다음 조각의 처음이다.
fn curve(element: &Element) -> Option<ShapeKind> {
    let mut parts = element.elements().filter(|own| own.name == "seg").peekable();
    let start = at(parts.peek()?, "x1", "y1");
    let segments = parts.map(|own| Segment {
        to: at(own, "x2", "y2"),
        curved: own.attribute("type") == Some("CURVE"),
    });
    Some(ShapeKind::Curve {
        start,
        segments: segments.collect(),
    })
}

fn equation(element: &Element) -> Equation {
    let text = |name: &str| element.attribute(name).unwrap_or_default().to_owned();
    let script = element.child("script").map(Element::own_text).unwrap_or_default();
    Equation {
        script: script.replace("\r\n", "\n").replace('\r', "\n"),
        size: element.length("baseUnit"),
        color: color_or_black(element, "textColor"),
        baseline: element.number("baseLine"),
        whole_line: element.attribute("lineMode") == Some("LINE"),
        version: text("version"),
        font: text("font"),
    }
}

fn corners(element: &Element) -> [Point; 4] {
    ["pt0", "pt1", "pt2", "pt3"].map(|name| point(element, name))
}

fn point(element: &Element, name: &str) -> Point {
    element.child(name).map_or(Point::default(), |own| at(own, "x", "y"))
}

fn at(element: &Element, x: &str, y: &str) -> Point {
    Point {
        x: element.length(x),
        y: element.length(y),
    }
}

fn size(element: &Element, width: &str, height: &str) -> Size {
    Size {
        width: element.length(width),
        height: element.length(height),
    }
}
