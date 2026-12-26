//! 문단, 표의 칸, 개체를 주소와 함께 적는다.

use super::{Part, View, addressable_text, cut, laid_out::Whereabouts, length, scope::Found, word};
use crate::{
    address::{Address, ObjectAddress},
    fields::FieldEntry,
    queries::Heading,
    registry::CommandError,
};
use doocom_model::{
    document::Document,
    frame::Extent,
    object::Object,
    paragraph::{Control, ControlKind, ListRole, OBJECT, Paragraph},
    position::{ParagraphPath, Position},
    style::StyleKind,
};
use serde_json::{Map, Value, json};
use std::{collections::HashMap, ops::Range, sync::Arc};

/// 칸이나 글상자의 글을 여기까지만 보여 준다. 나머지는 `--at`으로 읽는다.
const LONGEST: usize = 300;

pub struct Looking<'a> {
    pub document: &'a Document,
    pub part: Part,
    pub places: Whereabouts,
    pub within: Found,
    pub view: &'a View,
}

impl Looking<'_> {
    fn paragraphs(&self) -> impl Iterator<Item = (ParagraphPath, &Arc<Paragraph>)> {
        self.document.every_paragraph()
    }

    fn has_words(&self, paragraph: &Paragraph) -> bool {
        self.view.has_words(&paragraph.plain_text())
    }

    pub fn chosen_paragraphs(&self) -> impl Iterator<Item = (ParagraphPath, &Arc<Paragraph>)> {
        self.paragraphs().filter(|(path, own)| {
            self.within.holds(path) && self.has_words(own) && self.view.shows(self.places.of_paragraph(path))
        })
    }

    /// 볼 범위에 든 문단들에서 이번에 보일 것과, 모두의 수와, 이어 읽을 곳
    #[allow(clippy::type_complexity)]
    pub fn shown_paragraphs(
        &self,
    ) -> Result<(Vec<(ParagraphPath, &Arc<Paragraph>)>, usize, Option<String>), CommandError> {
        cut(
            self.chosen_paragraphs().collect(),
            |(path, _)| Address::of(self.document, path).to_string(),
            self.view,
            self.part,
        )
    }

    pub fn text(&self) -> Result<Value, CommandError> {
        let found: Vec<&Arc<Paragraph>> = match self.view.query {
            Some(_) => self.chosen_paragraphs().map(|(_, own)| own).collect(),
            None => vec![],
        };
        let (shown, total, next) = self.shown_paragraphs()?;
        let address = |path: &ParagraphPath| Address::of(self.document, path);
        let shown = shown.into_iter().map(|(path, own)| {
            let style = self.document.styles.named.get(own.style.0 as usize);
            let mut out = json!({
                "at": address(&path),
                "page": self.places.of_paragraph(&path).first(),
                "style": style.map(|own| &own.name),
                "text": addressable_text(own),
            });
            if let Some(query) = &self.view.query {
                let at = |offset| {
                    let path = path.clone();
                    Address::at(self.document, &Position { path, offset })
                };
                let places = places_of(own, query).into_iter();
                out["matches"] = places
                    .map(|own| json!({ "from": at(own.start), "to": at(own.end) }))
                    .collect();
            }
            out
        });
        let mut out = json!({ "total": total, "next": next });
        if let Some(query) = &self.view.query {
            out["matches"] = json!(found.iter().map(|own| places_of(own, query).len()).sum::<usize>());
        }
        out["paragraphs"] = shown.collect();
        Ok(out)
    }

    pub fn outline(&self, headings: Vec<Heading>, read: &mut Vec<ParagraphPath>) -> Result<Value, CommandError> {
        let empty = headings.is_empty();
        let shown = headings.into_iter().filter_map(|mut own| {
            let path = own.at.resolve(self.document).ok()?;
            let pages = self.places.of_paragraph(&path);
            own.page = pages.first().copied();
            let shown = self.within.holds(&path) && self.view.has_words(&own.text) && self.view.shows(pages);
            shown.then_some(own)
        });
        let (shown, total, next) = cut(shown.collect(), |own| own.at.to_string(), self.view, self.part)?;
        read.extend(shown.iter().filter_map(|own| own.at.resolve(self.document).ok()));
        let mut out = json!({ "total": total, "next": next, "headings": shown });
        if empty {
            out["note"] = json!(
                "개요로 표시한 문단이 없다. 제목이 있어도 모양만 바꾼 글이면 여기 나오지 않는다. --part text --query로 찾는다"
            );
        }
        Ok(out)
    }

    pub fn tables(&self) -> Result<Value, CommandError> {
        let mut cells = vec![];
        for (path, paragraph) in self.paragraphs() {
            for (offset, control) in paragraph.controls().filter(|(_, own)| own.kind == ControlKind::Table) {
                let owner = Position {
                    path: path.clone(),
                    offset,
                };
                let lists = control.lists.iter().enumerate();
                for (list, own) in lists.filter(|(_, own)| own.role != ListRole::Caption) {
                    let first = ParagraphPath::inside(&owner, list, 0);
                    let within = self.within.holds(&first) || self.within.holds_object(&owner);
                    if within
                        && own.paragraphs.iter().any(|own| self.has_words(own))
                        && self.view.shows(self.places.of_paragraph(&first))
                    {
                        cells.push((owner.clone(), control, list, first));
                    }
                }
            }
        }
        let address = |path: &ParagraphPath| Address::of(self.document, path);
        let (cells, total, next) = cut(
            cells,
            |(_, _, _, first)| address(first).to_string(),
            self.view,
            self.part,
        )?;
        let mut tables: Vec<(Position, Map<String, Value>, Vec<Value>)> = vec![];
        for (owner, control, list, first) in cells {
            if tables.last().is_none_or(|(last, _, _)| *last != owner) {
                tables.push((owner.clone(), self.table(&owner, control), vec![]));
            }
            let paragraphs = &control.lists[list].paragraphs;
            let mut cell = json!({ "at": address(&first) });
            say_text(&mut cell, "text", paragraphs);
            if paragraphs.len() > 1 {
                cell["paragraphs"] = json!(paragraphs.len());
            }
            if let Some(own) = control.table.as_deref().and_then(|table| table.cells.get(list)) {
                for (name, span) in [("rows", own.row_span), ("columns", own.column_span)] {
                    if span > 1 {
                        cell[name] = json!(span);
                    }
                }
            }
            if let Some((_, _, cells)) = tables.last_mut() {
                cells.push(cell);
            }
        }
        let tables = tables.into_iter().map(|(_, mut table, cells)| {
            table.insert("cells".into(), cells.into());
            Value::Object(table)
        });
        Ok(json!({ "total": total, "next": next, "tables": tables.collect::<Vec<_>>() }))
    }

    /// 칸을 뺀 표의 틀
    fn table(&self, owner: &Position, control: &Control) -> Map<String, Value> {
        let mut out = Map::new();
        let size = control.table.as_deref();
        out.insert("table".into(), json!(ObjectAddress::of(self.document, owner)));
        out.insert("page".into(), json!(self.places.of_object(owner).first()));
        out.insert("rows".into(), json!(size.map(|own| own.rows)));
        out.insert("columns".into(), json!(size.map(|own| own.columns)));
        if let Some(caption) = caption(control) {
            out.insert("caption".into(), caption);
        }
        out
    }

    pub fn objects(&self, read: &mut Vec<ParagraphPath>) -> Result<Value, CommandError> {
        let mut found = vec![];
        for (path, paragraph) in self.paragraphs() {
            let own = |(offset, control)| {
                let at = Position {
                    path: path.clone(),
                    offset,
                };
                Some((ObjectAddress::of(self.document, &at)?, at, control))
            };
            let is_object = |control: &Control| matches!(control.kind, ControlKind::Shape | ControlKind::Equation);
            let own = paragraph.controls().filter(|(_, own)| is_object(own)).filter_map(own);
            found.extend(
                own.filter(|(_, at, _)| self.within.holds_object(at) && self.view.shows(self.places.of_object(at))),
            );
        }
        let (found, total, next) = cut(found, |(address, _, _)| address.to_string(), self.view, self.part)?;
        // 글상자와 캡션의 글이 함께 간다. 길어서 잘린 뒤의 문단은 가지 않는다.
        for (_, at, control) in &found {
            let mut left = LONGEST;
            for (list, own) in control.lists.iter().enumerate() {
                let mut own_left = LONGEST;
                let left = match own.role {
                    ListRole::Caption => &mut own_left,
                    _ => &mut left,
                };
                for (index, own) in own.paragraphs.iter().enumerate() {
                    if *left == 0 {
                        break;
                    }
                    read.push(ParagraphPath::inside(at, list, index));
                    *left = left.saturating_sub(addressable_text(own).chars().count() + 1);
                }
            }
        }
        let found = found.into_iter().map(|(address, at, control)| {
            let frame = control.frame.as_deref();
            let size = |own: Option<Extent>| match own {
                Some(Extent::Length(own)) => json!(length(own)),
                Some(Extent::Share { share, .. }) => json!(format!("{}%", f64::from(share) / 100.0)),
                None => Value::Null,
            };
            let mut out = json!({
                "object": address,
                "kind": word(control),
                "page": self.places.of_object(&at).first(),
                "width": size(frame.map(|own| own.width)),
                "height": size(frame.map(|own| own.height)),
                "as_character": frame.map(|own| own.as_character),
            });
            if let Some(Object::Equation(own)) = control.object.as_deref() {
                out["script"] = json!(own.script);
            }
            let inside = control.lists.iter().filter(|own| own.role != ListRole::Caption);
            let inside: Vec<_> = inside.flat_map(|own| own.paragraphs.iter().cloned()).collect();
            if !inside.is_empty() {
                say_text(&mut out, "text", &inside);
            }
            if let Some(caption) = caption(control) {
                out["caption"] = caption;
            }
            out
        });
        Ok(json!({ "total": total, "next": next, "objects": found.collect::<Vec<_>>() }))
    }

    /// 말은 이름, 값, 안내문, 링크의 주소, 메모의 글에서 찾는다.
    pub fn fields(&self, read: &mut Vec<ParagraphPath>) -> Result<Value, CommandError> {
        let every = crate::fields::every(self.document).into_iter().map(|own| {
            let path = own.place.start().path;
            (
                path,
                own.entry(self.document),
                own.around(self.document),
                own.holds(self.document),
            )
        });
        let shown = every.filter(|(path, own, _, _)| {
            let words = [
                Some(&own.name),
                Some(&own.text),
                own.guide.as_ref(),
                own.target.as_ref(),
                own.comment.as_ref(),
            ];
            self.within.holds(path)
                && self.view.shows(self.places.of_paragraph(path))
                && words.into_iter().flatten().any(|own| self.view.has_words(own))
        });
        // 한 칸에 필드가 여럿이면 주소가 같을 수 있어 순번까지 붙인다.
        type Shown = (ParagraphPath, FieldEntry, Option<(String, String)>, Vec<ParagraphPath>);
        let key = |(_, own, _, _): &Shown| format!("{}#{}", own.at, own.number);
        let (shown, total, next) = cut(shown.collect(), key, self.view, self.part)?;
        read.extend(shown.iter().flat_map(|(_, _, _, holds)| holds.iter().cloned()));
        let shown = shown.into_iter().map(|(path, own, around, _)| {
            let mut out = json!(own);
            if let Some((before, after)) = around {
                (out["before"], out["after"]) = (json!(before), json!(after));
            }
            out["page"] = json!(self.places.of_paragraph(&path).first());
            out
        });
        Ok(json!({ "total": total, "next": next, "fields": shown.collect::<Vec<_>>() }))
    }

    pub fn styles(&self) -> Result<Value, CommandError> {
        let mut used: HashMap<usize, usize> = HashMap::new();
        for (_, own) in self.paragraphs() {
            *used.entry(own.style.0 as usize).or_default() += 1;
        }
        let named = self.document.styles.named.iter().enumerate();
        let named = named.filter(|(_, own)| self.view.has_words(&own.name));
        let (named, total, next) = cut(
            named.collect(),
            |(index, _)| (index + 1).to_string(),
            self.view,
            self.part,
        )?;
        let named = named.into_iter().map(|(index, own)| {
            let shape = self.document.styles.char_shape(own.char_shape);
            let is_paragraph = own.kind == StyleKind::Paragraph;
            json!({
                "name": own.name,
                "kind": if is_paragraph { "paragraph" } else { "character" },
                "paragraphs": is_paragraph.then(|| used.get(&index).copied().unwrap_or(0)),
                "size": shape.map(|own| length(own.size)),
                "bold": shape.map(|own| own.bold),
            })
        });
        Ok(json!({ "total": total, "next": next, "styles": named.collect::<Vec<_>>() }))
    }
}

/// 문단에서 `query`가 나오는 자리들. 겹치지 않게 앞에서부터다. 보이지 않는 것이 낀 말도 찾는 것은 `has_words`와 같다.
fn places_of(own: &Paragraph, query: &str) -> Vec<Range<usize>> {
    let letters: Vec<usize> = (0..own.len()).filter(|at| own.units()[*at] != OBJECT).collect();
    let text: Vec<u16> = letters.iter().map(|at| own.units()[*at]).collect();
    let wanted: Vec<u16> = query.encode_utf16().collect();
    let mut out = vec![];
    let mut from = 0;
    while !wanted.is_empty() && from + wanted.len() <= text.len() {
        if text[from..].starts_with(&wanted) {
            out.push(letters[from]..letters[from + wanted.len() - 1] + 1);
            from += wanted.len();
        } else {
            from += 1;
        }
    }
    out
}

/// 문단들의 글을 줄바꿈으로 이어 적는다. 길면 자르고, 잘랐다고 적는다.
pub fn say_text(out: &mut Value, name: &str, paragraphs: &[Arc<Paragraph>]) {
    let whole: Vec<String> = paragraphs.iter().map(|own| addressable_text(own)).collect();
    let whole = whole.join("\n");
    let end = whole.char_indices().nth(LONGEST).map(|(at, _)| at);
    out[name] = json!(end.map_or(&whole[..], |end| &whole[..end]));
    if end.is_some() {
        out["cut"] = json!(true);
    }
}

/// 캡션의 글. 저절로 매기는 번호는 U+FFFC로 남는다.
fn caption(control: &Control) -> Option<Value> {
    let own = control.lists.iter().find(|own| own.role == ListRole::Caption)?;
    let mut out = json!({});
    say_text(&mut out, "text", &own.paragraphs);
    Some(out["text"].take())
}
