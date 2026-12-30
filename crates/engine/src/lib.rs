//! L4. 문서를 바꾸는 유일한 통로인 `Session`, 되돌리기, 명령 등록소, 파일 열기·저장.
//!
//! 화면과 CLI는 전달과 표시만 하고, 무엇을 어떻게 바꿀지는 모두 여기서 정한다.

mod address;
mod alike;
mod cell_name;
mod clip;
mod cmd;
mod compare;
mod count;
mod differ;
mod edit;
mod errand;
#[cfg(target_os = "macos")]
mod export;
mod fields;
mod figures;
mod files;
mod follow;
mod format;
mod formats;
mod heads;
mod history;
mod html;
mod html_read;
mod inspect;
mod marked;
mod marks;
mod names;
mod new_document;
mod picked;
mod pictures;
mod quantities;
mod queries;
mod quote;
mod reading;
mod recovery;
mod registry;
mod repeated;
mod report;
mod review;
mod rows;
mod save_guard;
mod schema;
mod script;
mod search;
mod session;
mod settings;
mod target;
mod templates;
mod text_export;
mod trial;
mod wrong_json;

pub use address::{Address, AddressError, CellRange, ObjectAddress};
pub use alike::{Alike, AlikeLook, AlikeParagraph, Zone};
pub use clip::{Clip, PasteStyle};
pub use count::Count;
pub use doocom_model::protection::Password;
pub use errand::{Clash, Errand, ErrandError, Fitted, NotNow};
#[cfg(target_os = "macos")]
pub use export::{ExportError, Exported, Printed};
pub use fields::{FieldEntry, FieldPart, FieldRef};
pub use files::{FileFormat, OpenError, needs_password, revision};
pub use formats::{CellFormats, Formats, ListFormat};
pub use history::{DroppedWork, HistoryStep, HistoryStepKind, LeftBehind, Past};
pub use inspect::{
    MissingFont, Overflow, Part, Scope, StyleUse, SubstitutedFont, Summary, TextParagraph, TextPart, View,
};
pub use names::MergedCell;
pub use picked::Selected;
pub use pictures::{Album, EmbeddedPicture, PictureFormat, SkippedPicture};
pub use queries::{
    Around, Copied, Geometry, Heading, ObjectPlace, PickedObject, Properties, Stage, Statistics, StyleEntry, TableLines,
};
pub use reading::{Outdated, OutdatedSpot, Reading};
pub use recovery::Snapshot;
pub use registry::{CommandError, CommandInfo, Outcome, areas, commands};
pub use repeated::{RepeatedKind, RepeatedText, Running};
pub use report::{Affected, LocatedReport};
pub use review::{
    Comparison, FigureChange, FilledPlace, Look, LookBefore, Reverted, ReviewGap, ReviewMark, ReviewReport, ReviewRow,
    ShownChange, Spot, SpotId, SpotKind,
};
pub use save_guard::SaveError;
pub use script::{Operation, PageMove, Script, ScriptError, ScriptOutcome};
pub use search::{Found, Query};
pub use session::{HistoryDetail, HistoryDetailKind, Lock, Motion, Session};
pub use templates::{Template, Unfilled, templates};
pub use text_export::TextExport;
pub use wrong_json::told as wrong_json;
