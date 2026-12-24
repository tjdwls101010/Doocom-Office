//! 그러데이션과 무늬 채우기. 실제 문서에는 쓰인 것이 없어 기대값을 명세(ECMA-376 Part 1의 20.1.8)에서 가져온다. 3차원 원형의 옆면만 한글 PDF에서 잰 색이다.

mod common;

use common::*;
use doocom_chart::ChartDrawing;
use doocom_geom::drawing::*;

const W: f64 = 32250.0;
const H: f64 = 18750.0;
const RED: &str = r#"<a:srgbClr val="FF0000"/>"#;
const NAVY: &str = r#"<a:srgbClr val="000080"/>"#;

fn painted(fill: &str) -> ChartDrawing {
    let xml = bars(false, "clustered", &[("계열 1", &[4.3, 2.5])], false)
        .replace("</c:tx>", &format!("</c:tx><c:spPr>{fill}</c:spPr>"));
    render(&xml, W, H)
}

/// 단색이 아닌 채우기와 그 도형의 상자
fn fancy(chart: &ChartDrawing) -> Vec<(Fill, Rect)> {
    all(chart)
        .into_iter()
        .filter_map(|item| match item {
            Item::Path(path) => match &path.fill {
                Some(Fill::Solid(_)) | None => None,
                Some(fill) => Some((fill.clone(), bounds(path))),
            },
            _ => None,
        })
        .collect()
}

fn gradient(direction: &str) -> (Gradient, Rect) {
    let fill = format!(
        r#"<a:gradFill><a:gsLst><a:gs pos="100000">{NAVY}</a:gs><a:gs pos="0">{RED}</a:gs><a:gs pos="25000"><a:srgbClr val="00FF00"><a:alpha val="50000"/></a:srgbClr></a:gs></a:gsLst>{direction}</a:gradFill>"#
    );
    let drawn = painted(&fill);
    assert_eq!(drawn.omitted, []);
    match fancy(&drawn).into_iter().next().expect("그러데이션") {
        (Fill::Gradient(gradient), area) => (gradient, area),
        other => panic!("{other:?}"),
    }
}

/// 한 점의 그러데이션 자리(0~1)
fn position(shape: GradientShape, point: Point) -> f64 {
    let GradientShape::Linear { from, to } = shape else {
        panic!("{shape:?}")
    };
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    ((point.x - from.x) * dx + (point.y - from.y) * dy) / (dx * dx + dy * dy)
}

fn corners(area: Rect) -> [Point; 4] {
    let (right, bottom) = (area.x + area.width, area.y + area.height);
    [(area.x, area.y), (right, area.y), (right, bottom), (area.x, bottom)].map(|(x, y)| Point { x, y })
}

#[test]
fn 그러데이션의_색은_자리의_차례로_놓인다() {
    let (gradient, _) = gradient(r#"<a:lin ang="0"/>"#);
    let stops: Vec<_> = gradient
        .stops
        .iter()
        .map(|(at, paint)| (*at, paint.color, paint.opacity))
        .collect();
    assert_eq!(
        stops,
        [
            (0.0, rgb(255, 0, 0), 1.0),
            (0.25, rgb(0, 255, 0), 0.5),
            (1.0, rgb(0, 0, 128), 1.0)
        ]
    );
}

#[test]
fn 각도는_왼쪽에서_오른쪽을_0으로_시계_방향으로_잰다() {
    let expect = |angle: &str, places: [f64; 4]| {
        let (gradient, area) = gradient(&format!(r#"<a:lin ang="{angle}" scaled="0"/>"#));
        for (corner, place) in corners(area).into_iter().zip(places) {
            close(position(gradient.shape, corner), place, 1e-6, angle);
        }
    };
    // 왼쪽 위, 오른쪽 위, 오른쪽 아래, 왼쪽 아래의 자리
    expect("0", [0.0, 1.0, 1.0, 0.0]);
    expect("5400000", [0.0, 0.0, 1.0, 1.0]);
    expect("10800000", [1.0, 0.0, 0.0, 1.0]);
    expect("16200000", [1.0, 1.0, 0.0, 0.0]);
}

#[test]
fn 비스듬한_그러데이션은_두_모서리에서_시작하고_끝난다() {
    for scaled in [0, 1] {
        let (gradient, area) = gradient(&format!(r#"<a:lin ang="2700000" scaled="{scaled}"/>"#));
        let [first, _, last, _] = corners(area);
        close(position(gradient.shape, first), 0.0, 1e-6, "왼쪽 위");
        close(position(gradient.shape, last), 1.0, 1e-6, "오른쪽 아래");
        let GradientShape::Linear { from, to } = gradient.shape else {
            panic!()
        };
        // 45도는 채울 곳의 비율을 따르면(scaled) 대각선을, 아니면 (1, 1)을 따라간다.
        let slope = if scaled == 1 { area.height / area.width } else { 1.0 };
        close((to.y - from.y) / (to.x - from.x), slope, 1e-6, "방향");
    }
}

#[test]
fn 길을_따르는_그러데이션은_가운데에서_모서리로_간다() {
    let focus = r#"<a:fillToRect l="50000" t="50000" r="50000" b="50000"/>"#;
    let (round, area) = gradient(&format!(r#"<a:path path="circle">{focus}</a:path>"#));
    let middle = Point {
        x: area.x + area.width / 2.0,
        y: area.y + area.height / 2.0,
    };
    let GradientShape::Radial { center, radius } = round.shape else {
        panic!("{round:?}")
    };
    close(center.x, middle.x, 0.01, "가운데 x");
    close(center.y, middle.y, 0.01, "가운데 y");
    close(radius, area.width.hypot(area.height) / 2.0, 0.01, "모서리까지");
    let corner = r#"<a:fillToRect l="100000" t="100000"/>"#;
    let (square, area) = gradient(&format!(r#"<a:path path="rect">{corner}</a:path>"#));
    let GradientShape::Square {
        center,
        half_width,
        half_height,
    } = square.shape
    else {
        panic!("{square:?}")
    };
    // 오른쪽 아래 모서리에서 번진다.
    close(center.x, area.x + area.width, 0.01, "모서리 x");
    close(center.y, area.y + area.height, 0.01, "모서리 y");
    close(half_width, area.width, 0.01, "가로 끝");
    close(half_height, area.height, 0.01, "세로 끝");
}

fn pattern(name: &str) -> Pattern {
    let fill = format!(
        r#"<a:pattFill prst="{name}"><a:fgClr>{RED}</a:fgClr><a:bgClr><a:srgbClr val="FFFFFF"/></a:bgClr></a:pattFill>"#
    );
    let drawn = painted(&fill);
    assert_eq!(drawn.omitted, [], "{name}");
    match fancy(&drawn).into_iter().next().expect("무늬").0 {
        Fill::Pattern(pattern) => pattern,
        other => panic!("{other:?}"),
    }
}

/// 앞 색으로 칠한 점들. 앞 색과 뒤 색 말고는 없어야 한다.
fn dots(pattern: &Pattern) -> Vec<Vec<bool>> {
    let width = pattern.tile.width as usize;
    assert_eq!(pattern.tile.data.len(), width * pattern.tile.height as usize * 4);
    let dots: Vec<bool> = pattern
        .tile
        .data
        .chunks(4)
        .map(|dot| match dot {
            [255, 0, 0, 255] => true,
            [255, 255, 255, 255] => false,
            other => panic!("{other:?}"),
        })
        .collect();
    dots.chunks(width).map(<[bool]>::to_vec).collect()
}

#[test]
fn 백분율_무늬는_그만큼만_앞_색으로_덮는다() {
    for percent in [5, 10, 20, 25, 30, 40, 50, 60, 70, 75, 80, 90] {
        let dots = dots(&pattern(&format!("pct{percent}")));
        let front = dots.iter().flatten().filter(|dot| **dot).count() as f64;
        let share = front / dots.iter().flatten().count() as f64;
        close(share * 100.0, f64::from(percent), 2.0, "덮은 비율");
    }
}

#[test]
fn 줄무늬는_이름의_방향으로_이어진다() {
    let same = |row: &Vec<bool>| row.iter().all(|dot| *dot == row[0]);
    for name in ["horz", "ltHorz", "dkHorz", "narHorz"] {
        let rows = dots(&pattern(name));
        assert!(
            rows.iter().all(same) && rows.iter().any(|row| row[0]) && rows.iter().any(|row| !row[0]),
            "{name}"
        );
    }
    for name in ["vert", "ltVert", "dkVert", "narVert"] {
        let rows = dots(&pattern(name));
        assert!(rows.iter().all(|row| *row == rows[0]) && !same(&rows[0]), "{name}");
    }
    // 내려가는 빗금은 한 줄 아래에서 한 점 오른쪽으로, 올라가는 빗금은 왼쪽으로 옮겨 간다.
    for (name, step) in [
        ("dnDiag", 1),
        ("ltDnDiag", 1),
        ("wdDnDiag", 1),
        ("upDiag", -1),
        ("ltUpDiag", -1),
        ("dkUpDiag", -1),
    ] {
        let rows = dots(&pattern(name));
        let (width, height) = (rows[0].len(), rows.len());
        for y in 0..height {
            for x in 0..width {
                let beside = (x as i32 + step).rem_euclid(width as i32) as usize;
                assert_eq!(rows[y][x], rows[(y + 1) % height][beside], "{name}");
            }
        }
        assert!(!same(&rows[0]), "{name}");
    }
}

#[test]
fn 명세의_무늬_이름을_모두_안다() {
    // ECMA-376 Part 1의 20.1.10.51 ST_PresetPatternVal
    let names = "pct5 pct10 pct20 pct25 pct30 pct40 pct50 pct60 pct70 pct75 pct80 pct90 horz vert ltHorz ltVert dkHorz dkVert narHorz narVert dashHorz dashVert cross dnDiag upDiag ltDnDiag ltUpDiag dkDnDiag dkUpDiag wdDnDiag wdUpDiag dashDnDiag dashUpDiag diagCross smCheck lgCheck smGrid lgGrid dotGrid smConfetti lgConfetti horzBrick diagBrick solidDmnd openDmnd dotDmnd plaid sphere weave divot shingle wave trellis zigZag";
    assert_eq!(names.split(' ').count(), 54);
    let mut seen: Vec<(String, Vec<Vec<bool>>)> = Vec::new();
    for name in names.split(' ') {
        let dots = dots(&pattern(name));
        // `lgGrid`와 `cross`는 같은 여덟 점 격자다.
        if let Some((other, _)) = seen.iter().find(|(_, known)| *known == dots) {
            assert_eq!((other.as_str(), name), ("cross", "lgGrid"));
        }
        seen.push((name.into(), dots));
    }
}

#[test]
fn 그림_채우기와_모르는_무늬는_말한다() {
    for (fill, element) in [
        ("<a:blipFill/>", "ser/blipFill"),
        (r#"<a:pattFill prst="없는무늬"/>"#, "ser/pattFill"),
    ] {
        let drawn = painted(fill);
        assert_eq!(fancy(&drawn), []);
        assert_eq!(drawn.omitted.len(), 1);
        assert_eq!(drawn.omitted[0].element, element);
    }
}

#[test]
fn 입체_원형의_옆면은_검정에서_제_색으로_밝아진다() {
    let xml = chart(&Spec {
        kind: "pie3DChart",
        head: r#"<c:varyColors val="1"/>"#,
        tail: "",
        series: &[("판매", &[10.0, 3.5, 1.5, 1.2])],
        categories: &["1 분기", "2 분기", "3 분기", "4 분기"],
        title: true,
        across: false,
        axis: "",
    });
    let sides = fancy(&render(&xml, W, H));
    assert_eq!(sides.len(), 2);
    // 한글 2020의 600dpi 그림에서 잰 자리(HWPUNIT)와 그곳의 밝기(제 색에 대한 비율)
    for ((fill, _), points) in sides
        .iter()
        .zip([[(15528.0, 0.81), (16368.0, 0.97)], [(13128.0, 0.58), (14328.0, 0.81)]])
    {
        let Fill::Gradient(gradient) = fill else {
            panic!("{fill:?}")
        };
        assert_eq!(gradient.stops[0].1.color, rgb(0, 0, 0));
        for (y, light) in points {
            close(position(gradient.shape, Point { x: 0.0, y }), light, 0.05, "밝기");
        }
    }
}
