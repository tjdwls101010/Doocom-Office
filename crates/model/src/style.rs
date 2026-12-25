//! 글자·문단 모양의 표. 문단은 번호로만 가리킨다.
//!
//! 표에는 더하기만 하고 이미 있는 것은 고치지 않는다. 그래서 번호가 같으면 값도 같고, 문단이 바뀌었는지를 번호만으로 비교할 수 있다. 이름 있는 스타일만 고칠 수 있다. 스타일을 고치면 새 모양을 더하고 그 스타일의 문단들이 새 번호를 가리키게 한다.

use doocom_geom::{color::Color, unit::HwpUnit};

macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident),*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(pub u32);
    )*};
}

ids!(
    CharShapeId,
    ParaShapeId,
    StyleId,
    BorderFillId,
    TabStopsId,
    NumberingId,
    BulletId,
    ResourceId
);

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

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FontFace {
    pub name: String,
    pub kind: FontKind,
    /// 이 글꼴이 없을 때 쓰라고 문서가 적어 둔 글꼴
    pub substitute: Option<(String, FontKind)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FontKind {
    #[default]
    Unknown,
    TrueType,
    /// 한글이 갖고 다니는 글꼴(HFT)
    Hancom,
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
    /// 글자 뒤의 음영
    pub shade: Option<Color>,
    pub underline: Option<Underline>,
    pub strike: Option<Strike>,
    pub outline: Option<Outline>,
    pub shadow: Option<Shadow>,
    pub relief: Option<Relief>,
    pub script_position: Option<ScriptPosition>,
    /// 강조점의 종류. 명세의 번호이고 0이면 없다.
    pub emphasis: u8,
    /// 글꼴에 어울리는 빈칸
    pub font_space: bool,
    pub kerning: bool,
    pub border_fill: Option<BorderFillId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Underline {
    pub place: UnderlinePlace,
    pub kind: LineKind,
    pub color: Color,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UnderlinePlace {
    #[default]
    Below,
    /// 글자 가운데를 지난다. 취소선과 따로 있는 선이다.
    Center,
    Above,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Strike {
    pub kind: LineKind,
    pub color: Color,
}

/// 글자의 외곽선
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Outline {
    #[default]
    Solid,
    Dot,
    Thick,
    Dash,
    DashDot,
    DashDotDot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shadow {
    /// 글자에서 그림자까지 이어서 칠한다.
    pub continuous: bool,
    /// 글자 크기의 %
    pub x: i8,
    pub y: i8,
    pub color: Color,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Relief {
    /// 양각
    Raised,
    /// 음각
    Sunken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScriptPosition {
    Superscript,
    Subscript,
}

/// 테두리·밑줄·취소선·채움선이 함께 쓰는 선의 종류
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineKind {
    #[default]
    Solid,
    Dash,
    Dot,
    DashDot,
    DashDotDot,
    LongDash,
    /// 큰 동그라미
    Circle,
    Double,
    ThinThick,
    ThickThin,
    ThinThickThin,
    Wave,
    DoubleWave,
    Thick3d,
    /// 빛이 반대쪽에서 온다.
    Thick3dReversed,
    Thin3d,
    Thin3dReversed,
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

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ParaShape {
    pub alignment: Alignment,
    /// 첫 줄 들여쓰기. 음수면 내어쓰기다.
    pub indent: Measure,
    pub margin_left: Measure,
    pub margin_right: Measure,
    pub space_before: Measure,
    pub space_after: Measure,
    pub line_spacing: LineSpacing,
    pub hangul_break: BreakUnit,
    pub latin_break: LatinBreak,
    /// 줄에 글자를 더 넣으려고 빈칸을 줄일 수 있는 정도(%). 빈칸은 원래 폭의 `100 - condense`%까지 준다.
    pub condense: u8,
    pub vertical_alignment: VerticalAlignment,
    /// 줄 높이를 글꼴에 맞춘다.
    pub font_line_height: bool,
    /// 편집 용지의 줄 격자를 쓴다.
    pub snap_to_grid: bool,
    pub wrap: Wrap,
    pub space_hangul_latin: bool,
    pub space_hangul_digit: bool,
    /// 외톨이줄 보호
    pub widow_orphan: bool,
    pub keep_with_next: bool,
    /// 문단 보호: 쪽이 바뀔 때 문단을 나누지 않는다.
    pub keep_lines: bool,
    pub page_break_before: bool,
    pub heading: Heading,
    pub tab_stops: TabStopsId,
    pub border: ParaBorder,
}

/// 글이 줄 폭을 넘칠 때
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Wrap {
    #[default]
    Break,
    /// 자간을 줄여 한 줄에 넣는다.
    Squeeze,
    /// 넘치게 둔다.
    Overflow,
}

/// 영문을 줄 끝에서 나누는 단위
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LatinBreak {
    #[default]
    Word,
    Hyphen,
    Character,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VerticalAlignment {
    #[default]
    Baseline,
    Top,
    Center,
    Bottom,
}

/// 문단 머리. `level`은 0부터 센다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Heading {
    #[default]
    None,
    /// 개요. 번호의 꼴은 구역이 정한다.
    Outline {
        level: u8,
    },
    Number {
        numbering: NumberingId,
        level: u8,
    },
    Bullet {
        bullet: BulletId,
        level: u8,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ParaBorder {
    pub fill: Option<BorderFillId>,
    pub left: HwpUnit,
    pub right: HwpUnit,
    pub top: HwpUnit,
    pub bottom: HwpUnit,
    /// 같은 테두리가 이어지면 하나로 잇는다.
    pub connect: bool,
    pub ignore_margin: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BorderFill {
    pub left: Option<Border>,
    pub right: Option<Border>,
    pub top: Option<Border>,
    pub bottom: Option<Border>,
    /// 대각선의 선. 어느 쪽으로 긋는지는 `slash`와 `back_slash`가 정한다.
    pub diagonal: Option<Border>,
    pub slash: Diagonal,
    pub back_slash: Diagonal,
    /// 칸을 나누는 중심선
    pub center_line: CenterLine,
    /// 표가 쪽에서 나뉠 때 나뉜 자리의 선을 따로 정한다. 선은 `diagonal`이고, 없으면 긋지 않는다.
    pub split_cell_line: bool,
    pub three_d: bool,
    pub shadow: bool,
    pub fill: Fill,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Border {
    pub kind: LineKind,
    /// 명세의 굵기 번호(0은 0.1mm, 15는 5mm)
    pub width: u8,
    pub color: Color,
}

/// `/`나 `\\` 방향의 대각선. 세 갈래를 따로 켤 수 있다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Diagonal {
    /// 명세의 세 비트 그대로
    pub shape: u8,
    /// 꺾은선
    pub crooked: u8,
    /// 180도 돌린다.
    pub reversed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CenterLine {
    #[default]
    None,
    Vertical,
    Horizontal,
    Cross,
}

/// 채우기. 한글은 단색 위에 그림이나 그러데이션을 겹칠 수 있다.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Fill {
    pub solid: Option<SolidFill>,
    pub gradient: Option<Gradient>,
    pub image: Option<ImageFill>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SolidFill {
    /// 없으면 바탕은 비우고 무늬만 그린다.
    pub color: Option<Color>,
    pub hatch: Option<Hatch>,
    /// 투명도. 0은 정하지 않은 것이고 불투명하다.
    pub alpha: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hatch {
    /// 명세의 무늬 번호(1~6)
    pub pattern: u8,
    pub color: Color,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Gradient {
    pub kind: GradientKind,
    pub angle: i32,
    pub center_x: i32,
    pub center_y: i32,
    pub steps: i32,
    /// 번짐의 중심(%)
    pub step_center: u8,
    /// 색과, 색이 셋 이상일 때 그 색이 놓이는 곳
    pub stops: Vec<(Color, Option<i32>)>,
    pub alpha: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GradientKind {
    #[default]
    Linear,
    Radial,
    Conical,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImageFill {
    pub image: Image,
    pub alpha: u8,
    /// 명세의 이미지 채우기 유형 번호(0~15)
    pub mode: u8,
}

/// 문서에 든 그림을 가리키고 어떻게 보일지 정한다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Image {
    pub resource: ResourceId,
    pub brightness: i8,
    pub contrast: i8,
    pub effect: ImageEffect,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ImageEffect {
    #[default]
    Original,
    Grayscale,
    BlackWhite,
    Pattern,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TabStops {
    pub stops: Vec<TabStop>,
    /// 내어쓰기한 자리에 저절로 생기는 탭
    pub auto_left: bool,
    pub auto_right: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TabStop {
    pub position: Measure,
    pub alignment: TabAlignment,
    pub leader: Option<LineKind>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TabAlignment {
    #[default]
    Left,
    Right,
    Center,
    Decimal,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Numbering {
    pub start: u16,
    /// 수준마다 하나. 열까지 있다.
    pub levels: Vec<NumberingLevel>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct NumberingLevel {
    pub head: ParaHead,
    /// `^1.`처럼 수준 번호가 들어갈 자리를 적은 글
    pub format: String,
    pub start: u32,
}

/// 글머리표. 글자가 없으면 `\0`이다.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Bullet {
    pub head: ParaHead,
    pub character: char,
    pub image: Option<Image>,
    pub checked_character: Option<char>,
}

/// 번호와 글머리표가 함께 갖는 것
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ParaHead {
    pub alignment: HeadAlignment,
    /// 번호의 꼴. 명세의 번호다(0은 1, 2, 3).
    pub number_kind: u8,
    /// 번호의 실제 너비를 쓴다.
    pub own_width: bool,
    pub auto_indent: bool,
    pub width_adjust: HwpUnit,
    pub text_offset: TextOffset,
    /// 없으면 문단의 글자 모양을 따른다.
    pub char_shape: Option<CharShapeId>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HeadAlignment {
    #[default]
    Left,
    Center,
    Right,
}

/// 번호에서 본문까지의 거리
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextOffset {
    /// 글자 크기의 %
    Percent(i32),
    Length(HwpUnit),
}

impl Default for TextOffset {
    fn default() -> Self {
        TextOffset::Percent(50)
    }
}

/// 이름 있는 스타일. 글자 스타일이면 문단 모양은 뜻이 없다.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct NamedStyle {
    pub name: String,
    pub english_name: String,
    pub kind: StyleKind,
    pub para_shape: ParaShapeId,
    pub char_shape: CharShapeId,
    /// 이 문단 다음에 새로 만든 문단이 가질 스타일
    pub next: StyleId,
    pub language: u16,
    /// 양식 모드에서 고치지 못한다.
    pub locked: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StyleKind {
    #[default]
    Paragraph,
    Character,
}

impl CharShape {
    /// 파일에 적힌 글자 크기. 규칙 "깨진 글자 크기": 명세의 범위(4096pt까지)를 벗어나면 한글처럼 기본 크기로 본다.
    pub fn size_from_file(written: i32) -> HwpUnit {
        match written {
            0..=409_600 => HwpUnit(written),
            _ => CharShape::default().size,
        }
    }
}

impl Default for CharShape {
    /// 한글이 새 문서에 쓰는 10포인트 검은 글자
    fn default() -> Self {
        CharShape {
            font: PerScript::default(),
            size: HwpUnit(1000),
            ratio: PerScript([100; 7]),
            spacing: PerScript::default(),
            relative_size: PerScript([100; 7]),
            offset: PerScript::default(),
            bold: false,
            italic: false,
            color: Color::BLACK,
            shade: None,
            underline: None,
            strike: None,
            outline: None,
            shadow: None,
            relief: None,
            script_position: None,
            emphasis: 0,
            font_space: false,
            kerning: false,
            border_fill: None,
        }
    }
}

/// 문단의 여백과 간격, 탭 자리. 실제 길이는 `Styles::length`가 안다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Measure {
    Length(HwpUnit),
    /// 글자 수로 정한 길이. 100이 바탕글 글자 크기의 절반이다. 바탕글이 바뀌면 함께 바뀌므로 길이로 바꿔 두지 않는다.
    Characters(i32),
}

impl Measure {
    pub const ZERO: Measure = Measure::Length(HwpUnit::ZERO);
}

impl Default for Measure {
    fn default() -> Self {
        Measure::ZERO
    }
}

impl From<HwpUnit> for Measure {
    fn from(length: HwpUnit) -> Self {
        Measure::Length(length)
    }
}

impl BorderFill {
    /// 선도 채움도 없어 아무것도 그리지 않는다.
    pub fn is_invisible(&self) -> bool {
        let sides = [self.left, self.right, self.top, self.bottom];
        let crossed = self.slash.shape != 0 || self.back_slash.shape != 0 || self.center_line != CenterLine::None;
        sides.iter().all(Option::is_none) && !crossed && !self.shadow && self.fill == Fill::default()
    }
}

impl Styles {
    /// 보이지 않는 테두리. 두 형식이 "테두리 없음"을 다르게 적는다: hwp는 0번, hwpx는 이 테두리다.
    pub fn no_border(&self) -> Option<BorderFillId> {
        let at = self.border_fills.as_slice().iter().position(BorderFill::is_invisible)?;
        Some(BorderFillId(at as u32 + 1))
    }

    /// 보이지 않는 테두리를 가리키는 것과 가리키지 않는 것은 같다.
    fn visible(&self, border: Option<BorderFillId>) -> Option<BorderFillId> {
        border.filter(|id| self.border_fills.get(id.0).is_none_or(|fill| !fill.is_invisible()))
    }

    /// 서로 다른 표의 이름. 저장한 것을 다시 읽어 잃은 것을 사용자에게 말할 때 쓴다.
    pub fn differences(&self, other: &Styles) -> Vec<&'static str> {
        let char_shapes = |own: &Styles| -> Vec<CharShape> {
            let shapes = own.char_shapes.iter().cloned();
            let plain = shapes.map(|shape| CharShape {
                border_fill: own.visible(shape.border_fill),
                ..shape
            });
            plain.collect()
        };
        let para_shapes = |own: &Styles| -> Vec<ParaShape> {
            let mut shapes = own.para_shapes.clone();
            for shape in &mut shapes {
                shape.border.fill = own.visible(shape.border.fill);
            }
            shapes
        };
        // hwp는 일곱 수준을 늘 적으므로, 비어 있는 아래 수준은 없는 것과 같다.
        let numberings = |own: &Styles| -> Vec<Numbering> {
            let mut all: Vec<Numbering> = own.numberings.as_slice().to_vec();
            for own in &mut all {
                let is_blank = |level: &NumberingLevel| level.format.is_empty() && level.head == ParaHead::default();
                while own.levels.last().is_some_and(is_blank) {
                    own.levels.pop();
                }
            }
            all
        };
        let tables = [
            ("글꼴", self.fonts != other.fonts),
            ("글자 모양", char_shapes(self) != char_shapes(other)),
            ("문단 모양", para_shapes(self) != para_shapes(other)),
            ("테두리와 배경", self.border_fills != other.border_fills),
            ("탭", self.tab_stops != other.tab_stops),
            ("문단 번호", numberings(self) != numberings(other)),
            ("글머리표", self.bullets != other.bullets),
            ("스타일", self.named != other.named),
        ];
        let different = tables.into_iter().filter(|(_, differs)| *differs);
        different.map(|(name, _)| name).collect()
    }

    /// 규칙 "글자 수 단위": 100은 바탕글(0번 스타일)의 글자 크기의 절반이다. 문단에 쓰인 글자의 크기와는 관계없다.
    pub fn length(&self, measure: Measure) -> HwpUnit {
        match measure {
            Measure::Length(length) => length,
            Measure::Characters(hundredths) => {
                let base = self.named.first().map_or(CharShapeId(0), |style| style.char_shape);
                let size = self
                    .char_shapes
                    .get(base.0 as usize)
                    .map_or(CharShape::default().size, |shape| shape.size);
                let length = i64::from(hundredths) * i64::from(size.0) / 200;
                HwpUnit(length.clamp(i32::MIN.into(), i32::MAX.into()) as i32)
            }
        }
    }
}

impl Default for LineSpacing {
    fn default() -> Self {
        LineSpacing::Percent(160)
    }
}

/// 번호를 1부터 세는 표. 테두리, 문단 번호, 글머리표가 그렇고 0번은 "없음"이다.
///
/// 0번 자리를 비워 둔 `Vec`이면, 새 항목을 그냥 밀어 넣었을 때 첫 항목이 "없음"의 자리에 들어가 조용히 사라진다.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FromOne<T>(Vec<T>);

impl<T> FromOne<T> {
    /// `id`번 항목. 0번은 늘 없다.
    pub fn get(&self, id: u32) -> Option<&T> {
        self.0.get((id as usize).checked_sub(1)?)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut T> {
        self.0.get_mut((id as usize).checked_sub(1)?)
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.0.iter_mut()
    }

    /// 새 항목의 번호를 돌려준다.
    pub fn push(&mut self, value: T) -> u32 {
        self.0.push(value);
        self.0.len() as u32
    }

    /// 1번부터 차례로
    pub fn as_slice(&self) -> &[T] {
        &self.0
    }
}

impl<T> Default for FromOne<T> {
    fn default() -> Self {
        FromOne(vec![])
    }
}

impl<T> From<Vec<T>> for FromOne<T> {
    /// 첫 항목이 1번이 된다.
    fn from(values: Vec<T>) -> Self {
        FromOne(values)
    }
}

/// 문서 하나의 모양 표
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Styles {
    pub fonts: PerScript<Vec<FontFace>>,
    pub char_shapes: Vec<CharShape>,
    pub para_shapes: Vec<ParaShape>,
    pub border_fills: FromOne<BorderFill>,
    pub tab_stops: Vec<TabStops>,
    pub numberings: FromOne<Numbering>,
    pub bullets: FromOne<Bullet>,
    pub named: Vec<NamedStyle>,
}

impl Styles {
    /// 파일이 없는 번호를 가리키면 `None`이다.
    pub fn char_shape(&self, id: CharShapeId) -> Option<&CharShape> {
        self.char_shapes.get(id.0 as usize)
    }

    pub fn para_shape(&self, id: ParaShapeId) -> Option<&ParaShape> {
        self.para_shapes.get(id.0 as usize)
    }

    pub fn tab_stops(&self, id: TabStopsId) -> Option<&TabStops> {
        self.tab_stops.get(id.0 as usize)
    }
}
