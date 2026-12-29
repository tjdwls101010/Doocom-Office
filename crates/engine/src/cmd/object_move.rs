//! 떠 있는 개체를 다른 쪽으로 옮겨 달기

use super::object::{after, framed};
use crate::{
    address::ObjectAddress,
    format::value::{Length, Within},
    registry::{Command, CommandError, Context},
};
use doocom_geom::unit::HwpUnit;
use doocom_layout::{Page, Pages};
use doocom_model::{
    frame::{self, Align, Area},
    paragraph::{ControlKind, Paragraph},
    position::Position,
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::ops::Range;

/// 개체 옮기기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Move {
    /// 표, 그림, 도형, 수식
    object: ObjectAddress,
    /// 놓을 쪽. 1부터 센다.
    page: Within<1, 100_000>,
    /// 종이의 왼쪽에서 개체의 왼쪽까지
    x: Length,
    /// 종이의 위에서 개체의 위까지
    y: Length,
}

/// 이만큼 어긋난 것은 맞은 것으로 본다(0.5pt). 자리는 정수 단위를 오가며 조금씩 달라진다.
const NEAR: i32 = 50;
/// 자리를 맞추는 횟수. 글이 개체를 비켜 가면 매달린 문단이 밀려 한 번에 맞지 않을 수 있다.
const TRIES: usize = 4;

impl Command for Move {
    const ID: &'static str = "object.move";
    const TITLE: &'static str = "개체 옮기기";
    const DESCRIPTION: &'static str = "표나 그림을 쪽의 한 자리로 옮긴다. 그 자리의 바로 위에서 시작하는 문단에 옮겨 달아, 다른 쪽으로도 간다. 글자처럼 취급하던 것이면 그것을 끈다. 무엇에서 재는지(`object.format`의 `from`과 `align`)는 되도록 그대로 두고 거리만 고친다.";
    const EXAMPLE: &'static str = r#"{"object": "s1/p5/o1", "page": 1, "x": "20pt", "y": "60pt"}"#;
    const FAILURES: &'static [&'static str] = &[
        "칸이나 글상자, 머리말에 든 개체는 거기서 꺼낼 수 없어 실패한다.",
        "그 쪽에서 시작하는 문단이 없으면 달 곳이 없어 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = framed(context, &self.object)?;
        if !at.path.is_body() {
            return Err(CommandError::Refused(
                "칸이나 글상자, 머리말에 든 개체는 거기서 꺼낼 수 없다".into(),
            ));
        }
        context.draft.edit_control(&at, |own| {
            if let Some(frame) = own.frame.as_deref_mut() {
                frame.as_character = false;
            }
        });
        let page = self.page.0 as usize - 1;
        let wanted = (self.x.0, self.y.0);
        let pages = lay(context)?;
        // 재는 곳을 그대로 두고 바로 위의 문단에 다는 것이 먼저다. 개체가 글을 밀어내 매달린 문단이 다음 쪽으로 넘어가면, 쪽의 첫 문단에 달고 종이에서 잰다.
        let near = anchor(&pages, page, wanted.1)?;
        let first = anchor(&pages, page, HwpUnit(0))?;
        let start = context.draft.clone();
        let exact = [(&near, false), (&first, false), (&near, true), (&first, true)];
        let ways = exact.map(|(anchor, from_paper)| (anchor, from_paper, false));
        // 큰 표가 빠져나가면 뒤의 글이 앞당겨져, 놓으려던 쪽의 글이 앞의 쪽으로 간다. 그 글을 따라간다.
        for (anchor, from_paper, follows) in ways.into_iter().chain([(&near, false, true)]) {
            *context.draft = start.clone();
            let page = if follows { None } else { Some(page) };
            if let Some(place) = put(context, &at, anchor, from_paper, page, wanted)? {
                return Ok(after(&place));
            }
        }
        Err(CommandError::Refused(format!(
            "개체와 글의 배치 때문에 {}쪽의 해당 위치에 놓을 수 없다",
            page + 1
        )))
    }
}

/// `anchor`에 옮겨 달고 `wanted`에 놓이게 거리를 고친다. 다른 쪽에 놓이면 `None`이다. `page`가 없으면 개체를 뺀 뒤에 `anchor`의 글이 있는 쪽이다.
fn put(
    context: &mut Context<'_>,
    at: &Position,
    anchor: &Position,
    from_paper: bool,
    mut page: Option<usize>,
    wanted: (HwpUnit, HwpUnit),
) -> Result<Option<Position>, CommandError> {
    let mut place = at.clone();
    if anchor.path != at.path {
        let own = context.draft.paragraph(&at.path);
        let own = own.ok_or_else(|| CommandError::Internal("개체가 없다".into()))?;
        // 개체만 감싼 링크는 개체와 함께 간다. 두고 가면 아무것도 없는 곳에 링크가 남는다.
        let range = wrapped(own, at.offset);
        let (ahead, count) = (at.offset - range.start, range.len());
        let mut moved = own.as_ref().clone();
        moved.remove(range.end..own.len());
        moved.remove(0..range.start);
        // 빈 문단에 달아도 그 문단의 모양은 그대로다.
        let host = context.draft.paragraph(&anchor.path);
        let mut alone = host
            .ok_or_else(|| CommandError::Internal("달 문단이 없다".into()))?
            .blank_like();
        alone.insert_paragraph(0, &moved);
        context.draft.replace(&at.path, range, "", None);
        if page.is_none() {
            page = page_of(&lay(context)?, anchor);
        }
        let end = context.draft.insert_paragraphs(anchor, vec![alone]);
        place = end.map_err(CommandError::Refused)?;
        place.offset -= count - ahead;
    }
    if from_paper {
        let paper = frame::Position {
            area: Area::Paper,
            ..frame::Position::default()
        };
        context.draft.edit_control(&place, |own| {
            if let Some(frame) = own.frame.as_deref_mut() {
                (frame.horizontal, frame.vertical) = (paper, paper);
            }
        });
    }
    for _ in 0..TRIES {
        let Some((found, now)) = find(&lay(context)?, &place) else {
            return Ok(None);
        };
        let by = (wanted.0 - now.0, wanted.1 - now.1);
        if Some(found) == page && by.0.0.abs() <= NEAR && by.1.0.abs() <= NEAR {
            return Ok(Some(place));
        }
        context.draft.edit_control(&place, |own| {
            let Some(frame) = own.frame.as_deref_mut() else { return };
            for (axis, by) in [(&mut frame.horizontal, by.0), (&mut frame.vertical, by.1)] {
                // 거리는 맞춘 쪽에서 안으로 잰다.
                axis.offset = match axis.align {
                    Align::End => axis.offset - by,
                    _ => axis.offset + by,
                };
            }
        });
    }
    // 글을 비켜 가느라 꼭 맞지는 않아도 그 쪽에 있으면 된다.
    let found = find(&lay(context)?, &place);
    Ok(found.is_some_and(|(found, _)| Some(found) == page).then_some(place))
}

/// 이 자리의 문단이 시작하는 쪽
fn page_of(pages: &Pages, at: &Position) -> Option<usize> {
    let starts = |own: &Page| own.lines().iter().any(|line| line.first && line.path == at.path);
    pages.iter().position(|own| starts(own))
}

/// 개체와, 개체 하나만 감싼 필드들까지의 범위
fn wrapped(own: &Paragraph, at: usize) -> Range<usize> {
    let kind = |at: usize| own.controls().find(|(own, _)| *own == at).map(|(_, own)| own);
    let mut range = at..at + 1;
    while let Some(before) = range.start.checked_sub(1).and_then(kind)
        && let Some(behind) = kind(range.end)
        && before.kind == ControlKind::FieldBegin
        && behind.kind == ControlKind::FieldEnd
        && before.pair == behind.pair
    {
        range = range.start - 1..range.end + 1;
    }
    range
}

fn lay(context: &mut Context<'_>) -> Result<Pages, CommandError> {
    let Some(own) = context.lay.as_deref_mut() else {
        return Err(CommandError::Internal("배치할 수 없는 곳에서 불렀다".into()));
    };
    Ok(own(&context.draft.document))
}

/// 그 쪽에서 시작하는 본문 문단 가운데 `y`의 바로 위에 있는 것. 없으면 첫째다. 앞쪽에서 이어진 문단에 달면 앞쪽에 놓인다.
fn anchor(pages: &Pages, page: usize, y: HwpUnit) -> Result<Position, CommandError> {
    let Some(own) = pages.iter().nth(page) else {
        let count = pages.iter().count();
        return Err(CommandError::Refused(format!(
            "{}쪽이 없다. 이 문서는 {count}쪽이다",
            page + 1
        )));
    };
    let starts: Vec<_> = own
        .lines()
        .iter()
        .filter(|line| line.first && line.path.is_body())
        .collect();
    let above = starts.iter().rev().find(|line| own.top_of(line) <= f64::from(y.0));
    let line = above
        .or(starts.first())
        .ok_or_else(|| CommandError::Refused(format!("{}쪽에서 시작하는 문단이 없어 달 곳이 없다", page + 1)))?;
    Ok(Position {
        path: line.path.clone(),
        offset: line.paragraph.text_start(),
    })
}

/// 개체가 놓인 쪽과 그 왼쪽 위
fn find(pages: &Pages, at: &Position) -> Option<(usize, (HwpUnit, HwpUnit))> {
    pages.iter().enumerate().find_map(|(page, own)| {
        let object = own.objects().iter().find(|own| own.owner == *at)?;
        Some((page, (object.area.left, object.area.top)))
    })
}
