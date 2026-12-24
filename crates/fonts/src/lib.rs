//! L1. 글꼴 찾기·대체·폭.
//!
//! 성진: 지금은 문서가 어떤 글꼴을 지정하든 글꼴 하나로 재고 그린다. 언어별 글꼴과 대체 규칙은 M3에서 넣는다.

mod face;

pub use face::{FontError, Fonts, GlyphId};
