//! L2. HWP 5.0 읽기·쓰기. 레코드 이름과 형식 규칙은 이 crate 밖으로 나가지 않는다.
//!
//! 본 제품은 한글과컴퓨터의 한글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.
//!
//! 원본에 있던 것은 두 길로만 저장된다. 뜻이 그대로면 원본 레코드를 복사하고, 바뀌었으면 바뀐 문단만 새로 쓰면서 컨트롤과 모르는 레코드는 원본 바이트째 옮긴다.

mod blank;
mod cipher;
mod container;
mod docinfo;
mod equation;
mod frame;
mod information;
mod paragraph;
mod ranges;
mod record;
mod section;
mod setting;
mod setup;
mod shape;
mod table;
mod validate;

pub use docinfo::{read_styles, write as write_styles};
pub use section::{Opened, Source, read, read_with, write};
pub use validate::validate;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ReadError {
    #[error("HWP 5.0 문서가 아니다")]
    NotHwp5,
    #[error("암호가 걸린 문서다")]
    Encrypted,
    #[error("암호가 맞지 않는다")]
    WrongPassword,
    #[error("이 문서의 암호 방식은 지원하지 않는다: {0}")]
    UnknownEncryption(String),
    #[error("파일이 손상됐다: {0}")]
    Damaged(String),
}

#[derive(Debug, Error)]
pub enum WriteError {
    /// 이 문서를 읽은 원본이 아니다. 다른 문서에서 온 구역이 섞였거나 새 문서다.
    #[error("원본이 없는 구역은 아직 저장하지 못한다")]
    NoSource,
    #[error("구역을 지우거나 옮기거나 겹쳐 넣은 문서는 아직 저장하지 못한다")]
    SectionsMoved,
    #[error("배포용 문서는 고치거나 다른 형식으로 저장할 수 없다")]
    Distribution,
    #[error("구역에는 문단이 하나는 있어야 한다")]
    EmptySection,
    #[error("표와 글상자가 너무 여러 겹으로 들어 있어 저장하지 못한다")]
    TooDeep,
    #[error("저장할 파일을 만들지 못했다: {0}")]
    Package(String),
}
