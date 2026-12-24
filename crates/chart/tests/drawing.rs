//! 종류마다의 모양. 좌표의 기대값은 같은 데이터의 차트(32250×18750)를 한글 2020으로 찍은 600dpi 그림에서 잰 HWPUNIT이다.

mod common;

use common::*;
use doocom_geom::drawing::Item;

const W: f64 = 32250.0;
const H: f64 = 18750.0;
/// 600dpi 그림의 흐린 가장자리와 폭의 어림을 덮는 오차(약 0.9pt)
const NEAR: f64 = 90.0;

#[test]
fn 묶은_세로_막대의_자리가_한글과_같다() {
    let drawn = render(&bars(false, "clustered", &THREE, true), W, H);
    let blue = filled(&drawn, BLUE);
    // 막대 넷과 범례의 네모 하나
    assert_eq!(blue.len(), 5);
    for (bar, (left, top)) in blue[1..].iter().zip([
        (3426.0, 7626.0),
        (9498.0, 10986.0),
        (15582.0, 9114.0),
        (21654.0, 7266.0),
    ]) {
        close(bar.x, left, NEAR, "막대의 왼쪽");
        close(bar.y, top, NEAR, "막대의 위");
        close(bar.y + bar.height, 15570.0, NEAR, "막대의 바닥");
        close(bar.width, 1350.0, 20.0, "막대의 폭");
    }
    close(blue[0].x, 27786.0, NEAR, "범례 표시의 왼쪽");
    close(blue[0].y, 9090.0, NEAR, "범례 표시의 위");
}

#[test]
fn 제목은_계열이_여럿이면_차트_제목이고_하나면_계열의_이름이다() {
    let many = render(&bars(false, "clustered", &THREE, true), W, H);
    let title = texts(&many)
        .into_iter()
        .find(|text| text.text == "차트 제목")
        .expect("제목");
    assert_eq!(title.size, 1400.0);
    close(title.origin.y, 2334.0, NEAR, "제목의 기준선");
    let one = render(&bars(true, "clustered", &[("판매량", &[4.3])], true), W, H);
    assert!(
        texts(&one)
            .iter()
            .any(|text| text.text == "판매량" && text.size == 1400.0)
    );
    let none = render(&bars(false, "clustered", &THREE, false), W, H);
    assert!(!words(&none).contains(&"차트 제목"));
}

/// 범례에 적힌 계열의 차례
fn legend(xml: &str) -> Vec<String> {
    let drawn = render(xml, W, H);
    let mut names: Vec<_> = texts(&drawn)
        .into_iter()
        .filter(|text| text.text.starts_with("계열"))
        .map(|text| (text.origin.y, text.text.clone()))
        .collect();
    names.sort_by(|a, b| a.0.total_cmp(&b.0));
    names.into_iter().map(|(_, name)| name).collect()
}

#[test]
fn 옆_범례는_그림에서_위에_있는_계열부터_적는다() {
    let (up, down) = (["계열 3", "계열 2", "계열 1"], ["계열 1", "계열 2", "계열 3"]);
    assert_eq!(legend(&bars(false, "clustered", &THREE, true)), down);
    assert_eq!(legend(&bars(false, "stacked", &THREE, true)), up);
    assert_eq!(legend(&bars(true, "clustered", &THREE, true)), up);
    assert_eq!(legend(&bars(true, "stacked", &THREE, true)), down);
}

#[test]
fn 누적_막대는_앞_계열의_끝에서_시작한다() {
    let drawn = render(&bars(false, "stacked", &THREE, true), W, H);
    let (blue, orange, gray) = (filled(&drawn, BLUE), filled(&drawn, ORANGE), filled(&drawn, GRAY));
    for i in 1..5 {
        close(orange[i].y + orange[i].height, blue[i].y, 0.01, "둘째 계열의 바닥");
        close(gray[i].y + gray[i].height, orange[i].y, 0.01, "셋째 계열의 바닥");
    }
    // 한글의 그림에서 잰 첫 항목의 자리(0~15 눈금)
    close(blue[1].y, 12410.0, NEAR, "4.3의 높이");
    close(gray[1].y, 9150.0, NEAR, "8.7의 높이");
}

#[test]
fn 백분율_누적은_100퍼센트에서_끝난다() {
    let drawn = render(&bars(true, "percentStacked", &THREE, true), W, H);
    let numbers: Vec<&str> = words(&drawn).into_iter().filter(|word| word.ends_with('%')).collect();
    assert_eq!(numbers, ["0%", "20%", "40%", "60%", "80%", "100%"]);
    let (blue, gray) = (filled(&drawn, BLUE), filled(&drawn, GRAY));
    let whole = gray[1].x + gray[1].width - blue[1].x;
    close(blue[1].width / whole, 4.3 / 8.7, 1e-6, "첫 조각의 몫");
}

fn pie(kind: &str, tail: &str, values: &[f64]) -> String {
    chart(&Spec {
        kind,
        head: r#"<c:varyColors val="1"/>"#,
        tail,
        series: &[("판매", values)],
        categories: &["1 분기", "2 분기", "3 분기", "4 분기"],
        title: true,
        across: false,
        axis: "",
    })
}

#[test]
fn 원형은_12시에서_시계_방향으로_돈다() {
    let drawn = render(&pie("pieChart", "", &[10.0, 3.5, 1.5, 1.2]), W, H);
    let slice = filled(&drawn, BLUE)[1];
    // 첫 조각은 12시에서 222도까지라 오른쪽 끝과 아래 끝에 닿는다.
    close(slice.x + slice.width, 20526.0, NEAR, "원의 오른쪽");
    close(slice.y, 4002.0, NEAR, "원의 위");
    close(slice.y + slice.height, 17742.0, NEAR, "원의 아래");
    let names: Vec<&str> = words(&drawn)
        .into_iter()
        .filter(|word| word.ends_with("분기"))
        .collect();
    assert_eq!(names, ["1 분기", "2 분기", "3 분기", "4 분기"]);
    assert!(words(&drawn).contains(&"판매"));
}

#[test]
fn 원형_대_가로_막대는_뒤의_조각을_막대로_뺀다() {
    let tail = r#"<c:ofPieType val="bar"/><c:gapWidth val="100"/><c:secondPieSize val="75"/><c:serLines/>"#;
    let drawn = render(&pie("ofPieChart", tail, &[10.0, 3.5, 1.5, 1.2]), W, H);
    let (gray, yellow) = (filled(&drawn, GRAY)[1], filled(&drawn, YELLOW)[1]);
    close(gray.x, 19338.0, NEAR, "막대의 왼쪽");
    close(gray.y, 5994.0, NEAR, "막대의 위");
    close(gray.width, 4884.0, NEAR, "막대의 폭");
    close(yellow.y + yellow.height, 15726.0, NEAR, "막대의 아래");
    close(gray.height / yellow.height, 1.5 / 1.2, 1e-6, "두 조각의 비");
    // 뺀 조각을 묶은 조각은 넷째 다음 색이다.
    assert_eq!(filled(&drawn, rgb(40, 155, 110)).len(), 1);
}

#[test]
fn 주식형은_고저선과_시가_종가_막대를_그린다() {
    let none = r#"<c:spPr><a:ln><a:noFill/></a:ln></c:spPr><c:marker><c:symbol val="none"/></c:marker>"#;
    let xml = chart(&Spec {
        kind: "stockChart",
        head: "",
        tail: "<c:hiLowLines/><c:upDownBars><c:gapWidth val=\"150\"/></c:upDownBars>",
        series: &[
            ("시가", &[44.0, 22.0]),
            ("고가", &[55.0, 57.0]),
            ("저가", &[11.0, 12.0]),
            ("종가", &[32.0, 35.0]),
        ],
        categories: &["1 월", "2 월"],
        title: true,
        across: false,
        axis: r#"<c:numFmt formatCode="General"/>"#,
    })
    .replace("</c:tx>", &format!("</c:tx>{none}"));
    let drawn = render(&xml, W, H);
    // 첫 항목은 44에서 32로 내려 어둡고, 둘째는 22에서 35로 올라 희다. 흰 도형의 첫째는 바탕이다.
    let (down, up) = (filled(&drawn, rgb(64, 64, 64)), filled(&drawn, rgb(255, 255, 255)));
    assert_eq!((down.len(), up.len()), (1, 2));
    close(down[0].height / up[1].height, 12.0 / 13.0, 1e-6, "몸통의 비");
    let ranges: Vec<_> = all(&drawn)
        .into_iter()
        .filter_map(|item| match item {
            Item::Path(path) if path.fill.is_none() => Some(bounds(path)),
            _ => None,
        })
        .filter(|line| line.width == 0.0 && (line.x - (down[0].x + down[0].width / 2.0)).abs() < 1.0)
        .collect();
    assert_eq!(ranges.len(), 1);
    close(
        ranges[0].height / down[0].height,
        44.0 / 12.0,
        1e-6,
        "고저선과 몸통의 비",
    );
}

#[test]
fn 빈_값에서_선이_끊긴다() {
    let xml = chart(&Spec {
        kind: "lineChart",
        head: "",
        tail: "",
        series: &[("계열 1", &[1.0, 2.0, 3.0, 4.0, 5.0])],
        categories: &["가", "나", "다", "라", "마"],
        title: false,
        across: false,
        axis: "",
    });
    let lines = |xml: &str| {
        let drawn = render(xml, W, H);
        all(&drawn)
            .into_iter()
            .filter(|item| matches!(item, Item::Path(path) if path.fill.is_none() && path.stroke.as_ref().is_some_and(|line| line.width == 225.0)))
            .count()
    };
    // 범례의 선 하나를 더한 수
    assert_eq!(lines(&xml), 2);
    let gap = xml.replace(r#"<c:pt idx="2"><c:v>3</c:v></c:pt>"#, "");
    assert_ne!(gap, xml);
    assert_eq!(lines(&gap), 3);
}

#[test]
fn 이름표는_형식과_이름을_따른다() {
    let label = r#"<c:dLbls><c:numFmt formatCode="0.0_);[빨강](0.0)" sourceLinked="0"/><c:showVal val="1"/><c:showSerName val="1"/><c:separator> </c:separator></c:dLbls>"#;
    let xml =
        bars(false, "clustered", &[("수입", &[1.53, -2.24])], false).replace("</c:tx>", &format!("</c:tx>{label}"));
    let drawn = render(&xml, W, H);
    let words = words(&drawn);
    assert!(
        words.contains(&"수입 1.5") && words.contains(&"수입 (2.2)"),
        "{words:?}"
    );
}

#[test]
fn 그리지_못한_것을_말한다() {
    let xml = bars(false, "clustered", &THREE, true)
        .replace("<c:plotArea>", r#"<c:plotArea><c:layout><c:manualLayout/></c:layout>"#)
        .replace("</c:tx>", "</c:tx><c:trendline/>");
    let drawn = render(&xml, W, H);
    let elements: Vec<&str> = drawn.omitted.iter().map(|note| note.element.as_str()).collect();
    assert_eq!(elements, ["trendline", "plotArea/manualLayout"]);
    // 아는 것만 있는 차트에는 할 말이 없다.
    assert_eq!(render(&bars(false, "clustered", &THREE, true), W, H).omitted, []);
}

#[test]
fn 묶음이_반원이면_이음선은_두_원의_바깥_접선이다() {
    let tail = r#"<c:ofPieType val="pie"/><c:gapWidth val="100"/><c:secondPieSize val="75"/><c:serLines/>"#;
    let drawn = render(&pie("ofPieChart", tail, &[11.0, 11.0, 11.0, 11.0]), W, H);
    let lines: Vec<_> = all(&drawn)
        .into_iter()
        .filter_map(|item| match item {
            Item::Path(path) if path.fill.is_none() => Some(bounds(path)),
            _ => None,
        })
        .collect();
    let [upper, lower] = lines[..] else { panic!("{lines:?}") };
    // 한글의 그림에서 잰 선의 끝
    for (line, (top, bottom)) in [(upper, (5424.0, 6792.0)), (lower, (14952.0, 16320.0))] {
        close(line.x, 7338.0, NEAR, "선의 왼쪽 끝");
        close(line.x + line.width, 21846.0, NEAR, "선의 오른쪽 끝");
        close(line.y, top, NEAR, "선의 위");
        close(line.y + line.height, bottom, NEAR, "선의 아래");
    }
}

#[test]
fn 칸에_들지_않는_이름은_눈금의_왼쪽_아래로_기운다() {
    let xml = chart(&Spec {
        kind: "bar3DChart",
        head: r#"<c:barDir val="col"/><c:grouping val="clustered"/>"#,
        tail: r#"<c:gapWidth val="150"/>"#,
        series: &[
            ("계열 1", &[4.3, 2.5, 3.5, 4.5, 45.0]),
            ("계열 2", &[2.4, 4.4, 1.8, 2.8, 44.0]),
            ("계열 3", &[2.0, 2.0, 3.0, 5.0, 43.0]),
        ],
        categories: &["항목 1", "항목 2", "항목 3", "항목 4", "추가항목"],
        title: true,
        across: false,
        axis: "",
    });
    let drawn = render(&xml, W, H);
    let starts: Vec<_> = all(&drawn)
        .into_iter()
        .filter_map(|item| match item {
            Item::Group(group) => match &group.items[..] {
                [Item::Text(text)] => Some(group.transform.apply(text.origin)),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(starts.len(), 5);
    // 한글의 그림에서 잰 글자의 테두리(5058..7326, 14640..16836)와 글꼴의 획 자리로 셈한 기준선의 첫머리
    close(starts[0].x, 5530.0, 180.0, "첫 이름의 왼쪽");
    close(starts[0].y, 16900.0, 180.0, "첫 이름의 아래");
    // 이웃한 이름 사이(8226 - 5058)
    close(starts[1].x - starts[0].x, 3168.0, 120.0, "이름 사이");
}

#[test]
fn 입체_막대는_숫자의_폭과_상관없이_같은_가운데에_선다() {
    // 값의 자릿수만 다른 두 차트. 한글의 그림에서 잰 앞면 왼쪽 끝은 3906(한 자리)과 4062(두 자리)다.
    let left = |grouping: &str| {
        let xml = bars(false, grouping, &THREE, true).replace("barChart", "bar3DChart");
        let drawn = render(&xml, W, H);
        let bar = filled(&drawn, BLUE)[1];
        // 앞면의 왼쪽 끝은 첫 막대에서 간격의 절반과 깊이의 0.3배만큼 왼쪽이다.
        (bar.x, bar.width)
    };
    // 한글의 그림에서 잰 첫 막대의 왼쪽(테두리 빼고)
    close(left("clustered").0, 5190.0, 130.0, "묶은 막대의 왼쪽");
    close(left("stacked").0, 5946.0, 130.0, "누적 막대의 왼쪽");
}
