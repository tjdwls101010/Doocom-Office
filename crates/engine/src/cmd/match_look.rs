//! 서식 맞추기

use super::char::end_of;
use crate::{
    address::Address,
    alike::{main_shape, runs},
    edit::Part,
    format::char::CharFormat,
    marked::compared,
    registry::{Command, CommandError, Context},
};
use doocom_model::{
    position::{ParagraphPath, Position},
    step::Side,
    style::CharShape,
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::collections::BTreeSet;

/// 서식 맞추기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Match {
    /// 모양을 가져올 문단. 그 문단에서 가장 많은 글자의 모양이다.
    like: Address,
    /// 맞출 문단들. 떨어져 있어도 되고 표의 칸이어도 된다.
    paragraphs: Vec<Address>,
    /// 줄 간격과 문단 위아래의 간격까지 맞춘다.
    #[serde(default)]
    gaps: bool,
}

impl Command for Match {
    const ID: &'static str = "format.match";
    const TITLE: &'static str = "서식 맞추기";
    const DESCRIPTION: &'static str = "여러 문단의 글자 모양을 한 문단에 맞춘다. 굵은 말이나 색처럼 문단 안에서 다르게 강조한 것은 남고 나머지는 따라간다. 굵은 말이 섞인 15pt 문단을 10pt에 맞추면 굵은 말은 굵은 10pt가 된다. 줄을 맞추려고 준 자간과 장평도 글자마다 그대로다. inspect --part looks의 alike가 모양이 갈린 문단들을 알려 준다.";
    const EXAMPLE: &'static str = r#"{"like": "s1/p1", "paragraphs": ["s1/p3", "s1/p5"]}"#;
    const FAILURES: &'static [&'static str] = &["맞출 문단을 하나도 적지 않으면 실패한다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        if self.paragraphs.is_empty() {
            return Err(CommandError::BadParams(
                "`paragraphs`에 맞출 문단을 하나 이상 적는다".into(),
            ));
        }
        let like = context.resolve(&self.like, Side::After, |_| 0)?.path;
        let paths = self
            .paragraphs
            .iter()
            .map(|own| Ok(context.resolve(own, Side::After, |_| 0)?.path));
        // 같은 문단을 두 번 적어도 한 번만 맞춘다.
        let paths: BTreeSet<ParagraphPath> = paths.collect::<Result<_, CommandError>>()?;
        let paths: Vec<ParagraphPath> = paths.into_iter().collect();
        let document = &context.draft.document;
        let source = document.paragraph(&like).cloned();
        let source = source.ok_or_else(|| CommandError::Internal("모양을 가져올 문단이 없다".into()))?;
        let id = main_shape(document, &like, &source);
        let wanted = document.styles.char_shape(id).cloned().unwrap_or_default();
        let (mut parts, mut others, mut spaces, mut indents) = (vec![], vec![], vec![], vec![]);
        for path in paths.iter().filter(|own| **own != like) {
            let Some(own) = document.paragraph(path) else { continue };
            let part = |range: std::ops::Range<usize>| Part {
                path: path.clone(),
                to_end: range.end == own.len(),
                range,
            };
            let runs = runs(document, path, own);
            parts.extend(runs.main.into_iter().map(part));
            let main = compared(&document.styles, main_shape(document, path, own));
            others.push((main, runs.others.into_iter().map(part).collect::<Vec<_>>()));
            spaces.extend(runs.spaces.into_iter().map(part));
            indents.extend(runs.indent.into_iter().map(part));
        }
        let changed = context.draft.reshape_chars(&parts, |own, _| {
            Ok(CharShape {
                ratio: own.ratio,
                spacing: own.spacing,
                ..wanted.clone()
            })
        });
        changed.map_err(CommandError::BadParams)?;
        // 강조한 글은 둘레와 같던 것만 따라간다: 15pt 문단의 굵은 말은 10pt에 맞추면 굵은 10pt다.
        let new = compared(&context.draft.document.styles, id);
        for (old, parts) in &others {
            let changed = context.draft.reshape_chars(parts, |own, styles| {
                let look = CharFormat {
                    spacing: None,
                    ratio: None,
                    ..CharFormat::of(own, styles)
                };
                look.following(old, &new).apply(own, styles)
            });
            changed.map_err(CommandError::BadParams)?;
        }
        // 빈칸은 폭과 높이만 맞춘다. 밑줄이나 음영까지 주면 들여 쓴 자리에 선이 생기고, 빈칸에 있던 밑줄은 채울 자리일 수 있다.
        let changed = context.draft.reshape_chars(&spaces, |own, _| {
            Ok(CharShape {
                font: wanted.font,
                size: wanted.size,
                relative_size: wanted.relative_size,
                ..own.clone()
            })
        });
        changed.map_err(CommandError::BadParams)?;
        // 들여 쓴 빈칸은 글의 옛 선과 음영을 글과 함께 벗고, 새 선은 받지 않는다.
        let changed = context.draft.reshape_chars(&indents, |own, _| {
            Ok(CharShape {
                ratio: own.ratio,
                spacing: own.spacing,
                underline: None,
                strike: None,
                shade: None,
                border_fill: None,
                ..wanted.clone()
            })
        });
        changed.map_err(CommandError::BadParams)?;
        if self.gaps {
            let shape = context.draft.document.styles.para_shape(source.para_shape).cloned();
            let shape = shape.unwrap_or_default();
            let changed = context.draft.reshape_paras(&paths, |own, _| {
                let mut own = own.clone();
                own.line_spacing = shape.line_spacing;
                (own.space_before, own.space_after) = (shape.space_before, shape.space_after);
                Ok(own)
            });
            changed.map_err(CommandError::BadParams)?;
        }
        // 이미 모두 같은 모양이면 바꿀 글자가 없어도 실패가 아니다.
        let first = paths.first().cloned().unwrap_or(like);
        end_of(&parts).or_else(|_| {
            Ok(Position {
                offset: context.draft.paragraph(&first).map_or(0, |own| own.text_start()),
                path: first,
            })
        })
    }
}
