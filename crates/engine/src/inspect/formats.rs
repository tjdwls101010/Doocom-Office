//! 문단과 글자와 칸과 용지의 모양을 명령에 줄 수 있는 꼴로 적는다.

use super::{
    addressable,
    contents::{Looking, say_text},
};
use crate::{
    address::{Address, CellRange, ObjectAddress},
    cmd::page::PageFormat,
    edit::Part,
    format::{char::CharFormat, json},
    formats::{Formats, ListFormat},
    registry::CommandError,
    session::Session,
};
use doocom_model::{
    document::Document,
    paragraph::{ListRole, Paragraph},
    position::{ParagraphPath, Position},
    style::Script,
};
use serde_json::{Map, Value, json};
use std::{collections::BTreeSet, ops::Range, sync::Arc};

/// 구간의 글은 여기까지만 적는다. 어디까지인지는 구간의 주소가 말한다.
const LONGEST_RUN: usize = 40;

impl Looking<'_> {
    pub fn formats(&self, session: &Session) -> Result<Value, CommandError> {
        let (shown, total, next) = self.shown_paragraphs()?;
        let shown = shown.into_iter().map(|(path, own)| {
            let mut out = paragraph(self.document, &path, own);
            if path.is_body() && path.index() == 0 {
                out["page"] = json(&PageFormat::of(&self.document.sections[path.section()]));
            }
            if let Some(cell) = cell(session, &path) {
                out["cell"] = cell?;
            }
            Ok(out)
        });
        let shown: Result<Vec<Value>, CommandError> = shown.collect();
        Ok(json!({ "total": total, "next": next, "paragraphs": shown? }))
    }
}

/// 문단 하나. 문단 안에서 모두 같은 글자 모양은 `char`에 한 번만 적고, 섞인 것만 구간마다 적는다.
fn paragraph(document: &Document, path: &ParagraphPath, own: &Arc<Paragraph>) -> Value {
    let range = own.text_start()..own.len();
    let formats = Formats::of(
        document,
        &[Part {
            path: path.clone(),
            range: range.clone(),
            to_end: true,
        }],
    );
    // `font.hangul`만 섞였어도 `font`를 통째로 구간에 적는다. 구간의 것을 문단의 것에 얹기만 하면 온전해야 한다.
    let mixed: BTreeSet<&str> = formats
        .char_mixed
        .iter()
        .filter_map(|own| own.split('.').next())
        .collect();
    let mut char = brief(formats.char);
    if let Some(char) = char.as_object_mut() {
        char.retain(|name, _| !mixed.contains(&name[..]));
    }
    let mut out = json!({ "at": Address::of(document, path), "style": formats.style });
    say_text(&mut out, "text", std::slice::from_ref(own));
    out["para"] = formats.para;
    if let Some(list) = formats.list.filter(|own| *own != ListFormat::None) {
        out["list"] = json!(list);
    }
    out["char"] = char;
    if !mixed.is_empty() {
        out["runs"] = runs(document, path, own, range, &mixed);
    }
    out
}

/// 언어 칸마다 있는 값이 모두 같으면 하나로 적는다. 명령은 하나만 적은 것을 모든 칸에 쓴다.
pub fn brief(mut char: Value) -> Value {
    for own in char.as_object_mut().into_iter().flat_map(Map::values_mut) {
        let slots = own
            .as_object()
            .filter(|own| own.len() == Script::ALL.len() && own.contains_key("hangul"));
        let first = slots.and_then(|own| {
            own.values()
                .next()
                .filter(|first| own.values().all(|own| own == *first))
        });
        if let Some(first) = first.cloned() {
            *own = first;
        }
    }
    char
}

fn runs(
    document: &Document,
    path: &ParagraphPath,
    own: &Paragraph,
    range: Range<usize>,
    mixed: &BTreeSet<&str>,
) -> Value {
    let mut runs: Vec<(Range<usize>, Map<String, Value>)> = vec![];
    for (range, id) in own.shapes_in(range) {
        let shape = document.styles.char_shape(id).cloned().unwrap_or_default();
        let Value::Object(mut char) = brief(json(&CharFormat::of(&shape, &document.styles))) else {
            continue;
        };
        char.retain(|name, _| mixed.contains(&name[..]));
        match runs.last_mut().filter(|(_, last)| *last == char) {
            Some((last, _)) => last.end = range.end,
            None => runs.push((range, char)),
        }
    }
    let at = |offset| {
        let path = path.clone();
        Address::at(document, &Position { path, offset })
    };
    let runs = runs.into_iter().map(|(range, char)| {
        let text = addressable(&own.units()[range.clone()]);
        let text: String = text.chars().take(LONGEST_RUN).collect();
        json!({ "from": at(range.start), "to": at(range.end), "text": text, "char": char })
    });
    runs.collect()
}

/// 칸의 첫 문단이면 그 칸의 속성과 네 변의 선
fn cell(session: &Session, path: &ParagraphPath) -> Option<Result<Value, CommandError>> {
    let document = session.document();
    let (owner, list) = path.owner().filter(|_| path.index() == 0)?;
    let holder = document.paragraph(&owner.path)?;
    let (_, control) = holder.controls().find(|(at, _)| *at == owner.offset)?;
    control.lists.get(list).filter(|own| own.role != ListRole::Caption)?;
    let own = control.table.as_deref()?.cells.get(list)?;
    let corner = (usize::from(own.row), usize::from(own.column));
    let cells = CellRange {
        first: corner,
        last: corner,
    };
    let table = ObjectAddress::of(document, &owner)?;
    let formats = session.cell_formats(&table, Some(cells));
    Some(formats.map(|own| {
        let sides = ["left", "right", "top", "bottom"];
        let border = sides.map(|side| (side.to_owned(), own.cells[side].clone()));
        json!({
            "table": table,
            "cells": cells,
            "set": own.settable().cells,
            "border": Map::from_iter(border),
        })
    }))
}
