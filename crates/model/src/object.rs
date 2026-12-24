//! 개체의 내용: 선·네모·타원·다각형·곡선·연결선, 그림, 글상자의 틀, OLE와 차트, 묶음, 수식
//!
//! 개체가 쪽에서 차지하는 크기와 자리는 `frame`에, 글상자의 글은 `Control::lists`에 있다. 여기의 좌표는 도형마다의 것이고, 개체 네모 안의 좌표로는 `Shape::matrix_in`이 주는 행렬 하나로 바꾼다.

use crate::{
    style::{Fill, Image, LineKind, ResourceId, Wrap},
    table::{CellAlignment, Sides, TextDirection},
};
use doocom_geom::{color::Color, drawing::Transform, unit::HwpUnit};

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::large_enum_variant, reason = "`Control`이 늘 `Box`에 담는다")]
pub enum Object {
    Shape(Shape),
    Equation(Equation),
}

/// 표와 수식이 아닌 개체 하나. 묶음이면 그 안의 개체들을 `ShapeKind::Group`에 갖는다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    pub kind: ShapeKind,
    /// 문서 안의 고유 번호. 연결선이 이것으로 도형을 가리킨다. 적혀 있지 않으면 0이다.
    pub id: u32,
    /// 만들 때의 크기. 도형의 좌표는 이 크기에 맞춰 적혀 있다.
    pub original: Size,
    /// 돌리기 전의 지금 크기. 묶음 안에서는 그 묶음을 늘이고 줄인 것이 들어 있지 않다.
    pub current: Size,
    /// 뒤집기와 돌리기. `placing`에 이미 들어 있으므로 그릴 때 다시 쓰지 않는다.
    pub flip: Flip,
    pub rotation: Rotation,
    /// 도형의 좌표를 맨 바깥 개체의 좌표로 바꾸는 것. 묶음 안의 도형도 바로 맨 바깥의 좌표가 된다. 맨 바깥 도형에는 `matrix_in`을 쓴다.
    pub placing: Placing,
    /// 도형의 선이나 그림의 테두리
    pub line: Option<Line>,
    pub fill: Fill,
    pub shadow: Option<Shadow>,
    pub text: Option<TextBox>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ShapeKind {
    Line {
        start: Point,
        end: Point,
        /// 수직이나 수평으로 그은 선의 방향이 반대로 적혔다는 표시
        reversed: bool,
    },
    Rectangle {
        /// 왼쪽 위에서 시작해 시계 방향으로
        corners: [Point; 4],
        /// 모서리의 둥근 정도(%). 0이면 직각이고 50이면 반원이다.
        roundness: u8,
    },
    Ellipse {
        center: Point,
        /// 중심에서 두 축이 닿는 점
        axes: [Point; 2],
        /// 타원의 일부만 남긴 호면 그 범위
        arc: Option<ArcRange>,
    },
    /// 두 축 사이의 4분의 1 타원
    Arc {
        kind: ArcKind,
        center: Point,
        axes: [Point; 2],
    },
    Polygon(Vec<Point>),
    Curve {
        start: Point,
        segments: Vec<Segment>,
    },
    Connector {
        start: Joint,
        end: Joint,
        route: Route,
        /// 처음과 끝을 포함한 지나는 점이나 조절점. 곧은 선에는 뜻이 없다.
        points: Vec<ControlPoint>,
    },
    Picture(Box<Picture>),
    Embedded(Box<Embedded>),
    /// 뒤의 것을 위에 그린다.
    Group(Vec<Shape>),
    /// 읽을 줄 모르거나 깨진 것
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: HwpUnit,
    pub y: HwpUnit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    pub width: HwpUnit,
    pub height: HwpUnit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flip {
    /// 왼쪽과 오른쪽을 바꾼다.
    pub horizontal: bool,
    /// 위와 아래를 바꾼다.
    pub vertical: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rotation {
    /// 시계 방향의 도
    pub degrees: i32,
    pub center: Point,
}

/// 연결선의 한쪽 끝
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Joint {
    pub at: Point,
    /// 이어진 도형과 그 도형의 몇 번째 접점인지. 도형을 옮기면 끝도 따라간다.
    pub to: Option<Link>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Link {
    /// `Shape::id`
    pub shape: u32,
    pub site: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControlPoint {
    pub at: Point,
    /// 두 형식이 같은 수로 적는다. 뜻은 모른다.
    pub kind: u16,
}

/// 도형을 놓는 차례: 옮기기, 그리고 바깥 묶음의 것부터 늘이기와 돌리기의 짝
///
/// 파일에 적힌 짝을 그대로 갖는다. 합친 것만 남기면 다시 쓸 때 원래의 짝으로 나눌 수 없다. 합친 것이 쓸 수 있는 값일 때만 만들어진다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placing {
    shift: Matrix,
    steps: Vec<Step>,
    whole: Matrix,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub scale: Matrix,
    pub turn: Matrix,
}

/// 좌표를 바꾸는 행렬. 값이 모두 유한하고 `LARGEST`를 넘지 않는다.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Matrix(Transform);

/// 값이 유한하므로 자기와 늘 같다.
impl Eq for Matrix {}

/// 타원에서 남긴 부분
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArcRange {
    pub kind: ArcKind,
    pub start: Point,
    pub end: Point,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArcKind {
    /// 곡선만
    #[default]
    Open,
    /// 두 끝을 중심과 잇는 부채꼴
    Pie,
    /// 두 끝을 곧은 선으로 잇는 활꼴
    Chord,
}

/// 앞의 점에서 `to`까지
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Segment {
    pub to: Point,
    /// 곡선으로 잇는다. 이어진 곡선 조각의 수가 셋의 배수가 아니어서 3차 베지어의 조절점은 아니다.
    pub curved: bool,
}

/// 연결선이 두 끝을 잇는 방식. 화살표는 `Shape::line`에 있다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Route {
    #[default]
    Straight,
    /// 꺾은선
    Bent,
    Curved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub kind: LineKind,
    /// 0이면 가장 가는 선이다.
    pub width: HwpUnit,
    pub color: Color,
    pub cap: LineCap,
    pub alignment: LineAlignment,
    pub start: Option<Arrow>,
    pub end: Option<Arrow>,
    /// 투명도. `SolidFill::alpha`와 같다.
    pub alpha: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineCap {
    Round,
    #[default]
    Flat,
}

/// 굵은 선이 도형의 윤곽에서 놓이는 쪽
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineAlignment {
    #[default]
    Center,
    Outside,
    Inside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arrow {
    pub kind: ArrowKind,
    /// 속을 채운다. 다이아몬드·원·네모에만 뜻이 있다.
    pub filled: bool,
    pub width: ArrowSize,
    pub length: ArrowSize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrowKind {
    Arrow,
    Spear,
    ConcaveArrow,
    Diamond,
    Circle,
    Square,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArrowSize {
    Small,
    #[default]
    Medium,
    Large,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shadow {
    pub kind: ShadowKind,
    pub color: Color,
    pub x: HwpUnit,
    pub y: HwpUnit,
    pub alpha: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadowKind {
    /// 도형과 같은 모양을 옮겨 놓는다.
    Parallel(Corner),
    /// 비스듬히 기울인다.
    Shear(Corner),
    /// 원근감을 준다.
    Perspective(Corner),
    Smaller,
    Larger,
}

/// 그림자가 지는 쪽
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    LeftTop,
    RightTop,
    LeftBottom,
    RightBottom,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    /// 가리키는 그림이 목록에 없으면 `None`이다.
    pub image: Option<Image>,
    /// 그림을 놓는 네모. 왼쪽 위에서 시작해 시계 방향으로
    pub corners: [Point; 4],
    /// 원본에서 보일 부분. `source`와 같은 좌표다. 없으면 자르지 않는다.
    pub crop: Option<Crop>,
    /// 자르지 않은 원본의 크기. 적혀 있지 않으면 `None`이고, 그때 원본 한 화소는 75(96dpi)다.
    pub source: Option<Size>,
    pub padding: Sides,
    pub alpha: u8,
    /// 그림자·네온·부드러운 가장자리·반사 가운데 하나라도 있다. 그 내용은 원본에만 있어서, 새로 쓰면 잃는다고 말해야 한다.
    pub has_effects: bool,
}

/// 왼쪽 위에서 잰 네 변의 자리. 여백이 아니다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Crop {
    pub left: HwpUnit,
    pub top: HwpUnit,
    pub right: HwpUnit,
    pub bottom: HwpUnit,
}

/// OLE 개체와 차트
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Embedded {
    /// OLE 개체의 저장소
    pub resource: Option<ResourceId>,
    /// 저장소 밖에 따로 둔 차트 자료. 있으면 `resource` 안의 차트보다 새것이다. 없어도 `resource` 안에 차트가 있을 수 있고, hwp는 늘 그렇다.
    pub chart: Option<ResourceId>,
    /// 개체가 스스로 말하는 크기
    pub extent: Size,
    pub kind: EmbeddedKind,
    pub aspect: Aspect,
    /// 원본을 가리키는 이름(moniker)이 있다.
    pub linked: bool,
    /// 위에서 글의 기준선까지, 높이의 %. 정하지 않았으면 85로 본다.
    pub baseline: Option<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EmbeddedKind {
    #[default]
    Unknown,
    Embedded,
    Link,
    Static,
    Equation,
}

/// 개체를 무엇으로 보여 주는가
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Aspect {
    #[default]
    Content,
    Thumbnail,
    Icon,
    Print,
}

/// 도형에 든 글의 틀
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextBox {
    /// 글이 있는 `Control::lists`의 순번. 글을 읽지 못했으면 `None`이다.
    pub list: Option<usize>,
    pub margin: Sides,
    /// 저장할 때 글이 들어가던 너비
    pub width: HwpUnit,
    pub vertical_alignment: CellAlignment,
    pub direction: TextDirection,
    /// 한 줄에 다 들어가지 않을 때
    pub wrap: Wrap,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Equation {
    /// 한글 수식 스크립트. 줄은 `\n`으로 나눈다.
    pub script: String,
    /// 글자 크기
    pub size: HwpUnit,
    pub color: Color,
    /// 위에서 글의 기준선까지, 개체 높이의 %
    pub baseline: i16,
    /// 스크립트가 글자 단위가 아니라 줄 단위로 자리를 차지한다.
    pub whole_line: bool,
    pub version: String,
    pub font: String,
}

impl Matrix {
    /// 도형의 좌표(32비트)를 바꾸어도 넘치지 않을 만큼
    const LARGEST: f64 = 1e9;

    /// 유한하지 않거나 너무 큰 값이 있으면 `None`이다.
    pub fn new(transform: Transform) -> Option<Matrix> {
        let Transform { a, b, c, d, tx, ty } = transform;
        let fits = |value: &f64| value.abs() <= Self::LARGEST;
        [a, b, c, d, tx, ty].iter().all(fits).then_some(Matrix(transform))
    }

    /// 행렬들을 하나로 합친다. 뒤의 것이 도형에 먼저 닿는다. 합친 값이 너무 크면 `None`이다.
    fn compose(outermost_first: impl IntoIterator<Item = Matrix>) -> Option<Matrix> {
        let mut matrices = outermost_first.into_iter();
        matrices.try_fold(Matrix::default(), |Matrix(outer), Matrix(inner)| {
            Matrix::new(Transform {
                a: outer.a * inner.a + outer.c * inner.b,
                b: outer.b * inner.a + outer.d * inner.b,
                c: outer.a * inner.c + outer.c * inner.d,
                d: outer.b * inner.c + outer.d * inner.d,
                tx: outer.a * inner.tx + outer.c * inner.ty + outer.tx,
                ty: outer.b * inner.tx + outer.d * inner.ty + outer.ty,
            })
        })
    }

    pub fn transform(self) -> Transform {
        self.0
    }
}

impl Placing {
    /// 합친 값이 너무 크면 `None`이다.
    pub fn new(shift: Matrix, steps: Vec<Step>) -> Option<Placing> {
        let pairs = steps.iter().flat_map(|step| [step.turn, step.scale]);
        let whole = Matrix::compose([shift].into_iter().chain(pairs))?;
        Some(Placing { shift, steps, whole })
    }

    pub fn shift(&self) -> Matrix {
        self.shift
    }

    /// 바깥 묶음의 것부터다. 맨 뒤의 것이 이 도형 자신의 것이다.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// 하나로 합친 행렬
    pub fn whole(&self) -> Matrix {
        self.whole
    }
}

impl Crop {
    /// 남는 것이 없는 자르기는 깨진 값이므로 `None`이다.
    pub fn new(left: HwpUnit, top: HwpUnit, right: HwpUnit, bottom: HwpUnit) -> Option<Crop> {
        (left < right && top < bottom).then_some(Crop {
            left,
            top,
            right,
            bottom,
        })
    }
}

impl Shape {
    /// 맨 바깥 도형의 좌표를, 너비와 높이가 이만한 개체 네모 안의 좌표로 바꾸는 행렬
    ///
    /// 규칙 "도형의 행렬": 행렬이 적혀 있지 않으면(항등) 만들 때의 크기를 개체의 크기로 늘인다. 적혀 있으면 개체의 크기와 달라도 행렬대로다. 글이 늘어 커진 글상자가 그렇다.
    pub fn matrix_in(&self, width: HwpUnit, height: HwpUnit) -> Matrix {
        if self.placing.whole != Matrix::default() {
            return self.placing.whole;
        }
        let scale = |to: HwpUnit, from: HwpUnit| match (to.0, from.0) {
            (1.., 1..) => f64::from(to.0) / f64::from(from.0),
            _ => 1.0,
        };
        let stretched = Transform {
            a: scale(width, self.original.width),
            d: scale(height, self.original.height),
            ..Transform::IDENTITY
        };
        Matrix::new(stretched).unwrap_or_default()
    }
}

impl TextBox {
    /// 여백이 적혀 있지 않은 글상자의 여백(1mm)
    pub const MARGIN: Sides = Sides {
        left: HwpUnit(283),
        right: HwpUnit(283),
        top: HwpUnit(283),
        bottom: HwpUnit(283),
    };
}
