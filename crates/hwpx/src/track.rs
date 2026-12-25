//! 변경 추적의 기록과 만든 이. `header.xml`의 `refList` 끝에 있고, 본문의 표시가 번호로 가리킨다.

use crate::{
    ReadError, WriteError,
    header::bit,
    xml::{Attributes, Element, Writer, parse, with_attribute},
};
use doocom_model::{
    mark::{ChangeKind, TrackedChange},
    style::{CharShapeId, ParaShapeId},
};

const INSERTED: &str = "Insert";
const DELETED: &str = "Delete";
const CHAR_SHAPE: &str = "CharShape";
const PARA_SHAPE: &str = "ParaShape";
const CHANGES: &str = "trackChanges";
const AUTHORS: &str = "trackChangeAuthors";

/// 문서의 변경 기록들. 저장하면서 새 기록을 뒤에 더한다.
#[derive(Clone, Debug, Default)]
pub struct Tracking {
    changes: Vec<(u32, TrackedChange)>,
    authors: Vec<(u32, String)>,
    /// 원본에 있던 수
    known: (usize, usize),
}

impl Tracking {
    pub fn read(head: &Element) -> Tracking {
        let table = |name: &str| {
            let lists = head.child("refList").and_then(|own| own.child(name));
            lists.into_iter().flat_map(Element::elements).collect::<Vec<_>>()
        };
        let authors = table(AUTHORS).into_iter();
        let authors = authors.map(|own| (own.number("id"), own.attribute("name").unwrap_or_default().to_owned()));
        let authors: Vec<(u32, String)> = authors.collect();
        let author = |id: u32| authors.iter().find(|(own, _)| *own == id);
        let change = |own: &Element| {
            let kind = match own.attribute("type")? {
                INSERTED => ChangeKind::Inserted,
                DELETED => ChangeKind::Deleted,
                CHAR_SHAPE => ChangeKind::CharShape(CharShapeId(own.number("charshapeID"))),
                PARA_SHAPE => ChangeKind::ParaShape(ParaShapeId(own.number("parashapeID"))),
                _ => return None,
            };
            let own = TrackedChange {
                kind,
                author: author(own.number("authorID")).map_or(String::new(), |(_, name)| name.clone()),
                at: own.attribute("date").and_then(|own| own.parse().ok()),
                hidden: own.flag("hide"),
                covers_break: false,
            };
            Some(own)
        };
        let changes = table(CHANGES).into_iter();
        let changes: Vec<_> = changes
            .filter_map(|own| Some((own.number("id"), change(own)?)))
            .collect();
        Tracking {
            known: (changes.len(), authors.len()),
            changes,
            authors,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn get(&self, id: u32) -> Option<TrackedChange> {
        self.changes
            .iter()
            .find(|(own, _)| *own == id)
            .map(|(_, own)| own.clone())
    }

    /// 이 변경을 가리키는 번호. 같은 기록이 없으면 더한다.
    pub fn id(&mut self, own: &TrackedChange) -> u32 {
        fn next<T>(table: &[(u32, T)]) -> u32 {
            table.iter().map(|(id, _)| *id).max().unwrap_or(0).saturating_add(1)
        }
        let own = TrackedChange {
            covers_break: false,
            ..own.clone()
        };
        if let Some((id, _)) = self.changes.iter().find(|(_, known)| *known == own) {
            return *id;
        }
        if !self.authors.iter().any(|(_, name)| *name == own.author) {
            self.authors.push((next(&self.authors), own.author.clone()));
        }
        let id = next(&self.changes);
        self.changes.push((id, own));
        id
    }

    pub fn has_added(&self) -> bool {
        self.changes.len() > self.known.0
    }

    /// 새 기록을 더한 `header.xml`
    pub fn add_to(&self, header: &str, limit: &mut usize) -> Result<String, WriteError> {
        let unreadable = |error: ReadError| WriteError::Package(error.to_string());
        let write_change = |writer: &mut Writer, (id, own): &(u32, TrackedChange)| {
            let (kind, shape) = match own.kind {
                ChangeKind::Inserted => (INSERTED, None),
                ChangeKind::Deleted => (DELETED, None),
                ChangeKind::CharShape(shape) => (CHAR_SHAPE, Some(("charshapeID", shape.0))),
                ChangeKind::ParaShape(shape) => (PARA_SHAPE, Some(("parashapeID", shape.0))),
            };
            let author = self.authors.iter().find(|(_, name)| *name == own.author);
            let (author, hidden) = (author.map_or(0, |(id, _)| *id), bit(own.hidden));
            let date = own.at.map_or(String::new(), |at| at.to_string());
            let shape = shape.iter().map(|(name, id)| (*name, id as &dyn std::fmt::Display));
            let attributes: Attributes<'_> = &[
                ("type", &kind),
                ("date", &date),
                ("authorID", &author),
                ("hide", &hidden),
                ("id", id),
            ];
            writer.leaf(
                "hh:trackChange",
                &attributes.iter().copied().chain(shape).collect::<Vec<_>>(),
            );
        };
        let write_author = |writer: &mut Writer, (id, name): &(u32, String)| {
            writer.leaf("hh:trackChangeAuthor", &[("name", name), ("mark", &1), ("id", id)]);
        };
        let header = with_items(header, CHANGES, &self.changes[self.known.0..], write_change, limit);
        let header = header.map_err(unreadable)?;
        let authors = &self.authors[self.known.1..];
        with_items(&header, AUTHORS, authors, write_author, limit).map_err(unreadable)
    }
}

/// `refList` 안의 표 `name`의 끝에 `items`를 더한다. 표가 없으면 `refList`의 끝에 만든다.
fn with_items<T>(
    header: &str,
    name: &str,
    items: &[T],
    write: impl Fn(&mut Writer, &T),
    limit: &mut usize,
) -> Result<String, ReadError> {
    if items.is_empty() {
        return Ok(header.to_owned());
    }
    let head = parse("header.xml", header, limit)?;
    let lists = head.child("refList");
    let lists = lists.ok_or_else(|| ReadError::Damaged("header.xml: 모양 표가 없다".into()))?;
    let mut writer = Writer { out: String::new() };
    let end_of = |own: &Element| own.open.end + header[own.open.end..own.range.end].rfind("</").unwrap_or(0);
    let table = lists.child(name).filter(|own| own.open != own.range);
    let Some(table) = table else {
        writer.element(&format!("hh:{name}"), &[("itemCnt", &items.len())], |writer| {
            items.iter().for_each(|own| write(writer, own));
        });
        let end = end_of(lists);
        return Ok(format!("{}{}{}", &header[..end], writer.out, &header[end..]));
    };
    items.iter().for_each(|own| write(&mut writer, own));
    let count = (table.elements().count() + items.len()).to_string();
    let open = with_attribute(&header[table.open.clone()], "itemCnt", &count);
    let end = end_of(table);
    Ok(format!(
        "{}{open}{}{}{}",
        &header[..table.open.start],
        &header[table.open.end..end],
        writer.out,
        &header[end..]
    ))
}
