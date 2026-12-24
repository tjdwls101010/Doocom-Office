//! L1. 글꼴 찾기·대체·폭.

mod face;
#[cfg(target_os = "macos")]
mod installed;
mod library;
mod similar;
mod stand_in;
mod table;

pub use face::{FontError, FontFile, GlyphId};
pub use library::{Advance, Drawing, FaceId, FileId, FontKind, Fonts, Request, Widths};
