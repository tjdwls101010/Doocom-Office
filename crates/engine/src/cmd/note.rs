//! 각주와 미주

use super::{
    object::{setting, styled_paragraph},
    table::{first_of, paragraphs_of_text},
};
use crate::{
    address::Address,
    format::names::NoteKind,
    registry::{Command, CommandError, Context},
};
use doocom_model::{
    number::{AutoNumber, NumberKind},
    paragraph::{Control, ControlKind, Inline, List, ListRole, Setting},
    position::{ParagraphPath, Position},
    step::Side,
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::Arc;

/// 각주·미주 넣기
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Insert {
    /// 주석을 달 자리. 글자 자리를 적지 않으면 문단 끝이다.
    at: Address,
    /// 각주나 미주
    kind: NoteKind,
    /// 주석의 글. 번호는 저절로 앞에 붙는다. 줄바꿈(\n)마다 새 문단이 된다.
    #[serde(default)]
    text: String,
}

impl Command for Insert {
    const ID: &'static str = "note.insert";
    const TITLE: &'static str = "각주·미주";
    const DESCRIPTION: &'static str =
        "글에 각주나 미주를 단다. 번호는 문서에 나오는 차례로 매겨지고, 뒤의 번호는 저절로 하나씩 밀린다.";
    const EXAMPLE: &'static str = r#"{"at": "s1/p2@2", "kind": "footnote", "text": "2026년 기준"}"#;
    const FAILURES: &'static [&'static str] =
        &["각주, 미주, 머리말, 꼬리말 안에 달면 실패한다. 본문이나 표의 칸에 단다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let at = context.resolve(&self.at, Side::After, |length| length)?;
        let at = context.draft.open(at);
        if inside_note(context, &at.path) {
            return Err(CommandError::BadAddress {
                address: self.at.to_string(),
                reason: "각주, 미주, 머리말, 꼬리말 안에는 주석을 달 수 없다. 본문이나 표의 칸에서만 된다".into(),
            });
        }
        let setup = &context.draft.document.sections[at.path.section()].setup;
        let (kind, format, style) = match self.kind {
            NoteKind::Footnote => (NumberKind::Footnote, setup.footnotes.format, "각주"),
            NoteKind::Endnote => (NumberKind::Endnote, setup.endnotes.format, "미주"),
        };
        let blank = styled_paragraph(&context.draft.document, &at, style);
        let mut paragraphs = paragraphs_of_text(&blank, &self.text);
        // 한글은 주석의 글을 번호와 빈칸으로 시작한다.
        let number = Setting::AutoNumber(AutoNumber {
            kind,
            number: 1,
            format,
        });
        if let Some(first) = paragraphs.first_mut().map(Arc::make_mut) {
            first.insert_text(0, " ", None);
            first.insert_inline(0, Inline::Control(Arc::new(setting(ControlKind::Number, number))), None);
        }
        let last = paragraphs.len() - 1;
        let control = Control {
            lists: vec![List {
                role: ListRole::Note,
                paragraphs,
            }],
            ..setting(ControlKind::Note, Setting::Note(self.kind.into()))
        };
        context
            .draft
            .insert_control(&at, control)
            .map_err(CommandError::Refused)?;
        let mut end = first_of(&at, 0);
        end.path = end.path.with_index(last);
        end.offset = context.draft.paragraph(&end.path).map_or(0, |own| own.len());
        Ok(end)
    }
}

/// 주석이나 머리말 안, 또는 그 안에 든 표 안인가
pub fn inside_note(context: &Context<'_>, path: &ParagraphPath) -> bool {
    let owners = std::iter::successors(path.owner(), |(owner, _)| owner.path.owner());
    let mut roles = owners.filter_map(|(owner, list)| Some(context.draft.control(&owner)?.lists.get(list)?.role));
    roles.any(|role| matches!(role, ListRole::Note | ListRole::HeaderFooter | ListRole::MasterPage))
}
