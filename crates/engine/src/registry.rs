//! 명령 등록소. 메뉴·⌘K·CLI가 같은 이름으로 같은 명령을 부른다.

use crate::{address::Address, cmd, edit::Draft, wrong_json::told};
use doocom_layout::Pages;
use doocom_model::{
    document::Document,
    position::{ParagraphPath, Position},
    step::{Moved, Side, Step, map_through},
};
use schemars::JsonSchema;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::ops::Range;
use thiserror::Error;

/// 등록된 명령 하나. 도움말과 메뉴는 모두 여기서 만든다.
pub struct CommandInfo {
    /// `text.insert`처럼 영역과 하는 일
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// 그대로 부를 수 있는 인자
    pub example: &'static str,
    /// 자주 나는 실패와 그때 할 일
    pub failures: &'static [&'static str],
    schema: fn() -> Value,
    run: fn(&mut Context<'_>, Value) -> Result<Position, CommandError>,
}

impl CommandInfo {
    /// 인자의 JSON Schema
    pub fn schema(&self) -> Value {
        (self.schema)()
    }
}

/// 등록된 모든 명령
pub fn commands() -> &'static [CommandInfo] {
    cmd::ALL
}

/// 명령의 이름에서 점 앞의 말(영역)과, 그 영역이 하는 일. 등록한 차례다.
pub fn areas() -> &'static [(&'static str, &'static str)] {
    cmd::AREAS
}

#[derive(Debug, Error)]
pub enum CommandError {
    #[error("`{id}`라는 명령은 없다. 있는 명령: {known}")]
    Unknown { id: String, known: String },
    #[error("인자가 틀렸다: {0}")]
    BadParams(String),
    #[error("{address}: {reason}")]
    BadAddress { address: String, reason: String },
    #[error("{0}")]
    Refused(String),
    /// 엔진의 결함이다. 문서는 명령 전 그대로다.
    #[error("명령을 처리하는 중 내부 오류가 발생했다. 문서는 변경되지 않았다: {0}")]
    Internal(String),
}

/// 명령 하나가 한 일
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Outcome {
    /// 명령이 끝난 뒤 커서가 있을 자리
    pub caret: Address,
    /// 내용이 바뀌거나 새로 생긴 문단. 바뀐 뒤의 주소다.
    pub changed: Vec<Address>,
    /// 사람에게 할 말: 몇 곳을 바꿨는지처럼 문서만 보아서는 알기 어려운 것. 없으면 적지 않는다.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub said: Vec<String>,
}

/// 명령이 보는 문서
///
/// 주소는 문서를 연 시점의 것이다. 앞 명령이 문단을 늘리거나 줄였으면 여기서 새 자리로 옮겨 준다.
pub struct Context<'a> {
    pub draft: &'a mut Draft,
    pub original: &'a Document,
    /// 명령마다 만든 걸음의 범위. 지운 명령이 몇 번째인지 말해 주는 데 쓴다.
    pub done: &'a [Range<usize>],
    /// 명령을 부를 때의 커서. 한 곳을 가리키지 않는 명령(스타일 고치기)은 이것을 그대로 돌려준다.
    pub caret: &'a Position,
    /// 문서를 쪽에 놓아 본다. 줄 수처럼 배치해 봐야 아는 것을 묻는 명령이 쓴다. 문서를 들여다보기만 할 때는 없다.
    pub lay: Option<Lay<'a>>,
}

/// 이 문서를 배치하면 어떤 쪽들이 되는가
pub type Lay<'a> = &'a mut dyn FnMut(&Document) -> Pages;

impl Context<'_> {
    /// 명령이 끝난 뒤 사람에게 할 말을 남긴다. 명령이 실패하면 함께 버려진다.
    pub fn say(&mut self, text: impl Into<String>) {
        self.draft.said.push(text.into());
    }

    /// 연 시점의 문서에서 주소가 가리키는 자리. 글자 자리를 적지 않은 주소는 `default`가 정한다. 인자는 문단의 길이다.
    pub fn locate(&self, address: &Address, default: fn(usize) -> usize) -> Result<Position, CommandError> {
        let bad = |reason: String| CommandError::BadAddress {
            address: address.to_string(),
            reason,
        };
        let path = address.resolve(self.original).map_err(bad)?;
        let paragraph = self
            .original
            .paragraph(&path)
            .ok_or_else(|| bad("없는 문단이다".into()))?;
        let offset = address.offset.unwrap_or_else(|| default(paragraph.len()));
        if offset > paragraph.len() {
            return Err(bad(format!("이 문단은 {}글자까지다", paragraph.len())));
        }
        if !paragraph.is_boundary(offset) {
            return Err(bad(
                "이모지처럼 두 단위로 된 글자의 가운데다. 하나 앞이나 뒤를 가리킨다".into(),
            ));
        }
        Ok(Position {
            path,
            offset: offset.max(paragraph.text_start()),
        })
    }

    /// 주소가 가리키던 자리가 앞 명령들을 거친 지금 어디인가. 바로 그 자리에 글이 들어왔으면 `side`가 어느 쪽에 설지 정한다.
    pub fn resolve(
        &self,
        address: &Address,
        side: Side,
        default: fn(usize) -> usize,
    ) -> Result<Position, CommandError> {
        let position = self.locate(address, default)?;
        let mut now = self.follow(address, |steps| map_through(steps, &position, side))?;
        if let Some(paragraph) = self.draft.paragraph(&now.path) {
            now.offset = now.offset.max(paragraph.text_start());
        }
        Ok(now)
    }

    /// 지금 이 문단을 부른 쪽이 아는 주소. 앞 명령이 문단을 늘리거나 줄였으면 지금 주소는 부른 쪽이 본 적이 없는 것이다. 앞 명령이 만든 문단이면 지금 주소다.
    pub fn known(&self, path: &ParagraphPath) -> Address {
        let now = |own: &ParagraphPath| {
            let start = Position {
                path: own.clone(),
                offset: 0,
            };
            matches!(map_through(&self.draft.steps, &start, Side::Before), Moved::To(at) if at.path == *path)
        };
        let mut every = self.original.every_paragraph();
        let own = every.find(|(own, _)| now(own));
        own.map_or_else(
            || Address::of(&self.draft.document, path),
            |(own, _)| Address::of(self.original, &own),
        )
    }

    /// 연 시점의 자리를 지금 자리로 옮긴다. 지워졌으면 몇 번째 명령이 지웠는지 말한다.
    pub fn follow(&self, address: &impl ToString, moved: impl Fn(&[Step]) -> Moved) -> Result<Position, CommandError> {
        if let Moved::To(position) = moved(&self.draft.steps) {
            return Ok(position);
        }
        let deletes = |range: &Range<usize>| matches!(moved(&self.draft.steps[..range.end]), Moved::Deleted(_));
        let deleted_by = self.done.iter().position(deletes);
        Err(CommandError::BadAddress {
            address: address.to_string(),
            reason: format!("{}번째 명령이 지운 곳이다", deleted_by.map_or(0, |index| index + 1)),
        })
    }
}

pub fn find(id: &str) -> Result<&'static CommandInfo, CommandError> {
    commands().iter().find(|command| command.id == id).ok_or_else(|| {
        let known: Vec<&str> = commands().iter().map(|command| command.id).collect();
        CommandError::Unknown {
            id: id.to_owned(),
            known: known.join(", "),
        }
    })
}

impl CommandInfo {
    pub(crate) fn run(&self, context: &mut Context<'_>, params: Value) -> Result<Position, CommandError> {
        (self.run)(context, params)
    }
}

/// 인자의 타입 하나에서 스키마와 해석을 함께 얻는다.
pub trait Command: DeserializeOwned + JsonSchema {
    const ID: &'static str;
    const TITLE: &'static str;
    const DESCRIPTION: &'static str;
    const EXAMPLE: &'static str;
    /// 자주 나는 실패와 그때 할 일. `doocom commands 이름`이 보여 준다.
    const FAILURES: &'static [&'static str];

    /// 문서를 바꾸고 커서가 있을 자리를 돌려준다.
    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError>;
}

pub const fn register<C: Command>() -> CommandInfo {
    CommandInfo {
        id: C::ID,
        title: C::TITLE,
        description: C::DESCRIPTION,
        example: C::EXAMPLE,
        failures: C::FAILURES,
        schema: || schemars::schema_for!(C).to_value(),
        run: |context, params| {
            let command: C = serde_json::from_value(params).map_err(|error| {
                CommandError::BadParams(format!("{}. `{}`의 인자 예: {}", told(&error), C::ID, C::EXAMPLE))
            })?;
            command.run(context)
        },
    }
}
