//! 한 줄 당기기: 자간을 조금 줄여 문단의 줄을 하나 줄인다.

use super::{char::end_of, para::paths};
use crate::{
    address::Address,
    edit::{Draft, Part},
    format::{char::CharChange, value::Within},
    registry::{Command, CommandError, Context},
};
use doocom_model::position::{ParagraphPath, Position};
use schemars::JsonSchema;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

/// 한 줄 당기기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tighten {
    /// 당길 첫 문단
    from: Address,
    /// 당길 마지막 문단
    to: Address,
    /// 범위에 놓인 표와 글상자 안의 문단까지 당긴다.
    #[serde(default)]
    inside: bool,
    /// 지금 자간에서 더 줄여도 되는 만큼(%)
    #[serde(default = "usual_limit")]
    limit: Within<1, 50>,
}

/// 이보다 더 줄이면 글자가 붙어 보인다. 공문서를 다듬는 사람들이 쓰는 한도다.
fn usual_limit() -> Within<1, 50> {
    Within(10)
}

/// 엔진이 받는 가장 좁은 자간
const LEAST: i32 = -50;

impl Command for Tighten {
    const ID: &'static str = "para.tighten";
    const TITLE: &'static str = "한 줄 당기기";
    const DESCRIPTION: &'static str = "문단마다 줄이 하나 줄어드는 가장 작은 만큼만 자간을 줄인다. 마지막 줄에 한두 글자만 남은 문단을 다듬을 때 쓴다. 글자마다의 자간 차이는 지킨다. 줄은 이 엔진이 나눈 것이라 한컴 편집기와 다를 수 있다.";
    const EXAMPLE: &'static str = r#"{"from": "s1/p4/t1/r2c2/p1", "to": "s1/p4/t1/r2c2/p1", "limit": 20}"#;
    const FAILURES: &'static [&'static str] = &[
        "`limit`까지 줄여도 줄이 줄지 않으면 실패한다. 여러 문단이면 하나라도 줄었을 때 성공한다.",
        "모두 한 줄짜리 문단이면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let parts: Vec<Part> = whole(context, &paths(&context.span(&self.from, &self.to, self.inside)?));
        let known: HashSet<ParagraphPath> = parts.iter().map(|own| own.path.clone()).collect();
        let Some(lay) = context.lay.as_deref_mut() else {
            return Err(CommandError::Internal("배치할 수 없는 곳에서 불렀다".into()));
        };
        let mut lines = |draft: &Draft| lay(&draft.document).line_counts(&known);
        let before = lines(context.draft);
        let limit = |own: &Part| self.limit.0.min(least_spacing(context.draft, own) - LEAST);
        // 아직 모르는 문단마다, 줄지 않는 것을 아는 가장 큰 값과 주는 것을 아는 가장 작은 값
        let mut open: Vec<Search> = parts
            .into_iter()
            .filter(|own| before.get(&own.path).is_some_and(|lines| *lines > 1))
            .map(|part| Search {
                most: limit(&part),
                too_small: 0,
                enough: None,
                part,
            })
            .collect();
        if open.is_empty() {
            return Err(CommandError::Refused("한 줄짜리 문단이라 당길 줄이 없다".into()));
        }
        // 문단이 여럿이어도 한 번의 배치에서 모두 센다.
        while open.iter().any(|own| own.next().is_some()) {
            let mut trial = context.draft.clone();
            for own in &open {
                own.next().map_or(Ok(()), |by| narrow(&mut trial, &own.part, by))?;
            }
            let after = lines(&trial);
            for own in &mut open {
                own.learn(&before, &after);
            }
        }
        let (count, mut done) = (open.len(), vec![]);
        for own in &open {
            if let Some(by) = own.enough {
                narrow(context.draft, &own.part, by)?;
                done.push(by);
            }
        }
        let end = open.iter().map(|own| own.part.clone()).collect::<Vec<_>>();
        match done[..] {
            [] => Err(CommandError::Refused(format!(
                "자간을 {}% 더 줄여도 줄이 줄지 않는다",
                self.limit.0
            ))),
            [by] if count == 1 => {
                context.say(format!("자간을 {by}% 줄여 한 줄을 줄였다"));
                end_of(&end)
            }
            _ => {
                context.say(format!("{count}곳 가운데 {}곳에서 한 줄씩 줄였다", done.len()));
                end_of(&end)
            }
        }
    }
}

/// 문단 하나에서 찾는 중인 값
struct Search {
    part: Part,
    most: i32,
    too_small: i32,
    enough: Option<i32>,
}

impl Search {
    /// 다음에 해 볼 값. 다 찾았거나 안 되는 것을 알면 없다. 먼저 한도에서 되는지 보고, 되면 반씩 좁힌다.
    fn next(&self) -> Option<i32> {
        match self.enough {
            None => (self.too_small < self.most).then_some(self.most),
            Some(enough) => (enough - self.too_small > 1).then_some((enough + self.too_small) / 2),
        }
    }

    fn learn(&mut self, before: &HashMap<ParagraphPath, usize>, after: &HashMap<ParagraphPath, usize>) {
        let Some(by) = self.next() else { return };
        if after.get(&self.part.path) < before.get(&self.part.path) {
            self.enough = Some(by);
        } else {
            self.too_small = by;
        }
    }
}

/// 문단들의 처음부터 끝까지
fn whole(context: &Context<'_>, paths: &[ParagraphPath]) -> Vec<Part> {
    let own = paths.iter().filter_map(|path| {
        let paragraph = context.draft.paragraph(path)?;
        Some(Part {
            path: path.clone(),
            range: paragraph.text_start()..paragraph.len(),
            to_end: true,
        })
    });
    own.collect()
}

/// 문단의 글자 가운데 가장 좁은 자간
fn least_spacing(draft: &Draft, part: &Part) -> i32 {
    let Some(paragraph) = draft.paragraph(&part.path) else {
        return LEAST;
    };
    let shapes = paragraph.shapes_in(part.range.clone());
    let spacings = shapes.filter_map(|(_, id)| draft.document.styles.char_shape(id));
    let least = spacings.flat_map(|own| own.spacing.0).min();
    least.map_or(0, i32::from)
}

fn narrow(draft: &mut Draft, part: &Part, by: i32) -> Result<(), CommandError> {
    let change = CharChange {
        spacing: Some(Within(-by)),
        ..CharChange::default()
    };
    let changed = draft.reshape_chars(std::slice::from_ref(part), |own, _| Ok(change.apply(own)));
    changed.map_err(CommandError::BadParams)
}
