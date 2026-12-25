//! 구역 끝에 있는 메모. 문서 전체의 메모가 마지막 구역의 끝에 모여 있고, 저마다 번호로 본문의 메모 필드와 이어진다. 모델에서는 그 필드의 글 목록이다.

use super::{Saving, SectionSource, Source};
use crate::{
    control::{self, ListKind},
    paragraph::ListSource,
    record::{LIST_HEADER, MEMO_LIST, Record, put, u32_at},
};
use doocom_model::{
    document::{Document, PageSetup},
    field::FieldKind,
    paragraph::{Control, List, ListRole},
    position::{ParagraphPath, Position},
    source_token::SourceToken,
};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};

/// 구역마다의 끝에 둘 메모
pub struct Memos {
    /// 새 문서의 마지막 구역에 적을 것들. 원본대로면 `None`이고 메모는 원본의 자리에 있다.
    rewritten: Option<Vec<Placed>>,
    last: usize,
    /// 필드와 함께 지워진 메모의 수
    pub gone: usize,
    /// 번호가 겹쳐 적지 못한 메모의 수
    pub unplaced: usize,
}

/// 끝에 적을 메모 하나
enum Placed {
    /// 가리키는 필드가 없는 메모. 원본대로 옮긴다.
    Orphan { home: SourceToken, range: Range<usize> },
    Own {
        number: u32,
        /// 원본에 있던 메모면 그 필드의 이름표
        source: Option<SourceToken>,
        field: Position,
        list: usize,
        control: Arc<Control>,
    },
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

/// 메모 필드의 번호와 그 글 목록의 순번
fn memo_of(control: &Control) -> Option<(u32, usize)> {
    let field = control.field().filter(|own| own.kind == FieldKind::Memo)?;
    let list = control.lists.iter().position(|list| list.role == ListRole::Memo)?;
    Some((field.number, list))
}

impl Memos {
    pub fn new(source: &Source, document: &Document, sections: &[Option<SourceToken>], moved_lines: bool) -> Memos {
        let mut now = vec![];
        for (path, paragraph) in document.every_paragraph() {
            for (offset, control) in paragraph.controls() {
                if let Some((number, list)) = memo_of(control) {
                    let path = path.clone();
                    now.push((number, list, Position { path, offset }, control.clone()));
                }
            }
        }
        let fields = source.inlines.iter().filter_map(|(token, own)| {
            let (number, _) = memo_of(&own.control)?;
            Some((number, *token))
        });
        let fields: HashMap<u32, SourceToken> = fields.collect();
        let alive: HashSet<SourceToken> = now.iter().filter_map(|(.., control)| control.source).collect();
        let own = source.order.iter().flat_map(|token| {
            let memos = &source.sections[token].memos;
            memos.iter().map(move |memo| (*token, memo))
        });
        let own: Vec<(SourceToken, &Memo)> = own.collect();
        let field_of = |memo: &Memo| fields.get(&memo.number?).copied();
        let gone = own.iter().filter_map(|(_, memo)| field_of(memo));
        let gone = gone.filter(|token| !alive.contains(token)).count();

        let same_sections = sections.len() == source.order.len()
            && sections.iter().zip(&source.order).all(|(now, own)| *now == Some(*own));
        let unchanged = |control: &Control| {
            let was = control.source.and_then(|token| source.inlines.get(&token));
            was.is_some_and(|was| was.control.lists == control.lists && memo_of(&was.control) == memo_of(control))
        };
        let is_same = same_sections
            && gone == 0
            && now.len() == fields.len()
            && !(moved_lines && !now.is_empty())
            && now.iter().all(|(.., control)| unchanged(control));
        let mut memos = Memos {
            rewritten: None,
            last: sections.len().saturating_sub(1),
            gone,
            unplaced: 0,
        };
        if is_same {
            return memos;
        }
        let mut placed = vec![];
        let mut taken = HashSet::new();
        let mut left: Vec<Option<_>> = now.into_iter().map(Some).collect();
        let mut place = |(number, list, field, control): (u32, usize, Position, Arc<Control>), placed: &mut Vec<_>| {
            if !taken.insert(number) {
                return false;
            }
            let source = control.source.filter(|token| source.inlines.contains_key(token));
            placed.push(Placed::Own {
                number,
                source,
                field,
                list,
                control,
            });
            true
        };
        for (home, memo) in own {
            let Some(token) = field_of(memo) else {
                let range = memo.range.clone();
                placed.push(Placed::Orphan { home, range });
                continue;
            };
            let is_own = |own: &&mut Option<(u32, usize, Position, Arc<Control>)>| {
                own.as_ref().is_some_and(|(.., control)| control.source == Some(token))
            };
            if let Some(own) = left.iter_mut().find(is_own).and_then(Option::take) {
                memos.unplaced += usize::from(!place(own, &mut placed));
            }
        }
        for own in left.into_iter().flatten() {
            memos.unplaced += usize::from(!place(own, &mut placed));
        }
        memos.rewritten = Some(placed);
        memos
    }

    /// `index`번째 구역의 끝에 새로 적을 메모
    pub fn put(
        &self,
        index: usize,
        own: Option<&SectionSource>,
        source: &Source,
        out: &mut Vec<u8>,
        saving: &mut Saving,
    ) {
        match &self.rewritten {
            Some(memos) if index == self.last => memos.iter().for_each(|own| own.put(source, out, saving)),
            Some(_) => {}
            None => {
                let memos = own
                    .into_iter()
                    .flat_map(|own| own.memos.iter().map(move |memo| (own, memo)));
                memos.for_each(|(own, memo)| out.extend(&own.stream.bytes[memo.range.clone()]));
            }
        }
    }

    pub fn are_rewritten(&self) -> bool {
        self.rewritten.is_some()
    }
}

impl Placed {
    fn put(&self, source: &Source, out: &mut Vec<u8>, saving: &mut Saving) {
        /// 구역 끝의 목록은 마지막 문단의 하위 레코드처럼 적힌다.
        const LEVEL: u16 = 1;
        let (number, token, field, list, control) = match self {
            Placed::Orphan { home, range } => {
                out.extend(&source.sections[home].stream.bytes[range.clone()]);
                return;
            }
            Placed::Own {
                number,
                source,
                field,
                list,
                control,
            } => (number, source, field, *list, control),
        };
        let List { paragraphs, .. } = &control.lists[list];
        let old: Option<(&ListSource, &[u8])> = token.and_then(|token| {
            let own = source.inlines.get(&token)?.lists.iter();
            let own = own.into_iter().find(|own| own.list.role == ListRole::Memo)?;
            Some((own, source.stream_of(own.list.paragraphs.first()?.source?)?))
        });
        let mut header = match old {
            Some((own, stream)) => stream[own.header.clone()].to_vec(),
            None => control::list_header(ListKind::Note, &PageSetup::default()),
        };
        let count = u16::try_from(paragraphs.len()).unwrap_or(u16::MAX);
        header[..2].copy_from_slice(&count.to_le_bytes());
        put(out, MEMO_LIST, LEVEL, &number.to_le_bytes());
        put(out, LIST_HEADER, LEVEL, &header);
        let path = |inside| ParagraphPath::inside(field, list, inside);
        source.put_list(&paragraphs[..count.into()], &path, LEVEL, out, saving);
    }
}
