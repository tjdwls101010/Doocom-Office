//! L2. HWP 5.0 읽기·쓰기. 레코드 이름과 형식 규칙은 이 crate 밖으로 나가지 않는다.
//!
//! 본 제품은 한글과컴퓨터의 한글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.
//!
//! 원본에 있던 것은 뜻이 그대로면 원본 레코드를 복사하고, 바뀌었으면 바뀐 문단과 컨트롤만 새로 쓰면서 모르는 레코드와 모르는 비트는 원본에서 옮긴다. 원본이 없는 것은 모델만으로 쓴다. 쓴 것은 다시 읽어, 이 형식에 담기지 않은 값을 `SaveReport::lost`로 말한다.

mod blank;
mod chart;
mod cipher;
mod codes;
mod container;
mod control;
mod docinfo;
mod equation;
mod field;
mod form;
mod frame;
mod information;
mod mark;
mod paragraph;
mod parameters;
mod patch;
mod ranges;
mod record;
mod section;
mod sectors;
mod setting;
mod setup;
mod shape;
mod table;
mod track;
mod validate;

pub use docinfo::{read_styles, write as write_styles};
pub use section::{Opened, Source, needs_password, read, read_with, write};
pub use validate::validate;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ReadError {
    #[error("HWP 5.0 문서가 아니다")]
    NotHwp5,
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
    #[error("구역에는 문단이 하나는 있어야 한다")]
    EmptySection,
    #[error("표와 글상자가 너무 여러 겹으로 들어 있어 저장할 수 없다")]
    TooDeep,
    #[error("저장할 파일을 생성할 수 없다: {0}")]
    Package(String),
}
