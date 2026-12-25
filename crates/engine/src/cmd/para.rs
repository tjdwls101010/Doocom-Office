//! 문단 모양을 바꾸는 명령과 모양 복사

use super::char::end_of;
use crate::{
    address::Address,
    edit::Part,
    format::para::{ParaChange, ParaFormat},
    registry::{Command, CommandError, Context},
};
use doocom_model::{
    position::{ParagraphPath, Position},
    step::Side,
};
use schemars::JsonSchema;
use serde::Deserialize;

/// 문단 모양
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Format {
    /// 바꿀 첫 문단
    from: Address,
    /// 바꿀 마지막 문단. 한 표의 다른 칸을 적으면 두 칸 사이의 칸 모두를 바꾼다.
    to: Address,
    /// 범위에 놓인 표와 글상자 안의 문단까지 바꾼다.
    #[serde(default)]
    inside: bool,
    /// 바꿀 것만 적는다.
    set: ParaFormat,
}

impl Command for Format {
    const ID: &'static str = "para.format";
    const TITLE: &'static str = "문단 모양";
    const DESCRIPTION: &'static str = "범위에 걸친 문단의 모양을 바꾼다. 적지 않은 것은 문단마다 지금 값을 지킨다. 번호와 글머리표는 `list` 명령으로 바꾼다.";
    const EXAMPLE: &'static str = r#"{"from": "s1/p2", "to": "s1/p3", "set": {"alignment": "center", "margin_left": "10pt", "line_spacing": {"percent": 180}}}"#;
    const FAILURES: &'static [&'static str] = &[
        "여백이나 간격이 음수면 실패한다. 내어쓰기는 `indent`를 음수로 적는다.",
        "두 끝이 서로 다른 표의 칸이거나 한쪽만 칸 안이면 실패한다. 칸 안과 밖을 따로 한다.",
        "`from`이 `to`보다 뒤면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let parts = context.span(&self.from, &self.to, self.inside)?;
        let changed = context
            .draft
            .reshape_paras(&paths(&parts), |own, styles| self.set.apply(own, styles));
        changed.map_err(CommandError::BadParams)?;
        end_of(&parts)
    }
}

/// 문단 여백과 줄 간격 늘리고 줄이기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Adjust {
    /// 바꿀 첫 문단
    from: Address,
    /// 바꿀 마지막 문단
    to: Address,
    /// 범위에 놓인 표와 글상자 안의 문단까지 바꾼다.
    #[serde(default)]
    inside: bool,
    /// 지금 값에 더할 만큼
    by: ParaChange,
}

impl Command for Adjust {
    const ID: &'static str = "para.adjust";
    const TITLE: &'static str = "문단 여백·줄 간격 늘리고 줄이기";
    const DESCRIPTION: &'static str = "문단마다 지금 값에 더한다. 여백과 줄 간격은 0에서 멈춘다.";
    const EXAMPLE: &'static str =
        r#"{"from": "s1/p2", "to": "s1/p3", "by": {"margin_left": "10pt", "line_spacing": 10}}"#;
    const FAILURES: &'static [&'static str] = &[
        "`margin_left` 같은 길이를 단위 없이 적으면 실패한다. `line_spacing`은 단위 없는 수다.",
        "두 끝이 서로 다른 표의 칸이거나 한쪽만 칸 안이면 실패한다. 칸 안과 밖을 따로 한다.",
        "`from`이 `to`보다 뒤면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let parts = context.span(&self.from, &self.to, self.inside)?;
        let changed = context.draft.reshape_paras(&paths(&parts), |own, styles| {
            Ok(self.by.apply(own, |measure| styles.length(measure)))
        });
        changed.map_err(CommandError::BadParams)?;
        end_of(&parts)
    }
}

/// 모양 복사
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CopyFormat {
    /// 모양을 가져올 글자나 문단. 글자 자리를 적지 않으면 문단의 첫 글자다.
    like: Address,
    /// 입힐 곳의 처음
    from: Address,
    /// 입힐 곳의 끝
    to: Address,
    /// 글자 모양을 입힌다.
    #[serde(default = "yes")]
    char: bool,
    /// 문단 모양과 스타일을 입힌다.
    #[serde(default)]
    para: bool,
}

fn yes() -> bool {
    true
}

impl Command for CopyFormat {
    const ID: &'static str = "format.copy";
    const TITLE: &'static str = "모양 복사";
    const DESCRIPTION: &'static str =
        "한 곳의 글자 모양이나 문단 모양을 다른 곳에 입힌다. 문단 모양을 입히면 그 문단의 스타일도 따라간다.";
    const EXAMPLE: &'static str = r#"{"like": "s1/p1", "from": "s1/p3", "to": "s1/p4", "char": true, "para": true}"#;
    const FAILURES: &'static [&'static str] = &[
        "`char`와 `para`가 모두 false면 실패한다.",
        "두 끝이 서로 다른 표의 칸이거나 한쪽만 칸 안이면 실패한다. 칸 안과 밖을 따로 한다.",
        "`from`이 `to`보다 뒤면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        if !self.char && !self.para {
            return Err(CommandError::BadParams(
                "`char`와 `para`가 모두 false라 입힐 모양이 없다. 하나는 true여야 한다".into(),
            ));
        }
        let source = context.resolve(&self.like, Side::After, |_| 0)?;
        let source = context
            .draft
            .paragraph(&source.path)
            .map(|own| (own.clone(), source.offset));
        let (like, at) = source.ok_or_else(|| CommandError::Internal("모양을 가져올 문단이 없다".into()))?;
        let parts = context.span(&self.from, &self.to, false)?;
        for part in &parts {
            context.draft.format(&part.path, |own| {
                if self.char {
                    let shape = like.shape_at(at);
                    own.set_shape(part.range.clone(), shape);
                    if part.to_end {
                        own.set_end_shape(shape);
                    }
                }
                if self.para {
                    (own.para_shape, own.style) = (like.para_shape, like.style);
                }
            });
        }
        end_of(&parts)
    }
}

pub fn paths(parts: &[Part]) -> Vec<ParagraphPath> {
    parts.iter().map(|part| part.path.clone()).collect()
}
