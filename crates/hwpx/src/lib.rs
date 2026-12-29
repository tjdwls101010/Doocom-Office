//! L2. HWPX 읽기·쓰기. XML 이름과 형식 규칙은 이 crate 밖으로 나가지 않는다.
//!
//! 원본에 있던 것은 두 길로만 저장된다. 뜻이 그대로면 원본 바이트를 복사하고, 바뀌었으면 바뀐 부분만 새로 쓰면서 모르는 요소와 속성은 원본 조각째 옮긴다.

mod blank;
mod cipher;
mod content;
mod equation;
mod field;
mod form;
mod frame;
mod header;
mod information;
mod manifest;
mod mark;
mod merge;
mod package;
mod paragraph;
mod section;
mod setting;
mod setup;
mod shape;
mod shell;
mod sub_list;
mod table;
mod track;
mod validate;
mod write;
mod xml;

pub use header::{read_styles, write_styles};
pub use section::{Opened, Source, needs_password, read, read_with};
pub use validate::validate;
pub use write::write;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ReadError {
    #[error("HWPX 문서가 아니다")]
    NotHwpx,
    #[error("암호가 걸린 문서다")]
    Encrypted,
    #[error("암호가 올바르지 않다")]
    WrongPassword,
    #[error("이 문서의 암호 방식은 지원하지 않는다: {0}")]
    UnknownEncryption(String),
    #[error("파일이 손상되었다: {0}")]
    Damaged(String),
}

#[derive(Debug, Error)]
pub enum WriteError {
    #[error("배포용 문서는 고치거나 다른 형식으로 저장할 수 없다")]
    Distribution,
    #[error("표와 글상자가 너무 여러 겹으로 들어 있어 저장할 수 없다")]
    TooDeep,
    #[error("저장할 파일을 생성할 수 없다: {0}")]
    Package(String),
}
