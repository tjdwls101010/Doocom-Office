//! 한글이 만든 PDF에서 잰 기호의 모양과 자리. 비율의 단위는 수식 글자의 크기(em)다.

use doocom_equation::{FontMetrics, GlyphMetrics, render};
use doocom_geom::color::Color;
use doocom_geom::drawing::{Item, Point, Segment, Transform};

const EM: f64 = 900.0;

/// 기호의 잉크가 한글의 글꼴보다 낮고 작은 글꼴. '−'와 '='은 기준선에 닿지 않는다.
struct 낮은글꼴;

impl FontMetrics for 낮은글꼴 {
    fn glyph(&self, _: &str, ch: char, size: f64, _: bool, _: bool) -> GlyphMetrics {
        let (above, below) = match ch {
            '−' => (0.29, -0.23),
            '=' => (0.40, -0.12),
            '+' => (0.56, 0.04),
            '(' | ')' => (0.74, 0.20),
            _ => (0.66, 0.0),
        };
        GlyphMetrics {
            advance: 0.5 * size,
            above: above * size,
            below: below * size,
        }
    }
}

#[derive(Debug)]
struct 글자 {
    text: String,
    at: Point,
    italic: bool,
    size: f64,
    /// 세로로 늘인 정도
    tall: f64,
}

fn 모으기(items: &[Item], t: Transform, letters: &mut Vec<글자>, lines: &mut Vec<Vec<Point>>) {
    for item in items {
        match item {
            Item::Text(own) => letters.push(글자 {
                text: own.text.clone(),
                at: t.apply(own.origin),
                italic: own.italic,
                size: own.size,
                tall: t.d,
            }),
            Item::Path(own) => lines.push(
                own.segments
                    .iter()
                    .filter_map(|segment| match segment {
                        Segment::Move(at) | Segment::Line(at) | Segment::Curve(_, _, at) => Some(t.apply(*at)),
                        Segment::Close => None,
                    })
                    .collect(),
            ),
            Item::Group(own) => {
                let at = t.apply(Point {
                    x: own.transform.tx,
                    y: own.transform.ty,
                });
                let inside = Transform {
                    a: t.a * own.transform.a,
                    d: t.d * own.transform.d,
                    tx: at.x,
                    ty: at.y,
                    ..Transform::IDENTITY
                };
                모으기(&own.items, inside, letters, lines);
            }
            Item::Picture(_) => {}
        }
    }
}

fn 그림(script: &str) -> (Vec<글자>, Vec<Vec<Point>>, f64) {
    let own = render(script, EM, Color::BLACK, "시험", &낮은글꼴);
    let (mut letters, mut lines) = (vec![], vec![]);
    모으기(&own.drawing.items, Transform::IDENTITY, &mut letters, &mut lines);
    (letters, lines, own.baseline)
}

#[track_caller]
fn 가깝다(own: f64, pdf: f64) {
    assert!((own - pdf).abs() < 0.03, "{own} ≠ {pdf}");
}

#[test]
fn 그리스_글자는_대문자도_rm에서도_기울어진다() {
    // 'eq-uppercase-greek'의 SIGMA와 PI는 기울어진 대문자로, 'rm ANGLE CDE=theta'의 θ는 기울어진 글자로 찍혀 있다.
    for (script, text) in [
        ("SIGMA", "Σ"),
        ("PI", "Π"),
        ("Sigma", "Σ"),
        ("sigma", "σ"),
        ("rm theta", "θ"),
    ] {
        let (letters, ..) = 그림(script);
        assert_eq!((letters[0].text.as_str(), letters[0].italic), (text, true), "{script}");
    }
    assert!(!그림("rm A").0[0].italic);
}

#[test]
fn 이름으로_적은_기호_바로_뒤의_함수_이름은_지금_글씨체를_따른다() {
    // 'cos`x le cos`5over14 pi'의 PDF에서 앞의 cos는 곧고 뒤의 cos는 기울어 있다. 'rm triangle BPQ times cos theta'의 cos는 rm이라 곧다.
    let slants = |script| {
        let letters = 그림(script).0;
        let own = letters.into_iter().filter(|own| own.text == "cos");
        own.map(|own| own.italic).collect::<Vec<_>>()
    };
    assert_eq!(slants("cos`x le cos`5over14 pi"), [false, true]);
    assert_eq!(slants("2 TIMES cos` {3} over {4} pi"), [true]);
    assert_eq!(slants("rm triangle BPQ times cos theta"), [false]);
    assert_eq!(slants("a=cos x"), [false]);
    // 'g(x+t) times lim _{t->2+} g(x+t)'의 lim은 곧다.
    let letters = 그림("a times lim _{t->2+} b").0;
    assert!(!letters.iter().find(|own| own.text == "lim").unwrap().italic);
}

#[test]
fn 닮음_기호를_보여_준다() {
    // 한글 전용 코드 U+F0040은 PDF에 가로로 누운 S 모양(닮음)으로 찍힌다.
    let own = render("A \u{f0040} B", EM, Color::BLACK, "시험", &낮은글꼴);
    assert!(own.unparsed.is_empty());
    assert_eq!(그림("A \u{f0040} B").0[1].text, "∽");
}

#[test]
fn 연산_기호의_잉크는_축에_놓인다() {
    // PDF의 '−', '=', '+'는 잉크의 가운데가 기준선에서 0.33em 위에 있다.
    for (script, sign, middle) in [("a-b", "−", 0.26), ("a=b", "=", 0.26), ("a+b", "+", 0.26)] {
        let (letters, ..) = 그림(script);
        let base = letters[0].at.y;
        let own = letters.iter().find(|own| own.text == sign).unwrap();
        가깝다((base - own.at.y) / EM + middle, 0.33);
    }
}

#[test]
fn 괄호의_잉크는_내용의_상자를_꼭_채운다() {
    // '=1- LEFT ( {5} over {13} RIGHT )^2'의 괄호는 분수의 위끝과 아래끝(높이 2070)에 닿는다.
    let (letters, ..) = 그림("LEFT ( {5} over {13} RIGHT )");
    let own = &letters[0];
    가깝다(own.tall * 0.94, 2070.0 / EM);
    가깝다(own.at.y / EM - own.tall * 0.74, 0.0);
    // 보통 괄호의 잉크도 1em 상자를 채운다.
    let (letters, ..) = 그림("f(x)");
    가깝다(letters[1].tall * 0.94, 1.0);
}

#[test]
fn 분수선과_윗줄의_자리() {
    // '{1} over {5}': 선은 분자의 기준선보다 0.345em 아래, 분모의 기준선보다 0.96em 위이고 양 끝에서 0.1em 들어온다.
    let (letters, lines, _) = 그림("{1} over {5}");
    let y = lines[0][0].y;
    가깝다((y - letters[0].at.y) / EM, 0.345);
    가깝다((letters[1].at.y - y) / EM, 0.96);
    가깝다(lines[0][0].x / EM, 0.1);
    // 'bar{rm PQ it}': 선은 기준선보다 0.96em 위에서 글자의 처음부터 끝까지다.
    let (letters, lines, _) = 그림("bar{rm PQ}");
    가깝다((letters[0].at.y - lines[0][0].y) / EM, 0.96);
    가깝다((lines[0][0].x - letters[0].at.x) / EM, 0.0);
    가깝다((lines[0][1].x - letters[0].at.x) / EM, 1.0);
}

#[test]
fn 근호의_자리() {
    // '2 sqrt {2}': 가로선은 안쪽 글자의 기준선보다 0.93em 위, 안쪽 글자는 근호가 시작한 곳에서 1em 오른쪽이다. 갈고리는 0.22em에서 시작해 아래로 0.14em 내려간다.
    let (letters, lines, _) = 그림("sqrt {2}");
    let hook = &lines[0];
    let base = letters[0].at;
    가깝다(base.x / EM, 1.0);
    가깝다((base.y - hook[hook.len() - 1].y) / EM, 0.93);
    가깝다(hook[0].x / EM, 0.22);
    let lowest = hook.iter().map(|at| at.y).fold(f64::MIN, f64::max);
    가깝다((lowest - base.y) / EM, 0.13);
    // 'root {4} of …'의 지수는 근호의 왼쪽 0.25em에서 시작하고 크기는 0.507배다.
    let (letters, ..) = 그림("root {4} of {3}");
    let index = letters.iter().find(|own| own.text == "4").unwrap();
    가깝다(index.at.x / EM, 0.25);
    가깝다(index.size / EM, 0.507);
}
