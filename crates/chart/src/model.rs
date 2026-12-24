//! 두 형식이 함께 쓰는 안쪽 모델. 파일 형식의 이름은 여기까지 오지 않는다. 길이는 HWPUNIT이다.

use crate::Omitted;
use crate::ink::Ink;
use crate::scale::Fixed;
use doocom_geom::color::Color;
use doocom_geom::drawing::Paint;

/// 문서가 정한 것과 정하지 않은 것, 없애라고 한 것을 가른다.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Choice<T> {
    #[default]
    Auto,
    None,
    Is(T),
}

impl<T: Clone> Choice<T> {
    pub fn or(&self, automatic: T) -> Option<T> {
        match self {
            Choice::Auto => Some(automatic),
            Choice::None => None,
            Choice::Is(value) => Some(value.clone()),
        }
    }

    pub fn is_none(&self) -> bool {
        matches!(self, Choice::None)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub paint: Choice<Paint>,
    pub width: Option<f64>,
    pub dash: Vec<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct Shape {
    pub fill: Choice<Ink>,
    pub line: Line,
}

#[derive(Clone, Debug)]
pub struct TextStyle {
    /// 한글이 든 글의 글꼴
    pub font: String,
    /// 라틴 글자만 있는 글의 글꼴
    pub latin: String,
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub paint: Paint,
    /// 글자를 세워 위에서 아래로 쌓는다.
    pub stacked: bool,
    /// 시계 방향 각도
    pub rotation: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Debug)]
pub struct Title {
    pub text: String,
    pub style: TextStyle,
    pub shape: Shape,
    /// 그림 영역을 밀어내지 않고 겹친다.
    pub overlay: bool,
}

#[derive(Debug)]
pub struct Legend {
    pub side: Side,
    pub style: TextStyle,
    pub shape: Shape,
    pub overlay: bool,
    /// 숨긴 항목의 번호
    pub hidden: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ticks {
    None,
    Out,
    In,
    Cross,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelPlace {
    None,
    NextTo,
    Low,
    High,
}

/// 이 축이 상대 축의 어디를 지나는가
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Crossing {
    Zero,
    Min,
    Max,
    At(f64),
}

#[derive(Debug)]
pub struct Axis {
    /// 축 밖으로 나온 눈금의 길이
    pub tick_length: f64,
    /// 항목 몇 개마다 눈금과 눈금선을 긋는가
    pub tick_every: usize,
    pub deleted: bool,
    pub reversed: bool,
    pub fixed: Fixed,
    pub crossing: Crossing,
    pub ticks: Ticks,
    pub labels: LabelPlace,
    /// 표시 형식. 비어 있으면 일반 숫자다.
    pub format: String,
    /// 눈금 숫자를 이 값으로 나누어 적는다.
    pub unit: f64,
    pub line: Line,
    pub grid: Option<Line>,
    pub style: TextStyle,
    pub title: Option<Title>,
    /// 항목의 점이 칸의 가운데가 아니라 눈금 위에 놓인다.
    pub on_ticks: bool,
    pub label_skip: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stacking {
    None,
    Stacked,
    Percent,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Bar {
        horizontal: bool,
        gap: f64,
        overlap: f64,
        solid: bool,
    },
    Line {
        /// 줄이 없고 자리만 잡는 주식형의 계열 위에 얹는 것
        stock: Option<Stock>,
    },
    Area,
    Scatter,
    Pie {
        /// 12시에서 시계 방향으로 잰 첫 조각의 시작 각도(도)
        start: f64,
        solid: bool,
    },
    /// 끝의 몇 조각을 옆의 작은 원이나 막대로 뺀 원형
    Split {
        bar: bool,
        gap: f64,
        /// 큰 원 지름에 대한 둘째 그림의 비율
        size: f64,
        /// 둘째 그림으로 뺄 조각의 수. 없으면 자동이다.
        moved: Option<usize>,
        connector: Option<Line>,
    },
}

/// 주식형에서 항목마다 그리는 고저선과 시가·종가 막대
#[derive(Clone, Debug, PartialEq)]
pub struct Stock {
    pub range: Option<Line>,
    pub body: Option<Body>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub gap: f64,
    pub up: (Choice<Ink>, Line),
    pub down: (Choice<Ink>, Line),
}

#[derive(Debug)]
pub struct Plot {
    pub kind: Kind,
    pub stacking: Stacking,
    /// 계열이 하나일 때 점마다 색을 바꾼다.
    pub vary: bool,
    pub series: Vec<Series>,
    /// `Chart::axes`의 번호. 원형에는 없다.
    pub category_axis: Option<usize>,
    pub value_axis: Option<usize>,
}

#[derive(Debug, Default)]
pub struct Series {
    /// 기본 색과 표식을 고르는 번호
    pub index: usize,
    pub name: String,
    pub categories: Vec<String>,
    /// 분산형의 가로 값
    pub x: Vec<Option<f64>>,
    pub x_format: String,
    pub values: Vec<Option<f64>>,
    pub value_format: String,
    pub shape: Shape,
    pub marker: Marker,
    pub smooth: bool,
    pub explosion: f64,
    /// 점마다 따로 정한 꾸밈(번호 순서)
    pub points: Vec<PointStyle>,
    pub labels: Option<Labels>,
}

impl Series {
    pub fn point(&self, index: usize) -> Option<&PointStyle> {
        let at = self.points.binary_search_by_key(&index, |point| point.index).ok()?;
        self.points.get(at)
    }
}

#[derive(Debug, Default)]
pub struct PointStyle {
    pub index: usize,
    pub shape: Shape,
    pub explosion: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    Diamond,
    Square,
    Triangle,
    Cross,
    Star,
    Circle,
    Plus,
    Dash,
    Dot,
}

#[derive(Clone, Debug, Default)]
pub struct Marker {
    pub symbol: Choice<Symbol>,
    pub size: Option<f64>,
    pub shape: Shape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelAnchor {
    Center,
    InsideEnd,
    InsideBase,
    OutsideEnd,
    Left,
    Right,
    Above,
    Below,
}

#[derive(Clone, Debug)]
pub struct Label {
    pub value: bool,
    pub category: bool,
    pub series: bool,
    pub percent: bool,
    pub separator: String,
    pub anchor: Option<LabelAnchor>,
    pub format: Option<String>,
    pub style: TextStyle,
    pub shape: Shape,
}

impl Label {
    /// 적을 것이 하나라도 있는가
    pub fn shows(&self) -> bool {
        self.value || self.category || self.series || self.percent
    }
}

#[derive(Clone, Debug)]
pub struct Labels {
    pub default: Option<Label>,
    /// 점마다 따로 정한 것(번호 순서). `None`이면 그 점의 이름표를 지웠다.
    pub points: Vec<(usize, Option<Label>)>,
}

impl Labels {
    pub fn at(&self, index: usize) -> Option<&Label> {
        match self.points.binary_search_by_key(&index, |(point, _)| *point) {
            Ok(at) => self.points[at].1.as_ref(),
            Err(_) => self.default.as_ref(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blanks {
    Gap,
    Zero,
    Span,
}

/// 글과 그림이 들어갈 상자를 저장해 둔 차트의 배치. 저장할 때와 다른 크기로 놓이면 글자 크기는 그대로 두고 상자만 옮긴다.
#[derive(Debug)]
pub struct Stored {
    pub width: f64,
    pub height: f64,
    /// 상자와 상자, 상자와 차트 가장자리 사이
    pub margin: f64,
    /// 상자 안의 여백
    pub inset: f64,
    pub plot: Section,
    pub legend: Section,
    /// 범례 표시 네모의 한 변
    pub key: f64,
    pub title: Section,
    pub footnote: Option<(Section, String, TextStyle)>,
    /// 조각마다 저장된 이름표의 글. 옛 차트는 이름표에 값을 다시 적지 않고 이 글을 쓴다.
    pub slices: Vec<Option<SliceLabel>>,
}

#[derive(Clone, Debug)]
pub struct SliceLabel {
    pub text: String,
    pub style: TextStyle,
    pub outside: bool,
}

/// 저장된 상자 하나. 원점은 왼쪽 아래이고 y는 위로 커진다.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    pub visible: bool,
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
    pub top: f64,
    pub place: Place,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// 가장자리에 붙는다. 가로와 세로는 -1이 왼쪽·아래, 0이 가운데, 1이 오른쪽·위다.
    Edge(i8, i8),
    /// 사용자가 옮겼다. 차트 크기에 비례해 늘고 준다.
    Free,
}

#[derive(Debug)]
pub struct Chart {
    pub stored: Option<Stored>,
    pub title: Option<Title>,
    pub legend: Option<Legend>,
    pub plots: Vec<Plot>,
    pub axes: Vec<Axis>,
    pub style: TextStyle,
    pub frame: Shape,
    pub plot_area: Shape,
    pub blanks: Blanks,
    pub notes: Notes,
}

/// 그리지 못한 것. 같은 말은 한 번만 적는다.
#[derive(Debug, Default)]
pub struct Notes(Vec<Omitted>);

impl Notes {
    pub fn add(&mut self, element: &str, reason: &str) {
        if self.0.len() < 256
            && !self
                .0
                .iter()
                .any(|note| note.element == element && note.reason == reason)
        {
            self.0.push(Omitted {
                element: element.to_owned(),
                reason: reason.to_owned(),
            });
        }
    }

    pub fn into_list(self) -> Vec<Omitted> {
        self.0
    }
}

pub fn opaque(color: Color) -> Paint {
    Paint { color, opacity: 1.0 }
}
