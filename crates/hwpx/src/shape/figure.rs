//! 그리기 개체: 선, 연결선, 네모, 타원, 호, 다각형, 곡선

use super::{at, corners, point, write_point};
use crate::{
    header::{Names, bit, value},
    shell::{Pairs, Shell, named},
    xml::{Attributes, Element},
};
use doocom_model::object::{ArcKind, ArcRange, ControlPoint, Joint, Line, Link, Point, Route, Segment, ShapeKind};

const ARCS: &Names<ArcKind> = &[
    ("NORMAL", ArcKind::Open),
    ("PIE", ArcKind::Pie),
    ("CHORD", ArcKind::Chord),
];

/// 연결선의 종류는 이름의 앞쪽이고, 뒤쪽은 화살표의 수다.
const ROUTES: &Names<Route> = &[
    ("STRAIGHT_", Route::Straight),
    ("STROKE_", Route::Bent),
    ("ARC_", Route::Curved),
];

/// 그리기 개체의 요소가 아니면 `None`이다.
pub fn read(element: &Element) -> Option<ShapeKind> {
    Some(match element.name.as_str() {
        "line" => ShapeKind::Line {
            start: point(element, "startPt"),
            end: point(element, "endPt"),
            reversed: element.flag("isReverseHV"),
        },
        "connectLine" => connector(element),
        "rect" => ShapeKind::Rectangle {
            corners: corners(element),
            roundness: element.number("ratio"),
        },
        "ellipse" => ShapeKind::Ellipse {
            center: point(element, "center"),
            axes: [point(element, "ax1"), point(element, "ax2")],
            arc: element.flag("hasArcPr").then(|| ArcRange {
                kind: value(ARCS, element, "arcType").unwrap_or_default(),
                start: point(element, "start1"),
                end: point(element, "end1"),
            }),
        },
        "arc" => ShapeKind::Arc {
            kind: value(ARCS, element, "type").unwrap_or_default(),
            center: point(element, "center"),
            axes: [point(element, "ax1"), point(element, "ax2")],
        },
        "polygon" => {
            let points = element.elements().filter(|own| own.name == "pt");
            ShapeKind::Polygon(points.map(|own| at(own, "x", "y")).collect())
        }
        "curve" => curve(element).unwrap_or_default(),
        _ => return None,
    })
}

fn connector(element: &Element) -> ShapeKind {
    let points = element.child("controlPoints").into_iter().flat_map(Element::elements);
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
        route: ROUTES
            .iter()
            .find(|(name, _)| route.starts_with(name))
            .map_or(Route::Straight, |(_, route)| *route),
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

pub fn tag(kind: &ShapeKind) -> &'static str {
    match kind {
        ShapeKind::Line { .. } => "hp:line",
        ShapeKind::Connector { .. } => "hp:connectLine",
        ShapeKind::Rectangle { .. } => "hp:rect",
        ShapeKind::Ellipse { .. } => "hp:ellipse",
        ShapeKind::Arc { .. } => "hp:arc",
        ShapeKind::Polygon(_) => "hp:polygon",
        ShapeKind::Curve { .. } => "hp:curve",
        ShapeKind::Picture(_) | ShapeKind::Embedded(_) | ShapeKind::Group(_) | ShapeKind::Unknown => "hp:unknownObject",
    }
}

/// 이 종류에만 있는 속성
pub fn attributes(kind: &ShapeKind, line: Option<&Line>) -> Pairs {
    match kind {
        ShapeKind::Line { reversed, .. } => vec![("isReverseHV", bit(*reversed).to_string())],
        ShapeKind::Connector { route, .. } => {
            let arrows = line.map_or(0, |own| u8::from(own.start.is_some()) + u8::from(own.end.is_some()));
            let arrows = ["NOARROW", "ONEWAY", "BOTH"][usize::from(arrows)];
            vec![("type", format!("{}{arrows}", named(ROUTES, route, "STRAIGHT_")))]
        }
        ShapeKind::Rectangle { roundness, .. } => vec![("ratio", roundness.to_string())],
        ShapeKind::Ellipse { arc, .. } => vec![
            ("intervalDirty", "0".into()),
            ("hasArcPr", bit(arc.is_some()).to_string()),
            ("arcType", named(ARCS, &arc.unwrap_or_default().kind, "NORMAL").into()),
        ],
        ShapeKind::Arc { kind, .. } => vec![("type", named(ARCS, kind, "NORMAL").into())],
        _ => vec![],
    }
}

/// 도형의 점들
pub fn write(shell: &mut Shell, kind: &ShapeKind) {
    let mut points = |own: &[(&str, Point)]| own.iter().for_each(|(name, at)| write_point(shell, name, *at));
    match kind {
        ShapeKind::Line { start, end, .. } => points(&[("hc:startPt", *start), ("hc:endPt", *end)]),
        ShapeKind::Connector { start, end, points, .. } => {
            write_joint(shell, "hp:startPt", *start);
            write_joint(shell, "hp:endPt", *end);
            shell.element("hp:controlPoints", &[], |shell| {
                for ControlPoint { at, kind } in points {
                    shell.leaf("hp:point", &[("x", &at.x.0), ("y", &at.y.0), ("type", kind)]);
                }
            });
        }
        ShapeKind::Rectangle { corners, .. } => write_corners(shell, corners),
        ShapeKind::Ellipse { center, axes, arc } => {
            // 한글은 호가 아니어도 네 점을 적는다. 뒤의 둘은 뜻이 드러나지 않아 앞의 것과 같게 둔다.
            let arc = arc.unwrap_or_default();
            points(&[
                ("hc:center", *center),
                ("hc:ax1", axes[0]),
                ("hc:ax2", axes[1]),
                ("hc:start1", arc.start),
                ("hc:end1", arc.end),
                ("hc:start2", arc.start),
                ("hc:end2", arc.end),
            ]);
        }
        ShapeKind::Arc { center, axes, .. } => {
            points(&[("hc:center", *center), ("hc:ax1", axes[0]), ("hc:ax2", axes[1])]);
        }
        ShapeKind::Polygon(own) => own.iter().for_each(|at| write_point(shell, "hc:pt", *at)),
        ShapeKind::Curve { start, segments } => {
            let mut from = *start;
            for Segment { to, curved } in segments {
                let attributes: Attributes<'_> = &[
                    ("type", if *curved { &"CURVE" } else { &"LINE" }),
                    ("x1", &from.x.0),
                    ("y1", &from.y.0),
                    ("x2", &to.x.0),
                    ("y2", &to.y.0),
                ];
                shell.leaf("hp:seg", attributes);
                from = *to;
            }
        }
        ShapeKind::Picture(_) | ShapeKind::Embedded(_) | ShapeKind::Group(_) | ShapeKind::Unknown => {}
    }
}

pub fn write_corners(shell: &mut Shell, corners: &[Point; 4]) {
    let names = ["hc:pt0", "hc:pt1", "hc:pt2", "hc:pt3"];
    names
        .iter()
        .zip(corners)
        .for_each(|(name, at)| write_point(shell, name, *at));
}

fn write_joint(shell: &mut Shell, tag: &str, joint: Joint) {
    let link = joint.to.unwrap_or_default();
    let attributes: Attributes<'_> = &[
        ("x", &joint.at.x.0),
        ("y", &joint.at.y.0),
        ("subjectIDRef", &link.shape),
        ("subjectIdx", &link.site),
    ];
    shell.leaf(tag, attributes);
}
