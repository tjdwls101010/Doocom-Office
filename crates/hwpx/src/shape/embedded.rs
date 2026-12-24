//! OLE 개체와 차트

use super::{size, write_component};
use crate::{
    frame,
    header::{Names, ResourceNames, bit, value},
    shell::{Pairs, Shell, named},
    xml::{Attributes, Element},
};
use doocom_model::{
    frame::Frame,
    object::{Aspect, Embedded, EmbeddedKind, Shape, ShapeKind, Size},
};

/// 차트의 자료를 읽을 줄 아는 한글이 고르는 갈래
const CHART_CASE: &str = "http://www.hancom.co.kr/hwpml/2016/ooxmlchart";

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

pub fn read(element: &Element, names: &ResourceNames) -> Embedded {
    if element.name == "chart" {
        return Embedded {
            chart: element.attribute("chartIDRef").and_then(|name| names.id(name)),
            ..Embedded::default()
        };
    }
    let resource = element.attribute("binaryItemIDRef");
    Embedded {
        resource: resource.and_then(|name| names.id(name)),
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

/// 한글은 차트를 새 자료를 가리키는 갈래와, 옛 한글이 읽을 OLE 개체의 갈래로 적는다. 자료만 앞의 것이고 나머지는 OLE 개체와 같다. `component`는 갈래 안의 개체를 읽는다.
pub fn read_chart(switch: &Element, component: impl Fn(&Element) -> Option<Shape>) -> Option<Shape> {
    let mut branches = switch.elements().filter_map(|branch| branch.elements().next());
    let mut chosen = component(branches.next()?)?;
    let ShapeKind::Embedded(own) = &mut chosen.kind else {
        return Some(chosen);
    };
    let Some(chart) = own.chart else { return Some(chosen) };
    let old = branches.find(|own| own.name == "ole");
    let Some(mut old) = old.and_then(component) else {
        return Some(chosen);
    };
    if let ShapeKind::Embedded(own) = &mut old.kind {
        own.chart = Some(chart);
    }
    Some(old)
}

pub fn attributes(shell: &mut Shell, own: &Embedded) -> Pairs {
    vec![
        ("objectType", named(EMBEDDED_KINDS, &own.kind, "UNKNOWN").into()),
        ("binaryItemIDRef", shell.resource(own.resource)),
        ("hasMoniker", bit(own.linked).to_string()),
        ("drawAspect", named(ASPECTS, &own.aspect, "CONTENT").into()),
        (
            "eqBaseLine",
            own.baseline.map_or(0, |own| own.saturating_add(1)).to_string(),
        ),
    ]
}

/// 두 갈래에 같은 틀과 캡션을 되풀이한다.
pub fn write_chart(shell: &mut Shell, shape: &Shape, own: &Embedded, frame: Option<&Frame>, depth: usize) {
    let mut attributes = frame::attributes(frame, shell.id, "PICTURE");
    attributes.push(("chartIDRef", shell.resource(own.chart)));
    shell.element("hp:switch", &[], |shell| {
        let case: Attributes<'_> = &[("hp:required-namespace", &CHART_CASE)];
        shell.element("hp:case", case, |shell| {
            shell.element_of("hp:chart", &attributes, |shell| {
                if let Some(frame) = frame {
                    frame::write_place(shell, frame);
                    frame::write_caption(shell, frame, 0);
                }
            });
        });
        shell.element("hp:default", &[], |shell| {
            write_component(shell, shape, frame, depth, 1)
        });
    });
}
