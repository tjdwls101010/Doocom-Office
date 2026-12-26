//! 명령은 기능별 파일에 있다. 새 명령은 여기에 등록만 하면 메뉴·⌘K·CLI에 나타난다.

pub mod cell;
pub mod char;
pub mod document;
pub mod field;
pub mod list;
pub mod match_look;
pub mod note;
pub mod object;
pub mod object_move;
pub mod page;
pub mod para;
pub mod paste;
pub mod picture;
pub mod replace;
mod rewrite;
pub mod section;
pub mod shape;
pub mod start;
pub mod style;
pub mod table;
mod table_look;
mod table_sum;
pub mod table_text;
pub mod text;
mod tighten;
mod whole;

use crate::registry::{CommandInfo, register};

pub const ALL: &[CommandInfo] = &[
    register::<text::Insert>(),
    register::<text::Delete>(),
    register::<rewrite::Rewrite>(),
    register::<paste::Paste>(),
    register::<replace::Replace>(),
    register::<char::Format>(),
    register::<char::Adjust>(),
    register::<para::Format>(),
    register::<para::Adjust>(),
    register::<whole::Delete>(),
    register::<whole::Move>(),
    register::<para::CopyFormat>(),
    register::<match_look::Match>(),
    register::<tighten::Tighten>(),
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
    register::<table_look::CopyLook>(),
    register::<table_sum::Sum>(),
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
    register::<object_move::Move>(),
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
    register::<start::Start>(),
];

/// 영역마다 하는 일. `ALL`에 새 영역의 명령을 더하면 여기에도 적는다.
pub const AREAS: &[(&str, &str)] = &[
    ("text", "글을 넣고, 지우고, 새로 쓰고, 붙이고, 찾아 바꾼다"),
    ("char", "글자의 글꼴, 크기, 색, 진하게 따위를 바꾼다"),
    ("para", "문단의 모양을 바꾸고, 문단을 지우고 옮긴다"),
    ("format", "한 곳의 모양을 다른 곳에 입힌다"),
    ("style", "이름 있는 스타일을 입히고, 만들고, 고친다"),
    ("list", "글머리표, 문단 번호, 개요를 붙이고 없앤다"),
    ("table", "표를 만들고, 줄(행)과 칸(열)을 더하고 지우고, 크기를 바꾼다"),
    ("cell", "표의 칸(셀)을 합치고, 나누고, 비우고, 배경과 테두리를 바꾼다"),
    (
        "object",
        "표, 그림, 도형, 수식의 배치, 크기, 차례, 캡션을 바꾸고 지운다",
    ),
    ("picture", "그림을 넣고, 자르고, 밝기 따위를 바꾼다"),
    ("shape", "글상자와 도형을 넣고 선과 채우기를 바꾼다"),
    ("page", "용지와 여백, 쪽 나누기, 머리말과 꼬리말, 쪽 번호"),
    ("number", "쪽, 각주, 그림, 표의 번호를 새로 센다"),
    ("section", "구역을 나누고 없애고, 구역의 설정을 바꾼다"),
    ("column", "단의 수와 너비를 정하고 단을 나눈다"),
    ("note", "각주와 미주를 달고 그 모양을 바꾼다"),
    ("field", "누름틀, 책갈피, 하이퍼링크를 넣고 채우고 고치고 푼다"),
    (
        "document",
        "새 문서를 템플릿으로 시작하고, 문서의 제목 같은 정보를 바꾼다",
    ),
];
