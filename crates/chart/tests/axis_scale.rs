//! 자동 값축의 눈금. 기대값은 값과 차트 크기만 바꾼 문서를 한글 2020으로 찍은 PDF에서 읽은 숫자다.

mod common;

use common::*;

/// 첫 숫자, 마지막 숫자, 단위
type Ticks = (f64, f64, f64);

fn expect(across: bool, width: f64, height: f64, values: &[f64], (first, last, step): Ticks) {
    let xml = bars(across, "clustered", &[("계열 1", values)], false);
    let drawn = render(&xml, width, height);
    let numbers: Vec<f64> = words(&drawn).iter().filter_map(|word| word.parse().ok()).collect();
    let count = ((last - first) / step).round() as usize;
    assert_eq!(numbers.len(), count + 1, "{values:?}의 눈금 {numbers:?}");
    for (i, number) in numbers.iter().enumerate() {
        assert!(
            (number - (first + step * i as f64)).abs() < 1e-9,
            "{values:?}의 눈금 {numbers:?}"
        );
    }
}

#[test]
fn 세로_값축은_높이에_맞는_단위를_고른다() {
    let usual = |values: &[f64], ticks| expect(false, 32250.0, 18750.0, values, ticks);
    usual(&[9.5, 9.8, 9.8, 9.8], (8.0, 10.0, 0.5));
    usual(&[95.0, 98.0, 98.0, 98.0], (80.0, 100.0, 5.0));
    usual(&[9.6, 9.8, 9.8, 9.8], (8.6, 10.0, 0.2));
    usual(&[9.4, 9.8, 9.8, 9.8], (8.0, 10.0, 0.5));
    usual(&[9.7, 9.8, 9.8, 9.8], (8.6, 10.0, 0.2));
    usual(&[9.5, 9.9, 9.9, 9.9], (8.0, 10.5, 0.5));
    usual(&[96.0, 98.0, 98.0, 98.0], (86.0, 100.0, 2.0));
    usual(&[2.9, 3.0, 3.0, 3.0], (2.6, 3.1, 0.1));
    usual(&[19.0, 20.0, 20.0, 20.0], (17.0, 20.5, 0.5));
    usual(&[85.0, 98.0, 98.0, 98.0], (75.0, 100.0, 5.0));
    usual(&[3.0, 3.0, 3.0, 3.0], (0.0, 3.5, 0.5));
    usual(&[9.5, 10.0, 10.0, 10.0], (8.0, 10.5, 0.5));
    usual(&[9.6, 10.1, 10.1, 10.1], (8.0, 10.5, 0.5));
    usual(&[9.7, 10.2, 10.2, 10.2], (8.5, 10.5, 0.5));
    usual(&[9.6, 9.95, 9.95, 9.95], (8.6, 10.0, 0.2));
    usual(&[2.0, 6.0, 6.0, 6.0], (0.0, 7.0, 1.0));
    usual(&[4.65, 4.78, 4.89, 4.95], (4.0, 5.0, 0.2));
    usual(&[290.0, 300.0, 300.0, 300.0], (288.0, 302.0, 2.0));
}

#[test]
fn 낮은_차트는_성기고_높은_차트는_촘촘하다() {
    expect(false, 32250.0, 15000.0, &[3.0, 3.0, 3.0, 3.0], (0.0, 4.0, 1.0));
    expect(false, 32250.0, 15000.0, &[4.4, 4.4, 4.4, 4.4], (0.0, 5.0, 1.0));
    expect(false, 32250.0, 15000.0, &[1.0, 5.0, 5.0, 5.0], (0.0, 6.0, 2.0));
    expect(false, 32250.0, 22000.0, &[6.0, 6.0, 6.0, 6.0], (0.0, 7.0, 1.0));
    expect(false, 32250.0, 26000.0, &[3.0, 3.0, 3.0, 3.0], (0.0, 3.5, 0.5));
    expect(false, 32250.0, 26000.0, &[2.0, 4.5, 4.5, 4.5], (0.0, 5.0, 0.5));
    expect(false, 32250.0, 26000.0, &[2.9, 3.0, 3.0, 3.0], (2.6, 3.05, 0.05));
}

#[test]
fn 가로_값축은_숫자가_겹치지_않는_단위를_고른다() {
    let near = [2.9, 3.0, 3.0, 3.0];
    expect(true, 24000.0, 18750.0, &near, (2.6, 3.1, 0.1));
    expect(true, 28000.0, 18750.0, &near, (2.6, 3.1, 0.1));
    expect(true, 32250.0, 18750.0, &near, (2.6, 3.1, 0.1));
    expect(true, 36000.0, 18750.0, &near, (2.6, 3.05, 0.05));
    expect(true, 42000.0, 18750.0, &near, (2.6, 3.05, 0.05));
    let spread = [4.65, 4.78, 4.89, 4.95];
    expect(true, 32250.0, 18750.0, &spread, (4.1, 5.0, 0.1));
    expect(true, 42000.0, 18750.0, &spread, (4.1, 5.0, 0.1));
    expect(true, 32250.0, 18750.0, &[9.5, 9.8, 9.8, 9.8], (8.4, 10.0, 0.2));
}

#[test]
fn 문서가_정한_범위와_단위와_표시_단위를_따른다() {
    let axis = r#"<c:scaling><c:max val="500000000"/></c:scaling><c:numFmt formatCode="General"/><c:majorUnit val="100000000"/><c:dispUnits><c:builtInUnit val="hundredMillions"/></c:dispUnits>"#;
    let xml = chart(&Spec {
        kind: "barChart",
        head: r#"<c:barDir val="bar"/>"#,
        tail: "",
        series: &[("혜택", &[153176344.0, 250000000.0])],
        categories: &["가", "나"],
        title: false,
        across: true,
        axis,
    });
    let drawn = render(&xml, 32250.0, 18750.0);
    let numbers: Vec<&str> = words(&drawn).into_iter().filter(|w| w.parse::<f64>().is_ok()).collect();
    assert_eq!(numbers, ["0", "1", "2", "3", "4", "5"]);
    let bars = filled(&drawn, BLUE);
    // 첫 도형은 범례의 네모다. 막대의 길이는 값에 비례한다.
    close(
        bars[1].width / bars[2].width,
        153176344.0 / 250000000.0,
        1e-6,
        "막대의 비율",
    );
}

#[test]
fn 음수가_있으면_축이_아래로도_늘고_막대는_0에서_자란다() {
    let xml = bars(false, "clustered", &[("계열 1", &[-3.0, 4.0])], false);
    let drawn = render(&xml, 32250.0, 18750.0);
    let bars = filled(&drawn, BLUE);
    close(bars[1].y, bars[2].y + bars[2].height, 0.01, "두 막대가 만나는 0");
    close(bars[1].height / bars[2].height, 0.75, 1e-6, "길이의 비");
    assert!(words(&drawn).contains(&"-4"), "{:?}", words(&drawn));
}
