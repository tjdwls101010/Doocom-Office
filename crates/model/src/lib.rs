//! L1. 문서 구조. 파일 형식·조판·화면을 모른다.
//!
//! 문단은 `Arc`로 공유한다. 되돌리기 기록이 문서 전체를 복사하지 않고도 옛 상태를 그대로 들고 있을 수 있다.

pub mod columns;
pub mod document;
pub mod document_setup;
pub mod field;
pub mod form;
pub mod frame;
pub mod information;
mod intern;
pub mod mark;
pub mod number;
pub mod object;
pub mod paragraph;
pub mod position;
pub mod protection;
pub mod resource;
pub mod save;
pub mod saved;
pub mod section_setup;
mod shape_edit;
pub mod shown;
pub mod source_token;
pub mod step;
pub mod stored_layout;
pub mod style;
pub mod table;
pub mod table_edit;
pub mod validate;
