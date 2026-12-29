//! 두컴 AI의 부탁 하나의 처음과 끝. 문서의 사본에 일을 시키고, 끝나면 지금 문서에 맞춰 넣을 결과를 준다.
//!
//! 차례: `Room::ask`가 보낸 순간의 사본을 붙들고 돌아온다 → AI가 도구로 그 사본을 읽고 고친다 → `Event::Finished` → 부르는 쪽이 지금 문서의 사본을 `Room::fit`에 준다 → `Event::Fitted` → 사람이 쉬는 때에 `Room::take`로 넣는다. 그사이 문서가 또 바뀌었으면 `fit`부터 다시 한다. 문서를 만지는 것은 `take`뿐이다.
//!
//! AI가 띄운 `doocom mcp`는 소켓으로 도구를 부른다. 열쇠는 대화마다 하나이고, 그 부탁이 끝났거나 멈췄으면 듣지 않는다.

mod attachment;
mod desk;
mod door;
mod folder;
mod mcp;
mod prompt;
mod room;
mod shelf;
mod tools;

pub use attachment::{AttachError, Attachment};
pub use desk::{Desk, Setup};
pub use doocom_agents::{Effort, Kind, Model, Status, find, models, shell_path, status};
pub use door::{Copy, Door, Knock, NoDoor, Put, Refusal, Refused, Visitor, Wants};
pub use folder::{Convert, FileKind, Folder, FolderError, LeftOut, Listed, ListedFile, Readers};
pub use mcp::{gate, serve};
pub use room::{Ask, Choice, Event, Mode, NotAsked, NotTaken, Reason, Recalled, Room, Sent, Sight};
