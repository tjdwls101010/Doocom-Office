//! 표의 틀

use doocom_model::table::{Cell, Table};

#[test]
fn 합친_칸은_덮는_자리_어디로_불러도_같은_칸이다() {
    let cell = |row, column, row_span, column_span| Cell {
        row,
        column,
        row_span,
        column_span,
        ..Cell::default()
    };
    // 첫 줄은 두 칸을 합쳤고, 둘째 줄부터 왼쪽 칸이 두 줄을 합쳤다.
    let table = Table {
        rows: 3,
        columns: 2,
        cells: vec![cell(0, 0, 1, 2), cell(1, 0, 2, 1), cell(1, 1, 1, 1), cell(2, 1, 1, 1)],
        spacing: Default::default(),
        padding: Default::default(),
        border_fill: None,
        zones: vec![],
        page_break: Default::default(),
        repeat_header: false,
        fixed: false,
        label: None,
    };
    let at = [(0, 0), (0, 1), (1, 0), (2, 0), (1, 1), (2, 1)].map(|(row, column)| table.cell_at(row, column));
    assert_eq!(at, [Some(0), Some(0), Some(1), Some(1), Some(2), Some(3)]);
    assert_eq!((table.cell_at(3, 0), table.cell_at(0, 2)), (None, None));
}
