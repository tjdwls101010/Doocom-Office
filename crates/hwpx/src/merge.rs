//! 바뀐 컨트롤을 원본에 고쳐 넣는다. 옛 모델로 적은 것과 새 모델로 적은 것을 견줘 다른 속성과 자식만 원본에서 바꾼다. 둘에 없는 것은 모델이 모르는 것이므로 원본 글자째 남는다.

use crate::xml::{Element, Node, escape_attribute, name_of, with_attribute, without_attribute};
use std::ops::Range;

/// 안의 문단들이 놓일 자리의 이름. 접두사가 없어서 한글의 요소와 섞이지 않는다.
pub const PLACE: &str = "p";
/// 자리에 놓을 목록의 순번과, 원본에서 그 자리에 있던 목록의 순번
pub const LIST: &str = "list";
pub const FROM: &str = "from";

/// 원본과 새로 적은 것의 글
pub struct Merge<'a> {
    pub raw: &'a str,
    pub new: &'a str,
    /// 표의 칸마다 원본에서 짝이 되는 칸의 순번. 칸을 넣거나 빼면 순번이 어긋나므로 밖에서 정해 준다.
    pub cells: &'a [Option<usize>],
}

/// 같은 부모 안에서 요소를 짝짓는 이름
#[derive(Clone, Debug, PartialEq)]
struct Key(String, String);

fn keys(elements: &[&Element]) -> Vec<Key> {
    let mut out: Vec<Key> = Vec::with_capacity(elements.len());
    let mut counts: Vec<(&str, usize)> = vec![];
    for element in elements {
        // 묶음 안의 도형은 차례와 종류가 바뀌어도 고유 번호가 같으면 같은 도형이다.
        let named = ["instid", "idRef"].iter().find_map(|name| {
            let own = element.attribute(name).filter(|own| *own != "0")?;
            Some(Key((*name).to_owned(), own.to_owned()))
        });
        let key = named.filter(|key| !out.contains(key)).unwrap_or_else(|| {
            let at = counts.iter().position(|(name, _)| *name == element.name);
            let at = at.unwrap_or_else(|| {
                counts.push((&element.name, 0));
                counts.len() - 1
            });
            counts[at].1 += 1;
            Key(element.name.clone(), counts[at].1.to_string())
        });
        out.push(key);
    }
    out
}

/// 하나씩 짝지을 자식들. `moved`면 표의 줄은 뺀다.
fn listed(parent: &Element, moved: bool) -> Vec<&Element> {
    let own = parent.elements();
    own.filter(|own| !(moved && own.name == "tr")).collect()
}

/// 표의 칸들을 줄의 차례로
fn cells(table: &Element) -> Vec<(&Element, &Element)> {
    let rows = table.elements().filter(|own| own.name == "tr");
    let cells = rows.flat_map(|row| {
        row.elements()
            .filter(|own| own.name == "tc")
            .map(move |cell| (row, cell))
    });
    cells.collect()
}

impl Merge<'_> {
    pub fn element(&self, raw: &Element, old: &Element, new: &Element) -> String {
        let written = &self.raw[raw.open.clone()];
        let tag = attributes(written, old, new);
        let tag = if old.name == new.name {
            tag
        } else {
            renamed(&tag, &new.name)
        };
        let body = self.body(raw);
        let place = |parent: &Element| {
            parent
                .child(PLACE)
                .and_then(|own| own.attribute(LIST))
                .map(str::to_owned)
        };
        let inside = match (place(old), place(new)) {
            (Some(from), Some(to)) => {
                // 다른 프로그램은 문단들의 앞뒤에서 줄을 바꾸기도 한다.
                let own = || raw.elements().filter(|own| own.name == PLACE);
                let first = own().next().map_or(body.end, |own| own.range.start);
                let last = own().last().map_or(body.end, |own| own.range.end);
                let (before, after) = (&self.raw[body.start..first], &self.raw[last..body.end]);
                format!(r#"{before}<{PLACE} {LIST}="{to}" {FROM}="{from}"/>{after}"#)
            }
            _ if raw.elements().next().is_none() && new.elements().next().is_none() => {
                if old.own_text() == new.own_text() {
                    self.raw[body].to_owned()
                } else {
                    self.inside(new)
                }
            }
            _ => self.children(raw, old, new),
        };
        if inside.is_empty() && raw.open == raw.range {
            return tag;
        }
        let name = name_of(&tag).to_owned();
        let open = tag
            .strip_suffix("/>")
            .map_or(tag.clone(), |own| format!("{}>", own.trim_end()));
        format!("{open}{inside}</{name}>")
    }

    /// 여는 태그와 닫는 태그 사이
    fn body(&self, raw: &Element) -> Range<usize> {
        if raw.open == raw.range {
            return raw.open.end..raw.open.end;
        }
        let close = self.raw[raw.range.clone()].rfind("</").unwrap_or(0);
        raw.open.end..raw.range.start + close
    }

    fn inside(&self, new: &Element) -> String {
        if new.open == new.range {
            return String::new();
        }
        let whole = &self.new[new.open.end..new.range.end];
        whole[..whole.rfind("</").unwrap_or(whole.len())].to_owned()
    }

    fn children(&self, raw: &Element, old: &Element, new: &Element) -> String {
        // 칸을 넣거나 빼거나 옮기거나 줄의 경계가 바뀐 표의 줄들은 한 덩어리로 다시 짠다.
        let same_rows = |a: &Element, b: &Element| {
            fn counts(table: &Element) -> impl Iterator<Item = usize> + '_ {
                table
                    .elements()
                    .filter(|own| own.name == "tr")
                    .map(|row| row.elements().filter(|own| own.name == "tc").count())
            }
            counts(a).eq(counts(b))
        };
        let kept = self.cells.iter().enumerate().all(|(at, from)| *from == Some(at));
        let moved = raw.name == "tbl" && !(kept && self.cells.len() == cells(raw).len() && same_rows(raw, new));
        let (olds, news) = (listed(old, moved), listed(new, moved));
        let (raw_keys, old_keys, new_keys) = (keys(&listed(raw, moved)), keys(&olds), keys(&news));
        let find = |keys: &[Key], key: &Key| keys.iter().position(|own| own == key);

        // 원본의 자식마다 그 앞의 빈칸까지 한 조각이다.
        let mut pieces: Vec<(Option<Key>, String)> = vec![];
        let mut end = raw.open.end;
        let mut rows_at = None;
        let mut names = raw_keys.into_iter();
        for own in raw.elements() {
            let gap = &self.raw[end..own.range.start];
            end = own.range.end;
            if moved && own.name == "tr" {
                rows_at.get_or_insert(pieces.len());
                continue;
            }
            let Some(key) = names.next() else { continue };
            let whole = &self.raw[own.range.clone()];
            let text = match (find(&old_keys, &key), find(&new_keys, &key)) {
                (Some(_), None) => continue,
                (None, None) => whole.to_owned(),
                (None, Some(at)) => self.new[news[at].range.clone()].to_owned(),
                // 필드의 매개변수는 명령 글에서 푼 것들이라 하나만 바꾸면 서로 어긋난다.
                (Some(before), Some(after)) if own.name == "parameters" && !same(olds[before], news[after]) => {
                    self.new[news[after].range.clone()].to_owned()
                }
                (Some(before), Some(after)) => self.element(own, olds[before], news[after]),
            };
            pieces.push((Some(key), format!("{gap}{text}")));
        }
        let tail = &self.raw[end..self.body(raw).end.max(end)];
        if moved {
            pieces.insert(rows_at.unwrap_or(pieces.len()), (None, self.rows(raw, old, new)));
        }

        // 사용자가 차례를 바꿨을 때만 원본의 차례를 버린다. 한글의 버전마다 자식의 차례가 조금씩 다르다.
        let before = old_keys.iter().filter(|key| new_keys.contains(key));
        if !before.eq(new_keys.iter().filter(|key| old_keys.contains(key))) {
            let mut last = 0;
            let ordered = pieces.into_iter().map(|piece| {
                let place = piece.0.as_ref().and_then(|key| find(&new_keys, key));
                last = place.unwrap_or(last);
                (last, piece)
            });
            let mut ordered: Vec<_> = ordered.collect();
            ordered.sort_by_key(|(at, _)| *at);
            pieces = ordered.into_iter().map(|(_, piece)| piece).collect();
        }
        let mut at = 0;
        for (key, own) in new_keys.iter().zip(&news) {
            if let Some(known) = pieces.iter().position(|(own, _)| own.as_ref() == Some(key)) {
                at = known + 1;
            } else if !find(&old_keys, key).is_some_and(|before| same(olds[before], own)) {
                // 원본에 없던 것은 바뀌었을 때만 끼워 넣는다.
                pieces.insert(at, (Some(key.clone()), self.new[own.range.clone()].to_owned()));
                at += 1;
            }
        }
        let pieces: String = pieces.into_iter().map(|(_, text)| text).collect();
        pieces + tail
    }

    fn rows(&self, raw: &Element, old: &Element, new: &Element) -> String {
        let (raw_cells, old_cells) = (cells(raw), cells(old));
        let mut out = String::new();
        let mut at = 0;
        for row in new.elements().filter(|own| own.name == "tr") {
            let mut tag = None;
            let mut inside = String::new();
            for cell in row.elements() {
                let from = self.cells.get(at).copied().flatten();
                at += 1;
                match from.and_then(|from| Some((raw_cells.get(from)?, old_cells.get(from)?))) {
                    Some(((raw_row, raw), (_, old))) => {
                        tag.get_or_insert(&self.raw[raw_row.open.clone()]);
                        inside.push_str(&self.element(raw, old, cell));
                    }
                    None => inside.push_str(&self.new[cell.range.clone()]),
                }
            }
            let own = &self.new[row.open.clone()];
            let tag = tag.unwrap_or(own).trim_end_matches("/>").trim_end_matches('>');
            out.push_str(&format!("{tag}>{inside}</{}>", name_of(own)));
        }
        out
    }
}

/// 자리와 상관없이 같은 뜻으로 적혔는가
fn same(a: &Element, b: &Element) -> bool {
    a.name == b.name
        && a.attributes == b.attributes
        && a.children.len() == b.children.len()
        && a.children.iter().zip(&b.children).all(|pair| match pair {
            (Node::Element(a), Node::Element(b)) => same(a, b),
            (Node::Text(a), Node::Text(b)) => a == b,
            _ => false,
        })
}

/// 갈래의 이름, 꺼졌다는 값, 그때 뜻이 없어지는 속성들. 비어 있으면 요소의 모든 속성이다. 한글은 선과 그림자와 화살표가 없어도 나머지 속성에 값을 남겨 둔다.
const SWITCHES: [(&str, &str, &[&str]); 4] = [
    ("style", "NONE", &[]),
    ("type", "NONE", &[]),
    ("headStyle", "NORMAL", &["headfill", "headSz"]),
    ("tailStyle", "NORMAL", &["tailfill", "tailSz"]),
];

/// 꺼져 있던 것을 켜면서 뜻이 생긴 속성인가. 원본에 남은 값이 되살아나지 않게 새 값을 적는다.
fn is_awakened(name: &str, old: &Element, new: &Element) -> bool {
    SWITCHES.iter().any(|(kind, off, rest)| {
        let was_off = old.attribute(kind) == Some(*off);
        let is_on = new.attribute(kind).is_some_and(|own| own != *off);
        was_off && is_on && (rest.is_empty() || rest.contains(&name))
    })
}

fn attributes(tag: &str, old: &Element, new: &Element) -> String {
    let mut tag = tag.to_owned();
    for (name, value) in &new.attributes {
        if old.attribute(name) != Some(value) || is_awakened(name, old, new) {
            let mut escaped = String::new();
            escape_attribute(value, &mut escaped);
            tag = with_attribute(&tag, name, &escaped);
        }
    }
    for (name, _) in &old.attributes {
        if new.attribute(name).is_none() {
            tag = without_attribute(&tag, name);
        }
    }
    tag
}

fn renamed(tag: &str, name: &str) -> String {
    let old = name_of(tag);
    let prefix = old
        .rsplit_once(':')
        .map_or(String::new(), |(prefix, _)| format!("{prefix}:"));
    format!("<{prefix}{name}{}", &tag[1 + old.len()..])
}
