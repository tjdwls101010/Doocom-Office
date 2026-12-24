//! 구역 끝에 있는 것: 마지막 쪽과 임의 쪽의 바탕쪽, 그리고 문서 전체의 메모

use super::{SectionSource, Source};
use crate::{
    control,
    record::{MEMO_LIST, Record, u32_at},
};
use doocom_model::source_token::SourceToken;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

/// 글 속에 적힌 메모 필드의 이름. 컨트롤 머리의 이름은 `%unk`다.
const MEMO_FIELD: [u16; 2] = [0x6D65, 0x2525];

/// 구역마다의 끝에 둘 메모
pub struct Memos {
    /// 새 문서의 마지막 구역에 옮겨 적을 것. 옮길 것이 없으면 `None`이고 메모는 원본의 자리에 있다.
    moved: Option<Vec<u8>>,
    last: usize,
    /// 필드와 함께 지워진 메모의 수
    pub gone: usize,
}

impl Memos {
    /// 메모는 문서의 마지막 구역 끝에만 둔다. 구역의 차례가 바뀌거나 메모를 단 필드가 지워지면 남은 것을 모아 다시 놓는다.
    pub fn new(source: &Source, sections: &[Option<SourceToken>], alive: &HashSet<SourceToken>) -> Memos {
        let own = source.order.iter().map(|token| &source.sections[token]);
        let has_memos = own.clone().any(|own| !own.memos.is_empty());
        let same = sections.len() == source.order.len()
            && sections.iter().zip(&source.order).all(|(now, own)| *now == Some(*own));
        let gone = if has_memos {
            source.gone_memos(alive)
        } else {
            HashSet::new()
        };
        let count = own
            .clone()
            .flat_map(|own| &own.memos)
            .filter(|memo| memo.is_in(&gone))
            .count();
        let moved = (has_memos && !(same && gone.is_empty())).then(|| {
            let mut out = vec![];
            own.for_each(|own| own.put_memos(&gone, &mut out));
            out
        });
        Memos {
            moved,
            last: sections.len().saturating_sub(1),
            gone: count,
        }
    }

    /// `index`번째 구역의 끝에 새로 적을 메모
    pub fn of(&self, index: usize, own: Option<&SectionSource>) -> Vec<u8> {
        let mut out = vec![];
        match &self.moved {
            Some(moved) if index == self.last => out.extend(moved),
            Some(_) => {}
            None => own.into_iter().for_each(|own| own.put_memos(&HashSet::new(), &mut out)),
        }
        out
    }

    pub fn are_moved(&self) -> bool {
        self.moved.is_some()
    }
}

/// 구역 끝에 있는 메모 하나의 번호와 자리. 메모 레코드와 그 글이다.
#[derive(Debug)]
pub struct Memo {
    number: Option<u32>,
    pub range: Range<usize>,
}

/// 구역 끝의 레코드에서 메모를 가려낸다. 나머지 목록은 바탕쪽이다.
pub fn memos(stream: &[u8], tail: &[Record]) -> Vec<Memo> {
    let found = control::listed(tail).into_iter().filter_map(|(at, _, body)| {
        let memo = tail.get(at.checked_sub(1)?).filter(|own| own.tag == MEMO_LIST)?;
        Some(Memo {
            number: u32_at(&stream[memo.data.clone()], 0),
            range: memo.start..body.last()?.data.end,
        })
    });
    found.collect()
}

impl Memo {
    fn is_in(&self, gone: &HashSet<u32>) -> bool {
        self.number.is_some_and(|number| gone.contains(&number))
    }
}

impl SectionSource {
    fn put_memos(&self, gone: &HashSet<u32>, out: &mut Vec<u8>) {
        for memo in self.memos.iter().filter(|memo| !memo.is_in(gone)) {
            out.extend(&self.stream.bytes[memo.range.clone()]);
        }
    }
}

impl Source {
    /// 필드가 지워진 메모의 번호. 같은 번호의 필드가 남아 있으면 지워진 것이 아니다.
    fn gone_memos(&self, alive: &HashSet<SourceToken>) -> HashSet<u32> {
        let mut left: HashMap<u32, bool> = HashMap::new();
        for (token, inline) in &self.inlines {
            if inline.units.get(1..3) != Some(&MEMO_FIELD) {
                continue;
            }
            // 메모의 번호는 필드 머리의 마지막 4바이트다.
            let own = self.stream_of(*token).map(|stream| &stream[inline.records.clone()]);
            if let Some(number) = own.and_then(|own| u32_at(own, own.len().checked_sub(4)?)) {
                *left.entry(number).or_default() |= alive.contains(token);
            }
        }
        left.into_iter()
            .filter(|(_, left)| !left)
            .map(|(number, _)| number)
            .collect()
    }
}
