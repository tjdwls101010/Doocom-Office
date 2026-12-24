//! 표의 칸이 표를 덮는지

use doocom_model::validate::{CellPlace, tiling_problem};

fn problem(rows: usize, columns: usize, cells: &[[usize; 4]]) -> bool {
    let place = |&[row, column, row_span, column_span]: &[usize; 4]| CellPlace {
        row,
        column,
        row_span,
        column_span,
    };
    let cells: Vec<CellPlace> = cells.iter().map(place).collect();
    tiling_problem(rows, columns, &cells).is_some()
}

#[test]
fn 합친_칸까지_빈틈없이_덮으면_문제가_없다() {
    // 첫 줄은 두 칸을 합쳤고, 둘째 줄부터 왼쪽 칸이 두 줄을 합쳤다.
    assert!(!problem(
        3,
        2,
        &[[0, 0, 1, 2], [1, 0, 2, 1], [1, 1, 1, 1], [2, 1, 1, 1]]
    ));
}

#[test]
fn 덮지_못한_표마다_문제를_말한다() {
    for (what, cells) in [
        ("빈틈", &[[0, 0, 1, 1], [0, 1, 1, 1], [1, 0, 1, 1]][..]),
        ("겹침", &[[0, 0, 2, 1], [0, 1, 1, 1], [1, 0, 1, 1]]),
        ("벗어남", &[[0, 0, 1, 2], [1, 0, 1, 3]]),
        ("차례", &[[0, 1, 2, 1], [0, 0, 2, 1]]),
        ("빈 칸", &[[0, 0, 2, 2], [1, 1, 0, 1]]),
        ("칸 없음", &[]),
    ] {
        assert!(problem(2, 2, cells), "{what}");
    }
}

/// 파일에는 아무 크기나 적을 수 있다. 메모리는 적힌 크기가 아니라 칸의 수만큼만 쓴다.
#[test]
fn 큰_수를_적은_표도_칸의_수만큼만_셈한다() {
    const MAX: usize = usize::MAX;
    assert!(!problem(MAX, MAX, &[[0, 0, MAX, MAX]]));
    assert!(!problem(
        MAX,
        MAX,
        &[[0, 0, 1, MAX], [1, 0, MAX - 1, 1], [1, 1, MAX - 1, MAX - 1]]
    ));
    assert!(problem(MAX, MAX, &[[0, 0, 1, 1]]));
    assert!(problem(MAX, MAX, &[[1, 1, MAX, 1]]), "줄이 넘친다");
    assert!(problem(MAX, MAX, &[[1, 1, 1, MAX]]), "열이 넘친다");
    // 64비트에서 더하면 0으로 돌아가는 자리다.
    assert!(problem(1, 1, &[[0, MAX, 1, 1]]));
    assert!(problem(1, 1, &[[MAX, 0, 1, 1]]));
}

#[test]
fn 줄이나_열이_없는_표는_덮인_것이_아니다() {
    assert!(problem(1, 0, &[]));
    assert!(problem(0, 1, &[]));
    assert!(problem(0, 0, &[]));
}

#[test]
fn 넓은_칸의_아래를_나눠_덮어도_겹침과_빈틈을_가린다() {
    let wide = [0, 0, 1, 4];
    assert!(!problem(
        3,
        4,
        &[
            wide,
            [1, 0, 1, 1],
            [1, 1, 2, 2],
            [1, 3, 1, 1],
            [2, 0, 1, 1],
            [2, 3, 1, 1]
        ]
    ));
    // 가운데의 두 줄짜리 칸을 셋째 줄에서 다시 덮는다.
    assert!(problem(
        3,
        4,
        &[wide, [1, 0, 1, 1], [1, 1, 2, 2], [1, 3, 1, 1], [2, 0, 1, 2]]
    ));
    assert!(problem(
        3,
        4,
        &[wide, [1, 0, 1, 1], [1, 1, 2, 2], [1, 3, 1, 1], [2, 0, 1, 1]]
    ));
}
