//! 단 설정. 문단에 놓인 자리부터 다음 단 설정까지 쓰인다.

use crate::style::Border;
use doocom_geom::unit::HwpUnit;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Columns {
    pub kind: ColumnKind,
    /// 단의 수. 1부터다.
    pub count: u16,
    pub widths: ColumnWidths,
    pub order: ColumnOrder,
    /// 단 사이의 구분선
    pub line: Option<Border>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColumnKind {
    /// 일반: 한 단을 끝까지 채우고 다음 단으로 간다.
    #[default]
    Normal,
    /// 배분: 단들의 높이를 고르게 맞춘다.
    Balanced,
    /// 평행: 단마다 다른 글이 나란히 흐른다.
    Parallel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnWidths {
    /// 모두 같은 너비이고 사이의 간격이 `gap`이다.
    Equal { gap: HwpUnit },
    /// 단마다 정한 너비. `Columns::count`개다.
    Each(Vec<ColumnWidth>),
}

/// 단 하나의 몫과 그 뒤 간격의 몫. 길이가 아니라 비율이다: 모든 단의 `width`와 `gap`을 더한 것이 단들이 놓이는 영역의 너비다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColumnWidth {
    pub width: u32,
    /// 마지막 단이면 0이다.
    pub gap: u32,
}

/// 글이 단을 채우는 차례
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColumnOrder {
    #[default]
    FromLeft,
    FromRight,
    /// 맞쪽: 마주 보는 두 쪽이 서로 거꾸로다.
    Mirrored,
}

impl Columns {
    /// 한글이 둘 수 있는 단의 수. HWP가 한 바이트로 적는다.
    pub const MOST: u16 = 255;
}

impl ColumnWidths {
    /// 몫의 합이 0이면 나눌 수 없으므로 모두 같은 너비로 본다.
    pub fn each(shares: Vec<ColumnWidth>) -> Self {
        if shares.iter().all(|own| own.width == 0 && own.gap == 0) {
            return ColumnWidths::Equal { gap: HwpUnit::ZERO };
        }
        ColumnWidths::Each(shares)
    }
}

impl Default for Columns {
    fn default() -> Self {
        Columns {
            kind: ColumnKind::Normal,
            count: 1,
            widths: ColumnWidths::Equal { gap: HwpUnit::ZERO },
            order: ColumnOrder::FromLeft,
            line: None,
        }
    }
}
