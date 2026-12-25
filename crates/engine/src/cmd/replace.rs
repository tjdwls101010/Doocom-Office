//! 찾아 바꾸기

use super::text::insert;
use crate::quote::quoted;
use crate::{
    address::{Address, CellRange, ObjectAddress},
    format::char::CharFormat,
    registry::{Command, CommandError, Context},
    search::{Query, every, start},
};
use doocom_model::{
    position::{ParagraphPath, Position},
    step::{Moved, Side, map_through},
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::ops::Range;

/// 찾아 바꾸기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Replace {
    /// 찾을 것
    find: Query,
    /// 바꿀 글. 없으면 모양만 바꾼다. 정규식이면 `$1`로 묶음을 넣는다. 줄바꿈(\n)은 새 문단이 된다.
    replace: Option<String>,
    /// 바꾼 글에 입힐 글자 모양
    set: Option<CharFormat>,
    /// 바꿀 곳의 처음. `to`와 함께 적고, 한 문단이면 둘이 같다. 둘 다 없으면 문서 전체다.
    from: Option<Address>,
    /// 바꿀 곳의 끝. `from`과 함께 적는다. 글자 자리가 없으면 문단 끝이다.
    to: Option<Address>,
    /// 이 표 안에서만 바꾼다. `from`, `to`와 함께 못 쓴다.
    table: Option<ObjectAddress>,
    /// `table`의 칸들. 없으면 모두다.
    cells: Option<CellRange>,
}

impl Command for Replace {
    const ID: &'static str = "text.replace";
    const TITLE: &'static str = "찾아 바꾸기";
    const DESCRIPTION: &'static str =
        "맞는 곳을 모두 바꾼다. 표의 칸, 글상자, 각주, 머리말 안까지다. 바꾼 글은 찾은 글의 첫 글자 모양을 따른다.";
    const EXAMPLE: &'static str = r#"{"find": {"text": "성진"}, "replace": "박성진", "set": {"bold": true}}"#;
    const FAILURES: &'static [&'static str] = &[
        "맞는 곳이 없으면 실패한다. 띄어쓰기와 `match_case`, `whole_word`, 모양 조건을 확인한다.",
        "`replace`와 `set`을 둘 다 적지 않으면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        if self.replace.is_none() && self.set.is_none() {
            return Err(CommandError::BadParams(
                "`replace`와 `set` 가운데 하나는 적어야 한다".into(),
            ));
        }
        let within = self.within(context)?;
        let hits = every(
            &context.draft.document,
            &self.find,
            self.replace.as_deref(),
            within.as_deref(),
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
        let mixed = |own: &crate::search::Hit| {
            let paragraph = context.draft.paragraph(&own.path);
            let mut shapes = paragraph
                .into_iter()
                .flat_map(|own_text| own_text.shapes_in(own.range.clone()));
            let first = shapes.next().map(|(_, own)| own);
            shapes.any(|(_, own)| Some(own) != first)
        };
        let lost = hits
            .iter()
            .filter(|own| own.replacement.as_ref().is_some_and(|own| !own.is_empty()) && mixed(own));
        let lost = lost.count();
        if lost > 0 {
            context.say(format!(
                "{lost}곳은 찾은 글에 섞여 있던 글자 모양이 첫 글자의 것으로 같아졌다"
            ));
        }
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
            // 바꾼 글의 뒤에 커서를 둔다. 앞에 두면 바꾼 글이 찾는 말을 품을 때 이어서 찾은 것이 그것이다.
            last = last.or(Some((end, context.draft.steps.len())));
        }
        let Some((last, done)) = last else {
            return Err(CommandError::Internal("바꾼 곳이 없다".into()));
        };
        // 그 뒤에 앞의 글을 바꾸면서 자리가 밀렸다.
        match map_through(&context.draft.steps[done..], &last, Side::After) {
            Moved::To(at) | Moved::Deleted(at) => Ok(at),
        }
    }
}

impl Replace {
    /// 바꿀 곳들. 적지 않았으면 문서 전체라 `None`이다.
    fn within(&self, context: &Context<'_>) -> Result<Option<Vec<Range<Position>>>, CommandError> {
        if let Some(table) = &self.table {
            if self.from.is_some() || self.to.is_some() {
                return Err(CommandError::BadParams(
                    "`table`과 `from`, `to` 가운데 하나만 적는다".into(),
                ));
            }
            let block = context.cells(table, self.cells)?;
            let (at, own) = context.table(table)?;
            let lists = context.draft.control(&at).map_or(&[][..], |own| &own.lists);
            let whole = |list: usize| {
                let paragraphs = &lists.get(list)?.paragraphs;
                let place = |index: usize, offset| Position {
                    path: ParagraphPath::inside(&at, list, index),
                    offset,
                };
                let last = paragraphs.len().checked_sub(1)?;
                Some(place(0, 0)..place(last, paragraphs[last].len()))
            };
            let mut cells: Vec<_> = own.cells_in(block).filter_map(whole).collect();
            cells.sort_by(|a, b| a.start.cmp(&b.start));
            return Ok(Some(cells));
        }
        if self.cells.is_some() {
            return Err(CommandError::BadParams("`cells`는 `table`과 함께 적는다".into()));
        }
        match (&self.from, &self.to) {
            (None, None) => Ok(None),
            (Some(from), Some(to)) => Ok(Some(vec![context.range(from, to)?])),
            _ => Err(CommandError::BadParams("`from`과 `to`는 함께 적는다".into())),
        }
    }
}
