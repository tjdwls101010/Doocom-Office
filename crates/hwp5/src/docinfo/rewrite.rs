//! 바뀐 모양 표를 원본 `DocInfo`에 고쳐 넣는다. 바뀐 항목의 레코드만 새로 쓰고, 그 안에서도 우리가 모르는 비트는 원본대로 둔다.

use super::{Fields, border, font_face, heads, noise, shapes, write_font};
use crate::{
    ReadError, patch,
    record::{self, Record},
};
use doocom_model::style::Styles;
use std::collections::BTreeMap;

/// 아이디 매핑에서 그림과 OLE 개체의 수가 있는 칸
const BINARY_COUNT_AT: usize = 0;
const CHANGE_COUNT_AT: usize = 16;
const AUTHOR_COUNT_AT: usize = 17;
/// 아이디 매핑에서 언어별 글꼴 수가 시작하는 칸
const FONT_COUNTS_AT: usize = 1;
/// 아이디 매핑에서 표마다의 칸
const COUNTS_AT: [(u16, usize); 7] = [
    (record::BORDER_FILL, 8),
    (record::CHAR_SHAPE, 9),
    (record::TAB_DEF, 10),
    (record::NUMBERING, 11),
    (record::BULLET, 12),
    (record::PARA_SHAPE, 13),
    (record::STYLE, 14),
];

/// 표의 끝에 더할 레코드들
#[derive(Default)]
pub struct Added {
    /// 그림과 OLE 개체
    pub binaries: Vec<Vec<u8>>,
    /// 변경 추적의 기록과 만든 이
    pub changes: Vec<Vec<u8>>,
    pub authors: Vec<Vec<u8>>,
}

impl Added {
    pub fn is_empty(&self) -> bool {
        [&self.binaries, &self.changes, &self.authors]
            .iter()
            .all(|own| own.is_empty())
    }
}

/// `sections`는 구역의 수다.
pub fn rewrite(
    name: &str,
    original: &[u8],
    (old, new): (&Styles, &Styles),
    more: &Added,
    sections: u16,
    limit: &mut usize,
) -> Result<Vec<u8>, ReadError> {
    let records = record::parse_info(name, original, limit)?;
    let raw = |tag: u16| -> Vec<&[u8]> {
        let own = records.iter().filter(|record| record.tag == tag);
        own.map(|record| &original[record.data.clone()]).collect()
    };
    let mut tables: BTreeMap<u16, Vec<Vec<u8>>> = BTreeMap::new();
    tables.insert(record::FACE_NAME, fonts(&raw(record::FACE_NAME), old, new));
    for (tag, added) in [
        (record::BIN_DATA, &more.binaries),
        (record::TRACK_CHANGE, &more.changes),
        (record::TRACK_CHANGE_AUTHOR, &more.authors),
    ] {
        if !added.is_empty() {
            let own = raw(tag).into_iter().map(<[u8]>::to_vec);
            tables.insert(tag, own.chain(added.iter().cloned()).collect());
        }
    }
    macro_rules! table {
        ($tag:expr, $field:ident, $read:path, $write:path) => {
            let (old, new) = (old.$field.as_slice(), new.$field.as_slice());
            tables.insert($tag, entries(&raw($tag), old, new, $read, $write));
        };
    }
    table!(record::BORDER_FILL, border_fills, border::read, border::write);
    table!(record::CHAR_SHAPE, char_shapes, shapes::read_char, shapes::write_char);
    table!(record::TAB_DEF, tab_stops, heads::read_tabs, heads::write_tabs);
    table!(
        record::NUMBERING,
        numberings,
        heads::read_numbering,
        heads::write_numbering
    );
    table!(record::BULLET, bullets, heads::read_bullet, heads::write_bullet);
    table!(record::PARA_SHAPE, para_shapes, shapes::read_para, shapes::write_para);
    table!(record::STYLE, named, heads::read_named, heads::write_named);

    // 늘어난 항목은 그 표의 마지막 레코드 뒤에, 표가 없었으면 앞선 표 뒤에 놓는다.
    let mut added: BTreeMap<usize, Vec<u16>> = BTreeMap::new();
    let mut order: Vec<u16> = tables.keys().copied().collect();
    order.sort_by_key(|tag| place_of_table(*tag));
    for tag in &order {
        added.entry(end_of_table(&records, *tag)).or_default().push(*tag);
    }
    let mut out = Vec::with_capacity(original.len());
    let mut seen: BTreeMap<u16, usize> = BTreeMap::new();
    for index in 0..=records.len() {
        for tag in added.get(&index).into_iter().flatten() {
            let from = seen.get(tag).copied().unwrap_or(0);
            let rest = tables[tag].iter().skip(from);
            rest.for_each(|data| record::put(&mut out, *tag, 1, data));
        }
        let Some(record) = records.get(index) else { break };
        if let Some(entries) = tables.get(&record.tag) {
            let at = seen.entry(record.tag).or_default();
            if let Some(data) = entries.get(*at) {
                record::put(&mut out, record.tag, record.level, data);
            }
            *at += 1;
        } else if record.tag == record::ID_MAPPINGS {
            let counts = counts(&original[record.data.clone()], old, new, &tables);
            record::put(&mut out, record.tag, record.level, &counts);
        } else {
            let start = out.len();
            out.extend(&original[record.start..record.data.end]);
            if record.tag == record::DOCUMENT_PROPERTIES {
                // 구역의 수는 문서 속성의 처음 2바이트다.
                let data = &original[record.data.clone()];
                let at = start + (record.data.start - record.start) + noise(data);
                out[at..at + 2].copy_from_slice(&sections.to_le_bytes());
            }
        }
    }
    Ok(out)
}

/// 아이디 매핑 아래에 표가 놓이는 차례. 번호 차례이되 변경 추적은 스타일과 메모의 모양 바로 뒤에, 만든 이가 기록보다 먼저 온다. 다른 데 두면 한글이 손상된 파일이라고 한다. 표가 아니면 `None`이다.
fn place_of_table(tag: u16) -> Option<u16> {
    match tag {
        record::DOCUMENT_PROPERTIES..=record::STYLE => Some(tag),
        record::MEMO_SHAPE => Some(record::STYLE + 1),
        record::TRACK_CHANGE_AUTHOR => Some(record::STYLE + 2),
        record::TRACK_CHANGE => Some(record::STYLE + 3),
        _ => None,
    }
}

/// `tag`의 표가 끝나는 자리(레코드 번호). 마지막 레코드의 하위 레코드까지 지난 곳이다.
fn end_of_table(records: &[Record], tag: u16) -> usize {
    let own = place_of_table(tag);
    let known = |record: &Record| place_of_table(record.tag).is_some_and(|at| Some(at) <= own);
    let Some(last) = records.iter().rposition(known) else {
        return 0;
    };
    if records[last].level == 0 {
        // 아이디 매핑의 하위 레코드가 곧 표들이다.
        return last + 1;
    }
    let deeper = records[last + 1..]
        .iter()
        .take_while(|next| next.level > records[last].level);
    last + 1 + deeper.count()
}

fn entries<T: PartialEq>(
    raw: &[&[u8]],
    old: &[T],
    new: &[T],
    read: fn(&[u8]) -> Option<T>,
    write: fn(&T) -> Vec<u8>,
) -> Vec<Vec<u8>> {
    let entry = |(at, new): (usize, &T)| match (raw.get(at), old.get(at)) {
        (Some(raw), Some(old)) if old == new => raw.to_vec(),
        (Some(raw), Some(old)) => {
            let patched = patch::flipped(raw, &write(old), &write(new));
            patched
                .filter(|data| read(data).as_ref() == Some(new))
                .unwrap_or_else(|| write(new))
        }
        _ => write(new),
    };
    new.iter().enumerate().map(entry).collect()
}

/// 글꼴은 언어를 가리지 않고 한 줄로 적힌다.
fn fonts(raw: &[&[u8]], old: &Styles, new: &Styles) -> Vec<Vec<u8>> {
    let mut out = vec![];
    let mut start = 0;
    for (old, new) in old.fonts.0.iter().zip(&new.fonts.0) {
        let own = raw.get(start..).unwrap_or_default();
        for (at, font) in new.iter().enumerate() {
            let kept = own.get(at).filter(|_| at < old.len());
            out.push(match kept {
                Some(raw) if old[at] == *font => raw.to_vec(),
                Some(raw) if old[at].name == font.name => with_font_details(raw, write_font(font)),
                _ => write_font(font),
            });
        }
        start += old.len();
    }
    // 아이디 매핑이 세지 않은 글꼴은 가리키는 곳이 없지만 원본대로 둔다.
    out.extend(raw.get(start..).unwrap_or_default().iter().map(|raw| raw.to_vec()));
    out
}

/// 글꼴의 생김새를 적은 값과 기본 글꼴의 이름을 원본에서 옮긴다. 이름이 바뀌었으면 옛 글꼴의 것이라 옮기지 않는다.
fn with_font_details(raw: &[u8], mut written: Vec<u8>) -> Vec<u8> {
    const DETAILS: u8 = 0x60;
    let mut rest = Fields(raw);
    let known = rest.byte().and_then(|flags| {
        rest.string()?;
        if flags & 0x80 != 0 {
            rest.byte()?;
            rest.string()?;
        }
        Some(flags)
    });
    if let Some(flags) = known {
        written[0] |= flags & DETAILS;
        written.extend(rest.0);
    }
    debug_assert!(font_face(&written).is_some());
    written
}

/// 아이디 매핑. 늘거나 준 표의 수만 고친다.
fn counts(raw: &[u8], old: &Styles, new: &Styles, tables: &BTreeMap<u16, Vec<Vec<u8>>>) -> Vec<u8> {
    let mut out = raw.to_vec();
    let mut set = |at: usize, count: usize| {
        let place = at * 4..at * 4 + 4;
        if out.len() < place.end {
            out.resize(place.end, 0);
        }
        out[place].copy_from_slice(&(count as u32).to_le_bytes());
    };
    for (tag, at) in [
        (record::BIN_DATA, BINARY_COUNT_AT),
        (record::TRACK_CHANGE, CHANGE_COUNT_AT),
        (record::TRACK_CHANGE_AUTHOR, AUTHOR_COUNT_AT),
    ] {
        if let Some(own) = tables.get(&tag) {
            set(at, own.len());
        }
    }
    for (slot, (old, new)) in old.fonts.0.iter().zip(&new.fonts.0).enumerate() {
        if old.len() != new.len() {
            set(FONT_COUNTS_AT + slot, new.len());
        }
    }
    let before = record_counts(old);
    for (tag, at) in COUNTS_AT {
        let count = tables[&tag].len();
        if before[&tag] != count {
            set(at, count);
        }
    }
    out
}

fn record_counts(styles: &Styles) -> BTreeMap<u16, usize> {
    BTreeMap::from([
        (record::BORDER_FILL, styles.border_fills.as_slice().len()),
        (record::CHAR_SHAPE, styles.char_shapes.len()),
        (record::TAB_DEF, styles.tab_stops.len()),
        (record::NUMBERING, styles.numberings.as_slice().len()),
        (record::BULLET, styles.bullets.as_slice().len()),
        (record::PARA_SHAPE, styles.para_shapes.len()),
        (record::STYLE, styles.named.len()),
    ])
}
