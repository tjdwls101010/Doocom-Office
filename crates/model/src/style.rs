//! 글자·문단 모양의 표. 문단은 번호로만 가리킨다.
//!
//! 표에는 더하기만 하고 이미 있는 것은 고치지 않는다. 그래서 번호가 같으면 값도 같고, 문단이 바뀌었는지를 번호만으로 비교할 수 있다.

use doocom_geom::{color::Color, unit::HwpUnit};

macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident),*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(pub u32);
    )*};
}

ids!(CharShapeId, ParaShapeId, StyleId);

/// 글자마다 글꼴·장평·자간·상대 크기·위치를 따로 갖는 언어 7칸
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Script {
    Hangul,
    Latin,
    Hanja,
    Japanese,
    Other,
    Symbol,
    User,
}

impl Script {
    /// 두 파일 형식이 모두 쓰는 순서
    pub const ALL: [Script; 7] = [
        Script::Hangul,
        Script::Latin,
        Script::Hanja,
        Script::Japanese,
        Script::Other,
        Script::Symbol,
        Script::User,
    ];
}

/// 언어 7칸마다 하나씩
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PerScript<T>(pub [T; 7]);

impl<T> std::ops::Index<Script> for PerScript<T> {
    type Output = T;
    fn index(&self, script: Script) -> &T {
        &self.0[script as usize]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FontFace {
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CharShape {
    /// `Styles::fonts`의 같은 언어 칸 안에서의 번호
    pub font: PerScript<u16>,
    pub size: HwpUnit,
    /// 장평(%)
    pub ratio: PerScript<u8>,
    /// 자간(글자 크기의 %)
    pub spacing: PerScript<i8>,
    /// 상대 크기(%)
    pub relative_size: PerScript<u8>,
    /// 글자 위치(글자 크기의 %)
    pub offset: PerScript<i8>,
    pub bold: bool,
    pub italic: bool,
    pub color: Color,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Alignment {
    #[default]
    Justify,
    Left,
    Right,
    Center,
    /// 배분: 마지막 줄까지 글자를 고르게 벌린다
    Distribute,
    /// 나눔: 마지막 줄까지 낱말을 고르게 벌린다
    DistributeWords,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineSpacing {
    /// 글자 크기의 %
    Percent(i32),
    Fixed(HwpUnit),
    /// 줄 사이의 여백
    BetweenLines(HwpUnit),
    AtLeast(HwpUnit),
}

/// 한글을 줄 끝에서 나누는 단위
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BreakUnit {
    #[default]
    Word,
    Character,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ParaShape {
    pub alignment: Alignment,
    /// 첫 줄 들여쓰기. 음수면 내어쓰기다.
    pub indent: HwpUnit,
    pub margin_left: HwpUnit,
    pub margin_right: HwpUnit,
    pub space_before: HwpUnit,
    pub space_after: HwpUnit,
    pub line_spacing: LineSpacing,
    pub hangul_break: BreakUnit,
    /// 줄에 글자를 더 넣으려고 빈칸을 줄일 수 있는 정도(%). 빈칸은 원래 폭의 `100 - condense`%까지 준다.
    pub condense: u8,
}

/// 문서 하나의 모양 표
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Styles {
    pub fonts: PerScript<Vec<FontFace>>,
    pub char_shapes: Vec<CharShape>,
    pub para_shapes: Vec<ParaShape>,
}

impl Styles {
    /// 파일이 없는 번호를 가리키면 `None`이다.
    pub fn char_shape(&self, id: CharShapeId) -> Option<&CharShape> {
        self.char_shapes.get(id.0 as usize)
    }

    pub fn para_shape(&self, id: ParaShapeId) -> Option<&ParaShape> {
        self.para_shapes.get(id.0 as usize)
    }
}
