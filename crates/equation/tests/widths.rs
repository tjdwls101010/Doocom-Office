//! 한글이 저장한 너비와 견준다. 기대값은 개발용 문서의 수식 개체(글꼴 HYhwpEQ, 크기 900)에 적힌 값이고, 글자의 폭은 한글이 만든 PDF에 든 그 글꼴의 값이다.

use doocom_equation::{FontMetrics, GlyphMetrics, render};
use doocom_geom::color::Color;

struct 수식글꼴;

impl FontMetrics for 수식글꼴 {
    fn glyph(&self, _: &str, ch: char, size: f64, _: bool, italic: bool) -> GlyphMetrics {
        let units = match (ch, italic) {
            ('0'..='9', _) => 512,
            ('a', true) => 541,
            ('b', true) => 439,
            ('d', true) => 532,
            ('e', true) => 476,
            ('f', true) => 553,
            ('g', true) => 487,
            ('h', true) => 590,
            ('i', true) => 352,
            ('j', true) => 421,
            ('k', true) => 532,
            ('m', true) => 899,
            ('n', true) => 614,
            ('p', true) => 515,
            ('q', true) => 457,
            ('t', true) => 369,
            ('x', true) => 585,
            ('y', true) => 502,
            ('X', true) => 768,
            ('S', true) => 568,
            ('θ', _) => 480,
            ('A' | 'H' | 'K', false) => 768,
            ('B' | 'C' | 'E' | 'R', false) => 682,
            ('D' | 'O' | 'Q', false) => 725,
            ('F' | 'P', false) => 640,
            ('k' | 'n', false) => 554,
            ('s', false) => 512,
            ('(' | ')', _) => 398,
            ('{', _) => 594,
            ('−', _) => 774,
            ('+' | '=', _) => 795,
            ('×', _) => 831,
            ('<' | '>', _) => 864,
            (',' | '.' | '!' | ':', _) => 283,
            ('′', _) => 163,
            ('≤' | '≥' | '≠' | '∩' | '∪' | '⋯' | '→' | '∞' | '㉠', _) => 1024,
            ('∫', _) => 630,
            ('∑', _) => 739,
            ('l' | 'i', false) => 299,
            ('m', false) => 853,
            _ => panic!("폭을 적지 않은 글자 {ch}"),
        };
        GlyphMetrics {
            advance: f64::from(units) / 1024.0 * size,
            above: 0.7 * size,
            below: 0.0,
        }
    }
}

/// 저장된 높이와, 높이에 대한 기준선의 백분율
#[track_caller]
fn 높이가_같다(cases: &[(&str, f64, f64)]) {
    for (script, height, percent) in cases {
        let own = render(script, 900.0, Color::BLACK, "HYhwpEQ", &수식글꼴);
        let baseline = 100.0 * own.baseline / own.drawing.height;
        assert!(
            (own.drawing.height - height).abs() < 10.0 && (baseline - percent).abs() < 1.0,
            "{script}: {} {baseline} ≠ {height} {percent}",
            own.drawing.height
        );
    }
}

#[track_caller]
fn 너비가_같다(cases: &[(&str, f64)]) {
    for (script, stored) in cases {
        let own = render(script, 900.0, Color::BLACK, "HYhwpEQ", &수식글꼴);
        assert!(own.unparsed.is_empty(), "{script}");
        // 한글은 저장할 때 소수를 버린다.
        assert!(
            (own.drawing.width - stored).abs() < 2.0,
            "{script}: {} ≠ {stored}",
            own.drawing.width
        );
    }
}

#[test]
fn 글자의_폭은_화면_화소에_맞춘다() {
    너비가_같다(&[
        ("1", 450.0),
        ("x", 525.0),
        ("n", 525.0),
        ("b", 375.0),
        ("rmA", 675.0),
        ("rmD", 675.0),
        ("rmP", 600.0),
        ("rmABD", 1950.0),
    ]);
}

#[test]
fn 이항_연산과_관계_기호는_항_사이에서만_벌어진다() {
    너비가_같다(&[
        ("-4", 1251.0),
        ("=0", 1314.0),
        ("a+b", 1752.0),
        ("a times b", 1827.0),
        ("x=2", 2028.0),
        ("x GEQ 0", 2253.0),
        ("n{ge}3", 2253.0),
        // 관계 기호 바로 뒤의 부호는 붙는다.
        ("=-1", 1926.0),
        ("x LEQ -3", 2865.0),
        // `!=`은 이항 연산만큼만 벌어진다.
        ("x!=0", 2127.0),
    ]);
}

#[test]
fn 괄호와_쉼표와_빈칸() {
    너비가_같다(&[
        ("f(x)", 1851.0),
        ("g(t)", 1626.0),
        ("g(-1)", 2577.0),
        ("1,~2", 1638.0),
        ("5,~", 1188.0),
        ("0.4", 1125.0),
        ("y~", 900.0),
        ("k`", 562.0),
        ("(1,~f(1))", 3714.0),
        ("LEFT ( 2,~1 RIGHT )", 2388.0),
        ("f prime(x)", 2001.0),
    ]);
}

#[test]
fn 글씨체를_바꾸면_그_자리의_간격이_끊긴다() {
    너비가_같다(&[("x=it -1", 2829.0), ("rm B it (8)", 1863.0)]);
}

#[test]
fn 첨자_뒤의_간격은_더_넓다() {
    너비가_같다(&[
        ("x^9", 825.0),
        ("a_1", 750.0),
        ("e^{2}+e", 2181.0),
        ("4x ^{3} +3", 2706.0),
        ("e^x =t", 2259.0),
        ("=a^2 -5", 3045.0),
    ]);
}

#[test]
fn 분수와_근호와_윗줄() {
    너비가_같다(&[
        ("1 over 5", 900.0),
        ("13 over6", 1350.0),
        ("= {-2} over {a}", 2565.0),
        ("a< {- { 3} over { 4}}", 3090.0),
        ("sqrt{2}", 1503.0),
        ("4 sqrt {2}", 1953.0),
        ("bar{rmAP}", 1365.0),
        ("vec{p}", 540.0),
    ]);
}

#[test]
fn 구조의_뒤와_첨자가_붙은_연산_기호() {
    너비가_같다(&[
        ("{4!} over {3!} =4", 2439.0),
        ("=-root3 +1", 4230.0),
        ("BARX =751", 2979.0),
        ("f LEFT ( x RIGHT )", 1725.0),
        ("cdotscdots`", 2101.0),
        ("a `not= `0", 1799.0),
        ("{}_{3} rmC _{1} times _{3} rmC _{1} =9", 5040.0),
        ("S ^{2} =48", 2859.0),
        ("S ^{2}", 960.0),
        ("rm bar BH_1 =6", 2979.0),
    ]);
}

#[test]
fn 큰_기호의_끝과_항() {
    너비가_같다(&[
        ("int _{0} ^{2} {} (2x  ^{3} +3x  ^{2} )dx", 6825.0),
        ("=  int _{-1} ^{1} {} f(x)dx", 5208.0),
        ("sum _{k=1} ^{10} (a  _{k} -b  _{k} )", 4548.0),
        ("int _{4} ^{5} {g(x)dx} = {q} over {p}", 6069.0),
    ]);
}

#[test]
fn 글자_상자의_높이도_화면_화소에_맞춘다() {
    // 개발용 문서의 크기 1100과 800인 수식에 적힌 높이
    for (script, size, height) in [
        ("1", 1100.0, 1125.0),
        ("x_1", 1100.0, 1350.0),
        ("1", 800.0, 825.0),
        ("{1} over {2}", 1100.0, 2580.0),
    ] {
        let own = render(script, size, Color::BLACK, "HYhwpEQ", &수식글꼴);
        assert!(
            (own.drawing.height - height).abs() < 10.0,
            "{script}: {}",
            own.drawing.height
        );
    }
}

#[test]
fn 묶음과_열의_빈칸() {
    너비가_같다(&[
        ("= {cases{`-2x+a``&(x LEQ a)#`ax-6&(x>a)}}", 8175.0),
        ("bar{rmPB}=k", 2679.0),
        ("bold{f(x)=x  ^{2} (x-a)+1}", 8961.0),
    ]);
}

#[test]
fn 첨자는_받침의_위끝과_아래끝에서_일정하게_떨어진다() {
    높이가_같다(&[
        ("a^2", 1050.0, 88.0),
        ("a_1", 1078.0, 71.0),
        ("rm {bar BC} ^2", 1227.0, 89.0),
        ("LEFT ( x  ^{2} +2 RIGHT )  ^{6}", 1197.0, 89.0),
        ("=LEFT ( { 12} over {13 } RIGHT )^2", 2217.0, 68.0),
        ("lim _{n->inf} {b  _{n}} =6", 1650.0, 51.0),
    ]);
}
