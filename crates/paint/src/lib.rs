//! L3. 배치 결과를 CoreGraphics로 그린다. 화면·인쇄·PDF·PNG가 이 코드 하나를 쓴다.
//!
//! 글자는 윤곽선이 아니라 글리프로 그린다. 그래야 PDF에서 글자를 고르고 찾을 수 있다.

#![cfg(target_os = "macos")]

mod drawing;
mod equation;
mod export;
mod marks;
mod painter;
mod resources;

pub use painter::{Letter, Painter};
pub use resources::{NoResources, Resources};
