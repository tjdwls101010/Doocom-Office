//! 믿을 수 없는 입력. 무엇을 넣어도 그리거나 이유를 말한다.

mod common;

use common::*;
use doocom_chart::{ChartDrawing, ChartError, draw};
use doocom_geom::drawing::{Fill, Item};

const GRADIENT: &str = r#"<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst><a:path path="circle"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path></a:gradFill>"#;
const PATTERN: &str = r#"<a:pattFill prst="pct25"/>"#;

fn error(data: &[u8]) -> ChartError {
    draw(data, 32250.0, 18750.0, &Ruler).expect_err("그리지 못해야 한다")
}

#[test]
fn 차트가_아니면_그렇다고_말한다() {
    assert_eq!(error(b""), ChartError::UnknownFormat);
    assert_eq!(error(b"\x89PNG\r\n"), ChartError::UnknownFormat);
    assert_eq!(error(b"<html/>"), ChartError::UnknownFormat);
    assert!(matches!(error(b"<c:chartSpace><c:chart>"), ChartError::Malformed(_)));
}

#[test]
fn 그릴_줄_모르는_종류를_다른_모양으로_그리지_않는다() {
    let xml = bars(false, "clustered", &THREE, true).replace("barChart", "radarChart");
    assert_eq!(error(xml.as_bytes()), ChartError::UnsupportedKind("radarChart".into()));
}

#[test]
fn 크기가_이상하면_그리지_않는다() {
    let xml = bars(false, "clustered", &THREE, true);
    for (width, height) in [(0.0, 10.0), (10.0, -1.0), (f64::NAN, 10.0), (10.0, f64::INFINITY)] {
        assert_eq!(draw(xml.as_bytes(), width, height, &Ruler), Err(ChartError::BadSize));
    }
}

#[test]
fn 부풀린_개수와_깊이를_막는다() {
    let xml = bars(false, "clustered", &THREE, true);
    let huge = xml.replace(r#"<c:ptCount val="4"/>"#, r#"<c:ptCount val="4000000000"/>"#);
    assert!(matches!(error(huge.as_bytes()), ChartError::TooLarge(_)));
    let far = xml.replace(r#"idx="3""#, r#"idx="18446744073709551615""#);
    assert!(matches!(error(far.as_bytes()), ChartError::TooLarge(_)));
    let deep = format!("<c:chartSpace>{}", "<a>".repeat(100_000));
    assert!(matches!(error(deep.as_bytes()), ChartError::TooLarge(_)));
    // 값이 든 긴 계열 하나에 빈 계열을 많이 붙여 표를 부풀린다.
    let empty = r#"<c:ser><c:idx val="9"/></c:ser>"#.repeat(900);
    let wide = xml
        .replacen(r#"<c:ptCount val="4"/>"#, r#"<c:ptCount val="100000"/>"#, 1)
        .replace("<c:gapWidth", &format!("{empty}<c:gapWidth"));
    assert!(matches!(error(wide.as_bytes()), ChartError::TooLarge(_)));
}

/// 그림에 든 모든 수가 유한한가
fn sound(drawn: &ChartDrawing, what: &str) {
    for item in all(drawn) {
        match item {
            Item::Path(path) => {
                let area = bounds(path);
                assert!((area.x + area.y + area.width + area.height).is_finite(), "{what}: 자리");
                if let Some(line) = &path.stroke {
                    assert!((line.width + line.paint.opacity).is_finite(), "{what}: 선");
                }
                if let Some(Fill::Solid(paint)) = &path.fill {
                    assert!(paint.opacity.is_finite(), "{what}: 불투명도");
                }
            }
            Item::Text(text) => {
                assert!(
                    (text.origin.x + text.origin.y + text.size + text.paint.opacity).is_finite(),
                    "{what}: 글"
                );
            }
            _ => {}
        }
    }
}

#[test]
fn 극단의_값과_범위에서도_그림의_수는_유한하다() {
    let kinds = [
        bars(false, "clustered", &THREE, true),
        bars(false, "percentStacked", &THREE, true),
        bars(false, "clustered", &THREE, true).replace("barChart", "lineChart"),
    ];
    let edges = ["1e308", "-1e308", "1e-308", "5e-324", "1e999", "NaN", "inf", ""];
    for xml in &kinds {
        for first in edges {
            for second in edges {
                let xml = xml
                    .replacen("<c:v>4.3</c:v>", &format!("<c:v>{first}</c:v>"), 1)
                    .replacen("<c:v>2.5</c:v>", &format!("<c:v>{second}</c:v>"), 1);
                let drawn = render(&xml, 32250.0, 18750.0);
                sound(&drawn, &format!("{first}과 {second}"));
                let words = words(&drawn);
                let odd = words.iter().find(|word| word.contains("inf") || word.contains("NaN"));
                assert_eq!(odd, None, "{first}과 {second}");
            }
        }
    }
    // 작은 값만 있는 차트
    let tiny = bars(false, "clustered", &[("계열 1", &[5e-324, 1e-320])], false);
    sound(&render(&tiny, 32250.0, 18750.0), "아주 작은 값");
}

#[test]
fn 셀_수_없이_큰_값은_빼고_말한다() {
    let xml = bars(false, "clustered", &THREE, true).replacen("<c:v>4.3</c:v>", "<c:v>1e308</c:v>", 1);
    let drawn = render(&xml, 32250.0, 18750.0);
    assert_eq!(drawn.omitted.len(), 1, "{:?}", drawn.omitted);
    // 나머지 값은 제 눈금에 그대로 그린다.
    assert!(words(&drawn).contains(&"6"), "{:?}", words(&drawn));
}

#[test]
fn 수가_아닌_굵기와_불투명도를_쓰지_않는다() {
    for bad in ["NaN", "inf", "-inf", "1e999", ""] {
        let shape = format!(
            r#"<c:spPr><a:solidFill><a:srgbClr val="FF0000"><a:alpha val="{bad}"/><a:lumMod val="{bad}"/></a:srgbClr></a:solidFill><a:ln w="{bad}"><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill><a:prstDash val="dash"/></a:ln></c:spPr>"#
        );
        let xml = bars(false, "clustered", &THREE, true).replace("</c:tx>", &format!("</c:tx>{shape}"));
        sound(&render(&xml, 32250.0, 18750.0), bad);
    }
}

/// 씨앗이 정해진 난수로 자르고 바꾼 입력
#[test]
fn 바꾼_입력_삼천_개에서_멈추지_않는다() {
    let sources = [
        bars(false, "clustered", &THREE, true),
        bars(true, "percentStacked", &THREE, true),
        bars(false, "stacked", &THREE, true)
            .replace("barChart", "bar3DChart")
            .replacen("</c:tx>", &format!("</c:tx><c:spPr>{GRADIENT}</c:spPr>"), 2)
            .replace("</c:tx><c:cat>", &format!("</c:tx><c:spPr>{PATTERN}</c:spPr><c:cat>")),
    ];
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let extremes: [&[u8]; 6] = [b"1e308", b"-1", b"999999999999", b"NaN", b"0", b"&#x0;"];
    let mut drawn = 0;
    for round in 0..3000 {
        let mut data = sources[round % 3].clone().into_bytes();
        match random(3) {
            0 => data.truncate(random(data.len())),
            1 => {
                let at = random(data.len());
                data[at] = random(256) as u8;
            }
            _ => {
                let digits: Vec<usize> = (0..data.len()).filter(|i| data[*i].is_ascii_digit()).collect();
                let at = digits[random(digits.len())];
                data.splice(at..=at, extremes[random(6)].iter().copied());
            }
        }
        if let Ok(chart) = draw(&data, 32250.0, 18750.0, &Ruler) {
            sound(&chart, "바꾼 입력");
            drawn += 1;
        }
    }
    // 바꾼 것이 모두 읽기 단계에서 막히면 그리는 쪽을 시험하지 못한 것이다.
    assert!(drawn > 500, "{drawn}");
}
