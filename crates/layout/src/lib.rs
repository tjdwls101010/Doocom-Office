//! L2. 줄·쪽 배치를 계산하고, 문서 위치와 좌표를 서로 바꾼다.
//!
//! 한글이 파일에 저장한 줄은 입력이 같을 때만 쓰는 캐시다. 문서가 편집됐는지를 묻는 스위치는 없고, 문단마다 연 순간의 문단과 같은지만 본다. 그래서 넣었다 지우기, 되돌리기, 다시 실행이 저절로 원래 배치로 돌아온다.

mod boxed_symbol;
mod content;
mod decor;
mod figure;
mod flow;
mod form;
mod labels;
mod layouter;
mod learned;
mod line_break;
mod measure;
mod numbered;
mod object;
mod overlap;
mod page_ground;
mod pages;
mod paragraph_box;
mod reflow;
mod repeated;
mod running;
mod scene;
mod spread;
mod stored_turn;
mod table;
mod tabs;
mod text_marks;
mod text_room;
mod vertical;

pub use layouter::{Composing, Layouter};
pub use numbered::NumberedLine;
pub use pages::{Area, Caret, Frame, Glyph, Page, PageLine, PageObject, Pages, Spot};
pub use scene::{BackdropMark, EmbeddedMark, EquationMark, Mark, PictureMark};
