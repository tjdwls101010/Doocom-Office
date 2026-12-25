//! 표를 글로, 글을 표로 바꾸는 명령

use super::table::{Content, first_of, new_table, plain_paragraph};
use crate::{
    address::{Address, ObjectAddress},
    registry::{Command, CommandError, Context},
};
use doocom_model::{
    paragraph::{ControlKind, Inline, LINE_BREAK, ListRole, Paragraph, TAB},
    position::Position,
    table::Table,
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::Arc;

/// 칸과 칸 사이를 나누는 글자 하나
#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(try_from = "char")]
#[schemars(with = "char")]
struct Separator(char);

impl TryFrom<char> for Separator {
    type Error = String;
    fn try_from(c: char) -> Result<Self, String> {
        let forbidden = matches!(
            c,
            '\n' | '\r'
                | '\u{000B}'
                | '\u{000C}'
                | '\u{0085}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{FFFC}'
                | '\u{FFFE}'
                | '\u{FFFF}'
        ) || (c.is_control() && c != '\t');
        if forbidden {
            return Err(
                "구분자로 줄·문단 나눔과 제어 문자, U+FFFC는 쓸 수 없다. 탭(\\t), 쉼표(,), 빈칸 같은 보이는 글자를 적는다".into(),
            );
        }
        Ok(Separator(c))
    }
}

fn tab() -> Separator {
    Separator('\t')
}

/// 표를 문자열로
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToText {
    /// 표
    table: ObjectAddress,
    /// 칸 사이에 넣을 글자. 적지 않으면 탭이다.
    #[serde(default = "tab")]
    separator: Separator,
}

impl Command for ToText {
    const ID: &'static str = "table.to_text";
    const TITLE: &'static str = "표를 문자열로";
    const DESCRIPTION: &'static str = "표를 없애고 칸의 글을 본문에 남긴다. 표의 한 줄이 문단 하나가 되고, 칸 안의 여러 문단은 줄 바꿈으로 이어진다. 캡션은 마지막 문단이 된다. 합친 칸의 글은 첫 줄에 한 번만 나온다.";
    const EXAMPLE: &'static str = r#"{"table": "s1/p4/t1", "separator": ","}"#;
    const FAILURES: &'static [&'static str] = &["`separator`는 글자 하나다. 줄바꿈은 쓸 수 없다."];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let (at, table) = context.table(&self.table)?;
        let Some(control) = context.draft.control(&at) else {
            return Err(CommandError::Internal("표가 없다".into()));
        };
        let blank = plain_paragraph(&context.draft.document, &at.path);
        let mut rows = vec![];
        for row in 0..table.rows {
            let own = table
                .cells
                .iter()
                .zip(&control.lists)
                .filter(|(cell, _)| cell.row == row);
            let own: Vec<Paragraph> = own.map(|(_, list)| joined(&list.paragraphs, &blank)).collect();
            let mut own = own.into_iter();
            // 어느 칸도 시작하지 않는 줄에는 글이 없다.
            let Some(mut line) = own.next() else { continue };
            for cell in own {
                line.insert_text(line.len(), &self.separator.0.to_string(), None);
                line.append(&cell);
            }
            rows.push(line);
        }
        let captions = control.lists.iter().filter(|list| list.role == ListRole::Caption);
        rows.extend(
            captions
                .flat_map(|list| &list.paragraphs)
                .map(|own| Paragraph::clone(own)),
        );
        rows.iter_mut().for_each(|own| own.source = None);
        context.draft.replace(&at.path, at.offset..at.offset + 1, "", None);
        context
            .draft
            .insert_paragraphs(&at, rows)
            .map_err(CommandError::Refused)
    }
}

/// 문단들을 줄 바꿈으로 이은 하나
fn joined(paragraphs: &[Arc<Paragraph>], blank: &Paragraph) -> Paragraph {
    let mut own = paragraphs.iter();
    let mut out = own.next().map_or_else(|| blank.clone(), |own| Paragraph::clone(own));
    for next in own {
        out.insert_text(out.len(), "\n", None);
        out.append(next);
    }
    out
}

/// 문자열을 표로
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FromText {
    /// 표로 만들 첫 문단. 문단 전체를 쓰므로 글자 자리는 보지 않는다.
    from: Address,
    /// 표로 만들 마지막 문단
    to: Address,
    /// 칸을 나누는 글자. 적지 않으면 탭이다.
    #[serde(default = "tab")]
    separator: Separator,
}

impl Command for FromText {
    const ID: &'static str = "table.from_text";
    const TITLE: &'static str = "문자열을 표로";
    const DESCRIPTION: &'static str =
        "문단들을 표로 바꾼다. 문단 하나가 표의 한 줄이 되고, 나누는 글자마다 칸이 바뀐다. 글의 모양은 남는다.";
    const EXAMPLE: &'static str = r#"{"from": "s1/p2", "to": "s1/p3", "separator": " "}"#;
    const FAILURES: &'static [&'static str] = &[
        "누름틀이나 형광펜처럼 시작과 끝이 있는 것이 든 문단이면 실패한다.",
        "범위의 가운데에서 구역이나 단이 새로 시작하면 실패한다.",
        "`from`이 `to`보다 뒤면 실패한다.",
    ];

    fn run(self, context: &mut Context<'_>) -> Result<Position, CommandError> {
        let range = context.range(&whole(&self.from), &whole(&self.to))?;
        let (first, last) = (range.start.path.index(), range.end.path.index());
        let mut rows = vec![];
        let mut settings = 0;
        for index in first..=last {
            let path = range.start.path.with_index(index);
            let Some(own) = context.draft.paragraph(&path) else {
                continue;
            };
            let start = own.text_start();
            if index > first && start > 0 {
                let address = Address::of(&context.draft.document, &path);
                return Err(CommandError::Refused(format!(
                    "{address}: 여기서 구역이나 단이 새로 시작해 한 표로 만들 수 없다. 그 앞과 뒤를 따로 바꾼다"
                )));
            }
            if crosses_field(own) {
                let address = Address::of(&context.draft.document, &path);
                return Err(CommandError::Refused(format!(
                    "{address}: 여기에 누름틀이나 형광펜처럼 시작과 끝이 있는 것이 있어 칸으로 나눌 수 없다"
                )));
            }
            settings = if index == first { start } else { settings };
            rows.push(cells_of(own, start, self.separator.0));
        }
        let columns = rows.iter().map(Vec::len).max().unwrap_or(1);
        if columns > usize::from(Table::MOST_COLUMNS) || rows.len() > usize::from(Table::MOST_ROWS) {
            return Err(CommandError::Refused(format!(
                "{}줄 {columns}칸이 된다. 표는 {}줄 {}칸까지다. `separator`가 맞는지 확인한다",
                rows.len(),
                Table::MOST_ROWS,
                Table::MOST_COLUMNS
            )));
        }
        let path = range.start.path.clone();
        let control = new_table(context, &path, rows, columns)?;
        for index in (first + 1..=last).rev() {
            context.draft.remove(&path.with_index(index));
        }
        let length = context.draft.paragraph(&path).map_or(0, |own| own.len());
        context.draft.replace(&path, settings..length, "", None);
        let at = Position { path, offset: settings };
        context
            .draft
            .insert_control(&at, control)
            .map_err(CommandError::Refused)?;
        Ok(first_of(&at, 0))
    }
}

fn whole(address: &Address) -> Address {
    let mut own = address.clone();
    own.offset = None;
    own
}

fn crosses_field(own: &Paragraph) -> bool {
    let paired = |inline: &Inline| matches!(inline, Inline::Control(control) if control.pair.is_some() || matches!(control.kind, ControlKind::FieldBegin | ControlKind::FieldEnd));
    own.inlines().iter().any(paired)
}

/// 문단을 나누는 글자마다 잘라 칸의 글로
fn cells_of(own: &Paragraph, start: usize, separator: char) -> Vec<Content<'static>> {
    let mut rest = own.clone();
    rest.source = None;
    rest.breaks = Default::default();
    rest.remove(0..start);
    let mut code = [0; 2];
    let separator: &[u16] = match separator {
        '\t' => &[TAB],
        '\n' => &[LINE_BREAK],
        other => other.encode_utf16(&mut code),
    };
    let mut out = vec![];
    while let Some(at) = rest.units().windows(separator.len()).position(|own| own == separator) {
        let mut tail = rest.split_off(at);
        tail.remove(0..separator.len());
        out.push(Content::Paragraphs(vec![Arc::new(rest)]));
        rest = tail;
    }
    out.push(Content::Paragraphs(vec![Arc::new(rest)]));
    out
}
