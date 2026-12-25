//! 명령은 기능별 파일에 있다. 새 명령은 여기에 등록만 하면 메뉴·⌘K·CLI에 나타난다.

pub mod cell;
pub mod char;
pub mod document;
pub mod field;
pub mod list;
pub mod note;
pub mod object;
pub mod page;
pub mod para;
pub mod paste;
pub mod picture;
pub mod replace;
pub mod section;
pub mod shape;
pub mod style;
pub mod table;
pub mod table_text;
pub mod text;

use crate::registry::{CommandInfo, register};

pub const ALL: &[CommandInfo] = &[
    register::<text::Insert>(),
    register::<text::Delete>(),
    register::<paste::Paste>(),
    register::<replace::Replace>(),
    register::<char::Format>(),
    register::<char::Adjust>(),
    register::<para::Format>(),
    register::<para::Adjust>(),
    register::<para::CopyFormat>(),
    register::<style::Apply>(),
    register::<style::Create>(),
    register::<style::Edit>(),
    register::<style::Delete>(),
    register::<list::AddBullet>(),
    register::<list::AddNumber>(),
    register::<list::AddOutline>(),
    register::<list::Remove>(),
    register::<list::ChangeLevel>(),
    register::<table::Create>(),
    register::<table::Format>(),
    register::<table::Resize>(),
    register::<table::InsertRows>(),
    register::<table::InsertColumns>(),
    register::<table::DeleteRows>(),
    register::<table::DeleteColumns>(),
    register::<table::ResizeRows>(),
    register::<table::ResizeColumns>(),
    register::<table::MoveBorder>(),
    register::<table::EqualizeRows>(),
    register::<table::EqualizeColumns>(),
    register::<table_text::ToText>(),
    register::<table_text::FromText>(),
    register::<cell::Merge>(),
    register::<cell::Split>(),
    register::<cell::Format>(),
    register::<cell::Border>(),
    register::<cell::Clear>(),
    register::<object::Format>(),
    register::<object::Resize>(),
    register::<object::Turn>(),
    register::<object::Reorder>(),
    register::<object::SetCaption>(),
    register::<object::Delete>(),
    register::<picture::Insert>(),
    register::<picture::Format>(),
    register::<picture::CropPicture>(),
    register::<shape::Insert>(),
    register::<shape::Format>(),
    register::<page::Setup>(),
    register::<page::Break>(),
    register::<page::Header>(),
    register::<page::Footer>(),
    register::<page::Number>(),
    register::<page::Hide>(),
    register::<page::Restart>(),
    register::<page::SplitSection>(),
    register::<section::Format>(),
    register::<page::FormatColumns>(),
    register::<page::ColumnBreak>(),
    register::<note::Insert>(),
    register::<section::FormatNotes>(),
    register::<field::InsertClickHere>(),
    register::<field::InsertBookmark>(),
    register::<field::InsertHyperlink>(),
    register::<field::Fill>(),
    register::<field::Format>(),
    register::<field::Remove>(),
    register::<document::EditInformation>(),
];
