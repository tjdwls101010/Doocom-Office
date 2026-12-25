//! 변경 추적의 기록(`TRACK_CHANGE`)과 만든 이(`TRACK_CHANGE_AUTHOR`). 본문의 영역 태그가 이 기록을 번호로 가리킨다.
//!
//! 명세에는 레코드의 이름만 있다. 꼴은 `issue7587/track_change_deleted_sections_no_scripts.hwp`의 58개와 같은 뜻의 HWPX 요소를 견주어 알았다.

use crate::{
    codes::Codes,
    record::{u16_at, u32_at, units},
};
use doocom_model::{
    information::Timestamp,
    mark::{ChangeKind, TrackedChange},
    style::{CharShapeId, ParaShapeId},
};

const INSERTED: u32 = 0x10;
const DELETED: u32 = 0x11;
const CHAR_SHAPE: u32 = 0x12;
const PARA_SHAPE: u32 = 0x13;

/// 바꾼 모양의 번호를 뺀 갈래
#[derive(Clone, Copy, PartialEq)]
enum Plain {
    Inserted,
    Deleted,
    CharShape,
    ParaShape,
}

const KINDS: Codes<Plain> = Codes(&[
    (INSERTED, Plain::Inserted),
    (DELETED, Plain::Deleted),
    (CHAR_SHAPE, Plain::CharShape),
    (PARA_SHAPE, Plain::ParaShape),
]);

/// 문서의 변경 기록들. 번호는 1부터다. 저장하면서 새 기록을 뒤에 더한다.
#[derive(Clone, Debug, Default)]
pub struct Tracking {
    changes: Vec<Option<TrackedChange>>,
    authors: Vec<String>,
    /// 원본에 있던 수
    known: (usize, usize),
}

/// 만든 이를 아직 번호로만 아는 기록
pub struct Change {
    own: TrackedChange,
    author: usize,
}

impl Tracking {
    pub fn new(changes: Vec<Option<Change>>, authors: Vec<String>) -> Tracking {
        let named = |change: Change| TrackedChange {
            author: change
                .author
                .checked_sub(1)
                .and_then(|at| authors.get(at).cloned())
                .unwrap_or_default(),
            ..change.own
        };
        let changes: Vec<_> = changes.into_iter().map(|own| own.map(named)).collect();
        Tracking {
            known: (changes.len(), authors.len()),
            changes,
            authors,
        }
    }

    /// `kind`는 영역 태그의 갈래다. 가리키는 기록이 없어도 넣고 지운 글인지는 안다. 지운 글이 산 글처럼 보이면 안 된다.
    pub fn get(&self, kind: u32, id: u32, covers_break: bool) -> Option<TrackedChange> {
        let known = (id as usize)
            .checked_sub(1)
            .and_then(|at| self.changes.get(at)?.clone());
        let unknown = || {
            let kind = match KINDS.read(kind)? {
                Plain::Inserted => ChangeKind::Inserted,
                Plain::Deleted => ChangeKind::Deleted,
                Plain::CharShape | Plain::ParaShape => return None,
            };
            Some(TrackedChange::unrecorded(kind))
        };
        let own = known.or_else(unknown)?;
        Some(TrackedChange { covers_break, ..own })
    }

    /// 이 변경을 가리키는 영역 태그. 같은 기록이 없으면 더한다.
    pub fn tag(&mut self, own: &TrackedChange) -> u32 {
        let own = TrackedChange {
            covers_break: false,
            ..own.clone()
        };
        let known = self.changes.iter().position(|known| known.as_ref() == Some(&own));
        let kind = KINDS.code(plain(own.kind).0);
        let at = known.unwrap_or_else(|| {
            if !self.authors.contains(&own.author) {
                self.authors.push(own.author.clone());
            }
            self.changes.push(Some(own));
            self.changes.len() - 1
        });
        kind << 24 | (at as u32 + 1)
    }

    /// 더한 기록 가운데 이 형식에 적을 수 없는 초가 있는가
    pub fn loses_seconds(&self) -> bool {
        let mut added = self.changes.iter().skip(self.known.0).flatten();
        added.any(|own| own.at.is_some_and(|at| at.0.rem_euclid(60) != 0))
    }

    /// 원본의 표 뒤에 더할 레코드: 기록과 만든 이
    pub fn added(&self) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
        let author = |name: &String| self.authors.iter().position(|own| own == name).map_or(0, |at| at + 1);
        let changes = self.changes.iter().skip(self.known.0).flatten();
        let changes = changes.map(|own| write(own, author(&own.author) as u32));
        let authors = self.authors.iter().skip(self.known.1);
        (changes.collect(), authors.map(|own| write_author(own)).collect())
    }
}

fn plain(kind: ChangeKind) -> (Plain, Option<u32>) {
    match kind {
        ChangeKind::Inserted => (Plain::Inserted, None),
        ChangeKind::Deleted => (Plain::Deleted, None),
        ChangeKind::CharShape(id) => (Plain::CharShape, Some(id.0)),
        ChangeKind::ParaShape(id) => (Plain::ParaShape, Some(id.0)),
    }
}

/// 갈래, 해·달·날·시·분(2바이트씩), 만든 이의 번호, 덧붙은 값의 길이와 그 값(바꾼 모양의 번호), 감춤
pub fn read(data: &[u8]) -> Option<Change> {
    let extra = u32_at(data, 18)? as usize;
    let shape = u32_at(data, 22).filter(|_| extra == 4);
    let kind = match KINDS.read(u32_at(data, 0)?)? {
        Plain::Inserted => ChangeKind::Inserted,
        Plain::Deleted => ChangeKind::Deleted,
        Plain::CharShape => ChangeKind::CharShape(CharShapeId(shape?)),
        Plain::ParaShape => ChangeKind::ParaShape(ParaShapeId(shape?)),
    };
    let part = |at: usize| u16_at(data, 4 + 2 * at);
    let at = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:00Z",
        part(0)?,
        part(1)?,
        part(2)?,
        part(3)?,
        part(4)?
    );
    Some(Change {
        author: u32_at(data, 14)? as usize,
        own: TrackedChange {
            kind,
            author: String::new(),
            at: at.parse().ok(),
            hidden: u32_at(data, 22usize.checked_add(extra)?)? != 0,
            covers_break: false,
        },
    })
}

fn write(own: &TrackedChange, author: u32) -> Vec<u8> {
    let (kind, shape) = plain(own.kind);
    let mut out = Vec::from(KINDS.code(kind).to_le_bytes());
    out.extend(date(own.at).iter().flat_map(|part| part.to_le_bytes()));
    out.extend(author.to_le_bytes());
    out.extend(shape.map_or(0u32, |_| 4).to_le_bytes());
    out.extend(shape.iter().flat_map(|own| own.to_le_bytes()));
    out.extend(u32::from(own.hidden).to_le_bytes());
    out
}

/// `2026-12-24T13:40:59Z`에서 해·달·날·시·분
fn date(at: Option<Timestamp>) -> [u16; 5] {
    let text = at.map_or(String::new(), |at| at.to_string());
    let mut parts = text.split(['-', 'T', ':']).map(|part| part.parse().unwrap_or(0));
    std::array::from_fn(|_| parts.next().unwrap_or(0))
}

/// 글자 수(4바이트)와 이름, 표시하는지, 색
pub fn read_author(data: &[u8]) -> Option<String> {
    let end = 4usize.checked_add((u32_at(data, 0)? as usize).checked_mul(2)?)?;
    Some(String::from_utf16_lossy(&units(data.get(4..end)?)))
}

fn write_author(name: &str) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut out = Vec::from((units.len() as u32).to_le_bytes());
    out.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    out.extend(1u32.to_le_bytes());
    out.extend([0; 4]);
    out
}
