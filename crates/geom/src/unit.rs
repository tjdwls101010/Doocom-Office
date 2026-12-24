use std::{
    iter::Sum,
    ops::{Add, AddAssign, Neg, Sub, SubAssign},
};

/// 한글의 길이 단위. 1/7200인치다. 저장된 값과 정확히 비교해야 하므로 정수로만 셈한다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HwpUnit(pub i32);

impl HwpUnit {
    pub const ZERO: HwpUnit = HwpUnit(0);
    pub const PER_INCH: i32 = 7200;
    /// 글자 크기 1pt. 1/72인치
    pub const PER_POINT: i32 = 100;

    pub fn to_points(self) -> f64 {
        f64::from(self.0) / f64::from(Self::PER_POINT)
    }
}

// 깨진 파일의 큰 값이 넘쳐 패닉하지 않게 끝값에서 멈춘다.
impl Add for HwpUnit {
    type Output = HwpUnit;
    fn add(self, other: HwpUnit) -> HwpUnit {
        HwpUnit(self.0.saturating_add(other.0))
    }
}

impl Sub for HwpUnit {
    type Output = HwpUnit;
    fn sub(self, other: HwpUnit) -> HwpUnit {
        HwpUnit(self.0.saturating_sub(other.0))
    }
}

impl Neg for HwpUnit {
    type Output = HwpUnit;
    fn neg(self) -> HwpUnit {
        HwpUnit(self.0.saturating_neg())
    }
}

impl AddAssign for HwpUnit {
    fn add_assign(&mut self, other: HwpUnit) {
        *self = *self + other;
    }
}

impl SubAssign for HwpUnit {
    fn sub_assign(&mut self, other: HwpUnit) {
        *self = *self - other;
    }
}

impl Sum for HwpUnit {
    fn sum<I: Iterator<Item = HwpUnit>>(items: I) -> HwpUnit {
        items.fold(HwpUnit::ZERO, Add::add)
    }
}
