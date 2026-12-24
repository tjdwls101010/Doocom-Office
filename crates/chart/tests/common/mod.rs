//! 시험이 함께 쓰는 자. 폭은 한글 PDF의 차트 글자와 같은 비율이다(숫자 0.55, 한글 0.97).

#![allow(dead_code)]

use doocom_chart::{ChartDrawing, TextMeasure, draw};
use doocom_geom::color::Color;
use doocom_geom::drawing::*;

pub struct Ruler;

impl TextMeasure for Ruler {
    fn width(&self, text: &str, _font: &str, size: f64, _bold: bool, _italic: bool) -> f64 {
        let em: f64 = text
            .chars()
            .map(|c| match c {
                ' ' => 0.3,
                '.' => 0.25,
                '%' => 0.85,
                c if c.is_ascii() => 0.55,
                _ => 0.97,
            })
            .sum();
        em * size
    }
}

pub const BLUE: Color = rgb(97, 130, 214);
pub const ORANGE: Color = rgb(255, 132, 58);
pub const GRAY: Color = rgb(178, 178, 178);
pub const YELLOW: Color = rgb(255, 215, 0);

pub const fn rgb(red: u8, green: u8, blue: u8) -> Color {
    Color { red, green, blue }
}

pub fn render(xml: &str, width: f64, height: f64) -> ChartDrawing {
    draw(xml.as_bytes(), width, height, &Ruler).expect("그려야 한다")
}

fn walk<'a>(items: &'a [Item], out: &mut Vec<&'a Item>) {
    for item in items {
        out.push(item);
        if let Item::Group(group) = item {
            walk(&group.items, out);
        }
    }
}

pub fn all(chart: &ChartDrawing) -> Vec<&Item> {
    let mut out = Vec::new();
    walk(&chart.drawing.items, &mut out);
    out
}

/// 그린 차례대로의 글
pub fn texts(chart: &ChartDrawing) -> Vec<&Text> {
    all(chart)
        .into_iter()
        .filter_map(|item| match item {
            Item::Text(text) => Some(text),
            _ => None,
        })
        .collect()
}

pub fn words(chart: &ChartDrawing) -> Vec<&str> {
    texts(chart).into_iter().map(|text| text.text.as_str()).collect()
}

pub fn bounds(path: &Path) -> Rect {
    let mut points: Vec<Point> = Vec::new();
    for segment in &path.segments {
        match segment {
            Segment::Move(p) | Segment::Line(p) => points.push(*p),
            Segment::Curve(a, b, end) => {
                // 조절점은 곡선 밖에 있으므로 곡선 위의 점을 촘촘히 잡는다.
                let start = *points.last().expect("곡선 앞의 점");
                points.extend((1..=64).map(|i| {
                    let t = f64::from(i) / 64.0;
                    let u = 1.0 - t;
                    let mix = |p: f64, q: f64, r: f64, s: f64| {
                        u * u * u * p + 3.0 * u * u * t * q + 3.0 * u * t * t * r + t * t * t * s
                    };
                    Point {
                        x: mix(start.x, a.x, b.x, end.x),
                        y: mix(start.y, a.y, b.y, end.y),
                    }
                }));
            }
            Segment::Close => {}
        }
    }
    let fold = |pick: fn(&Point) -> f64| {
        points
            .iter()
            .map(pick)
            .fold((f64::MAX, f64::MIN), |(low, high), v| (low.min(v), high.max(v)))
    };
    let ((left, right), (top, bottom)) = (fold(|p| p.x), fold(|p| p.y));
    Rect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    }
}

/// 이 색으로 채운 도형의 테두리 상자
pub fn filled(chart: &ChartDrawing, color: Color) -> Vec<Rect> {
    all(chart)
        .into_iter()
        .filter_map(|item| match item {
            Item::Path(path) if matches!(&path.fill, Some(Fill::Solid(paint)) if paint.color == color) => {
                Some(bounds(path))
            }
            _ => None,
        })
        .collect()
}

pub fn close(actual: f64, expected: f64, within: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= within,
        "{what}: {actual:.0}이 {expected:.0}에서 {within}보다 멀다"
    );
}

pub struct Spec<'a> {
    /// `barChart`처럼 종류를 정하는 요소와 그 안의 앞쪽 요소
    pub kind: &'a str,
    pub head: &'a str,
    pub tail: &'a str,
    pub series: &'a [(&'a str, &'a [f64])],
    pub categories: &'a [&'a str],
    pub title: bool,
    /// 값축이 가로인가
    pub across: bool,
    pub axis: &'a str,
}

pub fn chart(spec: &Spec) -> String {
    let cells = |kind: &str, values: Vec<String>| {
        let points: String = values
            .iter()
            .enumerate()
            .map(|(i, value)| format!(r#"<c:pt idx="{i}"><c:v>{value}</c:v></c:pt>"#))
            .collect();
        format!(r#"<c:{kind}><c:ptCount val="{}"/>{points}</c:{kind}>"#, values.len())
    };
    let names = cells("strLit", spec.categories.iter().map(|name| name.to_string()).collect());
    let series: String = spec
        .series
        .iter()
        .enumerate()
        .map(|(i, (name, values))| {
            let values = cells("numLit", values.iter().map(f64::to_string).collect());
            format!(
                r#"<c:ser><c:idx val="{i}"/><c:order val="{i}"/><c:tx><c:v>{name}</c:v></c:tx><c:cat>{names}</c:cat><c:val>{values}</c:val></c:ser>"#
            )
        })
        .collect();
    let title = if spec.title { "<c:title/>" } else { "" };
    let (low, side) = if spec.across { ("l", "b") } else { ("b", "l") };
    let ticks = r#"<c:majorTickMark val="out"/>"#;
    let axis = if spec.axis.is_empty() {
        "<c:majorGridlines/><c:numFmt formatCode=\"General\"/>"
    } else {
        spec.axis
    };
    let kind = spec.kind;
    format!(
        r#"<?xml version="1.0"?><c:chartSpace xmlns:c="c" xmlns:a="a"><c:chart>{title}<c:plotArea><c:{kind}>{}{series}{}<c:axId val="1"/><c:axId val="2"/></c:{kind}><c:catAx><c:axId val="1"/><c:axPos val="{low}"/>{ticks}</c:catAx><c:valAx><c:axId val="2"/>{axis}<c:axPos val="{side}"/>{ticks}</c:valAx></c:plotArea><c:legend><c:legendPos val="r"/></c:legend></c:chart></c:chartSpace>"#,
        spec.head, spec.tail
    )
}

pub const FOUR: [&str; 4] = ["항목 1", "항목 2", "항목 3", "항목 4"];
pub const THREE: [(&str, &[f64]); 3] = [
    ("계열 1", &[4.3, 2.5, 3.5, 4.5]),
    ("계열 2", &[2.4, 4.4, 1.8, 2.8]),
    ("계열 3", &[2.0, 2.0, 3.0, 5.0]),
];

pub fn bars(across: bool, grouping: &str, series: &[(&str, &[f64])], title: bool) -> String {
    let direction = if across { "bar" } else { "col" };
    let head = format!(r#"<c:barDir val="{direction}"/><c:grouping val="{grouping}"/>"#);
    let axis = if grouping == "percentStacked" {
        r#"<c:majorGridlines/><c:numFmt formatCode="0%"/>"#
    } else {
        ""
    };
    chart(&Spec {
        kind: "barChart",
        head: &head,
        tail: r#"<c:gapWidth val="150"/>"#,
        series,
        categories: &FOUR[..series[0].1.len().min(4)],
        title,
        across,
        axis,
    })
}
