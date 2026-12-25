//! 두 문서를 견주어 바뀐 문단을 찾는다. 고치지 않은 문단은 두 문서가 나누어 갖고 있어(`Arc`), 긴 문서도 가리키는 곳만 견주면 된다.

use doocom_model::{
    document::Document,
    paragraph::{Control, Paragraph},
    position::{ParagraphPath, Position},
};
use std::{collections::HashMap, ops::Range, sync::Arc};

/// 이어진 문단들이 바뀐 곳 하나. 두 문서에서의 자리를 짝지어 준다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// 앞 문서에서의 문단들. 새로 생긴 것이면 비어 있고, 처음의 번호가 그 앞에 생긴 자리다.
    pub before: Span,
    /// 뒤 문서에서의 문단들. 지운 것이면 비어 있고, 처음의 번호가 지운 자리의 다음 문단이다.
    pub after: Span,
}

/// 한 목록(구역의 본문, 표의 칸, 글상자 …) 안에 이어진 문단들
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    /// 목록의 첫 문단
    pub list: ParagraphPath,
    pub range: Range<usize>,
}

impl Span {
    /// 이 자리를 보일 때 볼 문단들. 비어 있으면 그 자리의 이웃이다.
    pub fn shown(&self, document: &Document) -> Vec<ParagraphPath> {
        let exists = |index: &usize| document.paragraph(&self.list.with_index(*index)).is_some();
        let own: Vec<ParagraphPath> = self.range.clone().map(|index| self.list.with_index(index)).collect();
        if !own.is_empty() {
            return own;
        }
        let beside = [Some(self.range.start), self.range.start.checked_sub(1)];
        let beside = beside.into_iter().flatten().find(exists);
        beside.map(|index| self.list.with_index(index)).into_iter().collect()
    }
}

/// `before`에서 `after`로 가며 바뀐 곳들. 문서에 나오는 차례다. 표의 칸 하나가 바뀌었으면 표가 놓인 문단이 아니라 그 칸의 문단을 준다.
pub fn changes(before: &Document, after: &Document) -> Vec<Change> {
    let mut out = vec![];
    // 구역의 수가 다르면 문단을 구역마다 짝지을 수 없다. 앞에서부터 같은 구역들과 뒤에서부터 같은 구역들을 빼고 견준다.
    let (old, new) = (&before.sections, &after.sections);
    for index in 0..old.len().max(new.len()) {
        let list = ParagraphPath::body(index, 0);
        let own = |sections: &[Arc<doocom_model::document::Section>]| sections.get(index).cloned();
        match (own(old), own(new)) {
            (Some(a), Some(b)) if Arc::ptr_eq(&a, &b) => {}
            (a, b) => {
                let empty: &[Arc<Paragraph>] = &[];
                compare(
                    (&list, a.as_deref().map_or(empty, |own| &own.paragraphs)),
                    (&list, b.as_deref().map_or(empty, |own| &own.paragraphs)),
                    &mut out,
                );
            }
        }
    }
    out
}

type List<'a> = (&'a ParagraphPath, &'a [Arc<Paragraph>]);

fn compare((old_list, old): List<'_>, (new_list, new): List<'_>, out: &mut Vec<Change>) {
    let is_same = |a: &Arc<Paragraph>, b: &Arc<Paragraph>| Arc::ptr_eq(a, b) || a == b;
    let head = old.iter().zip(new).take_while(|(a, b)| Arc::ptr_eq(a, b)).count();
    let rest = old.len().min(new.len()) - head;
    let tail = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(rest)
        .take_while(|(a, b)| Arc::ptr_eq(a, b))
        .count();
    let (old_end, new_end) = (old.len() - tail, new.len() - tail);
    let mut tell = |a: Range<usize>, b: Range<usize>| {
        // 수가 같으면 하나씩 짝이다. 안이 바뀐 것이면 바뀐 칸까지 들어간다.
        if a.len() == b.len() {
            for (a, b) in a.zip(b).filter(|(a, b)| !is_same(&old[*a], &new[*b])) {
                let (old_path, new_path) = (old_list.with_index(a), new_list.with_index(b));
                if !inside((&old_path, &old[a]), (&new_path, &new[b]), out) {
                    out.push(Change {
                        before: Span {
                            list: old_list.clone(),
                            range: a..a + 1,
                        },
                        after: Span {
                            list: new_list.clone(),
                            range: b..b + 1,
                        },
                    });
                }
            }
        } else {
            out.push(Change {
                before: Span {
                    list: old_list.clone(),
                    range: a,
                },
                after: Span {
                    list: new_list.clone(),
                    range: b,
                },
            });
        }
    };
    // 가운데에서도 나누어 가진 문단은 바뀌지 않은 것이다. 그것들을 말뚝으로 삼아 사이만 견준다.
    let places: HashMap<*const Paragraph, usize> = (head..new_end).map(|at| (Arc::as_ptr(&new[at]), at)).collect();
    let (mut a, mut b) = (head, head);
    for (at, own) in old.iter().enumerate().take(old_end).skip(head) {
        let Some(&to) = places.get(&Arc::as_ptr(own)).filter(|to| **to >= b) else {
            continue;
        };
        if a < at || b < to {
            tell(a..at, b..to);
        }
        (a, b) = (at + 1, to + 1);
    }
    if a < old_end || b < new_end {
        tell(a..old_end, b..new_end);
    }
}

/// 두 문단의 바깥이 같고 안에 든 글(칸, 글상자, 각주)만 다르면 그 안의 바뀐 곳들을 더하고 참을 준다.
fn inside(
    (old_path, old): (&ParagraphPath, &Paragraph),
    (new_path, new): (&ParagraphPath, &Paragraph),
    out: &mut Vec<Change>,
) -> bool {
    let hollow = |own: &Paragraph| {
        let mut own = own.clone();
        let at: Vec<usize> = own.controls().map(|(at, _)| at).collect();
        for at in at {
            if let Some(control) = own.control_mut(at) {
                control.lists.iter_mut().for_each(|own| own.paragraphs.clear());
            }
        }
        own
    };
    let lists = |own: &Control| own.lists.len();
    let same_shape = old
        .controls()
        .map(|(at, own)| (at, lists(own)))
        .eq(new.controls().map(|(at, own)| (at, lists(own))));
    if !same_shape || hollow(old) != hollow(new) {
        return false;
    }
    let told = out.len();
    for ((offset, a), (_, b)) in old.controls().zip(new.controls()) {
        if Arc::ptr_eq(a, b) {
            continue;
        }
        for (list, (a, b)) in a.lists.iter().zip(&b.lists).enumerate() {
            let first = |path: &ParagraphPath| {
                ParagraphPath::inside(
                    &Position {
                        path: path.clone(),
                        offset,
                    },
                    list,
                    0,
                )
            };
            compare(
                (&first(old_path), &a.paragraphs),
                (&first(new_path), &b.paragraphs),
                out,
            );
        }
    }
    out.len() > told
}
