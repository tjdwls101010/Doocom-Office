//! 구역 설정에서 여백과 개요 번호 밖의 것

use crate::{
    number::{NumberFormat, Pages},
    style::{Border, BorderFillId, LineKind, Measure},
    table::{Sides, TextDirection},
};
use doocom_geom::{color::Color, unit::HwpUnit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SectionSetup {
    /// 용지를 넓게 쓴다. `PageSetup`의 너비와 높이에는 이미 반영돼 있다.
    pub landscape: bool,
    pub binding: Binding,
    /// 첫 쪽의 번호를 짝수나 홀수로 맞춘다. 맞지 않으면 번호 하나를 건너뛴다.
    pub starts_on: Pages,
    pub start_numbers: StartNumbers,
    pub first_page: FirstPage,
    /// 쪽의 맨 위에 오는 빈 줄을 감춘다.
    pub hide_empty_lines: bool,
    /// 줄을 맞추는 세로 격자의 간격
    pub line_grid: Option<HwpUnit>,
    /// 글자를 맞추는 가로 격자의 간격
    pub character_grid: Option<HwpUnit>,
    /// 한 쪽에서 서로 다른 단 설정 사이에 두는 간격
    pub column_gap: HwpUnit,
    /// 문단에 정한 탭이 없는 자리에서 탭이 멈추는 간격
    pub default_tab: Measure,
    pub direction: TextDirection,
    pub footnotes: NoteShape,
    pub endnotes: NoteShape,
    pub borders: PageBorders,
}

/// 제본
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Binding {
    /// 한쪽
    #[default]
    Left,
    /// 맞쪽: 마주 보는 두 쪽의 왼쪽과 오른쪽 여백을 서로 바꾼다.
    Facing,
    /// 위로 넘기기
    Top,
}

/// 구역에서 새로 시작하는 번호. 없으면 앞 구역에 이어 센다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartNumbers {
    pub page: Option<u16>,
    pub figure: Option<u16>,
    pub table: Option<u16>,
    pub equation: Option<u16>,
}

/// 구역의 첫 쪽만 다르게 하는 것
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FirstPage {
    pub hide_header: bool,
    pub hide_footer: bool,
    pub hide_master_page: bool,
    pub hide_page_number: bool,
    pub border: Shown,
    pub background: Shown,
}

/// 쪽 테두리나 배경이 보이는 쪽
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shown {
    #[default]
    EveryPage,
    ExceptFirst,
    OnlyFirst,
}

/// 각주나 미주의 모양
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteShape {
    pub format: NumberFormat,
    /// 본문과 주석 사이의 구분선. 없어도 위아래 여백은 남는다.
    pub line: Option<Border>,
    pub line_length: NoteLineLength,
    pub above_line: HwpUnit,
    pub below_line: HwpUnit,
    pub between_notes: HwpUnit,
    pub numbering: NoteNumbering,
    /// `numbering`이 구역마다일 때 시작하는 번호
    pub start: u16,
    pub place: NotePlace,
    /// 글 바로 아래에 이어 놓는다. 아니면 쪽의 아래에 붙인다.
    pub beneath_text: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteLineLength {
    /// 단보다 훨씬 긴 값도 흔하다. 한글이 미주에 쓰는 기본값이 그렇다.
    Length(HwpUnit),
    ThirdOfColumn,
    Column,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoteNumbering {
    /// 앞 구역에 이어서
    #[default]
    Continuous,
    EachSection,
    /// 각주에만 있다.
    EachPage,
}

/// 주석을 놓는 자리. 앞의 셋은 각주, 뒤의 둘은 미주의 것이다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotePlace {
    /// 각주가 달린 단의 아래
    #[default]
    EachColumn,
    /// 쪽 아래에 단을 나누지 않고
    AcrossColumns,
    RightmostColumn,
    DocumentEnd,
    SectionEnd,
}

/// 쪽 테두리와 배경. 한글은 쓰지 않는 것까지 셋을 모두 적는다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageBorders {
    /// 양쪽
    pub every: Option<PageBorder>,
    pub even: Option<PageBorder>,
    pub odd: Option<PageBorder>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageBorder {
    pub border_fill: Option<BorderFillId>,
    /// 테두리의 자리를 재는 기준
    pub from: BorderBase,
    /// 기준에서 테두리까지의 거리
    pub margin: Sides,
    /// 머리말이나 꼬리말까지 두른다.
    pub around_header: bool,
    pub around_footer: bool,
    pub background: BackgroundArea,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BorderBase {
    Paper,
    #[default]
    Body,
}

/// 배경을 칠하는 곳
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackgroundArea {
    #[default]
    Paper,
    Page,
    /// 테두리 안
    Border,
}

impl NoteShape {
    /// 한글이 새 문서의 각주에 쓰는 것
    pub const FOOTNOTE: NoteShape = NoteShape {
        format: NumberFormat {
            number_kind: 0,
            symbol: None,
            prefix: None,
            suffix: Some(')'),
            superscript: false,
        },
        line: Some(Border {
            kind: LineKind::Solid,
            width: 1,
            color: Color::BLACK,
        }),
        line_length: NoteLineLength::Length(NoteLineLength::FIVE_CENTIMETERS),
        above_line: HwpUnit(850),
        below_line: HwpUnit(567),
        between_notes: HwpUnit(283),
        numbering: NoteNumbering::Continuous,
        start: 1,
        place: NotePlace::EachColumn,
        beneath_text: false,
    };
    /// 한글이 새 문서의 미주에 쓰는 것
    pub const ENDNOTE: NoteShape = NoteShape {
        between_notes: HwpUnit::ZERO,
        place: NotePlace::DocumentEnd,
        ..NoteShape::FOOTNOTE
    };
}

impl NoteLineLength {
    pub const FIVE_CENTIMETERS: HwpUnit = HwpUnit(14173);
    pub const TWO_CENTIMETERS: HwpUnit = HwpUnit(5669);
}

impl Default for SectionSetup {
    fn default() -> Self {
        SectionSetup {
            landscape: false,
            binding: Binding::Left,
            starts_on: Pages::Every,
            start_numbers: StartNumbers::default(),
            first_page: FirstPage::default(),
            hide_empty_lines: false,
            line_grid: None,
            character_grid: None,
            column_gap: HwpUnit(1134),
            default_tab: Measure::Length(HwpUnit(4000)),
            direction: TextDirection::Horizontal,
            footnotes: NoteShape::FOOTNOTE,
            endnotes: NoteShape::ENDNOTE,
            borders: PageBorders::default(),
        }
    }
}
