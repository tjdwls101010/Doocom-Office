//! 바뀐 모양 표를 원본 `header.xml`에 고쳐 넣는다. 바뀐 항목만 새로 쓰고, 그 안에서도 뜻이 그대로인 속성과 자식 요소, 우리가 모르는 것은 원본 글자째 둔다.

use super::{
    FONT_LANGUAGES, ResourceNames, all, border_fill, char_shape, list, numbered_from_one, para_shape,
    with_explicit_borders, write_named,
};
use crate::{
    ReadError,
    xml::{Element, Writer, escape_attribute, parse, with_attribute},
};
use doocom_model::style::{FontFace, Styles};
use std::{collections::HashSet, ops::Range};

/// 새로 쓰는 조각의 접두사. 한글은 모두 뿌리에 선언하지만 다른 프로그램은 쓰는 것만 선언하기도 한다.
const NAMESPACES: [(&str, &str); 3] = [
    ("hh", "http://www.hancom.co.kr/hwpml/2011/head"),
    ("hc", "http://www.hancom.co.kr/hwpml/2011/core"),
    ("hp", "http://www.hancom.co.kr/hwpml/2011/paragraph"),
];

/// `refList` 안에서 표가 놓이는 차례
const TABLES: [&str; 8] = [
    "fontfaces",
    "borderFills",
    "charProperties",
    "tabProperties",
    "numberings",
    "bullets",
    "paraProperties",
    "styles",
];

/// 모양 표와 그 항목의 이름, 그리고 항목을 번호로 가리키는 속성들
const REFERENCES: [(&str, &str, &[&str]); 7] = [
    ("borderFills", "borderFill", &["borderFillIDRef"]),
    ("charProperties", "charPr", &["charPrIDRef"]),
    ("tabProperties", "tabPr", &["tabPrIDRef"]),
    // 문단 모양이 문단 머리(`heading`)에서 가리키는 것은 갈래까지 보아야 해서 따로 센다.
    ("numberings", "numbering", &["outlineShapeIDRef"]),
    ("bullets", "bullet", &[]),
    ("paraProperties", "paraPr", &["paraPrIDRef"]),
    ("styles", "style", &["styleIDRef", "nextStyleIDRef", "charStyleIDRef"]),
];

/// 글자 모양이 글꼴을 가리키는 속성. `FONT_LANGUAGES`의 차례다.
const FONT_REFERENCES: [&str; 7] = ["hangul", "latin", "hanja", "japanese", "other", "symbol", "user"];

/// 모양 표의 이름과 번호. 글꼴의 표는 언어의 이름이다.
pub type Unlisted = HashSet<(&'static str, usize)>;

/// `texts`가 가리키는데 `header`에는 없는 항목들. 번호를 건너뛴 파일을 읽으면 그 자리를 빈 값으로 채우므로, 명령이 그 자리를 골라 쓰면 파일에 없는 항목을 가리키게 된다.
pub fn unlisted<'a>(header: &Element, texts: impl IntoIterator<Item = &'a str>) -> Unlisted {
    let lists = header.child("refList");
    let tables = REFERENCES.map(|(container, item, names)| {
        let own = lists.and_then(|lists| lists.child(container));
        (container, ids_of(own, item), names)
    });
    let mut out = Unlisted::new();
    for text in texts {
        for (container, ids, names) in &tables {
            for name in *names {
                let name = format!(" {name}=\"");
                let used = text.split(&name).skip(1);
                let used = used.filter_map(|rest| rest.split('"').next()?.parse().ok());
                out.extend(used.filter(|id| !ids.contains(id)).map(|id| (*container, id)));
            }
        }
    }
    out
}

/// 표의 항목들에 적힌 번호. 번호가 없으면 차례다.
fn ids_of(table: Option<&Element>, item: &str) -> HashSet<usize> {
    let items = table
        .into_iter()
        .flat_map(Element::elements)
        .filter(|own| own.name == item);
    let id = |own: &Element| own.attribute("id").and_then(|id| id.parse().ok());
    items.enumerate().map(|(at, own)| id(own).unwrap_or(at)).collect()
}

/// 모양 표끼리 가리키는데 `text`에는 없는 항목들
fn unlisted_inside(text: &str) -> Result<Unlisted, ReadError> {
    let header = parse("header.xml", text, &mut usize::MAX.clone())?;
    let mut out = unlisted(&header, [text]);
    let lists = header.child("refList");
    let table = |name: &str| lists.and_then(|lists| lists.child(name));
    let (numberings, bullets) = (
        ids_of(table("numberings"), "numbering"),
        ids_of(table("bullets"), "bullet"),
    );
    let fonts = FONT_LANGUAGES.map(|language| {
        let tables = table("fontfaces").into_iter().flat_map(Element::elements);
        let own = tables.filter(|own| own.attribute("lang") == Some(language)).last();
        ids_of(own, "font")
    });
    for own in header.descendants() {
        match &own.name[..] {
            "heading" => {
                let (table, ids) = match own.attribute("type") {
                    Some("NUMBER") => ("numberings", &numberings),
                    Some("BULLET") => ("bullets", &bullets),
                    _ => continue,
                };
                let id = own.number("idRef");
                out.extend((!ids.contains(&id)).then_some((table, id)));
            }
            "fontRef" => {
                for ((name, language), ids) in FONT_REFERENCES.iter().zip(FONT_LANGUAGES).zip(&fonts) {
                    let id = own.attribute(name).and_then(|id| id.parse().ok());
                    out.extend(id.filter(|id| !ids.contains(id)).map(|id| (language, id)));
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

/// 원본의 한 자리를 새 글로 바꾼다. 빈 자리면 끼워 넣는 것이다.
type Edits = Vec<(Range<usize>, String)>;

/// 표 하나를 고치는 데 필요한 것
struct Table<'a, T> {
    /// 항목 요소의 이름과, 항목 수를 적는 속성의 이름
    item: &'a str,
    count: &'a str,
    old: Vec<(usize, &'a T)>,
    new: Vec<(usize, &'a T)>,
    write: &'a dyn Fn(&mut Writer, usize, &T),
    /// 바뀌지 않았어도 적어야 하는, 파일에 없던 번호들
    needed: HashSet<usize>,
}

/// `needed`는 본문이 새로 가리키는, 파일에 없던 항목들이다.
pub fn rewrite(
    text: &str,
    old: &Styles,
    new: &Styles,
    names: &ResourceNames,
    needed: &Unlisted,
    limit: &mut usize,
) -> Result<String, ReadError> {
    let before = unlisted_inside(text)?;
    let mut needed = needed.clone();
    // 새로 적은 모양이 다시 없던 항목을 가리킬 수 있다. 스타일이 문단 모양을, 문단 모양이 탭과 테두리와 번호를, 글자 모양이 글꼴을 가리킨다.
    loop {
        let out = rewrite_once(text, old, new, names, &needed, limit)?;
        let more = &(&unlisted_inside(&out)? - &before) - &needed;
        if more.is_empty() {
            return Ok(out);
        }
        needed.extend(more);
    }
}

fn rewrite_once(
    text: &str,
    old: &Styles,
    new: &Styles,
    names: &ResourceNames,
    needed: &Unlisted,
    limit: &mut usize,
) -> Result<String, ReadError> {
    // 고치지 않은 항목이 달라 보이지 않게 둘 다 바꾼다.
    let (old, new) = (&*with_explicit_borders(old), &*with_explicit_borders(new));
    let head = parse("header.xml", text, limit)?;
    let lists = head
        .child("refList")
        .ok_or_else(|| ReadError::Damaged("header.xml: 모양 표가 없다".into()))?;
    let mut edits = Edits::new();
    fonts(text, lists, old, new, needed, &mut edits)?;
    macro_rules! table {
        ($container:expr, $item:expr, $entries:path, $field:ident, $write:expr) => {
            let table = Table {
                item: $item,
                count: "itemCnt",
                old: $entries(&old.$field),
                new: $entries(&new.$field),
                write: &$write,
                needed: ids_in(needed, $container),
            };
            match lists.child($container) {
                Some(container) => table.edit(text, container, &mut edits)?,
                None if !table.new.is_empty() => {
                    let place = place_of(lists, $container);
                    edits.push((place..place, table.whole(&format!("hh:{}", $container), &[])));
                }
                None => {}
            }
        };
    }
    table!(
        "borderFills",
        "borderFill",
        numbered_from_one,
        border_fills,
        |writer: &mut Writer, id, fill: &_| border_fill::write(writer, id, fill, names)
    );
    table!("charProperties", "charPr", all, char_shapes, char_shape::write);
    table!("tabProperties", "tabPr", all, tab_stops, list::write_tabs);
    table!(
        "numberings",
        "numbering",
        numbered_from_one,
        numberings,
        list::write_numbering
    );
    table!(
        "bullets",
        "bullet",
        numbered_from_one,
        bullets,
        |writer: &mut Writer, id, bullet: &_| list::write_bullet(writer, id, bullet, names)
    );
    table!("paraProperties", "paraPr", all, para_shapes, para_shape::write);
    table!("styles", "style", all, named, write_named);

    let tag = &text[head.open.clone()];
    let declared = NAMESPACES.iter().fold(tag.to_owned(), |tag, (prefix, uri)| {
        let used = edits.iter().any(|(_, own)| own.contains(&format!("<{prefix}:")));
        let name = format!("xmlns:{prefix}");
        if used && !tag.contains(&format!("{name}=")) {
            with_attribute(&tag, &name, uri)
        } else {
            tag
        }
    });
    edits.push((head.open.clone(), declared));

    // 같은 자리에 끼울 것이 둘이면 넣은 차례대로 놓이고, 끼우기는 같은 자리에서 시작하는 바꾸기보다 앞선다.
    edits.sort_by_key(|(range, _)| (range.start, range.end));
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (range, replacement) in edits {
        out.push_str(&text[at..range.start]);
        out.push_str(&replacement);
        at = range.end;
    }
    out.push_str(&text[at..]);
    Ok(out)
}

/// `needed` 가운데 이 표의 번호들
fn ids_in(needed: &Unlisted, table: &str) -> HashSet<usize> {
    let own = needed.iter().filter(|(own, _)| *own == table);
    own.map(|(_, id)| *id).collect()
}

/// `refList` 안에서 새 표가 들어갈 자리. 차례가 뒤인 첫 표의 앞이다.
fn place_of(lists: &Element, container: &str) -> usize {
    let order = |name: &str| TABLES.iter().position(|table| *table == name);
    let next = lists.elements().find(|other| order(&other.name) > order(container));
    next.map_or_else(|| end_of(lists), |next| next.range.start)
}

/// 마지막 자식의 바로 뒤
fn end_of(element: &Element) -> usize {
    element
        .elements()
        .last()
        .map_or(element.open.end, |last| last.range.end)
}

/// 글꼴은 언어마다 표가 하나씩이다.
fn fonts(
    text: &str,
    lists: &Element,
    old: &Styles,
    new: &Styles,
    needed: &Unlisted,
    edits: &mut Edits,
) -> Result<(), ReadError> {
    let holder = lists.child("fontfaces");
    let mut added = String::new();
    let mut languages = 0;
    for (slot, language) in FONT_LANGUAGES.iter().enumerate() {
        let table: Table<'_, FontFace> = Table {
            item: "font",
            count: "fontCnt",
            old: all(&old.fonts.0[slot]),
            new: all(&new.fonts.0[slot]),
            write: &char_shape::write_font,
            needed: ids_in(needed, language),
        };
        let own = holder.and_then(|holder| {
            let mut tables = holder.elements();
            tables.find(|table| table.name == "fontface" && table.attribute("lang") == Some(language))
        });
        match own {
            Some(container) => table.edit(text, container, edits)?,
            None if !table.new.is_empty() => {
                languages += 1;
                added.push_str(&table.whole("hh:fontface", &[("lang", language)]));
            }
            None => {}
        }
    }
    if added.is_empty() {
        return Ok(());
    }
    match holder {
        Some(holder) if holder.range != holder.open => {
            let count = holder.elements().count() + languages;
            let tag = with_attribute(&text[holder.open.clone()], "itemCnt", &count.to_string());
            edits.push((holder.open.clone(), tag));
            edits.push((end_of(holder)..end_of(holder), added));
        }
        _ => {
            let place = place_of(lists, "fontfaces");
            let range = holder.map_or(place..place, |holder| holder.range.clone());
            let whole = format!(r#"<hh:fontfaces itemCnt="{languages}">{added}</hh:fontfaces>"#);
            edits.push((range, whole));
        }
    }
    Ok(())
}

impl<T: PartialEq> Table<'_, T> {
    fn text_of(&self, id: usize, value: &T) -> String {
        let mut writer = Writer { out: String::new() };
        (self.write)(&mut writer, id, value);
        writer.out
    }

    /// 표를 통째로 새로 쓴 것
    fn whole(&self, name: &str, attributes: &[(&str, &str)]) -> String {
        let count = self.new.len();
        let mut writer = Writer { out: String::new() };
        let mut all: Vec<(&str, &dyn std::fmt::Display)> = vec![];
        all.extend(
            attributes
                .iter()
                .map(|(key, value)| (*key, value as &dyn std::fmt::Display)),
        );
        all.push((self.count, &count));
        writer.element(name, &all, |writer| {
            for (id, value) in &self.new {
                (self.write)(writer, *id, value);
            }
        });
        writer.out
    }

    fn edit(&self, text: &str, container: &Element, edits: &mut Edits) -> Result<(), ReadError> {
        if self.old == self.new && self.needed.is_empty() {
            return Ok(());
        }
        let find = |table: &[(usize, &T)], id: usize| table.iter().position(|(known, _)| *known == id);
        let mut seen = HashSet::new();
        let mut places: Vec<(usize, usize)> = vec![];
        for (at, element) in container.elements().filter(|e| e.name == self.item).enumerate() {
            let id = element.attribute("id").and_then(|id| id.parse().ok()).unwrap_or(at);
            seen.insert(id);
            places.push((id, element.range.start));
            let new = find(&self.new, id).map(|at| self.new[at].1);
            let old = find(&self.old, id).map(|at| self.old[at].1);
            let replacement = match (old, new) {
                (_, None) => String::new(),
                (Some(old), Some(new)) if old == new => continue,
                (None, Some(new)) => self.text_of(id, new),
                (Some(old), Some(new)) => merge(text, element, &self.text_of(id, old), &self.text_of(id, new))?,
            };
            edits.push((element.range.clone(), replacement));
        }
        // 새 항목은 번호가 큰 첫 항목의 앞에, 없으면 끝에 놓는다.
        let mut added: Vec<(usize, String)> = vec![];
        for (id, value) in &self.new {
            // 번호를 건너뛴 자리를 채운 빈 값은 고쳤거나 쓰일 때만 적는다.
            let same = !self.needed.contains(id) && find(&self.old, *id).is_some_and(|at| self.old[at].1 == *value);
            if !seen.contains(id) && !same {
                seen.insert(*id);
                let next = places.iter().find(|(own, _)| own > id);
                let place = next.map_or_else(|| end_of(container), |(_, at)| *at);
                added.push((place, self.text_of(*id, value)));
            }
        }
        let kept = seen.iter().filter(|id| find(&self.new, **id).is_some()).count();
        let tag = with_attribute(&text[container.open.clone()], self.count, &kept.to_string());
        if container.open == container.range {
            // 자식이 없는 표
            let name = tag
                .trim_start_matches('<')
                .split([' ', '/', '>'])
                .next()
                .unwrap_or_default()
                .to_owned();
            let open = tag.trim_end_matches('>').trim_end_matches('/').trim_end();
            let added: String = added.into_iter().map(|(_, own)| own).collect();
            edits.push((container.range.clone(), format!("{open}>{added}</{name}>")));
        } else {
            edits.push((container.open.clone(), tag));
            edits.extend(added.into_iter().map(|(at, own)| (at..at, own)));
        }
        Ok(())
    }
}

/// 자식 요소를 뜻이 같은 것끼리 묶는 이름. 길이와 문단 머리와 탭은 갈래(`switch`) 안에도 밖에도 적힌다.
fn kind(child: &Element) -> &str {
    let named = |element: &Element| match element.name.as_str() {
        "margin" | "lineSpacing" => Some("margin"),
        "heading" => Some("heading"),
        "tabItem" => Some("tabItem"),
        _ => None,
    };
    let inside = || child.elements().flat_map(Element::elements).find_map(named);
    let branch = if child.name == "switch" { inside() } else { None };
    named(child).or(branch).unwrap_or(&child.name)
}

/// 자식을 종류마다 묶어, 처음 나온 차례대로
fn groups(text: &str, element: &Element) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for child in element.elements() {
        let own = &text[child.range.clone()];
        match out.iter_mut().find(|(known, _)| known == kind(child)) {
            Some((_, before)) => before.push_str(own),
            None => out.push((kind(child).to_owned(), own.to_owned())),
        }
    }
    out
}

/// 원본의 항목에서, 새로 쓴 글이 `old`와 `new`에서 다른 속성과 자식만 바꾼다.
fn merge(text: &str, raw: &Element, old: &str, new: &str) -> Result<String, ReadError> {
    let mut limit = usize::MAX;
    let (before, after) = (
        parse("header.xml", old, &mut limit)?,
        parse("header.xml", new, &mut limit)?,
    );
    let mut tag = text[raw.open.clone()].to_owned();
    for (name, value) in &after.attributes {
        if before.attribute(name) != Some(value) {
            let mut escaped = String::new();
            escape_attribute(value, &mut escaped);
            tag = with_attribute(&tag, name, &escaped);
        }
    }
    let mut children = groups(text, raw);
    let (before, after) = (groups(old, &before), groups(new, &after));
    let find = |table: &[(String, String)], kind: &str| table.iter().position(|(known, _)| known == kind);
    children.retain(|(kind, _)| find(&before, kind).is_none() || find(&after, kind).is_some());
    for (at, (kind, own)) in after.iter().enumerate() {
        if find(&before, kind).is_some_and(|at| before[at].1 == *own) {
            continue;
        }
        if let Some(known) = find(&children, kind) {
            children[known].1.clone_from(own);
            continue;
        }
        let next = after[at + 1..].iter().find_map(|(later, _)| find(&children, later));
        children.insert(next.unwrap_or(children.len()), (kind.clone(), own.clone()));
    }
    let name = tag
        .trim_start_matches('<')
        .split(|c: char| c.is_whitespace() || c == '/' || c == '>');
    let name = name.into_iter().next().unwrap_or_default().to_owned();
    let open = tag.trim_end_matches('>').trim_end_matches('/').trim_end().to_owned();
    let children: String = children.into_iter().map(|(_, own)| own).collect();
    Ok(if children.is_empty() {
        format!("{open}/>")
    } else {
        format!("{open}>{children}</{name}>")
    })
}
