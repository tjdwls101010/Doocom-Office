//! 본문의 한 지점이나 구간에 붙는 표시: 변경 추적, 찾아보기, 겹친 글자, 덧말

use crate::{
    information::Timestamp,
    style::{CharShapeId, ParaShapeId, StyleId},
};

/// 변경 추적이 기록한 것 하나. 같은 때 고친 여러 곳이 같은 값을 갖는다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackedChange {
    pub kind: ChangeKind,
    pub author: String,
    /// HWP에는 분까지만 적힌다.
    pub at: Option<Timestamp>,
    /// 화면에 표시하지 않는다. 한글은 지운 글에 켜 둔다.
    pub hidden: bool,
    /// 문단이 끝나는 자리까지 넣거나 지웠다.
    pub covers_break: bool,
}

impl TrackedChange {
    /// 누가 언제 바꿨는지 적혀 있지 않은 변경
    pub fn unrecorded(kind: ChangeKind) -> TrackedChange {
        TrackedChange {
            kind,
            author: String::new(),
            at: None,
            hidden: false,
            covers_break: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Inserted,
    Deleted,
    /// 글자 모양을 바꿨다. 바꾼 뒤의 모양이다.
    CharShape(CharShapeId),
    /// 문단 모양을 바꿨다.
    ParaShape(ParaShapeId),
}

/// 글자 겹침: 여러 글자를 한 자리에 겹치거나 도형 안에 넣는다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overlap {
    pub text: String,
    pub outline: OverlapOutline,
    /// 안의 글자 크기를 이만큼 키운다. 음수면 줄인다. 단위는 10%다.
    pub size: i8,
    /// 글자들을 겹치지 않고 도형 안에 나란히 놓는다.
    pub spread: bool,
    /// 글자마다의 모양. 모자라거나 `None`이면 본문의 모양을 따른다.
    pub shapes: Vec<Option<CharShapeId>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlapOutline {
    /// 도형 없이 글자끼리 겹친다.
    #[default]
    None,
    Circle,
    /// 검은 원에 흰 글자
    FilledCircle,
    Rectangle,
    FilledRectangle,
    Triangle,
    /// 이름은 "뒤집은 삼각형"이지만 문서에서 본 적이 없다.
    FilledTriangle,
    /// 해 모양
    Light,
    Diamond,
    FilledDiamond,
    RoundedRectangle,
    /// 재활용 표시 셋: 빈 것, 가는 것, 굵은 것
    Recycle,
    ThinRecycle,
    ThickRecycle,
}

/// 덧말: 글의 위나 아래에 작은 글을 붙인다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ruby {
    pub text: String,
    pub above: String,
    pub place: RubyPlace,
    /// 본말에 대한 크기의 %. 0이면 한글이 정한다.
    pub size: u32,
    /// 뜻을 모르는 값. 두 형식이 같은 수로 적는다.
    pub option: u32,
    pub style: StyleId,
    pub align: RubyAlign,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RubyPlace {
    #[default]
    Top,
    Bottom,
    Center,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RubyAlign {
    Justify,
    Left,
    Right,
    #[default]
    Center,
    Distribute,
    DistributeSpace,
}
