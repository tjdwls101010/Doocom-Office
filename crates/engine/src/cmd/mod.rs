//! 명령은 기능별 파일에 있다. 새 명령은 여기에 등록만 하면 메뉴·⌘K·CLI에 나타난다.

pub mod text;

use crate::registry::{CommandInfo, register};

pub const ALL: &[CommandInfo] = &[register::<text::Insert>(), register::<text::Delete>()];
