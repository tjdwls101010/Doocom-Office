//! 글자 모양을 바꾸는 명령

use crate::{
    address::Address,
    edit::Part,
    format::char::{CharChange, CharFormat},
    registry::{Command, CommandError, Context},
};
use doocom_model::position::Position;
use schemars::JsonSchema;
use serde::Deserialize;

/// 글자 모양
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Format {
    /// 바꿀 곳의 처음. 글자 자리를 적지 않으면 문단 처음이다.
    from: Address,
    /// 바꿀 곳의 끝. 글자 자리를 적지 않으면 문단 끝이다. 한 표의 다른 칸을 적으면 두 칸 사이의 칸 모두를 바꾼다.
    to: Address,
    /// 범위에 놓인 표와 글상자 안의 글까지 바꾼다.
    #[serde(default)]
    inside: bool,
    /// 바꿀 것만 적는다.
    set: CharFormat,
}

impl Command for Format {
    const ID: &'static str = "char.format";
    const TITLE: &'static str = "글자 모양";
    const DESCRIPTION: &'static str = "범위의 글자 모양을 바꾼다. 적지 않은 것은 글자마다 지금 값을 지킨다.";
    const EXAMPLE: &'static str =
        r##"{"from": "s1/p3@0", "to": "s1/p3@4", "set": {"bold": true, "size": "12pt", "color": "#FF0000"}}"##;
    const FAILURES: &'static [&'static str] = &[
        "길이를 단위 없이 적으면 실패한다. `12`가 아니라 `\"12pt\"`다.",
        "두 끝이 서로 다른 표의 칸이거나 한쪽만 칸 안이면 실패한다. 칸 안과 밖을 따로 한다.",
        "`from`이 `to`보다 뒤면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let parts = context.span(&self.from, &self.to, self.inside)?;
        let changed = context
            .draft
            .reshape_chars(&parts, |own, styles| self.set.apply(own, styles));
        changed.map_err(CommandError::BadParams)?;
        end_of(&parts)
    }
}

/// 글자 모양 키우고 줄이기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Adjust {
    /// 바꿀 곳의 처음
    from: Address,
    /// 바꿀 곳의 끝
    to: Address,
    /// 범위에 놓인 표와 글상자 안의 글까지 바꾼다.
    #[serde(default)]
    inside: bool,
    /// 지금 값에 더할 만큼
    by: CharChange,
}

impl Command for Adjust {
    const ID: &'static str = "char.adjust";
    const TITLE: &'static str = "글자 크기·장평·자간 늘리고 줄이기";
    const DESCRIPTION: &'static str = "글자마다 지금 값에 더한다. 크기가 섞인 글도 차이를 지키며 함께 커진다. 쓸 수 있는 끝값에 닿으면 거기서 멈춘다.";
    const EXAMPLE: &'static str = r#"{"from": "s1/p3", "to": "s1/p3", "by": {"size": "1pt", "spacing": -1}}"#;
    const FAILURES: &'static [&'static str] = &[
        "`size`를 단위 없이 적으면 실패한다. `1`이 아니라 `\"1pt\"`다. `ratio`와 `spacing`은 수다.",
        "두 끝이 서로 다른 표의 칸이거나 한쪽만 칸 안이면 실패한다. 칸 안과 밖을 따로 한다.",
        "`from`이 `to`보다 뒤면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let parts = context.span(&self.from, &self.to, self.inside)?;
        let changed = context.draft.reshape_chars(&parts, |own, _| Ok(self.by.apply(own)));
        changed.map_err(CommandError::BadParams)?;
        end_of(&parts)
    }
}

/// 바꾼 곳의 끝. 명령이 끝난 뒤 커서가 설 자리다.
pub fn end_of(parts: &[Part]) -> Result<Position, CommandError> {
    let last = parts.last().map(|part| Position {
        path: part.path.clone(),
        offset: part.range.end,
    });
    last.ok_or_else(|| CommandError::Internal("바꿀 문단이 없다".into()))
}
