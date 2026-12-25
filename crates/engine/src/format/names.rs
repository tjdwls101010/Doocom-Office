//! 고를 수 있는 값들의 이름. 모델의 이름을 명령의 인자로 쓰는 글과 잇는다. 여기의 글은 스크립트가 쓰는 계약이라 모델의 이름을 바꿔도 따라 바꾸지 않는다.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

macro_rules! names {
    ($($(#[$doc:meta])* $module:ident::$name:ident { $($(#[$own:meta])* $variant:ident),* $(,)? })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($(#[$own])* $variant),* }

        impl From<doocom_model::$module::$name> for $name {
            fn from(own: doocom_model::$module::$name) -> Self {
                match own { $(doocom_model::$module::$name::$variant => $name::$variant),* }
            }
        }

        impl From<$name> for doocom_model::$module::$name {
            fn from(own: $name) -> Self {
                match own { $($name::$variant => doocom_model::$module::$name::$variant),* }
            }
        }
    )*};
}

names! {
    /// 밑줄의 자리
    style::UnderlinePlace { Below, Center, Above }
    /// 외곽선
    style::Outline { Solid, Dot, Thick, Dash, DashDot, DashDotDot }
    /// 양각(raised)과 음각(sunken)
    style::Relief { Raised, Sunken }
    /// 위 첨자와 아래 첨자
    style::ScriptPosition { Superscript, Subscript }
    /// 선의 종류
    style::LineKind {
        Solid, Dash, Dot, DashDot, DashDotDot, LongDash, Circle, Double, ThinThick, ThickThin, ThinThickThin, Wave,
        DoubleWave, Thick3d, Thick3dReversed, Thin3d, Thin3dReversed,
    }
    /// 정렬 방식: 양쪽, 왼쪽, 오른쪽, 가운데, 배분, 나눔
    style::Alignment { Justify, Left, Right, Center, Distribute, DistributeWords }
    /// 한글을 줄 끝에서 나누는 기준: 어절, 글자
    style::BreakUnit { Word, Character }
    /// 영어를 줄 끝에서 나누는 기준: 단어, 하이픈, 글자
    style::LatinBreak { Word, Hyphen, Character }
    /// 문단의 세로 정렬
    style::VerticalAlignment { Baseline, Top, Center, Bottom }
    /// 글이 폭을 넘칠 때: 줄 바꿈, 자간을 줄여 한 줄로, 넘치게 둠
    style::Wrap { Break, Squeeze, Overflow }
    /// 탭의 종류
    style::TabAlignment { Left, Right, Center, Decimal }
    /// 표가 쪽을 넘을 때: 나누지 않음, 셀 단위로 나눔, 셀 안의 글까지 나눔
    table::TableBreak { None, BetweenCells, InsideCells }
    /// 세로 정렬
    table::CellAlignment { Top, Center, Bottom }
    /// 글자 방향: 가로, 세로(영문 눕힘), 세로(영문 세움)
    table::TextDirection { Horizontal, Vertical, VerticalUpright }
    /// 자리의 기준: 종이, 쪽, 단, 문단
    frame::Area { Paper, Page, Column, Paragraph }
    /// 기준에서의 정렬: 왼쪽이나 위, 가운데, 오른쪽이나 아래, 안쪽, 바깥쪽
    frame::Align { Start, Center, End, Inside, Outside }
    /// 본문과의 배치: 어울림, 자리 차지, 글 뒤로, 글 앞으로. `tight`와 `through`는 옛 문서에만 있다.
    frame::TextWrap { Square, TopAndBottom, BehindText, InFrontOfText, Tight, Through }
    /// 어울림에서 글이 흐르는 쪽
    frame::TextFlow { Both, Left, Right, Larger }
    /// 캡션의 자리
    frame::CaptionSide { Left, Right, Top, Bottom }
    /// 단의 종류: 일반, 배분, 평행
    columns::ColumnKind { Normal, Balanced, Parallel }
    /// 단을 채우는 차례: 왼쪽부터, 오른쪽부터, 맞쪽
    columns::ColumnOrder { FromLeft, FromRight, Mirrored }
    /// 쪽의 위나 아래
    number::PageEdge { Top, Bottom }
    /// 적용할 쪽: 양쪽, 짝수 쪽, 홀수 쪽
    number::Pages { Every, Even, Odd }
    /// 번호의 종류
    number::NumberKind { Page, Footnote, Endnote, Figure, Table, Equation, TotalPages }
    /// 제본: 한쪽, 맞쪽, 위로
    section_setup::Binding { Left, Facing, Top }
    /// 각주와 미주
    paragraph::NoteKind { Footnote, Endnote }
    /// 구역에서 쪽 테두리나 배경이 보이는 쪽: 모든 쪽, 첫 쪽만 빼고, 첫 쪽에만
    section_setup::Shown { EveryPage, ExceptFirst, OnlyFirst }
    /// 주석 번호 매기기: 앞 구역에 이어서, 구역마다, 쪽마다(각주에만)
    section_setup::NoteNumbering { Continuous, EachSection, EachPage }
    /// 주석을 놓는 자리. 각주는 각 단마다, 통단으로, 가장 오른쪽 단에. 미주는 문서의 끝, 구역의 끝
    section_setup::NotePlace { EachColumn, AcrossColumns, RightmostColumn, DocumentEnd, SectionEnd }
    /// 하이퍼링크가 가리키는 것: 웹 주소, 전자우편, 이 문서의 책갈피, 다른 파일
    field::LinkKind { Web, Mail, Bookmark, File }
    /// 그림 효과: 그대로, 회색조, 흑백, 워터마크
    style::ImageEffect { Original, Grayscale, BlackWhite, Pattern }
}
