//! 문단을 통째로 지우고 옮긴다. 글을 지우고 다시 넣으면 문단의 모양을 잃고, 앞뒤 문단이 이어지면서 모양이 바뀐다.

use super::note::inside_note;
use crate::{
    address::Address,
    edit::is_character,
    registry::{Command, CommandError, Context},
};
use doocom_model::{
    paragraph::{ControlKind, DEEPEST, Paragraph},
    position::{ParagraphPath, Position},
    step::Side,
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::Arc;

/// 문단 지우기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Delete {
    /// 지울 첫 문단
    from: Address,
    /// 지울 마지막 문단. 한 문단이면 `from`과 같다.
    to: Address,
    /// 문단에 놓인 표와 그림도 함께 지운다. 적지 않으면 표나 그림이 있는 문단은 지우지 않고 거절한다.
    #[serde(default)]
    objects: bool,
}

impl Command for Delete {
    const ID: &'static str = "para.delete";
    const TITLE: &'static str = "문단 지우기";
    const DESCRIPTION: &'static str = "문단을 줄째 없앤다. 앞뒤 문단의 글과 모양은 그대로다. 글자 자리(@)는 보지 않고, 걸친 문단을 모두 지운다. 구역이나 칸의 문단을 모두 지우면 빈 문단 하나가 남는다. 그 문단에 달린 용지 설정과 머리말은 다음 문단으로 옮겨 남긴다.";
    const EXAMPLE: &'static str = r#"{"from": "s1/p3", "to": "s1/p3"}"#;
    const FAILURES: &'static [&'static str] = &[
        "문단에 표나 그림이 있으면 실패한다. 함께 지우려면 `objects`를 true로 준다.",
        "두 끝이 서로 다른 구역이나 칸에 있으면 실패한다. 구역마다, 칸마다 따로 한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let own = whole(context, &self.from, &self.to)?;
        let mut notes = 0;
        for (path, own) in &own {
            for (_, control) in own.controls() {
                notes += usize::from(control.kind == ControlKind::Note);
                if !self.objects && control.kind.is_object() && !is_character(control) {
                    return Err(CommandError::Refused(format!(
                        "{}: 이 문단에 표나 그림 같은 개체가 있다. 함께 지우려면 `objects`를 true로 준다",
                        context.known(path)
                    )));
                }
            }
        }
        if notes > 0 {
            context.say(format!("각주와 미주 {notes}개를 문단과 함께 지웠다"));
        }
        let first = &own[0].0;
        Ok(context.draft.delete_whole(first, own.len()))
    }
}

/// 문단 옮기기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Move {
    /// 옮길 첫 문단
    from: Address,
    /// 옮길 마지막 문단. 한 문단이면 `from`과 같다.
    to: Address,
    /// 이 문단의 앞에 놓는다. `after`와 둘 가운데 하나만 적는다.
    before: Option<Address>,
    /// 이 문단의 뒤에 놓는다.
    after: Option<Address>,
}

impl Command for Move {
    const ID: &'static str = "para.move";
    const TITLE: &'static str = "문단 옮기기";
    const DESCRIPTION: &'static str = "문단을 글, 모양, 안에 든 표와 그림까지 통째로 다른 자리로 옮긴다. 다른 구역이나 표의 칸으로도 옮긴다. 용지와 단의 설정, 머리말, 쪽 번호는 그 자리에 남는다. 옮긴 문단은 같은 스크립트의 뒤 명령에서도 원래 주소로 부른다.";
    const EXAMPLE: &'static str = r#"{"from": "s1/p5", "to": "s1/p6", "before": "s1/p2"}"#;
    const FAILURES: &'static [&'static str] = &[
        "`before`와 `after` 가운데 하나만 적지 않으면 실패한다.",
        "놓을 자리가 옮길 문단들의 사이나 그 안의 칸이면 실패한다.",
        "각주가 달린 문단을 머리말이나 각주 안으로 옮기려 하면 실패한다.",
        "여러 문단에 걸친 링크나 책갈피의 한쪽만 옮기려 하면 실패한다. 걸친 문단을 모두 옮긴다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let (near, leads) = match (&self.before, &self.after) {
            (Some(own), None) => (own, true),
            (None, Some(own)) => (own, false),
            _ => {
                return Err(CommandError::BadParams(
                    "`before`와 `after` 가운데 하나만 적는다".into(),
                ));
            }
        };
        let own = whole(context, &self.from, &self.to)?;
        let (first, count) = (own[0].0.clone(), own.len());
        let place = context.resolve(near, Side::After, |_| 0)?.path;
        let place = place.with_index(place.index() + usize::from(!leads));
        let is_mine = |path: &ParagraphPath| {
            path.same_list(&first) && (first.index()..first.index() + count).contains(&path.index())
        };
        let outward = std::iter::successors(place.owner(), |(own, _)| own.path.owner());
        if outward.map(|(own, _)| own.path).any(|own| is_mine(&own)) {
            return Err(CommandError::Refused(format!(
                "옮길 문단의 안으로는 옮길 수 없다({near})"
            )));
        }
        let stays = place.same_list(&first) && (first.index()..=first.index() + count).contains(&place.index());
        if stays {
            // 이미 그 자리다. 문단들 사이를 가리켰으면 잘못 부른 것이다.
            return match is_mine(&place) && place != first {
                true => Err(CommandError::Refused(format!(
                    "옮길 문단들의 사이로는 옮길 수 없다({near})"
                ))),
                false => Ok(start_of(context, &first)),
            };
        }
        check_pairs(&own)?;
        let has_note = |own: &Paragraph| own.controls().any(|(_, own)| own.kind == ControlKind::Note);
        if inside_note(context, &place) && own.iter().any(|(_, own)| has_note(own)) {
            return Err(CommandError::Refused(format!(
                "각주나 미주가 달린 문단은 머리말이나 다른 각주 안으로 옮길 수 없다({near})"
            )));
        }
        let deep = own.iter().map(|(_, own)| own.nesting()).max().unwrap_or(0);
        let outside = std::iter::successors(place.owner(), |(own, _)| own.path.owner()).count();
        if outside + deep > DEEPEST {
            return Err(CommandError::Refused(format!(
                "표와 글상자를 {DEEPEST}겹보다 깊이 넣을 수 없다"
            )));
        }
        let new = context.draft.move_whole(&first, count, &place, leads);
        let new = new.ok_or_else(|| CommandError::Internal("옮길 위치를 찾을 수 없다".into()))?;
        Ok(start_of(context, &new))
    }
}

fn start_of(context: &Context<'_>, path: &ParagraphPath) -> Position {
    Position {
        path: path.clone(),
        offset: context.draft.paragraph(path).map_or(0, |own| own.text_start()),
    }
}

/// 두 주소가 걸친 문단들. 하나는 늘 있다.
fn whole(
    context: &Context<'_>,
    from: &Address,
    to: &Address,
) -> Result<Vec<(ParagraphPath, Arc<Paragraph>)>, CommandError> {
    let range = context.range(from, to)?;
    let paths = (range.start.path.index()..=range.end.path.index()).map(|index| range.start.path.with_index(index));
    let own: Vec<_> = paths
        .filter_map(|path| Some((path.clone(), context.draft.paragraph(&path)?.clone())))
        .collect();
    match own.is_empty() {
        true => Err(CommandError::Internal("문단이 없다".into())),
        false => Ok(own),
    }
}

/// 시작과 끝이 짝을 이루는 것이 옮길 문단들에 반만 들어 있으면 거절한다. 옮기면 끝이 시작보다 앞에 올 수 있다.
fn check_pairs(own: &[(ParagraphPath, Arc<Paragraph>)]) -> Result<(), CommandError> {
    let controls = own.iter().flat_map(|(_, own)| own.controls());
    let pairs: Vec<_> = controls.filter_map(|(_, own)| own.pair).collect();
    let is_half = pairs
        .iter()
        .any(|own| pairs.iter().filter(|other| *other == own).count() == 1);
    match is_half {
        true => Err(CommandError::Refused(
            "링크나 책갈피처럼 여러 문단에 걸친 것의 한쪽만 들어 있다. 걸친 문단을 모두 함께 옮긴다".into(),
        )),
        false => Ok(()),
    }
}
