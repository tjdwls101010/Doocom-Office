//! 문단 머리: 글머리표, 문단 번호, 개요

use super::{char::end_of, para::paths};
use crate::{
    address::Address,
    edit::Part,
    format::{number::NumberShape, value::Within},
    registry::{Command, CommandError, Context},
};
use doocom_model::{
    position::{ParagraphPath, Position},
    style::{Bullet, Heading, Numbering, NumberingId, NumberingLevel, ParaHead},
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::Arc;

/// 한글이 새 문서에 두는 문단 번호. 개발용 hwpx 362개 가운데 178개의 첫 번호 목록이 이것이다. 뒤의 두 수준에는 글이 없다.
const LEVELS: [(&str, u8); 10] = [
    ("^1.", 0),
    ("^2.", 8),
    ("^3)", 0),
    ("^4)", 8),
    ("(^5)", 0),
    ("(^6)", 8),
    ("^7", 1),
    ("^8", 9),
    ("", 10),
    ("", 3),
];

/// 수준. 1이 가장 높다.
type Level = Within<1, 10>;

/// 글머리표
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddBullet {
    /// 첫 문단
    from: Address,
    /// 마지막 문단
    to: Address,
    /// 글머리표 글자 하나. 적지 않으면 `●`이다.
    character: Option<char>,
    /// 적지 않으면 문단마다 지금 수준을 지킨다.
    level: Option<Level>,
}

impl Command for AddBullet {
    const ID: &'static str = "list.bullet";
    const TITLE: &'static str = "글머리표";
    const DESCRIPTION: &'static str = "범위에 걸친 문단에 글머리표를 붙인다. 문단 번호나 개요였으면 글머리표로 바뀐다.";
    const EXAMPLE: &'static str = r#"{"from": "s1/p2", "to": "s1/p3", "character": "■"}"#;
    const FAILURES: &'static [&'static str] = &[
        "글머리표가 두 글자 이상이거나 빈칸이면 실패한다.",
        "두 끝이 서로 다른 표의 칸이거나 한쪽만 칸 안이면 실패한다. 칸 안과 밖을 따로 한다.",
        "`from`이 `to`보다 뒤면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let character = self.character.unwrap_or('●');
        if character.is_control() || character.is_whitespace() {
            return Err(CommandError::BadParams(
                "글머리표로 빈칸이나 제어 문자는 쓸 수 없다. 보이는 글자 하나를 적는다".into(),
            ));
        }
        let bullet = Bullet {
            head: ParaHead {
                auto_indent: true,
                ..ParaHead::default()
            },
            character,
            ..Bullet::default()
        };
        let bullet = context.draft.with_styles(|styles| styles.intern_bullet(bullet));
        set_heading(context, &self.from, &self.to, |own| Heading::Bullet {
            bullet,
            level: chosen(self.level, own),
        })
    }
}

/// 수준 하나의 번호 모양
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LevelFormat {
    /// 번호의 글. `^1`은 1수준의 번호가 들어갈 자리다. 2수준의 `^1.^2`는 `1.1`이 된다.
    format: String,
    /// 번호의 종류. 적지 않으면 1, 2, 3이다.
    number: Option<NumberShape>,
}

/// 문단 번호
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddNumber {
    /// 첫 문단. `to`와 함께 적는다.
    from: Option<Address>,
    /// 마지막 문단
    to: Option<Address>,
    /// 떨어져 있는 문단들. `from`, `to` 대신 적으면 사이의 문단은 건드리지 않고 이것들만 한 번호로 잇는다. 첫 문단에 이미 번호가 있으면 그 번호에 이어 매긴다.
    #[schemars(length(min = 1))]
    paragraphs: Option<Vec<Address>>,
    /// 적지 않으면 문단마다 지금 수준을 지킨다.
    level: Option<Level>,
    /// 새 번호 목록을 시작한다. 적지 않으면 바로 앞 문단에 번호가 있을 때 이어 매기고, 없을 때 새로 시작한다.
    restart: Option<bool>,
    /// 새 번호 목록의 첫 번호
    start: Option<Within<1, 65535>>,
    /// 새 번호 목록의 번호 모양. 1수준부터 적고, 적지 않은 수준은 한글의 기본 모양이다.
    #[schemars(length(max = 10))]
    levels: Option<Vec<LevelFormat>>,
}

impl Command for AddNumber {
    const ID: &'static str = "list.number";
    const TITLE: &'static str = "문단 번호";
    const DESCRIPTION: &'static str = "범위에 걸친 문단에 번호를 매긴다. 빈 문단이나 설명이 사이에 끼었으면 `paragraphs`에 번호를 매길 문단만 적는다. `start`나 `levels`를 적으면 새 번호 목록을 시작한다.";
    const EXAMPLE: &'static str = r#"{"from": "s1/p2", "to": "s1/p3", "start": 1, "levels": [{"format": "제^1조"}]}"#;
    const FAILURES: &'static [&'static str] = &[
        "`restart`를 false로 하고 `start`나 `levels`를 적으면 실패한다.",
        "앞 문단에 번호가 없는데 `restart`가 false면 이어 매길 것이 없어 실패한다.",
        "`from`과 `to`를 함께 적거나 `paragraphs`만 적지 않으면 실패한다.",
        "두 끝이 서로 다른 표의 칸이거나 한쪽만 칸 안이면 실패한다. 칸 안과 밖을 따로 한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let parts = self.parts(context)?;
        let first = self
            .from
            .as_ref()
            .or(self.paragraphs.as_ref().and_then(|own| own.first()));
        let first = first.map(ToString::to_string).unwrap_or_default();
        let levels = self.levels.unwrap_or_default();
        if levels.len() > LEVELS.len() {
            return Err(CommandError::BadParams(format!(
                "`levels`는 {}개까지다. {}개를 적었다",
                LEVELS.len(),
                levels.len()
            )));
        }
        let fresh = self.start.is_some() || !levels.is_empty();
        let given_levels = levels.len();
        let mut wanted = default_numbering();
        for (level, given) in wanted.levels.iter_mut().zip(levels) {
            level.format = doocom_model::paragraph::storable(&given.format);
            level.head.number_kind = given.number.unwrap_or_default().into();
        }
        if let Some(Within(start)) = self.start {
            wanted.start = start as u16;
            wanted.levels[0].start = start as u32;
        }
        // `properties`가 준 지금 값을 그대로 다시 부를 때(`restart: false`와 같은 시작·모양)만 지금 목록을 지킨다.
        if self.restart == Some(false) && fresh {
            let Some(existing) = same_numbering(context, &parts, &wanted, given_levels) else {
                return Err(CommandError::BadParams(
                    "앞 번호에 이어 매길 때(`restart`가 false)는 `start`와 `levels`를 적지 않는다".into(),
                ));
            };
            return set_heading_of(context, &parts, |own| Heading::Number {
                numbering: existing,
                level: chosen(self.level, own),
            });
        }
        // 떨어진 문단들이면 첫 문단의 번호가 이미 이을 목록이다.
        let standing = parts.first().filter(|_| self.paragraphs.is_some());
        let standing = standing.and_then(|own| numbering_of(context, &own.path));
        let above = standing.or_else(|| above(context, &parts));
        let known = above.filter(|_| !fresh && self.restart != Some(true));
        if known.is_none() && self.restart == Some(false) {
            return Err(CommandError::Refused(format!(
                "{first}: 앞 문단에 번호가 없어 이어 매길 수 없다. `restart`를 적지 않으면 새로 시작한다"
            )));
        }
        let numbering = known.unwrap_or_else(|| {
            if !fresh
                && self.restart != Some(true)
                && let Some(existing) = same_numbering(context, &parts, &wanted, given_levels)
            {
                return existing;
            }
            // 같은 목록을 쓰면 번호를 함께 세므로, 새로 시작할 때는 값이 같아도 새 항목이다.
            context
                .draft
                .with_styles(|styles| NumberingId(styles.numberings.push(wanted)))
        });
        set_heading_of(context, &parts, |own| Heading::Number {
            numbering,
            level: chosen(self.level, own),
        })
    }
}

impl AddNumber {
    fn parts(&self, context: &Context<'_>) -> Result<Vec<Part>, CommandError> {
        match (&self.from, &self.to, &self.paragraphs) {
            (Some(from), Some(to), None) => context.span(from, to, false),
            (None, None, Some(own)) if !own.is_empty() => {
                let mut parts = vec![];
                for own in own {
                    parts.extend(context.span(own, own, false)?);
                }
                parts.sort_by(|a, b| a.path.cmp(&b.path));
                parts.dedup_by(|a, b| a.path == b.path);
                Ok(parts)
            }
            _ => Err(CommandError::BadParams(
                "`from`과 `to`를 함께 적거나, 떨어진 문단들이면 `paragraphs`만 적는다".into(),
            )),
        }
    }
}

/// 개요
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddOutline {
    /// 첫 문단
    from: Address,
    /// 마지막 문단
    to: Address,
    /// 적지 않으면 문단마다 지금 수준을 지킨다.
    level: Option<Level>,
}

impl Command for AddOutline {
    const ID: &'static str = "list.outline";
    const TITLE: &'static str = "개요";
    const DESCRIPTION: &'static str = "범위에 걸친 문단을 개요로 만든다. 번호의 모양은 구역이 정한 개요 번호를 따르고, 정한 것이 없으면 한글의 기본 모양을 쓴다.";
    const EXAMPLE: &'static str = r#"{"from": "s1/p2", "to": "s1/p2", "level": 1}"#;
    const FAILURES: &'static [&'static str] = &[
        "`level`이 1에서 10까지가 아니면 실패한다.",
        "두 끝이 서로 다른 표의 칸이거나 한쪽만 칸 안이면 실패한다. 칸 안과 밖을 따로 한다.",
        "`from`이 `to`보다 뒤면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = set_heading(context, &self.from, &self.to, |own| Heading::Outline {
            level: chosen(self.level, own),
        })?;
        let first = context
            .resolve(&self.from, doocom_model::step::Side::After, |_| 0)?
            .path
            .section();
        for section in first..=at.path.section() {
            if context.draft.document.sections[section].outline.is_none() {
                let own = context
                    .draft
                    .with_styles(|styles| styles.intern_numbering(default_numbering()));
                Arc::make_mut(&mut context.draft.document.sections[section]).outline = Some(own);
            }
        }
        Ok(at)
    }
}

/// 문단 머리 없애기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Remove {
    /// 첫 문단
    from: Address,
    /// 마지막 문단
    to: Address,
}

impl Command for Remove {
    const ID: &'static str = "list.remove";
    const TITLE: &'static str = "번호·글머리표 없애기";
    const DESCRIPTION: &'static str = "범위에 걸친 문단에서 글머리표, 문단 번호, 개요를 없앤다.";
    const EXAMPLE: &'static str = r#"{"from": "s1/p2", "to": "s1/p3"}"#;
    const FAILURES: &'static [&'static str] = &[
        "두 끝이 서로 다른 표의 칸이거나 한쪽만 칸 안이면 실패한다. 칸 안과 밖을 따로 한다.",
        "`from`이 `to`보다 뒤면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        set_heading(context, &self.from, &self.to, |_| Heading::None)
    }
}

/// 수준 바꾸기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeLevel {
    /// 첫 문단
    from: Address,
    /// 마지막 문단
    to: Address,
    /// 수준에 더할 수. 1이면 한 수준 아래로(1. → 가.), -1이면 한 수준 위로 간다.
    by: Within<-9, 9>,
}

impl Command for ChangeLevel {
    const ID: &'static str = "list.level";
    const TITLE: &'static str = "한 수준 증가·감소";
    const DESCRIPTION: &'static str =
        "글머리표, 문단 번호, 개요의 수준을 바꾼다. 문단 머리가 없는 문단은 그대로 두고, 1수준과 10수준에서 멈춘다.";
    const EXAMPLE: &'static str = r#"{"from": "s1/p2", "to": "s1/p3", "by": 1}"#;
    const FAILURES: &'static [&'static str] = &[
        "두 끝이 서로 다른 표의 칸이거나 한쪽만 칸 안이면 실패한다. 칸 안과 밖을 따로 한다.",
        "`from`이 `to`보다 뒤면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let moved = |level: u8| (i32::from(level) + self.by.0).clamp(0, 9) as u8;
        set_heading(context, &self.from, &self.to, |own| match own {
            Heading::None => Heading::None,
            Heading::Outline { level } => Heading::Outline { level: moved(level) },
            Heading::Number { numbering, level } => Heading::Number {
                numbering,
                level: moved(level),
            },
            Heading::Bullet { bullet, level } => Heading::Bullet {
                bullet,
                level: moved(level),
            },
        })
    }
}

fn set_heading(
    context: &mut Context<'_>,
    from: &Address,
    to: &Address,
    heading: impl Fn(Heading) -> Heading,
) -> Result<Position, CommandError> {
    let parts: Vec<Part> = context.span(from, to, false)?;
    set_heading_of(context, &parts, heading)
}

fn set_heading_of(
    context: &mut Context<'_>,
    parts: &[Part],
    heading: impl Fn(Heading) -> Heading,
) -> Result<Position, CommandError> {
    let changed = context.draft.reshape_paras(&paths(parts), |own, _| {
        let mut own = own.clone();
        own.heading = heading(own.heading);
        Ok(own)
    });
    changed.map_err(CommandError::Internal)?;
    end_of(parts)
}

fn chosen(given: Option<Level>, now: Heading) -> u8 {
    let now = match now {
        Heading::None => 0,
        Heading::Outline { level } | Heading::Number { level, .. } | Heading::Bullet { level, .. } => level,
    };
    given.map_or(now, |Within(level)| level as u8 - 1)
}

pub fn default_numbering() -> Numbering {
    let level = |(format, number_kind): (&str, u8)| NumberingLevel {
        head: ParaHead {
            number_kind,
            own_width: true,
            auto_indent: true,
            ..ParaHead::default()
        },
        format: format.to_owned(),
        start: 1,
    };
    Numbering {
        start: 1,
        levels: LEVELS.map(level).to_vec(),
    }
}

/// 바로 앞 문단의 번호 목록
fn above(context: &Context<'_>, parts: &[Part]) -> Option<NumberingId> {
    let first = &parts.first()?.path;
    numbering_of(context, &first.with_index(first.index().checked_sub(1)?))
}

fn numbering_of(context: &Context<'_>, path: &ParagraphPath) -> Option<NumberingId> {
    let own = context.draft.paragraph(path)?;
    match context.draft.document.styles.para_shape(own.para_shape)?.heading {
        Heading::Number { numbering, .. } => Some(numbering),
        _ => None,
    }
}

/// 범위의 문단들이 이미 같은 번호 목록을 쓰고 그 모양과 시작 번호가 `wanted`와 같으면 그 번호 목록
fn same_numbering(
    context: &Context<'_>,
    parts: &[Part],
    wanted: &Numbering,
    given_levels: usize,
) -> Option<NumberingId> {
    let styles = &context.draft.document.styles;
    let mut ids = parts.iter().map(|part| numbering_of(context, &part.path));
    let first = ids.next()??;
    if !ids.all(|id| id == Some(first)) {
        return None;
    }
    let existing = styles.numberings.get(first.0)?;
    let same_start = existing.levels.first().map_or(1, |own| own.start.max(1))
        == wanted.levels.first().map_or(1, |own| own.start.max(1));
    let compare = if given_levels > 0 {
        &wanted.levels[..given_levels]
    } else {
        &wanted.levels[..]
    };
    let same_levels = existing.levels.len() == compare.len()
        && existing
            .levels
            .iter()
            .zip(compare)
            .all(|(a, b)| a.format == b.format && a.head.number_kind == b.head.number_kind);
    (same_start && same_levels).then_some(first)
}
