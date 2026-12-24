//! L4. 문서를 바꾸는 유일한 통로인 `Session`, 되돌리기, 명령 등록소, 파일 열기·저장.
//!
//! 화면과 CLI는 전달과 표시만 하고, 무엇을 어떻게 바꿀지는 모두 여기서 정한다.

mod address;
mod cmd;
mod edit;
#[cfg(target_os = "macos")]
mod export;
mod files;
mod history;
mod inspect;
mod registry;
mod save_guard;
mod script;
mod session;

pub use address::{Address, AddressError};
pub use doocom_model::protection::Password;
#[cfg(target_os = "macos")]
pub use export::{ExportError, Exported};
pub use files::{FileFormat, OpenError};
pub use inspect::{Summary, TextParagraph, TextPart};
pub use registry::{CommandError, CommandInfo, Outcome, commands};
pub use save_guard::SaveError;
pub use script::{Script, ScriptError, ScriptOutcome};
pub use session::{Motion, Session};
