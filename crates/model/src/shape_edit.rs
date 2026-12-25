//! 도형을 늘이고 줄인다.

use crate::object::{Flip, Matrix, Placing, Rotation, Shape, ShapeKind, Size, Step};
use doocom_geom::{drawing::Transform, unit::HwpUnit};

impl Shape {
    /// 개체의 네모가 가로로 `x`배, 세로로 `y`배가 될 때의 맨 바깥 도형. 돌린 도형은 가로와 세로를 다르게 늘이면 일그러져 행렬의 짝으로 적을 수 없으므로 `None`이다.
    pub fn stretched(&self, x: f64, y: f64) -> Option<Shape> {
        let mut out = self.clone();
        // 행렬이 없는 도형은 그릴 때 만들 때의 크기에서 개체의 크기로 늘어난다.
        if self.placing.whole() != Matrix::default() {
            out.placing = stretch(&self.placing, x, y)?;
        }
        out.current.width = scaled(self.current.width, x);
        out.current.height = scaled(self.current.height, y);
        out.rotation.center.x = scaled(self.rotation.center.x, x);
        out.rotation.center.y = scaled(self.rotation.center.y, y);
        if let Some(text) = &mut out.text {
            text.width = scaled(text.width, x);
        }
        out.kind = stretched_children(&self.kind, x, y)?;
        Some(out)
    }
}

impl Shape {
    /// 시계 방향으로 `degrees`도 돌리고 `flip`대로 뒤집은 맨 바깥 도형과, 그것을 두르는 네모의 크기. `size`는 돌리기 전의 크기다. 묶음은 안의 도형마다 행렬이 있어 돌리지 못하고 `None`이다.
    ///
    /// 규칙 "도형 돌리기": 만들 때의 좌표를 지금 크기로 늘이고, 가운데에서 뒤집은 다음 가운데에서 돌린다. 개체의 네모는 돌린 도형을 두르는 네모다. 개발용 문서에서 뒤집은 도형 16개와 돌린 도형 7개가 행렬까지 이 규칙과 같다. 어긋난 31개에는 크기가 음수이거나 적힌 각도와 행렬이 서로 다른 것이 섞여 있다.
    pub fn turned(&self, size: Size, degrees: i32, flip: Flip) -> Option<(Shape, Size)> {
        if matches!(self.kind, ShapeKind::Group(_)) {
            return None;
        }
        let of = |length: HwpUnit| f64::from(length.0);
        let (width, height) = (of(size.width), of(size.height));
        let ratio = |now: f64, made: HwpUnit| if made.0 > 0 { now / of(made) } else { 1.0 };
        let radians = f64::from(degrees.rem_euclid(360)).to_radians();
        // 직각이면 0과 1이 정확해야 한다. 아니면 0.0001만큼 기운 도형이 저장된다.
        let exact = |own: f64| {
            if (own - own.round()).abs() < 1e-12 {
                own.round()
            } else {
                own
            }
        };
        let (sin, cos) = (exact(radians.sin()), exact(radians.cos()));
        let sign = |on: bool| if on { -1.0 } else { 1.0 };
        let (x, y) = (sign(flip.horizontal), sign(flip.vertical));
        let (a, b, c, d) = (cos * x, sin * x, -sin * y, cos * y);
        let turn = Transform {
            a,
            b,
            c,
            d,
            tx: width / 2.0 - (a * width + c * height) / 2.0,
            ty: height / 2.0 - (b * width + d * height) / 2.0,
        };
        let scale = Transform {
            a: ratio(width, self.original.width),
            d: ratio(height, self.original.height),
            ..Transform::IDENTITY
        };
        let around = (
            width * cos.abs() + height * sin.abs(),
            width * sin.abs() + height * cos.abs(),
        );
        let shift = Transform {
            tx: (around.0 - width) / 2.0,
            ty: (around.1 - height) / 2.0,
            ..Transform::IDENTITY
        };
        let step = Step {
            scale: Matrix::new(scale)?,
            turn: Matrix::new(turn)?,
        };
        let unit = |own: f64| HwpUnit(own.round() as i32);
        let whole = Size {
            width: unit(around.0),
            height: unit(around.1),
        };
        let mut out = self.clone();
        out.placing = Placing::new(Matrix::new(shift)?, vec![step])?;
        (out.current, out.flip) = (size, flip);
        out.rotation = Rotation {
            // 한글이 저장한 돌린 그림 38개가 모두 켜져 있다.
            turns_image: self.rotation.turns_image || matches!(self.kind, ShapeKind::Picture(_)),
            degrees,
            center: crate::object::Point {
                x: HwpUnit(whole.width.0 / 2),
                y: HwpUnit(whole.height.0 / 2),
            },
        };
        Some((out, whole))
    }
}

/// 묶음 안의 도형도 바로 맨 바깥의 좌표로 옮겨지므로 저마다 늘인다.
fn stretched_children(kind: &ShapeKind, x: f64, y: f64) -> Option<ShapeKind> {
    let ShapeKind::Group(children) = kind else {
        return Some(kind.clone());
    };
    let child = |own: &Shape| {
        Some(Shape {
            placing: stretch(&own.placing, x, y)?,
            kind: stretched_children(&own.kind, x, y)?,
            ..own.clone()
        })
    };
    children.iter().map(child).collect::<Option<_>>().map(ShapeKind::Group)
}

fn stretch(own: &Placing, x: f64, y: f64) -> Option<Placing> {
    let scale = Transform {
        a: x,
        d: y,
        ..Transform::IDENTITY
    };
    // 늘이기를 안쪽으로 밀어 넣는다. 옮기기는 옮기는 거리가, 맨 바깥 짝은 늘이기가 바뀐다.
    let moved = |matrix: Matrix| {
        let own = matrix.transform();
        Matrix::new(Transform {
            tx: own.tx * x,
            ty: own.ty * y,
            ..own
        })
    };
    let mut steps = own.steps().to_vec();
    match steps.first_mut() {
        Some(first) => {
            *first = Step {
                scale: Matrix::new(scale.after(&first.scale.transform()))?,
                turn: moved(first.turn)?,
            };
        }
        None => steps.push(Step {
            scale: Matrix::new(scale)?,
            turn: Matrix::default(),
        }),
    }
    let out = Placing::new(moved(own.shift())?, steps)?;
    let wanted = scale.after(&own.whole().transform());
    same(&out.whole().transform(), &wanted).then_some(out)
}

fn same(a: &Transform, b: &Transform) -> bool {
    let near = |(a, b): (f64, f64), least: f64| (a - b).abs() <= least;
    [(a.a, b.a), (a.b, b.b), (a.c, b.c), (a.d, b.d)]
        .into_iter()
        .all(|pair| near(pair, 1e-4))
        && [(a.tx, b.tx), (a.ty, b.ty)].into_iter().all(|pair| near(pair, 1.0))
}

fn scaled(length: HwpUnit, by: f64) -> HwpUnit {
    HwpUnit((f64::from(length.0) * by).round() as i32)
}
