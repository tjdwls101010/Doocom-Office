//! 번호의 종류

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

macro_rules! shapes {
    ($($(#[$doc:meta])* $variant:ident = $kind:literal),*) => {
        /// 번호의 종류
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
        #[serde(rename_all = "snake_case")]
        pub enum NumberShape { $($(#[$doc])* $variant),* }

        impl From<NumberShape> for u8 {
            fn from(own: NumberShape) -> u8 {
                match own { $(NumberShape::$variant => $kind),* }
            }
        }

        impl NumberShape {
            /// 이름이 없는 번호(사용자 기호 따위)면 `None`이다.
            pub fn of(kind: u8) -> Option<NumberShape> {
                match kind { $($kind => Some(NumberShape::$variant),)* _ => None }
            }
        }
    };
}

shapes! {
    /// 1, 2, 3
    #[default] Digit = 0,
    /// ①, ②, ③
    CircledDigit = 1,
    /// I, II, III
    RomanCapital = 2,
    /// i, ii, iii
    RomanSmall = 3,
    /// A, B, C
    LatinCapital = 4,
    /// a, b, c
    LatinSmall = 5,
    /// Ⓐ, Ⓑ, Ⓒ
    CircledLatinCapital = 6,
    /// ⓐ, ⓑ, ⓒ
    CircledLatinSmall = 7,
    /// 가, 나, 다
    HangulSyllable = 8,
    /// ㉮, ㉯, ㉰
    CircledHangulSyllable = 9,
    /// ㄱ, ㄴ, ㄷ
    HangulJamo = 10,
    /// ㉠, ㉡, ㉢
    CircledHangulJamo = 11,
    /// 일, 이, 삼
    HangulPhonetic = 12,
    /// 一, 二, 三
    Ideograph = 13,
    /// ㊀, ㊁, ㊂
    CircledIdeograph = 14,
    /// 갑, 을, 병
    TenStems = 15,
    /// 甲, 乙, 丙
    TenStemsHanja = 16
}
