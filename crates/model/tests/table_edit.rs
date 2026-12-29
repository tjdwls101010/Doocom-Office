//! 표의 줄과 칸 고치기. 기대값은 종이에 그린 표에서 센 것이다.

use doocom_geom::unit::HwpUnit;
use doocom_model::{
    frame::{Extent, Frame},
    paragraph::{Control, ControlKind, List, ListRole, Paragraph},
    step::ListPlace,
    table::{Block, Cell, Table, TableBreak},
    table_edit::{TableEdit, TableError},
};
use std::sync::Arc;

fn paragraph(text: &str) -> Arc<Paragraph> {
    let mut own = Paragraph::new(Default::default(), Default::default(), Default::default());
    own.insert_text(0, text, None);
    Arc::new(own)
}

/// (글, 줄, 칸, 줄 수, 칸 수). 칸 하나의 크기는 3000×1000이고 칸 사이에 `spacing`을 둔다. 캡션이 하나 있다.
fn table(rows: u16, columns: u16, spacing: i32, cells: &[(&str, u16, u16, u16, u16)]) -> Control {
    let size = |each: i32, span: u16| HwpUnit(each * i32::from(span) + spacing * (i32::from(span) - 1));
    let own = |(_, row, column, row_span, column_span): &(&str, u16, u16, u16, u16)| Cell {
        row: *row,
        column: *column,
        row_span: *row_span,
        column_span: *column_span,
        width: size(3000, *column_span),
        height: size(1000, *row_span),
        ..Cell::default()
    };
    let list = |role, text: &str| List {
        role,
        paragraphs: vec![paragraph(text)],
    };
    let mut lists: Vec<_> = cells.iter().map(|cell| list(ListRole::Cell, cell.0)).collect();
    lists.push(list(ListRole::Caption, "캡션"));
    Control {
        kind: ControlKind::Table,
        pair: None,
        source: None,
        lists,
        table: Some(Box::new(Table {
            rows,
            columns,
            cells: cells.iter().map(own).collect(),
            spacing: HwpUnit(spacing),
            padding: Default::default(),
            border_fill: None,
            zones: vec![],
            page_break: TableBreak::InsideCells,
            repeat_header: true,
            fixed: false,
            label: None,
        })),
        frame: Some(Box::new(Frame {
            width: Extent::Length(size(3000, columns)),
            height: Extent::Length(size(1000, rows)),
            ..Frame::default()
        })),
        object: None,
        setting: None,
    }
}

/// 칸마다 "글@줄,칸 줄수×칸수 너비×높이"
fn shown(control: &Control) -> Vec<String> {
    let table = control.table.as_deref().expect("표");
    assert_eq!(table.problem(), None);
    let text = |list: &List| {
        let own: Vec<String> = list.paragraphs.iter().map(|own| own.plain_text()).collect();
        own.join("/")
    };
    let cells = table.cells.iter().zip(&control.lists);
    cells
        .map(|(cell, list)| {
            let (row, column, tall, wide) = (cell.row, cell.column, cell.row_span, cell.column_span);
            format!(
                "{}@{row},{column} {tall}×{wide} {}×{}",
                text(list),
                cell.width.0,
                cell.height.0
            )
        })
        .collect()
}

fn edit(control: &mut Control, change: impl FnOnce(&mut TableEdit) -> Result<(), String>) -> Vec<ListPlace> {
    let places = control.edit_table(change).expect("고칠 수 있다");
    assert_eq!(control.lists.last().map(|own| own.role), Some(ListRole::Caption));
    assert_eq!(
        places.last(),
        Some(&ListPlace::At {
            list: control.lists.len() - 1,
            after: 0
        })
    );
    places
}

/// 거절한 까닭
fn refused(control: &mut Control, change: impl FnOnce(&mut TableEdit) -> Result<(), String>) -> String {
    match control.edit_table(change) {
        Err(TableError::Refused(reason)) => reason,
        other => panic!("{other:?}"),
    }
}

fn size(control: &Control) -> (Extent, Extent) {
    control.frame.as_ref().map(|own| (own.width, own.height)).expect("틀")
}

const fn block(top: u16, left: u16, bottom: u16, right: u16) -> Block {
    Block {
        top,
        left,
        bottom,
        right,
    }
}

/// 가 가 나
/// 다 라 나
/// 다 마 바
fn merged(spacing: i32) -> Control {
    table(
        3,
        3,
        spacing,
        &[
            ("가", 0, 0, 1, 2),
            ("나", 0, 2, 2, 1),
            ("다", 1, 0, 2, 1),
            ("라", 1, 1, 1, 1),
            ("마", 2, 1, 1, 1),
            ("바", 2, 2, 1, 1),
        ],
    )
}

#[test]
fn 합친_칸을_가로지르는_줄은_그_칸을_늘린다() {
    let mut own = merged(0);
    // 첫 줄 아래에 두 줄. "나"는 걸쳐 있어 늘고, 나머지 칸은 첫 줄("가")을 따라 새로 생긴다.
    let places = edit(&mut own, |table| table.insert_rows(1, 2, 0));
    assert_eq!(
        shown(&own),
        [
            "가@0,0 1×2 6000×1000",
            "나@0,2 4×1 3000×4000",
            "@1,0 1×2 6000×1000",
            "@2,0 1×2 6000×1000",
            "다@3,0 2×1 3000×2000",
            "라@3,1 1×1 3000×1000",
            "마@4,1 1×1 3000×1000",
            "바@4,2 1×1 3000×1000"
        ]
    );
    assert_eq!(places[2], ListPlace::At { list: 4, after: 0 });
    assert_eq!(
        size(&own),
        (Extent::Length(HwpUnit(9000)), Extent::Length(HwpUnit(5000)))
    );
}

#[test]
fn 칸_사이에_틈이_있으면_걸친_칸은_틈까지_늘고_준다() {
    let mut own = merged(100);
    edit(&mut own, |table| table.insert_columns(1, 1, 1));
    // "가"는 6100에서 새 칸 3000과 틈 100만큼 는다.
    assert_eq!(shown(&own)[0], "가@0,0 1×3 9200×1000");
    assert_eq!(size(&own).0, Extent::Length(HwpUnit(9200 + 3100)));
    edit(&mut own, |table| table.delete_columns(1..2));
    assert_eq!(shown(&own), shown(&merged(100)));
    assert_eq!(size(&own), size(&merged(100)));
}

#[test]
fn 줄을_지우면_걸친_칸은_줄고_그_줄의_칸은_사라진다() {
    let mut own = merged(0);
    let places = edit(&mut own, |table| table.delete_rows(1..2));
    // "라"가 사라지고 "나"와 "다"가 한 줄씩 준다.
    assert_eq!(
        shown(&own),
        [
            "가@0,0 1×2 6000×1000",
            "나@0,2 1×1 3000×1000",
            "다@1,0 1×1 3000×1000",
            "마@1,1 1×1 3000×1000",
            "바@1,2 1×1 3000×1000"
        ]
    );
    assert_eq!(places[3], ListPlace::Gone);
    let error = refused(&mut own, |table| table.delete_rows(0..2));
    assert!(error.contains("2줄을 모두"), "{error}");
}

#[test]
fn 합치면_글이_모이고_아무_칸도_시작하지_않는_줄은_없어진다() {
    let mut own = table(
        2,
        2,
        0,
        &[
            ("가", 0, 0, 1, 1),
            ("", 0, 1, 1, 1),
            ("나", 1, 0, 1, 1),
            ("다", 1, 1, 1, 1),
        ],
    );
    // 둘째 칸을 위아래로 합쳐도 첫 칸이 줄마다 시작하므로 두 줄이 남는다.
    let mut column = own.clone();
    let places = edit(&mut column, |table| table.merge(block(0, 1, 2, 2)));
    assert_eq!(
        shown(&column),
        ["가@0,0 1×1 3000×1000", "다@0,1 2×1 3000×2000", "나@1,0 1×1 3000×1000"]
    );
    assert_eq!(places[3], ListPlace::At { list: 1, after: 0 });
    // 모두 합치면 한글처럼 1줄 1칸이 된다.
    let places = edit(&mut own, |table| table.merge(block(0, 0, 2, 2)));
    assert_eq!(shown(&own), ["가/나/다@0,0 1×1 6000×2000"]);
    assert_eq!(
        places[..4],
        [
            ListPlace::At { list: 0, after: 0 },
            ListPlace::End {
                list: 0,
                index: 2,
                offset: 1,
            },
            ListPlace::At { list: 0, after: 1 },
            ListPlace::At { list: 0, after: 2 },
        ]
    );
    assert!(own.edit_table(|table| table.merge(block(0, 0, 1, 1))).is_err());
}

#[test]
fn 칸을_나누면_다른_줄의_칸은_그대로_보인다() {
    let mut own = table(
        2,
        2,
        0,
        &[
            ("가", 0, 0, 1, 1),
            ("나", 0, 1, 1, 1),
            ("다", 1, 0, 1, 1),
            ("라", 1, 1, 1, 1),
        ],
    );
    edit(&mut own, |table| table.split(block(0, 0, 1, 1), 1, 2));
    assert_eq!(
        shown(&own),
        [
            "가@0,0 1×1 1500×1000",
            "@0,1 1×1 1500×1000",
            "나@0,2 1×1 3000×1000",
            "다@1,0 1×2 3000×1000",
            "라@1,2 1×1 3000×1000"
        ]
    );
    // 셋으로 나누면 경계가 1000, 2000에 있어야 한다. 1500의 경계와는 따로다.
    edit(&mut own, |table| table.split(block(1, 0, 2, 2), 2, 3));
    let widths: Vec<i32> = own
        .table
        .as_ref()
        .map(|own| own.column_widths().iter().map(|own| own.0).collect())
        .unwrap_or_default();
    assert_eq!(widths, [1000, 500, 500, 1000, 3000]);
    assert_eq!(
        size(&own),
        (Extent::Length(HwpUnit(6000)), Extent::Length(HwpUnit(2000)))
    );
    let error = refused(&mut own, |table| table.split(block(0, 0, 1, 2), 5, 1));
    assert!(error.contains("3개까지"), "{error}");
}

#[test]
fn 합쳤던_칸을_나누면_원래의_경계를_다시_쓴다() {
    let mut own = merged(0);
    edit(&mut own, |table| table.split(block(0, 0, 1, 2), 1, 2));
    assert_eq!(own.table.as_ref().map(|own| own.columns), Some(3));
    assert_eq!(shown(&own)[..2], ["가@0,0 1×1 3000×1000", "@0,1 1×1 3000×1000"]);
}

#[test]
fn 크기를_바꾸면_걸친_칸도_따라간다() {
    let mut own = merged(0);
    edit(&mut own, |table| table.resize_columns(&[(1, HwpUnit(5000))]));
    assert_eq!(shown(&own)[0], "가@0,0 1×2 8000×1000");
    edit(&mut own, |table| table.equalize_columns(0..2));
    assert_eq!(
        (shown(&own)[0].as_str(), shown(&own)[2].as_str()),
        ("가@0,0 1×2 8000×1000", "다@1,0 2×1 4000×2000")
    );
    edit(&mut own, |table| table.resize_width(HwpUnit(5500)));
    let widths = own.table.as_ref().map(|own| own.column_widths()).unwrap_or_default();
    assert_eq!(widths, [HwpUnit(2000), HwpUnit(2000), HwpUnit(1500)]);
    assert_eq!(size(&own).0, Extent::Length(HwpUnit(5500)));
    assert!(own.edit_table(|table| table.resize_height(HwpUnit(800))).is_err());
}

#[test]
fn 깨진_표는_고치지_않고_까닭을_말한다() {
    let mut own = merged(0);
    if let Some(table) = &mut own.table {
        table.cells[3].column_span = 2;
    }
    let before = own.clone();
    let error = refused(&mut own, |table| table.insert_rows(0, 1, 0));
    assert!(error.contains("손상된 표") && own == before, "{error}");
}

#[test]
fn 칸_사이의_틈이_넓어도_나눈_칸은_모두_너비가_있다() {
    // 3000짜리 칸 둘 사이가 2000이다. 합친 8000을 셋으로 나누면 틈 둘을 뺀 4000의 3분의 1씩이다.
    let mut own = table(1, 2, 2000, &[("가", 0, 0, 1, 1), ("나", 0, 1, 1, 1)]);
    edit(&mut own, |table| table.merge(block(0, 0, 1, 2)));
    edit(&mut own, |table| table.split(block(0, 0, 1, 1), 1, 3));
    let widths: Vec<i32> = own
        .table
        .iter()
        .flat_map(|own| &own.cells)
        .map(|cell| cell.width.0)
        .collect();
    assert_eq!(widths, [1333, 1333, 1334]);
    // 칸마다 1mm가 남아야 하므로 (8000 + 2000) / (283 + 2000) = 4개까지다.
    let mut own = table(1, 2, 2000, &[("가", 0, 0, 1, 1), ("나", 0, 1, 1, 1)]);
    edit(&mut own, |table| table.merge(block(0, 0, 1, 2)));
    let error = refused(&mut own, |table| table.split(block(0, 0, 1, 1), 1, 5));
    assert!(error.contains("4개까지"), "{error}");
}
