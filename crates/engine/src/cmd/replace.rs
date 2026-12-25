//! 찾아 바꾸기

use super::text::insert;
use crate::quote::quoted;
use crate::{
    address::Address,
    format::char::CharFormat,
    registry::{Command, CommandError, Context},
    search::{Query, every, start},
};
use doocom_model::{
    position::Position,
    step::{Moved, Side, map_through},
};
use schemars::JsonSchema;
use serde::Deserialize;

/// 찾아 바꾸기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Replace {
    /// 찾을 것
    find: Query,
    /// 바꿀 글. 적지 않으면 글은 두고 모양만 바꾼다. 정규식이면 `$1`로 묶음을 넣는다. 줄바꿈(\n)은 새 문단이 된다.
    replace: Option<String>,
    /// 바꾼 글에 입힐 글자 모양
    set: Option<CharFormat>,
    /// 바꿀 곳의 처음. `to`와 함께 적는다. 둘 다 적지 않으면 문서 전체다.
    from: Option<Address>,
    /// 바꿀 곳의 끝. `from`과 함께 적는다. 글자 자리를 적지 않으면 문단 끝이다.
    to: Option<Address>,
}

impl Command for Replace {
    const ID: &'static str = "text.replace";
    const TITLE: &'static str = "찾아 바꾸기";
    const DESCRIPTION: &'static str = "맞는 곳을 모두 바꾼다. 표의 칸, 글상자, 각주, 머리말 안까지 바꾼다. 바꾼 글은 찾은 글의 첫 글자 모양을 따른다. 맞는 곳이 없으면 실패한다.";
    const EXAMPLE: &'static str = r#"{"find": {"text": "성진"}, "replace": "박성진", "set": {"bold": true}}"#;
    const FAILURES: &'static [&'static str] = &[
        "맞는 곳이 없으면 실패한다. 띄어쓰기와 `match_case`, `whole_word`, 모양 조건을 확인한다. 문단을 넘는 글은 찾지 못한다.",
        "`replace`와 `set`을 둘 다 적지 않으면 실패한다.",
        "`from`과 `to` 가운데 하나만 적으면 실패한다. 한 문단이면 둘에 같은 주소를 적는다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        if self.replace.is_none() && self.set.is_none() {
            return Err(CommandError::BadParams(
                "`replace`와 `set` 가운데 하나는 적어야 한다".into(),
            ));
        }
        let within = self.range(context)?.map(|(from, to)| from..to);
        let hits = every(
            &context.draft.document,
            &self.find,
            self.replace.as_deref(),
            within.as_ref(),
        )?;
        if hits.is_empty() {
            if self.find.text.is_empty() {
                return Err(CommandError::Refused(
                    "이 모양인 글이 없다. 모양 조건을 확인한다".into(),
                ));
            }
            return Err(CommandError::Refused(format!(
                "{}에 맞는 곳이 없다. 띄어쓰기와 `match_case`, `whole_word`, 모양 조건을 확인한다",
                quoted(&self.find.text)
            )));
        }
        // 같은 말이 한 문단에 여럿일 수 있어, 바뀐 문단의 수로는 몇 곳인지 알 수 없다.
        let erases = self.replace.as_deref() == Some("");
        let done = if erases { "지웠다" } else { "바꿨다" };
        context.say(format!("{}곳을 {done}", hits.len()));
        let mut last = None;
        // 뒤에서부터 바꾸면 앞의 자리가 밀리지 않는다.
        for own in hits.into_iter().rev() {
            let from = start(&own);
            let to = Position {
                path: own.path.clone(),
                offset: own.range.end,
            };
            let end = match &own.replacement {
                Some(text) => {
                    let shape = context.draft.paragraph(&own.path).map(|own| own.shape_at(from.offset));
                    // 범위를 통째로 지우면 사이에 낀 누름틀과 책갈피도 지워진다.
                    for part in own.parts.iter().rev() {
                        let at = |offset| Position {
                            path: own.path.clone(),
                            offset,
                        };
                        context.draft.delete(&at(part.start), &at(part.end), false);
                    }
                    insert(context, from.clone(), text, shape)?
                }
                None => to,
            };
            if let Some(set) = &self.set {
                let parts = context.between(&from, &end);
                let changed = context
                    .draft
                    .reshape_chars(&parts, |own, styles| set.apply(own, styles));
                changed.map_err(CommandError::BadParams)?;
            }
            last = last.or(Some((from, context.draft.steps.len())));
        }
        let Some((last, done)) = last else {
            return Err(CommandError::Internal("바꾼 곳이 없다".into()));
        };
        // 그 뒤에 앞의 글을 바꾸면서 자리가 밀렸다.
        match map_through(&context.draft.steps[done..], &last, Side::Before) {
            Moved::To(at) | Moved::Deleted(at) => Ok(at),
        }
    }
}

impl Replace {
    fn range(&self, context: &Context<'_>) -> Result<Option<(Position, Position)>, CommandError> {
        match (&self.from, &self.to) {
            (None, None) => Ok(None),
            (Some(from), Some(to)) => {
                let range = context.range(from, to)?;
                Ok(Some((range.start, range.end)))
            }
            _ => Err(CommandError::BadParams("`from`과 `to`는 함께 적는다".into())),
        }
    }
}
