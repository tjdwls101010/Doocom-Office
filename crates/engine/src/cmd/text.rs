use crate::{
    address::Address,
    edit::{has_objects, is_locked},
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
    refuse_objects(context, &at.path)?;
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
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
}

impl Command for Delete {
    const ID: &'static str = "text.delete";
    const TITLE: &'static str = "글 지우기";
    const DESCRIPTION: &'static str = "두 자리 사이의 글을 지운다. 문단을 넘으면 사이의 문단이 없어지고 앞뒤가 이어진다. 구역과 표의 칸은 넘을 수 없다. 범위에 든 책갈피와 각주, 한쪽만 든 형광펜과 누름틀은 지우지 않고 남긴다.";
    const EXAMPLE: &'static str = r#"{"from": "s1/p3@0", "to": "s1/p3@4"}"#;

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let (whole_from, whole_to) = (
            context.locate(&self.from, |_| 0)?,
            context.locate(&self.to, |length| length)?,
        );
        if whole_from.path.same_list(&whole_to.path) && whole_from > whole_to {
            return Err(CommandError::Refused(format!(
                "지울 곳의 처음 {}이 끝 {}보다 뒤에 있다",
                self.from, self.to
            )));
        }
        // 앞 명령이 경계에 넣은 글은 지우라고 한 글이 아니므로, 양 끝을 안쪽으로 찾는다.
        let from = context.resolve(&self.from, Side::After, |_| 0)?;
        let to = context.resolve(&self.to, Side::Before, |length| length)?;
        if !from.path.same_list(&to.path) {
            return Err(CommandError::Refused(
                "구역이나 표의 칸을 넘어 지울 수 없다. 구역마다, 칸마다 따로 지운다".into(),
            ));
        }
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
        for index in from.path.index()..=to.path.index() {
            let path = from.path.with_index(index);
            refuse_objects(context, &path)?;
            refuse_contents(context, &path, &from, &to)?;
        }
        Ok(context.draft.delete(&from, &to))
    }
}

fn refuse_objects(context: &Context<'_>, path: &ParagraphPath) -> Result<(), CommandError> {
    let paragraph = context.draft.paragraph(path);
    if paragraph.is_some_and(|paragraph| is_locked(path, paragraph)) {
        let address = Address::of(&context.draft.document, path);
        return Err(CommandError::Refused(format!(
            "{address}에는 표나 그림 같은 개체가 있어 아직 글을 고칠 수 없다"
        )));
    }
    Ok(())
}

/// 용지 설정을 지우면 구역이 깨지고, 단 설정이 있는 문단을 앞 문단에 이으면 말없이 단이 바뀐다. 표나 그림은 글을 지우라는 말에 함께 지우라는 뜻이 있는지 알 수 없다.
///
/// 성진: 단 설정을 바꾸는 명령과 개체를 지우는 명령이 생기면(M5) 여기서 막는 대신 그 명령으로 안내한다.
fn refuse_contents(
    context: &Context<'_>,
    path: &ParagraphPath,
    from: &Position,
    to: &Position,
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
    if has_objects(inside) {
        let address = Address::of(&context.draft.document, path);
        return Err(CommandError::Refused(format!(
            "{address}에서 지울 범위에 표나 그림 같은 개체가 있다. 개체의 앞과 뒤를 따로 지운다"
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
        "문단 앞의 용지 설정과 단 설정은 지우거나 앞 문단에 이을 수 없다. 그 문단의 글은 {text}부터다"
    ))
}
