//! 표의 선과 배경, 글자 꾸밈. 기대값은 한글 PDF에서 잰 규칙(`docs/layout-rules.md`의 「선과 면」, 「글자 꾸밈」)으로 손으로 계산한 것이다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_geom::{
    color::Color,
    drawing::{Fill, Item, Path, Segment},
    unit::HwpUnit,
};
use doocom_layout::{Glyph, Mark};
use doocom_model::{
    paragraph::{Control, ControlKind, Inline, List, ListRole, Paragraph},
    style::*,
    table::{Cell, Sides, Table, TableBreak},
};
use std::sync::Arc;

const RED: Color = Color {
    red: 255,
    green: 0,
    blue: 0,
};

fn paths(items: &[Item]) -> Vec<Path> {
    let path = |item: &'_ Item| match item {
        Item::Path(path) => path.clone(),
        _ => panic!("길이 아닌 것이 있다"),
    };
    items.iter().map(path).collect()
}

/// 곧은 선의 (x1, y1, x2, y2, 굵기)
fn strokes(items: &[Item]) -> Vec<[f64; 5]> {
    let lines = paths(items).into_iter().filter(|path| path.stroke.is_some());
    let ends = |path: Path| {
        let [Segment::Move(from), Segment::Line(to)] = path.segments[..] else {
            panic!("곧은 선이 아니다")
        };
        [from.x, from.y, to.x, to.y, path.stroke.as_ref().unwrap().width]
    };
    lines.map(ends).collect()
}

fn shaped(change: impl FnOnce(&mut CharShape)) -> Sample {
    let mut shape = char_shape();
    change(&mut shape);
    Sample::with_shapes(vec![shape], vec![para_shape()]).paragraph("가나")
}

/// 첫 쪽의 그릴 것에서 선과 면만
fn items(sample: Sample) -> Vec<Item> {
    let item = |mark| match mark {
        Mark::Item(item) => Some(item),
        _ => None,
    };
    sample
        .layout()
        .iter()
        .next()
        .unwrap()
        .scene()
        .into_iter()
        .filter_map(item)
        .collect()
}

fn glyphs(sample: Sample) -> Vec<Glyph> {
    sample.layout().iter().next().unwrap().glyphs()
}

#[test]
fn 밑줄은_글자_상자의_아래_끝에_닿는다() {
    // 10pt면 굵기는 40을 점(12)으로 반올림한 36이다. 줄의 기준선은 본문의 위 끝(2000)에서 850 아래이고, 글자 상자는 거기서 150 더 내려간다.
    let underline = |place| Underline {
        place,
        kind: LineKind::Solid,
        color: RED,
    };
    let below = items(shaped(|shape| shape.underline = Some(underline(UnderlinePlace::Below))));
    assert_eq!(strokes(&below), [[1000.0, 3018.0, 3000.0, 3018.0, 36.0]]);
    let above = items(shaped(|shape| shape.underline = Some(underline(UnderlinePlace::Above))));
    assert_eq!(strokes(&above), [[1000.0, 1982.0, 3000.0, 1982.0, 36.0]]);
    // 가운데 밑줄이 있으면 취소선은 그리지 않는다.
    let both = items(shaped(|shape| {
        shape.underline = Some(underline(UnderlinePlace::Center));
        shape.strike = Some(Strike {
            kind: LineKind::Solid,
            color: RED,
        });
    }));
    assert_eq!(strokes(&both), [[1000.0, 2500.0, 3000.0, 2500.0, 36.0]]);
}

#[test]
fn 음영은_글자_상자를_칠한다() {
    let layer = items(shaped(|shape| shape.shade = Some(RED)));
    let [path] = &paths(&layer)[..] else { panic!() };
    let corner = |segment: &Segment| match segment {
        Segment::Move(point) | Segment::Line(point) => Some((point.x, point.y)),
        _ => None,
    };
    let corners: Vec<_> = path.segments.iter().filter_map(corner).collect();
    assert_eq!(
        corners,
        [(1000.0, 2000.0), (3000.0, 2000.0), (3000.0, 3000.0), (1000.0, 3000.0)]
    );
    assert!(matches!(&path.fill, Some(Fill::Solid(paint)) if paint.color == RED));
}

#[test]
fn 첨자는_작아지고_기준선에서_벗어난다() {
    let place = |position| {
        let layer = glyphs(shaped(|shape| shape.script_position = Some(position)));
        (layer[0].size, layer[0].y)
    };
    assert_eq!(place(ScriptPosition::Superscript), (640.0, 2850.0 - 440.0));
    assert_eq!(place(ScriptPosition::Subscript), (640.0, 2850.0 + 120.0));
}

#[test]
fn 그림자는_글자보다_먼저_점_단위로_어긋나게_그린다() {
    let shadow = |continuous| {
        let layer = glyphs(shaped(|shape| {
            shape.shadow = Some(Shadow {
                continuous,
                x: 5,
                y: 5,
                color: RED,
            });
        }));
        let of_first = layer.iter().take_while(|glyph| glyph.character == '가');
        of_first
            .map(|glyph| (glyph.x - 1000.0, glyph.color == RED))
            .collect::<Vec<_>>()
    };
    // 10pt의 5%는 50이고, 점으로 내리면 넷(48)이다.
    assert_eq!(shadow(false), [(48.0, true), (0.0, false)]);
    assert_eq!(
        shadow(true),
        [(48.0, true), (36.0, true), (24.0, true), (12.0, true), (0.0, false)]
    );
}

#[test]
fn 표는_배경을_먼저_칠하고_가로선이_모서리를_채운다() {
    let border = |width| {
        Some(Border {
            kind: LineKind::Solid,
            width,
            color: RED,
        })
    };
    // 0.5mm(12점)의 가로선과 0.7mm(17점)의 세로선
    let own = BorderFill {
        left: border(9),
        right: border(9),
        top: border(7),
        bottom: border(7),
        fill: doocom_model::style::Fill {
            solid: Some(SolidFill {
                color: Some(RED),
                hatch: None,
                alpha: 0,
            }),
            ..Default::default()
        },
        ..BorderFill::default()
    };
    let cell = Cell {
        row_span: 1,
        column_span: 1,
        width: HwpUnit(5000),
        height: HwpUnit(1200),
        border_fill: Some(BorderFillId(1)),
        ..Cell::default()
    };
    let paragraph = Arc::new(Paragraph::new(ParaShapeId(0), StyleId(0), CharShapeId(0)));
    let table = Control {
        kind: ControlKind::Table,
        pair: None,
        source: None,
        lists: vec![List {
            role: ListRole::Cell,
            paragraphs: vec![paragraph],
        }],
        table: Some(Box::new(Table {
            rows: 1,
            columns: 1,
            cells: vec![cell],
            spacing: HwpUnit::ZERO,
            padding: Sides::default(),
            border_fill: None,
            zones: vec![],
            page_break: TableBreak::None,
            repeat_header: false,
            fixed: false,
        })),
        object: None,
        frame: Some(Box::default()),
        setting: None,
    };
    let mut sample = Sample::new().paragraph_with("", vec![], |paragraph| {
        paragraph.insert_inline(0, Inline::Control(Arc::new(table)), None);
    });
    Arc::make_mut(&mut sample.document.styles).border_fills.push(own);
    let items = items(sample);
    assert!(paths(&items)[0].fill.is_some());
    // 왼쪽 위가 본문의 (1000, 2000)이다. 가로선은 17점의 절반을 왼쪽은 내리고(8) 오른쪽은 올려(9) 더 나간다.
    let (left, right) = (1000.0 - 96.0, 6000.0 + 108.0);
    assert_eq!(
        strokes(&items),
        [
            [1000.0, 2000.0, 1000.0, 3200.0, 204.0],
            [6000.0, 2000.0, 6000.0, 3200.0, 204.0],
            [left, 2000.0, right, 2000.0, 144.0],
            [left, 3200.0, right, 3200.0, 144.0],
        ]
    );
}
