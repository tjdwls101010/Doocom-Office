//! 개체의 틀: 표, 그림·글상자·도형·OLE·차트, 수식, 양식이 함께 갖는 크기와 자리

use crate::{
    number::NumberKind,
    table::{CellAlignment, Sides},
};
use doocom_geom::unit::HwpUnit;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub width: Extent,
    pub height: Extent,
    /// 바깥 여백
    pub margin: Sides,
    /// 글자처럼 취급한다. 켜져 있으면 줄 안에 놓이고 `wrap`·`flow`·`horizontal`·`vertical`·`allow_overlap`은 쓰지 않는다.
    pub as_character: bool,
    /// 줄 간격이 개체의 높이도 따른다. 글자처럼 취급할 때만 쓴다.
    pub affects_line_spacing: bool,
    pub wrap: TextWrap,
    pub flow: TextFlow,
    pub horizontal: Position,
    /// 세로의 기준에 단은 없다.
    pub vertical: Position,
    /// 세로 위치를 쪽 영역 안으로 제한한다. 세로 기준이 문단일 때만 뜻이 있다.
    pub keep_in_page: bool,
    /// 다른 개체와 겹칠 수 있다. `keep_in_page`면 한글은 겹치지 않는 것으로 본다. 여기에는 적힌 값을 둔다.
    pub allow_overlap: bool,
    /// 쪽 나눔 방지: 개체와 그 조판 부호를 늘 같은 쪽에 놓는다.
    pub keep_with_anchor: bool,
    /// 클수록 위에 그린다.
    pub z_order: i32,
    /// 그림, 표, 수식 가운데 무엇으로 번호를 세는가. 캡션이 없는 개체도 센다.
    pub numbering: Option<NumberKind>,
    pub caption: Option<Caption>,
    /// 대체 텍스트. 줄은 `\n`으로 나눈다. 한글은 새 개체에 "사각형입니다." 같은 글을 저절로 적는다.
    pub description: String,
    /// 크기를 바꾸지 못하게 한다.
    pub fixed_size: bool,
    /// 고르거나 옮기지 못하게 한다.
    pub locked: bool,
}

/// 개체의 너비나 높이
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    Length(HwpUnit),
    /// `area`의 너비나 높이에 대한 비율. 10000이 100%다.
    Share {
        area: Area,
        share: i32,
    },
}

/// 크기와 자리의 기준이 되는 영역
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Area {
    Paper,
    /// 종이에서 여백을 뺀 본문 영역
    Page,
    Column,
    #[default]
    Paragraph,
}

/// 한 방향의 자리
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    pub area: Area,
    pub align: Align,
    /// 정렬한 자리에서 떨어진 거리
    pub offset: HwpUnit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// 왼쪽이나 위
    #[default]
    Start,
    Center,
    /// 오른쪽이나 아래
    End,
    /// 안쪽: 맞쪽 편집에서 제본하는 쪽
    Inside,
    /// 바깥쪽: 제본하는 쪽의 반대
    Outside,
}

/// 본문과의 배치
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextWrap {
    /// 어울림: 글이 개체를 두르는 네모를 피한다.
    #[default]
    Square,
    /// 자리 차지: 개체의 양옆에 글을 두지 않는다.
    TopAndBottom,
    BehindText,
    InFrontOfText,
    /// 빈틈 없이: 글이 개체의 윤곽을 따른다. 지금의 한글은 만들지 않는다.
    Tight,
    /// 개체 안의 빈 곳까지 글이 들어간다. 지금의 한글은 만들지 않는다.
    Through,
}

/// 어울림에서 글이 흐르는 쪽
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextFlow {
    #[default]
    Both,
    Left,
    Right,
    /// 왼쪽과 오른쪽 가운데 넓은 쪽
    Larger,
}

/// 캡션의 틀. 글은 `ListRole::Caption`인 목록에 있다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Caption {
    pub side: CaptionSide,
    /// 왼쪽이나 오른쪽에 놓을 때만 쓴다. 위아래면 개체의 너비를 따른다.
    pub width: HwpUnit,
    /// 개체와의 거리. 음수면 겹친다.
    pub gap: HwpUnit,
    /// 위나 아래에 놓을 때 개체의 바깥 여백까지 펼친다.
    pub over_margin: bool,
    /// 왼쪽이나 오른쪽에 놓을 때 글이 개체의 높이 안에서 붙는 곳
    ///
    /// 성진: 옮기고 보존하기만 하고 조판은 언제나 위에 붙인다. 가운데나 아래로 정한 캡션(개발용 문서 하나)의 자리를 맞출 때 조판이 읽게 한다.
    pub vertical_alignment: CellAlignment,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CaptionSide {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
}

impl Default for Extent {
    fn default() -> Self {
        Extent::Length(HwpUnit::ZERO)
    }
}
