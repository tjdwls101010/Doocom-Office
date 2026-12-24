//! 그리기 명령. 수식, 차트, 옛 그림, 도형이 모두 이것을 내놓고, 화면과 PDF는 이것만 그린다.
//!
//! 좌표의 단위는 HWPUNIT(1/7200인치)이고 왼쪽 위가 원점이며 아래로 커진다. 저장값과 견주는 셈이 아니라 그림이므로 실수다.

use crate::color::Color;
use std::sync::Arc;

/// 그림 하나. 내용은 `width`와 `height` 밖으로 나갈 수 있다. 자를지는 놓는 쪽이 정한다.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub width: f64,
    pub height: f64,
    /// 앞의 것부터 그린다.
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Path(Path),
    Text(Text),
    Picture(Picture),
    /// 함께 옮기고 자르는 묶음
    Group(Group),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub segments: Vec<Segment>,
    pub fill: Option<Fill>,
    pub rule: FillRule,
    pub stroke: Option<Stroke>,
}

/// 호는 부르는 쪽이 3차 곡선으로 바꿔 넣는다.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Move(Point),
    Line(Point),
    /// 조절점 둘과 끝점
    Curve(Point, Point, Point),
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillRule {
    #[default]
    NonZero,
    EvenOdd,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Paint {
    pub color: Color,
    /// 1이면 불투명
    pub opacity: f64,
}

/// 도형의 안을 채우는 것
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    Solid(Paint),
    Gradient(Gradient),
    Pattern(Pattern),
}

impl From<Paint> for Fill {
    fn from(paint: Paint) -> Self {
        Fill::Solid(paint)
    }
}

/// 번져 가는 색. 좌표는 이 도형의 좌표다.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub shape: GradientShape,
    /// 0에서 1까지의 자리와 그 자리의 색. 자리가 커지는 차례다. 처음의 앞과 마지막의 뒤는 그 끝의 색으로 채운다.
    pub stops: Vec<(f64, Paint)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GradientShape {
    Linear {
        from: Point,
        to: Point,
    },
    Radial {
        center: Point,
        radius: f64,
    },
    /// 가운데를 도는 색. `angle`(도)에서 시작해 시계 방향이다.
    Conical {
        center: Point,
        angle: f64,
    },
    /// 가운데에서 네모난 테두리로 번진다. `half_width`와 `half_height`가 마지막 자리다.
    Square {
        center: Point,
        half_width: f64,
        half_height: f64,
    },
}

/// 바둑판처럼 되풀이하는 그림. 빗금 같은 무늬도 작은 그림으로 만들어 넣는다.
#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub tile: Pixels,
    /// 한 장이 놓이는 자리와 크기. 여기서부터 사방으로 되풀이한다.
    pub area: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub paint: Paint,
    /// 0이면 그릴 수 있는 가장 가는 선
    pub width: f64,
    pub cap: Cap,
    pub join: Join,
    /// 그은 길이와 뗀 길이를 번갈아. 비어 있으면 실선이다.
    pub dash: Vec<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cap {
    #[default]
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Join {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// 한 줄의 글. 돌리거나 눕히려면 `Group`에 넣는다.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub text: String,
    /// 기준선에서 첫 글자가 시작하는 곳
    pub origin: Point,
    /// 문서가 적은 글꼴 이름. 없는 글꼴을 무엇으로 바꿀지는 그리는 쪽이 정한다.
    pub font: String,
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub paint: Paint,
    /// 글자마다 시작하는 x(`origin.x`에서의 거리). 비어 있으면 글꼴의 폭대로 잇는다.
    pub advances: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub area: Rect,
    pub pixels: Pixels,
}

/// 풀어 놓은 그림. 한 점이 빨강·초록·파랑·불투명도 네 바이트이고, 색에 불투명도를 미리 곱하지 않는다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub data: Arc<[u8]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// 묶음 안의 좌표를 바깥 좌표로 바꾼다.
    pub transform: Transform,
    /// 묶음 안의 좌표로 적은 테두리. 없으면 자르지 않는다. 한 곳만 빼고 그리려면 바깥을 두른 큰 네모와 그곳을 함께 적고 `EvenOdd`로 둔다.
    pub clip: Option<(Vec<Segment>, FillRule)>,
    pub items: Vec<Item>,
}

/// `x' = a·x + c·y + tx`, `y' = b·x + d·y + ty`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Transform {
    pub const IDENTITY: Transform = Transform {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    /// `inner`를 먼저 적용하고 이것을 적용하는 것
    pub fn after(&self, inner: &Transform) -> Transform {
        Transform {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            tx: self.a * inner.tx + self.c * inner.ty + self.tx,
            ty: self.b * inner.tx + self.d * inner.ty + self.ty,
        }
    }

    pub fn apply(&self, point: Point) -> Point {
        Point {
            x: self.a * point.x + self.c * point.y + self.tx,
            y: self.b * point.x + self.d * point.y + self.ty,
        }
    }
}

impl Default for Transform {
    fn default() -> Self {
        Transform::IDENTITY
    }
}
