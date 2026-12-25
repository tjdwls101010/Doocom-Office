//! 값·축·범례·이름표의 뜻. 실제 문서에 쓰인 것이 없는 것은 기대값을 명세(ECMA-376 Part 1의 18.8.31과 21.2.2)에서 가져온다.

mod common;

use common::*;
use doocom_chart::ChartDrawing;
use doocom_geom::drawing::*;

const W: f64 = 32250.0;
const H: f64 = 18750.0;

/// 0부터 `max`까지의 범위
fn range(max: u32) -> String {
    format!(r#"<c:scaling><c:min val="0"/><c:max val="{max}"/></c:scaling>"#)
}

fn columns(values: &[f64], axis: &str) -> String {
    let names = &FOUR[..values.len()];
    chart(&Spec {
        kind: "barChart",
        head: r#"<c:barDir val="col"/>"#,
        tail: r#"<c:gapWidth val="150"/>"#,
        series: &[("계열 1", values)],
        categories: names,
        title: false,
        across: false,
        axis,
    })
}

fn with_format(xml: &str, code: &str) -> String {
    xml.replace(
        "<c:val><c:numLit>",
        &format!("<c:val><c:numLit><c:formatCode>{code}</c:formatCode>"),
    )
}

/// 이 글을 적은 자리
fn spot(chart: &ChartDrawing, word: &str) -> Point {
    let found = texts(chart).into_iter().find(|text| text.text == word);
    found.unwrap_or_else(|| panic!("{word}: {:?}", words(chart))).origin
}

/// 범례의 네모를 뺀 막대
fn columns_of(chart: &ChartDrawing) -> Vec<Rect> {
    filled(chart, BLUE)[1..].to_vec()
}

#[test]
fn 일반_형식을_데이터에_맡긴_값축은_데이터의_형식을_따른다() {
    let linked = r#"<c:numFmt formatCode="General" sourceLinked="1"/>"#;
    let drawn = render(&with_format(&columns(&[0.25, 0.75], linked), "0%"), W, H);
    assert!(words(&drawn).contains(&"20%"), "{:?}", words(&drawn));
    // 축이 형식을 적어 두면 데이터가 일반 형식이어도 축의 것을 쓴다. 한글이 100% 누적 차트를 그렇게 찍는다.
    let percent = bars(false, "percentStacked", &THREE, false)
        .replace(r#"formatCode="0%""#, r#"formatCode="0%" sourceLinked="1""#);
    let drawn = render(&with_format(&percent, "General"), W, H);
    assert!(words(&drawn).contains(&"20%"), "{:?}", words(&drawn));
    // 데이터의 형식이 백분율이 아니어도 100% 누적의 축은 백분율이다.
    let plain = percent.replace(r#"formatCode="0%""#, r#"formatCode="General""#);
    let drawn = render(&with_format(&plain, "#,##0"), W, H);
    assert!(words(&drawn).contains(&"20%"), "{:?}", words(&drawn));
}

/// 값 하나를 이 형식의 이름표로 적은 글
fn formatted(value: f64, code: &str) -> (String, usize) {
    let code = code
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");
    let label = format!(r#"<c:dLbls><c:numFmt formatCode="{code}" sourceLinked="0"/><c:showVal val="1"/></c:dLbls>"#);
    let axis = r#"<c:delete val="1"/>"#;
    let xml = columns(&[value], axis).replace("</c:tx>", &format!("</c:tx>{label}"));
    let drawn = render(&xml, W, H);
    let word = words(&drawn)
        .into_iter()
        .find(|word| !["항목 1", "계열 1"].contains(word));
    (word.unwrap_or_default().to_owned(), drawn.omitted.len())
}

#[test]
fn 자리_끝의_쉼표마다_천으로_나눈다() {
    assert_eq!(formatted(1500.0, "#,##0,.0"), ("1.5".into(), 0));
    assert_eq!(formatted(1234567.0, "#,##0,"), ("1,235".into(), 0));
    assert_eq!(formatted(12_345_678.0, "0.0,,"), ("12.3".into(), 0));
    assert_eq!(formatted(1500.0, "#,##0.0"), ("1,500.0".into(), 0));
}

#[test]
fn 조건이_있는_형식은_조건에_맞는_구역을_쓴다() {
    let code = r#"[>=1000000]0.0,,"M";[>=1000]0.0,"K";0"#;
    assert_eq!(formatted(500.0, code), ("500".into(), 0));
    assert_eq!(formatted(2500.0, code), ("2.5K".into(), 0));
    assert_eq!(formatted(3_200_000.0, code), ("3.2M".into(), 0));
    assert_eq!(formatted(-5.0, "[<0]0.0;[=0]\"없음\";0"), ("5.0".into(), 0));
    // 맞는 구역이 없으면 일반 숫자로 적고 말한다.
    assert_eq!(formatted(7.0, "[>10]0.0;[<5]0.00"), ("7".into(), 1));
}

/// `General` 앞의 G는 그냥 글자다.
#[test]
fn 일반_형식의_앞에_글자를_둘_수_있다() {
    assert_eq!(formatted(7.0, "G General"), ("G 7".into(), 0));
    assert_eq!(formatted(7.0, "General\"개\""), ("7개".into(), 0));
}

#[test]
fn 날짜_형식은_1899년_12월_30일부터_센_날이다() {
    // 18.17.4.1: 1900년 체계에서 1은 1900년 1월 1일이고 60은 있지도 않은 2월 29일이다.
    assert_eq!(formatted(44927.0, "yyyy-mm-dd"), ("2023-01-01".into(), 0));
    assert_eq!(formatted(45291.0, "yy.m.d"), ("23.12.31".into(), 0));
    assert_eq!(
        formatted(45351.0, r#"yyyy"년" m"월" d"일""#),
        ("2024년 2월 29일".into(), 0)
    );
    assert_eq!(formatted(1.0, "yyyy-mm-dd"), ("1900-01-01".into(), 0));
    assert_eq!(formatted(61.0, "m/d/yyyy"), ("3/1/1900".into(), 0));
    assert_eq!(formatted(44927.75, "h:mm AM/PM"), ("6:00 PM".into(), 0));
    assert_eq!(
        formatted(44927.5, "[$-412]mmm d, hh:mm:ss"),
        ("Jan 1, 12:00:00".into(), 0)
    );
    // 흐른 시간은 다루지 않으므로 말한다.
    assert_eq!(formatted(1.5, "[h]:mm").1, 1);
}

#[test]
fn 날짜_축의_번호는_날짜로_적는다() {
    let points: String = [44927, 44958, 45291]
        .iter()
        .enumerate()
        .map(|(i, day)| format!(r#"<c:pt idx="{i}"><c:v>{day}</c:v></c:pt>"#))
        .collect();
    let dated = |source: &str, axis: &str| {
        let cache = format!("<c:formatCode>{source}</c:formatCode>{points}");
        let xml = columns(&[1.0, 2.0, 3.0], "").replace("catAx", "dateAx");
        let (head, rest) = xml.split_once("<c:cat>").expect("항목");
        let (_, tail) = rest.split_once("</c:cat>").expect("항목의 끝");
        let xml = format!("{head}<c:cat><c:numRef><c:numCache>{cache}</c:numCache></c:numRef></c:cat>{tail}")
            .replace("<c:dateAx>", &format!("<c:dateAx>{axis}"));
        words(&render(&xml, W, H))
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let own = dated("yyyy-mm-dd", "");
    assert!(
        own.contains(&"2023-01-01".into()) && own.contains(&"2023-12-31".into()),
        "{own:?}"
    );
    // 축이 제 형식을 적으면 그것이 앞선다.
    let axis = dated("yyyy-mm-dd", r#"<c:numFmt formatCode="m/d" sourceLinked="0"/>"#);
    assert!(axis.contains(&"2/1".into()), "{axis:?}");
}

#[test]
fn 항목_축의_crosses는_항목_축이_지나는_값이다() {
    // 21.2.2.36: 이 축이 직각인 축을 지나는 자리. 둘째 값축의 `crosses="max"`가 그 값축을 항목의 끝에 세우는 것과 같은 읽기다.
    let axis = format!("{}<c:numFmt formatCode=\"0\"/>", range(100));
    let xml = columns(&[30.0, 80.0], &axis).replace("<c:catAx>", r#"<c:catAx><c:crossesAt val="50"/>"#);
    let bars = columns_of(&render(&xml, W, H));
    close(bars[0].y, bars[1].y + bars[1].height, 0.01, "50에서 만난다");
    close(bars[0].height / bars[1].height, 20.0 / 30.0, 1e-6, "50에서 잰 길이");
}

#[test]
fn 값축은_정해진_번호의_항목_앞이나_끝에_선다() {
    let axis = |extra: &str| format!("{}<c:numFmt formatCode=\"0\"/>{extra}", range(80));
    let left = |extra: &str| {
        let drawn = render(&columns(&[30.0, 60.0, 40.0, 50.0], &axis(extra)), W, H);
        (spot(&drawn, "80").x, columns_of(&drawn))
    };
    let (first, bars) = left("");
    let band = bars[1].x - bars[0].x;
    // 셋째 항목 앞이면 두 칸 오른쪽이다. 막대는 그대로 0에서 자란다.
    let (third, moved) = left(r#"<c:crossesAt val="3"/>"#);
    close(third - first, 2.0 * band, 60.0, "축이 옮겨 간 거리");
    close(moved[0].height, bars[0].height, 0.01, "막대의 높이");
    let (last, _) = left(r#"<c:crosses val="max"/>"#);
    assert!(last > bars[3].x + bars[3].width, "오른쪽 끝");
}

fn labelled(group: &str, own: &str) -> ChartDrawing {
    let xml = columns(&[123.0, 456.0], r#"<c:delete val="1"/>"#)
        .replace("</c:tx>", &format!("</c:tx>{own}"))
        .replace("<c:gapWidth", &format!("{group}<c:gapWidth"));
    render(&xml, W, H)
}

#[test]
fn 점의_이름표는_적지_않은_것을_위에서_물려받는다() {
    let yellow = r#"<c:spPr><a:solidFill><a:srgbClr val="FFFF00"/></a:solidFill></c:spPr>"#;
    let drawn = labelled(
        "",
        &format!(
            r#"<c:dLbls><c:dLbl><c:idx val="0"/>{yellow}</c:dLbl><c:numFmt formatCode="0.0" sourceLinked="0"/><c:showVal val="1"/></c:dLbls>"#
        ),
    );
    assert!(
        words(&drawn).contains(&"123.0") && words(&drawn).contains(&"456.0"),
        "{:?}",
        words(&drawn)
    );
    assert_eq!(filled(&drawn, rgb(255, 255, 0)).len(), 1);
    // 끈 것은 물려받지 않는다.
    let off = labelled(
        "",
        r#"<c:dLbls><c:dLbl><c:idx val="0"/><c:showVal val="0"/></c:dLbl><c:showVal val="1"/></c:dLbls>"#,
    );
    assert!(
        !words(&off).contains(&"123") && words(&off).contains(&"456"),
        "{:?}",
        words(&off)
    );
}

#[test]
fn 계열의_이름표는_적지_않은_것을_차트에서_물려받는다() {
    let group = r#"<c:dLbls><c:showVal val="1"/></c:dLbls>"#;
    let drawn = labelled(
        group,
        r#"<c:dLbls><c:dLbl><c:idx val="0"/><c:delete val="1"/></c:dLbl></c:dLbls>"#,
    );
    assert!(
        !words(&drawn).contains(&"123") && words(&drawn).contains(&"456"),
        "{:?}",
        words(&drawn)
    );
    let gone = labelled(group, r#"<c:dLbls><c:delete val="1"/></c:dLbls>"#);
    assert!(!words(&gone).contains(&"456"), "{:?}", words(&gone));
}

fn pie(kind: &str, tail: &str, values: &[f64], labels: &str) -> ChartDrawing {
    let xml = chart(&Spec {
        kind,
        head: r#"<c:varyColors val="1"/>"#,
        tail,
        series: &[("판매", values)],
        categories: &FOUR[..values.len()],
        title: false,
        across: false,
        axis: "",
    });
    render(&xml.replace("</c:tx>", &format!("</c:tx>{labels}")), W, H)
}

#[test]
fn 원형의_백분율은_이름표의_형식을_따른다() {
    let label = |format: &str| format!(r#"<c:dLbls>{format}<c:showPercent val="1"/></c:dLbls>"#);
    let fine = pie(
        "pieChart",
        "",
        &[1.0, 2.0],
        &label(r#"<c:numFmt formatCode="0.0%" sourceLinked="0"/>"#),
    );
    assert!(
        words(&fine).contains(&"33.3%") && words(&fine).contains(&"66.7%"),
        "{:?}",
        words(&fine)
    );
    let usual = pie("pieChart", "", &[1.0, 2.0], &label(""));
    assert!(words(&usual).contains(&"33%"), "{:?}", words(&usual));
}

#[test]
fn 숨긴_범례_항목의_번호는_뒤집기_전의_번호다() {
    let hidden = r#"<c:legendEntry><c:idx val="0"/><c:delete val="1"/></c:legendEntry>"#;
    let xml = bars(false, "stacked", &THREE, false).replace("<c:legend>", &format!("<c:legend>{hidden}"));
    let drawn = render(&xml, W, H);
    let names: Vec<_> = words(&drawn)
        .into_iter()
        .filter(|word| word.starts_with("계열"))
        .collect();
    assert_eq!(names, ["계열 3", "계열 2"]);
}

#[test]
fn 둘째_값축도_뒤집기와_제목과_눈금선을_따른다() {
    let numbers: String = [0, 300]
        .iter()
        .enumerate()
        .map(|(i, v)| format!(r#"<c:pt idx="{i}"><c:v>{v}</c:v></c:pt>"#))
        .collect();
    let line = format!(
        r#"<c:lineChart><c:marker val="0"/><c:ser><c:idx val="1"/><c:tx><c:v>선</c:v></c:tx><c:val><c:numLit>{numbers}</c:numLit></c:val></c:ser><c:axId val="1"/><c:axId val="4"/></c:lineChart>"#
    );
    let axis = r#"<c:valAx><c:axId val="4"/><c:axPos val="r"/><c:scaling><c:orientation val="maxMin"/><c:min val="0"/><c:max val="300"/></c:scaling><c:majorGridlines><c:spPr><a:ln><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill></a:ln></c:spPr></c:majorGridlines><c:title><c:tx><c:rich><a:p><a:r><a:t>둘째</a:t></a:r></a:p></c:rich></c:tx></c:title><c:numFmt formatCode="0"/><c:crosses val="max"/></c:valAx>"#;
    let xml = columns(&[30.0, 60.0], &range(80))
        .replace("</c:barChart>", &format!("</c:barChart>{line}"))
        .replace("</c:plotArea>", &format!("{axis}</c:plotArea>"));
    let drawn = render(&xml, W, H);
    assert!(spot(&drawn, "300").y > spot(&drawn, "100").y, "300이 아래에 온다");
    // 0에서 300으로 가는 선은 위에서 아래로 내려간다.
    let ends: Vec<Point> = all(&drawn)
        .into_iter()
        .filter_map(|item| match item {
            Item::Path(path) if path.stroke.as_ref().is_some_and(|line| line.paint.color == ORANGE) => {
                match path.segments[..] {
                    [Segment::Move(a), Segment::Line(b)] if a.y != b.y => Some([a, b]),
                    _ => None,
                }
            }
            _ => None,
        })
        .flatten()
        .collect();
    assert!(ends[0].y < ends[1].y, "{ends:?}");
    assert!(words(&drawn).contains(&"둘째"), "{:?}", words(&drawn));
    let green = |item: &&Item| matches!(item, Item::Path(path) if path.stroke.as_ref().is_some_and(|line| line.paint.color == rgb(0, 255, 0)));
    assert_eq!(all(&drawn).iter().filter(|item| green(item)).count(), 7);
}

#[test]
fn 쌓은_막대는_0에서_시작한다() {
    let series: [(&str, &[f64]); 2] = [("계열 1", &[85.0, 90.0]), ("계열 2", &[5.0, 8.0])];
    let drawn = render(&bars(false, "stacked", &series, false), W, H);
    let (lower, upper) = (filled(&drawn, BLUE)[1], filled(&drawn, ORANGE)[1]);
    close(lower.height / upper.height, 17.0, 1e-6, "두 계열의 비");
}

fn stacked(kind: &str, blanks: &str) -> ChartDrawing {
    let xml = chart(&Spec {
        kind,
        head: r#"<c:grouping val="stacked"/>"#,
        tail: r#"<c:marker val="0"/>"#,
        series: &[("계열 1", &[50.0, 50.0, 50.0]), ("계열 2", &[20.0, 7.0, 20.0])],
        categories: &FOUR[..3],
        title: false,
        across: false,
        axis: &range(100),
    })
    .replace(r#"<c:pt idx="1"><c:v>7</c:v></c:pt>"#, "")
    .replace("</c:chart>", &format!("{blanks}</c:chart>"));
    render(&xml, W, H)
}

#[test]
fn 쌓은_영역의_빈_값은_아래_계열에_붙는다() {
    let drawn = stacked("areaChart", "");
    let (lower, upper) = (filled(&drawn, BLUE)[1], filled(&drawn, ORANGE)[1]);
    close(upper.y + upper.height, lower.y, 0.01, "둘째 영역의 바닥");
}

#[test]
fn 빈_값을_0으로_보면_쌓은_선이_이어진다() {
    let count = |drawn: &ChartDrawing| {
        all(drawn)
            .into_iter()
            .filter(|item| matches!(item, Item::Path(path) if path.segments.len() == 3 && path.stroke.as_ref().is_some_and(|line| line.paint.color == ORANGE)))
            .count()
    };
    assert_eq!(count(&stacked("lineChart", r#"<c:dispBlanksAs val="zero"/>"#)), 1);
    assert_eq!(count(&stacked("lineChart", r#"<c:dispBlanksAs val="gap"/>"#)), 0);
}

#[test]
fn 나눈_원형은_0도_한_자리로_센다() {
    let tail = r#"<c:ofPieType val="bar"/><c:splitType val="pos"/><c:splitPos val="2"/><c:gapWidth val="100"/>"#;
    let label = r#"<c:dLbls><c:showVal val="1"/></c:dLbls>"#;
    // 뒤의 두 점이 0이므로 첫째와 둘째는 큰 원에 남는다. 두 조각을 합친 상자는 원이다.
    let drawn = pie("ofPieChart", tail, &[10.0, 5.0, 0.0, 0.0], label);
    let (blue, orange) = (filled(&drawn, BLUE)[1], filled(&drawn, ORANGE)[1]);
    let left = blue.x.min(orange.x);
    let right = (blue.x + blue.width).max(orange.x + orange.width);
    let top = blue.y.min(orange.y);
    let bottom = (blue.y + blue.height).max(orange.y + orange.height);
    close(right - left, bottom - top, 20.0, "한 원의 가로와 세로");
    assert!(
        words(&drawn).contains(&"10") && words(&drawn).contains(&"5"),
        "{:?}",
        words(&drawn)
    );
}

#[test]
fn 뒤집힌_값축에서도_바깥_이름표는_막대_밖이다() {
    let axis = r#"<c:scaling><c:orientation val="maxMin"/><c:min val="0"/><c:max val="100"/></c:scaling><c:numFmt formatCode="0"/>"#;
    let label = r#"<c:dLbls><c:dLblPos val="outEnd"/><c:showVal val="1"/></c:dLbls>"#;
    let drawn = render(
        &columns(&[55.0], axis).replace("</c:tx>", &format!("</c:tx>{label}")),
        W,
        H,
    );
    let bar = columns_of(&drawn)[0];
    // 글의 윗부분(기준선에서 글자 크기의 0.74배 위)까지 막대 아래에 있다.
    assert!(spot(&drawn, "55").y - 740.0 > bar.y + bar.height, "{bar:?}");
}

#[test]
fn 세운_이름과_좁은_숫자는_겹치지_않게_건너뛴다() {
    let values = [1.0; 40];
    let names: Vec<String> = (0..40).map(|i| format!("가{i}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let many = |body: &str| {
        let xml = chart(&Spec {
            kind: "barChart",
            head: r#"<c:barDir val="col"/>"#,
            tail: "",
            series: &[("계열 1", &values)],
            categories: &names,
            title: false,
            across: false,
            axis: "",
        });
        let style = format!("<c:catAx><c:txPr>{body}</c:txPr>");
        render(&xml.replace("<c:catAx>", &style), W, H)
    };
    // 세운 글자의 기둥 사이가 글자 폭(0.97)보다 넓다.
    let mut columns: Vec<f64> = texts(&many(r#"<a:bodyPr vert="eaVert"/>"#))
        .into_iter()
        .filter(|text| text.text == "가")
        .map(|text| text.origin.x)
        .collect();
    columns.sort_by(f64::total_cmp);
    assert!(
        columns.len() > 5 && columns.windows(2).all(|pair| pair[1] - pair[0] > 970.0),
        "{columns:?}"
    );
    let axis =
        r#"<c:scaling><c:min val="0"/><c:max val="200"/></c:scaling><c:numFmt formatCode="0"/><c:majorUnit val="10"/>"#;
    let xml = chart(&Spec {
        kind: "barChart",
        head: r#"<c:barDir val="bar"/>"#,
        tail: "",
        series: &[("계열 1", &[50.0])],
        categories: &["가"],
        title: false,
        across: true,
        axis,
    });
    let drawn = render(&xml, 15000.0, H);
    let mut ends: Vec<(f64, f64)> = texts(&drawn)
        .into_iter()
        .filter(|text| text.text.parse::<f64>().is_ok())
        .map(|text| (text.origin.x, text.origin.x + 550.0 * text.text.len() as f64))
        .collect();
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(
        ends.len() > 1 && ends.windows(2).all(|pair| pair[1].0 >= pair[0].1),
        "{ends:?}"
    );
}

#[test]
fn 아래_범례의_바탕을_칠한다() {
    let legend = r#"<c:legendPos val="b"/><c:spPr><a:solidFill><a:srgbClr val="123456"/></a:solidFill></c:spPr>"#;
    let xml = bars(false, "clustered", &THREE, false).replace(r#"<c:legendPos val="r"/>"#, legend);
    let drawn = render(&xml, W, H);
    let [plate] = filled(&drawn, rgb(0x12, 0x34, 0x56))[..] else {
        panic!("바탕이 하나 있어야 한다")
    };
    let name = spot(&drawn, "계열 3");
    assert!(
        plate.x < spot(&drawn, "계열 1").x && plate.x + plate.width > name.x + 2790.0,
        "{plate:?}"
    );
    assert!(plate.y < name.y - 740.0 && plate.y + plate.height > name.y, "{plate:?}");
}
