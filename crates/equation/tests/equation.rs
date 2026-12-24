use doocom_equation::{FontMetrics, GlyphMetrics, render};
use doocom_geom::color::Color;
use doocom_geom::drawing::{Item, Point, Transform};

struct 글꼴;

impl FontMetrics for 글꼴 {
    fn glyph(&self, _: &str, _: char, size: f64, _: bool, _: bool) -> GlyphMetrics {
        GlyphMetrics {
            advance: size / 2.0,
            above: 0.7 * size,
            below: 0.1 * size,
        }
    }
}

fn 그림(script: &str) -> doocom_equation::Equation {
    render(script, 900.0, Color::BLACK, "시험", &글꼴)
}

fn 항목(items: &[Item], transform: Transform, text: &mut Vec<(String, Point, f64)>) -> usize {
    let mut lines = 0;
    for item in items {
        match item {
            Item::Path(_) => lines += 1,
            Item::Text(t) => text.push((t.text.clone(), transform.apply(t.origin), t.size)),
            Item::Group(g) => {
                let origin = transform.apply(Point {
                    x: g.transform.tx,
                    y: g.transform.ty,
                });
                let nested = Transform {
                    a: transform.a * g.transform.a + transform.c * g.transform.b,
                    b: transform.b * g.transform.a + transform.d * g.transform.b,
                    c: transform.a * g.transform.c + transform.c * g.transform.d,
                    d: transform.b * g.transform.c + transform.d * g.transform.d,
                    tx: origin.x,
                    ty: origin.y,
                };
                lines += 항목(&g.items, nested, text);
            }
            Item::Picture(_) => {}
        }
    }
    lines
}

#[test]
fn 한글이_저장한_간단한_분수와_첨자_높이() {
    for (script, height, percent) in [
        ("{1} over {2}", 2070.0, 66.0),
        ("x  ^{2}", 1050.0, 88.0),
        ("x_1", 1078.0, 71.0),
        ("sqrt{2}", 1035.0, 87.0),
    ] {
        let result = 그림(script);
        assert!(result.unparsed.is_empty(), "{script}");
        assert!(
            (result.drawing.height - height).abs() <= 9.0,
            "{script}: {}",
            result.drawing.height
        );
        assert!((100.0 * result.baseline / height - percent).abs() <= 1.0, "{script}");
    }
}

#[test]
fn 분수와_근호를_선으로_그리고_첨자를_올린다() {
    let result = 그림("x = {-b +- sqrt {b^2 -4ac}} over {2a}");
    let mut text = Vec::new();
    assert!(항목(&result.drawing.items, Transform::IDENTITY, &mut text) >= 2);
    assert!(result.unparsed.is_empty());
    let exponent = text.iter().find(|(t, _, s)| t == "2" && *s < 900.0);
    assert!(exponent.is_some());
    let (_, exp, _) = exponent.expect("위첨자");
    assert!(text.iter().any(|(t, base, _)| t == "b" && base.y > exp.y));
}

#[test]
fn 해석하지_못한_입력을_글자로_남긴다() {
    let script = r"가 \unknown }";
    let result = 그림(script);
    assert_eq!(
        result.unparsed.iter().map(|r| &script[r.clone()]).collect::<Vec<_>>(),
        [r"\unknown", "}"]
    );
    let mut text = Vec::new();
    항목(&result.drawing.items, Transform::IDENTITY, &mut text);
    assert!(text.iter().any(|(t, _, _)| t == r"\unknown"));
    assert!(!text.iter().any(|(t, _, _)| t == "}"));
}

#[test]
fn 너무_긴_입력과_깊은_묶음을_제한한다() {
    let script = format!("{}{}{}", "{".repeat(20_000), "가".repeat(100_000), "}".repeat(20_000));
    let result = 그림(&script);
    assert!(!result.unparsed.is_empty());
    assert!(result.drawing.width.is_finite());
    assert!(result.drawing.height.is_finite());
    assert!(result.unparsed.iter().all(|r| script.get(r.clone()).is_some()));
}

#[test]
fn 적분과_총합의_한계를_한글_저장_치수에_맞춘다() {
    for (script, height, percent) in [
        ("int _{0} ^{2} {v(t)dt}", 2298.0, 62.0),
        ("sum _{k=1} ^{10} S _{k}", 2438.0, 63.0),
    ] {
        let result = 그림(script);
        assert!(result.unparsed.is_empty());
        assert!((result.drawing.height - height).abs() <= 9.0, "{script}");
        assert!((100.0 * result.baseline / height - percent).abs() <= 1.0, "{script}");
    }
}

#[test]
fn 분수와_괄호를_잇고_양쪽_첨자를_놓는다() {
    let result = 그림("LEFT ( {1} over {2} RIGHT ) + {3} over {4} + {5} over {6} + {7} over {8} + {9} over {10}");
    assert!(result.unparsed.is_empty());
    let mut text = Vec::new();
    assert_eq!(항목(&result.drawing.items, Transform::IDENTITY, &mut text), 5);
    assert_eq!(
        text.iter().map(|(t, _, _)| t.as_str()).collect::<Vec<_>>(),
        [
            "(", "1", "2", ")", "+", "3", "4", "+", "5", "6", "+", "7", "8", "+", "9", "10"
        ]
    );

    let result = 그림("rm C it LSUB {3} _{1}");
    assert!(result.unparsed.is_empty());
    text.clear();
    항목(&result.drawing.items, Transform::IDENTITY, &mut text);
    let x = |name| text.iter().find(|(t, _, _)| t == name).map(|(_, p, _)| p.x);
    assert!(x("3") < x("C") && x("C") < x("1"));
}

#[test]
fn 열_정렬과_긴_나눗셈과_테두리를_그린다() {
    let matrix = 그림("BMATRIX COL{1#2} RCOL{3#44}");
    assert!(matrix.unparsed.is_empty());
    let mut text = Vec::new();
    항목(&matrix.drawing.items, Transform::IDENTITY, &mut text);
    let point = |name| {
        text.iter()
            .find(|(t, _, _)| t == name)
            .map(|(_, p, _)| *p)
            .expect("글자")
    };
    assert_eq!(point("1").x, point("2").x);
    assert!(point("3").x > point("44").x);
    assert_eq!(point("1").y, point("3").y);
    assert!(point("2").y > point("1").y);

    for (script, paths) in [
        ("LADDER{2&12&28#2&6&14#3&7&}", 2),
        ("LONGDIV{6}{422}{2532#24#13#12#12#12#0}", 5),
        ("BOX{```2```}", 1),
    ] {
        let result = 그림(script);
        assert!(result.unparsed.is_empty(), "{script}");
        assert_eq!(
            항목(&result.drawing.items, Transform::IDENTITY, &mut Vec::new()),
            paths,
            "{script}"
        );
    }
}

#[test]
fn 망가진_글꼴_치수도_유한한_그림을_낸다() {
    struct 깨진글꼴;

    impl FontMetrics for 깨진글꼴 {
        fn glyph(&self, _: &str, _: char, _: f64, _: bool, _: bool) -> GlyphMetrics {
            GlyphMetrics {
                advance: f64::MAX,
                above: f64::INFINITY,
                below: f64::NAN,
            }
        }
    }
    let result = render(
        "LEFT [ x ^{root 2} over {x} RIGHT ]",
        f64::INFINITY,
        Color::BLACK,
        "시험",
        &깨진글꼴,
    );
    assert!(result.drawing.width.is_finite() && result.drawing.height.is_finite() && result.baseline.is_finite());
}

#[test]
fn 등록되지_않은_인자_명령을_표시한다() {
    let script = "mystery {x}";
    let result = 그림(script);
    assert_eq!(
        result.unparsed.iter().map(|r| &script[r.clone()]).collect::<Vec<_>>(),
        ["mystery"]
    );
    let mut text = Vec::new();
    항목(&result.drawing.items, Transform::IDENTITY, &mut text);
    assert_eq!(
        text.iter().map(|(t, _, _)| t.as_str()).collect::<Vec<_>>(),
        ["mystery", "x"]
    );
}

fn 글자(script: &str) -> Vec<(String, Point, f64)> {
    let mut text = Vec::new();
    항목(&그림(script).drawing.items, Transform::IDENTITY, &mut text);
    text
}

#[test]
fn 붙은_항은_연산_기호까지_첨자에_들어간다() {
    for (script, suffix) in [
        ("10^-14", "−14"),
        ("r^n-1", "n−1"),
        ("e^2t", "2t"),
        ("lim_x->0 f(x)", "x→0"),
        ("a^(n+1)", "(n+1)"),
    ] {
        let text = 글자(script);
        assert_eq!(
            text.iter()
                .filter(|(_, _, size)| *size < 900.0)
                .map(|(s, _, _)| s.as_str())
                .collect::<String>(),
            suffix,
            "{script}"
        );
    }
    let text = 글자("r^{n}-1");
    assert!(text.iter().any(|(s, _, size)| s == "1" && *size == 900.0));
}

#[test]
fn 붙은_항_전체가_분자나_분모다() {
    for (script, numerator, denominator) in [
        ("a+b OVER c+d", "a+b", "c+d"),
        ("-1 OVER -2", "−1", "−2"),
        ("{4!}over3!", "4!", "3!"),
        ("(x OVER y)", "(x", "y)"),
        ("f(x) over g(x)", "f(x)", "g(x)"),
    ] {
        let text = 글자(script);
        let high = text.iter().map(|(_, p, _)| p.y).fold(f64::INFINITY, f64::min);
        let low = text.iter().map(|(_, p, _)| p.y).fold(f64::NEG_INFINITY, f64::max);
        assert!(high < low, "{script}");
        assert_eq!(
            text.iter()
                .filter(|(_, p, _)| (p.y - high).abs() < 90.0)
                .map(|(s, _, _)| s.as_str())
                .collect::<String>(),
            numerator,
            "{script}"
        );
        assert_eq!(
            text.iter()
                .filter(|(_, p, _)| (p.y - low).abs() < 90.0)
                .map(|(s, _, _)| s.as_str())
                .collect::<String>(),
            denominator,
            "{script}"
        );
    }
    let spaced = 글자("1.2 ( P over {g} )");
    let open = spaced.iter().find(|(s, _, _)| s == "(").expect("(").1.y;
    let p_y = spaced.iter().find(|(s, _, _)| s == "P").expect("P").1.y;
    let g_y = spaced.iter().find(|(s, _, _)| s == "g").expect("g").1.y;
    assert!(p_y < open && open < g_y);
}

#[test]
fn 기호_접두어와_선분_이름을_구별한다() {
    for (script, expected) in [
        ("rmW simZ", "W∼Z"),
        ("rm bar PM + rm MP", "PM+MP"),
        ("F primeF", "F′F"),
        ("RIGHTARROW rightarrow", "⇒→"),
        ("=rm`triangleDAE", "=△DAE"),
        ("RmP", "P"),
    ] {
        assert_eq!(
            글자(script).into_iter().map(|(s, _, _)| s).collect::<String>(),
            expected,
            "{script}"
        );
    }
}

#[test]
fn 한글처럼_짝없는_문법_기호는_진단하고_숨긴다() {
    for (script, expected) in [
        ("CH_3}COOH", "CH3COOH"),
        ("{3root3", "33"),
        ("x RIGHT .", "x"),
        ("cases{x#y", "{xy"),
        ("LEFT ( pile{ `# `}", "("),
    ] {
        assert!(!그림(script).unparsed.is_empty(), "{script}");
        assert_eq!(
            글자(script).into_iter().map(|(s, _, _)| s).collect::<String>(),
            expected,
            "{script}"
        );
    }
    assert_eq!(글자("A\u{e04d}B")[1].0, "|");
}

#[test]
fn 인쇄된_구문으로_근호_관계_밑줄과_줄_맞춤을_확인한다() {
    let root = 글자("SQRT(3) of x");
    assert_eq!(root.iter().map(|(s, _, _)| s.as_str()).collect::<String>(), "x(3)");
    assert!((root.iter().find(|(s, _, _)| s == "3").expect("지수").2 / 900.0 - 0.504).abs() < 0.005);
    assert_eq!(
        글자("SqRt x").into_iter().map(|(s, _, _)| s).collect::<String>(),
        "SqRtx"
    );
    assert_eq!(
        글자("RoOt {a+b}").into_iter().map(|(s, _, _)| s).collect::<String>(),
        "RoOta+b"
    );
    assert_eq!(글자("BIGG (")[0].2, 900.0);
    assert_eq!(글자("BIGG x")[0].2, 900.0);
    assert!(글자("REL -> {f} {g}").iter().all(|(_, _, size)| *size == 900.0));
    let aligned = 글자("EQALIGN{aa#b}");
    assert_eq!(aligned[0].1.x, aligned[1].1.x);
    for script in ["UNDERLINE{x}", "a OVERRIGHTARROW{x} b"] {
        assert_eq!(
            항목(&그림(script).drawing.items, Transform::IDENTITY, &mut Vec::new()),
            1
        );
    }
    let mixed_over = 글자("a OVERline b");
    assert!(mixed_over[0].1.y < mixed_over[1].1.y);
}

#[test]
fn 큰_기호와_프라임의_인쇄_크기를_따른다() {
    for (script, symbol, scale) in [("lim_x->0", "lim", 1.2), ("f' x", "′", 1.0)] {
        let text = 글자(script);
        let item = text.iter().find(|(s, _, _)| s == symbol).expect("기호");
        assert!((item.2 / 900.0 - scale).abs() < 0.005, "{script}");
        if symbol == "′" {
            assert_eq!(item.1.y, text[0].1.y);
        }
    }

    // STIX Two Math처럼 1em 잉크가 큰 글꼴(∑ 1.03em, ∫ 0.953em)에서도 한계와 겹치지 않게 한글 잉크 높이에 맞춘다.
    struct 큰잉크글꼴;
    impl FontMetrics for 큰잉크글꼴 {
        fn glyph(&self, _: &str, ch: char, size: f64, _: bool, _: bool) -> GlyphMetrics {
            match ch {
                '∑' | '∏' => GlyphMetrics {
                    advance: 0.936 * size,
                    above: 0.782 * size,
                    below: 0.248 * size,
                },
                '∫' => GlyphMetrics {
                    advance: 0.684 * size,
                    above: 0.728 * size,
                    below: 0.226 * size,
                },
                _ => GlyphMetrics {
                    advance: 0.5 * size,
                    above: 0.7 * size,
                    below: 0.1 * size,
                },
            }
        }
    }
    let eq = render("sum_k=1 ^6 x", 900.0, Color::BLACK, "STIX", &큰잉크글꼴);
    let mut text = Vec::new();
    항목(&eq.drawing.items, Transform::IDENTITY, &mut text);
    let (_, sum_p, sum_sz) = text.iter().find(|(s, _, _)| s == "∑").expect("∑");
    let (_, up_p, up_sz) = text.iter().find(|(s, _, _)| s == "6").expect("6");
    let (_, dn_p, dn_sz) = text.iter().find(|(s, _, _)| s == "k").expect("k");
    let sum_top = sum_p.y - 0.782 * sum_sz;
    let sum_bot = sum_p.y + 0.248 * sum_sz;
    let up_bot = up_p.y + 0.1 * up_sz;
    let dn_top = dn_p.y - 0.7 * dn_sz;
    assert!(sum_top - up_bot > 0.05 * 900.0, "위 한계 겹침: {sum_top} vs {up_bot}");
    assert!(dn_top - sum_bot > 0.05 * 900.0, "아래 한계 겹침: {dn_top} vs {sum_bot}");
    assert!(((sum_bot - sum_top) / 900.0 - 1.249).abs() < 0.02);
}

#[test]
fn eqalign은_앰퍼샌드_앞을_오른쪽_맞춤하고_여분_열간격을_두지_않는다() {
    let text = 글자("EQALIGN{a &= 1 # longword &= 2}");
    let a = text.iter().find(|(s, _, _)| s == "a").expect("a").1;
    let long = text.iter().find(|(s, _, _)| s == "longword").expect("longword").1;
    let eqs: Vec<_> = text.iter().filter(|(s, _, _)| s == "=").map(|(_, p, _)| p.x).collect();
    assert!(a.x > long.x);
    assert_eq!(eqs.len(), 2);
    assert!((eqs[0] - eqs[1]).abs() < 1.0);
    // longword(8글자 * 450 = 3600) 끝에서 '='까지의 간격은 '=' 자체 여백(0.15em = 135) 수준이어야 한다.
    assert!(eqs[1] - (long.x + 8.0 * 450.0) < 200.0);
}

#[test]
fn rel_화살표는_위아래_글보다_길게_늘어난다() {
    let eq = 그림("REL -> {f} {g}");
    assert!(eq.drawing.width >= 1.05 * 900.0, "width={}", eq.drawing.width);
    fn arrow_span(items: &[Item], t: Transform) -> Option<f64> {
        for item in items {
            match item {
                Item::Text(txt) if txt.text == "→" => return Some(0.5 * txt.size * t.a),
                Item::Group(g) => {
                    let nested = Transform {
                        a: t.a * g.transform.a,
                        d: t.d * g.transform.d,
                        tx: t.tx + g.transform.tx,
                        ty: t.ty + g.transform.ty,
                        ..Transform::IDENTITY
                    };
                    if let Some(w) = arrow_span(&g.items, nested) {
                        return Some(w);
                    }
                }
                _ => {}
            }
        }
        None
    }
    let span = arrow_span(&eq.drawing.items, Transform::IDENTITY).expect("→");
    assert!(span >= 0.95 * 900.0, "arrow span={span}");
}

#[test]
fn 분수_첨자와_높은_받침의_위첨자를_겹치지_않게_둔다() {
    let text = 글자("4^{1 over 4}");
    let base = text[0].1.y;
    assert!(text[2].1.y < base - 0.30 * 900.0);
    let text = 글자("{bar{x}}^2");
    assert!(text[0].1.y - text[1].1.y > 0.55 * 900.0);
}

#[test]
fn 명세의_특수_기호를_표시한다() {
    assert_eq!(
        글자("ISO varphi varepsilon RTANGLE")
            .into_iter()
            .map(|(s, _, _)| s)
            .collect::<String>(),
        "≎φε⦜"
    );
}

#[test]
fn 명세의_두_점_장식은_채운_점_두_개다() {
    fn 채운_수(items: &[Item]) -> usize {
        items
            .iter()
            .map(|item| match item {
                Item::Path(path) => usize::from(path.fill.is_some()),
                Item::Group(group) => 채운_수(&group.items),
                _ => 0,
            })
            .sum()
    }
    assert_eq!(채운_수(&그림("DDOT A").drawing.items), 2);
}

#[test]
fn 수식_글꼴에_없는_글자가_줄의_높이를_늘리지_않는다() {
    // 'rmF''의 저장 높이는 1125지만 PDF의 'f`` prime (0)'에서 글자는 보통 상자(900)의 기준선에 찍힌다. 네모의 위에서 (85% - 78%)만큼 내린 자리에서 0.855em 아래다.
    // 'cases{0&(n이``홀수인``경우)#-2&…}'의 두 행도 PDF에서 1044만큼 떨어져 보통 글자의 행 간격(1035)과 같다.
    for script in ["rmPF prime F", "rm triangle ABC", "㉠", "홀수"] {
        let drawing = 그림(script);
        assert!((drawing.drawing.height - 900.0).abs() < 1.0, "{script}");
    }
}
