//! 도형의 좌표를 개체 네모 안의 좌표로 바꾸는 행렬. 기대값은 손으로 셈했다.

use doocom_geom::{
    drawing::{Point, Transform},
    unit::HwpUnit,
};
use doocom_model::object::{Matrix, Placing, Shape, Size, Step};

const fn scale(x: f64, y: f64) -> Transform {
    Transform {
        a: x,
        d: y,
        ..Transform::IDENTITY
    }
}

const fn shift(x: f64, y: f64) -> Transform {
    Transform {
        tx: x,
        ty: y,
        ..Transform::IDENTITY
    }
}

/// 원점을 두고 시계 방향으로 90도(y가 아래로 자란다)
const QUARTER: Transform = Transform {
    a: 0.0,
    b: 1.0,
    c: -1.0,
    d: 0.0,
    tx: 0.0,
    ty: 0.0,
};

#[test]
fn 뒤에_적힌_행렬이_도형에_먼저_닿는다() {
    let matrix = |own| Matrix::new(own).unwrap_or_default();
    let quarter = Step {
        scale: matrix(scale(2.0, 3.0)),
        turn: matrix(QUARTER),
    };
    let at = |steps: Vec<Step>| {
        let placing = Placing::new(matrix(shift(100.0, 10.0)), steps)?;
        Some(placing.whole().transform().apply(Point { x: 1.0, y: 1.0 }))
    };
    // (1, 1)을 늘이면 (2, 3), 돌리면 (-3, 2), 옮기면 (97, 12)
    assert_eq!(at(vec![quarter]), Some(Point { x: 97.0, y: 12.0 }));
    // 뒤의 짝이 도형에 먼저 닿는다. (-3, 2)를 다시 늘이면 (-6, 6), 돌리면 (-6, -6), 옮기면 (94, 4)
    assert_eq!(at(vec![quarter, quarter]), Some(Point { x: 94.0, y: 4.0 }));
}

#[test]
fn 쓸_수_없는_값이_든_행렬은_만들지_않는다() {
    assert_eq!(Matrix::new(scale(f64::NAN, 1.0)), None);
    assert_eq!(Matrix::new(shift(f64::INFINITY, 0.0)), None);
    assert_eq!(Matrix::new(scale(1e300, 1.0)), None);
    let huge = Step {
        scale: Matrix::new(scale(1e8, 1.0)).unwrap_or_default(),
        ..Step::default()
    };
    assert!(Placing::new(Matrix::default(), vec![huge]).is_some());
    assert_eq!(Placing::new(Matrix::default(), vec![huge, huge]), None);
}

/// 규칙 "도형의 행렬"
#[test]
fn 행렬이_없는_도형은_개체의_크기로_늘고_있으면_행렬대로다() {
    let size = |width, height| Size {
        width: HwpUnit(width),
        height: HwpUnit(height),
    };
    let mut shape = Shape {
        original: size(15900, 15180),
        ..Shape::default()
    };
    let whole = |shape: &Shape| {
        let corner = Point { x: 15900.0, y: 15180.0 };
        shape.matrix_in(HwpUnit(7950), HwpUnit(30360)).transform().apply(corner)
    };
    assert_eq!(whole(&shape), Point { x: 7950.0, y: 30360.0 });
    let doubled = Step {
        scale: Matrix::new(scale(2.0, 1.0)).unwrap_or_default(),
        ..Step::default()
    };
    shape.placing = Placing::new(Matrix::default(), vec![doubled]).unwrap_or_default();
    assert_eq!(whole(&shape), Point { x: 31800.0, y: 15180.0 });
    // 크기가 없는 도형에서 나누지 않는다.
    let empty = Shape::default();
    assert_eq!(empty.matrix_in(HwpUnit(100), HwpUnit(0)), Matrix::default());
}
