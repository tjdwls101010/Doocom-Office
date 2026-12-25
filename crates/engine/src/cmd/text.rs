use crate::{
    address::Address,
    edit::is_character,
    registry::{Command, CommandError, Context},
};
use doocom_model::{
    paragraph::{ControlKind, Inline, Paragraph},
    position::{ParagraphPath, Position},
    step::Side,
    style::CharShapeId,
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::ops::Range;

/// 글 넣기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Insert {
    /// 넣을 자리. 글자 자리를 적지 않으면 문단 끝이다.
    at: Address,
    /// 넣을 글. 줄바꿈(\n)마다 새 문단이 된다. 문단을 나누지 않고 줄만 바꾸려면 U+2028을 쓴다.
    text: String,
}

impl Command for Insert {
    const ID: &'static str = "text.insert";
    const TITLE: &'static str = "글 넣기";
    const DESCRIPTION: &'static str =
        "글을 넣는다. 앞 글자의 모양을 따르고, 새로 생긴 문단은 나뉜 문단의 모양을 따른다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p3", "text": " 덧붙인 글"}"#;
    const FAILURES: &'static [&'static str] =
        &["글자 자리(@)가 문단의 글자 수를 넘으면 실패하고, 몇 글자까지인지 말한다. 적지 않으면 문단 끝이다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = context.resolve(&self.at, Side::After, |length| length)?;
        insert(context, at, &self.text, None)
    }
}

/// `at`에 글을 넣고 넣은 글의 끝을 돌려준다. 모양을 주지 않으면 앞 글자를 따른다.
pub fn insert(
    context: &mut Context<'_>,
    mut at: Position,
    text: &str,
    shape: Option<CharShapeId>,
) -> Result<Position, CommandError> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if !text.is_empty() {
        at = context.draft.open(at);
    }
    for (index, piece) in text.split('\n').enumerate() {
        if index > 0 {
            at = context.draft.split(&at);
        }
        let piece = piece.replace('\u{2028}', "\n");
        at = context.draft.replace(&at.path, at.offset..at.offset, &piece, shape);
    }
    Ok(at)
}

/// 글 지우기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Delete {
    /// 지울 곳의 처음. 글자 자리를 적지 않으면 문단 처음이다.
    from: Address,
    /// 지울 곳의 끝. 글자 자리를 적지 않으면 문단 끝이다. 다른 문단이면 두 문단이 하나로 이어진다.
    to: Address,
    /// 범위에 든 표, 그림, 각주도 함께 지운다. 적지 않으면 표나 그림이 든 범위는 지우지 않고 거절하고, 각주는 남긴다.
    #[serde(default)]
    objects: bool,
}

impl Command for Delete {
    const ID: &'static str = "text.delete";
    const TITLE: &'static str = "글 지우기";
    const DESCRIPTION: &'static str = "두 자리 사이의 글을 지운다. 문단을 넘으면 사이의 문단이 없어지고 앞뒤가 이어진다. 구역과 표의 칸은 넘을 수 없다. 범위에 든 책갈피와 한쪽만 든 형광펜과 누름틀은 지우지 않고 남긴다. 누름틀의 안내문은 글이 아니라서 지울 수 없다.";
    const EXAMPLE: &'static str = r#"{"from": "s1/p3@0", "to": "s1/p3@4"}"#;
    const FAILURES: &'static [&'static str] = &[
        "두 끝이 서로 다른 구역이나 서로 다른 칸에 있으면 구역이나 칸을 넘는 범위라 실패한다. 구역마다, 칸마다 따로 지운다.",
        "범위에 표나 그림이 있으면 실패한다. 함께 지우려면 `objects`를 true로 준다.",
        "구역의 첫 문단에서 @0부터 지우라고 하면 용지 설정이 들어 실패한다. @를 적지 않으면 글의 처음부터다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let (whole_from, whole_to) = (
            context.locate(&self.from, |_| 0)?,
            context.locate(&self.to, |length| length)?,
        );
        let Range { start: from, end: to } = context.range(&self.from, &self.to)?;
        if from > to {
            // 빈 범위에 글이 들어왔다. 지울 것이 없다.
            return Ok(to);
        }
        // 자리는 설정 뒤로 맞춰지므로, 설정만 지우라는 명령은 여기서 알아본다.
        let original = context.original.paragraph(&whole_to.path);
        if let (Some(paragraph), Some(end)) = (original, self.to.offset)
            && end <= paragraph.text_start()
            && self.from.offset.unwrap_or(0) < end
            && whole_from.path == whole_to.path
        {
            return Err(settings_refused(context, &to.path, paragraph));
        }
        refuse_range(context, &(from.clone()..to.clone()), self.objects)?;
        let Range { start: from, end: to } = outside_guides(context, from..to)?;
        Ok(context.draft.delete(&from, &to, self.objects))
    }
}

/// 범위의 끝이 안내문 속에 있으면 누름틀 밖으로 물린다. 안내문의 일부만 지우면 남은 글이 채운 내용이 된다. 범위가 안내문에서 벗어나지 않으면 지울 것이 없다.
pub fn outside_guides(context: &Context<'_>, range: Range<Position>) -> Result<Range<Position>, CommandError> {
    let Range { mut start, mut end } = range;
    if start == end {
        return Ok(start..end);
    }
    if let Some(blank) = context.draft.blank_at(&start) {
        start.offset = blank.end + 1;
    }
    if let Some(blank) = context.draft.blank_at(&end) {
        end.offset = blank.begin;
    }
    if start >= end {
        return Err(CommandError::Refused(
            "누름틀의 안내문은 글을 넣으면 저절로 사라진다. 안내문을 바꾸려면 `field.format`을, 누름틀을 없애려면 `field.remove`를 부른다".into(),
        ));
    }
    Ok(start..end)
}

/// 이 범위에 지울 수 없는 것이 있으면 까닭을 말한다. `objects`면 표와 그림은 지울 수 있는 것이다.
pub fn refuse_range(context: &Context<'_>, range: &Range<Position>, objects: bool) -> Result<(), CommandError> {
    let (from, to) = (&range.start, &range.end);
    for index in from.path.index()..=to.path.index() {
        refuse_contents(context, &from.path.with_index(index), from, to, objects)?;
    }
    Ok(())
}

/// 용지 설정을 지우면 구역이 깨지고, 단 설정이 있는 문단을 앞 문단에 이으면 말없이 단이 바뀐다. 표나 그림은 글을 지우라는 말에 함께 지우라는 뜻이 있는지 알 수 없다.
fn refuse_contents(
    context: &Context<'_>,
    path: &ParagraphPath,
    from: &Position,
    to: &Position,
    objects: bool,
) -> Result<(), CommandError> {
    let Some(paragraph) = context.draft.paragraph(path) else {
        return Ok(());
    };
    let start = if *path == from.path { from.offset } else { 0 };
    let end = if *path == to.path { to.offset } else { paragraph.len() };
    let inside = &paragraph.inlines()[paragraph.inline_index(start)..paragraph.inline_index(end)];
    let is_setting = |inline: &Inline| matches!(inline, Inline::Control(c) if matches!(c.kind, ControlKind::SectionStart | ControlKind::Columns));
    if inside.iter().any(is_setting) {
        return Err(settings_refused(context, path, paragraph));
    }
    let is_object = |inline: &Inline| matches!(inline, Inline::Control(c) if c.kind.is_object() && !is_character(c));
    if !objects && inside.iter().any(is_object) {
        let address = Address::of(&context.draft.document, path);
        return Err(CommandError::Refused(format!(
            "{address}: 지울 범위에 표나 그림 같은 개체가 있다. 함께 지우려면 `objects`를 true로 주고, 남기려면 개체의 앞과 뒤를 따로 지운다"
        )));
    }
    Ok(())
}

fn settings_refused(context: &Context<'_>, path: &ParagraphPath, paragraph: &Paragraph) -> CommandError {
    let text = Address::at(
        &context.draft.document,
        &Position {
            path: path.clone(),
            offset: paragraph.text_start(),
        },
    );
    CommandError::Refused(format!(
        "문단 앞의 용지 설정과 단 설정은 지우거나 앞 문단에 이을 수 없다. 그 앞은 남기고 지운다(글의 처음 {text})"
    ))
}
