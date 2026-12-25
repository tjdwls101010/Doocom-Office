//! 두 문서를 견주어 바뀐 문단을 찾는다. 고치지 않은 문단은 두 문서가 나누어 갖고 있어(`Arc`), 긴 문서도 가리키는 곳만 견주면 된다.

use doocom_model::{
    document::{Document, Section},
    paragraph::{Control, Paragraph},
    position::{ParagraphPath, Position},
};
use std::{collections::HashMap, ops::Range, sync::Arc};

/// 이어진 문단들이 바뀐 곳 하나. 두 문서에서의 자리를 짝지어 준다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub before: Span,
    pub after: Span,
}

/// 한 문서에서의 이어진 문단들
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub paragraphs: Vec<ParagraphPath>,
    /// 이 문서에 그 문단이 없으면(새로 생겼거나 지웠다), 그 자리의 이웃. 앞뒤에 아무 문단도 없으면 `None`이다.
    pub beside: Option<ParagraphPath>,
}

impl Span {
    /// 이 자리를 보일 때 볼 문단들
    pub fn shown(self) -> impl Iterator<Item = ParagraphPath> {
        self.paragraphs.into_iter().chain(self.beside)
    }
}

/// `before`에서 `after`로 가며 바뀐 곳들. 문서에 나오는 차례다. 표의 칸 하나가 바뀌었으면 표가 놓인 문단이 아니라 그 칸의 문단을 준다.
pub fn changes(before: &Document, after: &Document) -> Vec<Change> {
    // 구역을 나누거나 이으면 뒤 구역의 번호가 밀린다. 앞뒤의 같은 구역들을 빼고 남은 것의 문단을 한 줄로 이어 견준다.
    let (old, new) = (&before.sections, &after.sections);
    let head = shared(old.iter().zip(new));
    let rest = old.len().min(new.len()) - head;
    let tail = shared(old.iter().rev().zip(new.iter().rev()).take(rest));
    let mut out = vec![];
    let middle = |sections: &'_ [Arc<Section>]| head..sections.len() - tail;
    compare(&List::body(old, middle(old)), &List::body(new, middle(new)), &mut out);
    out
}

/// 앞에서부터 나누어 가진 것의 수
fn shared<'a, T: 'a>(pairs: impl Iterator<Item = (&'a Arc<T>, &'a Arc<T>)>) -> usize {
    pairs.take_while(|(a, b)| Arc::ptr_eq(a, b)).count()
}

/// 견줄 문단들
struct List<'a> {
    paragraphs: Vec<&'a Arc<Paragraph>>,
    /// 이어진 목록마다, 그 첫 문단이 `paragraphs`의 몇 번째이고 문서의 어디인가
    parts: Vec<(usize, ParagraphPath)>,
}

impl<'a> List<'a> {
    fn body(sections: &'a [Arc<Section>], range: Range<usize>) -> Self {
        let (mut paragraphs, mut parts) = (vec![], vec![]);
        for (index, own) in sections.iter().enumerate().take(range.end).skip(range.start) {
            parts.push((paragraphs.len(), ParagraphPath::body(index, 0)));
            paragraphs.extend(&own.paragraphs);
        }
        List { paragraphs, parts }
    }

    fn inside(owner: &Position, list: usize, paragraphs: &'a [Arc<Paragraph>]) -> Self {
        List {
            paragraphs: paragraphs.iter().collect(),
            parts: vec![(0, ParagraphPath::inside(owner, list, 0))],
        }
    }

    fn path(&self, index: usize) -> ParagraphPath {
        let part = self.parts.partition_point(|(start, _)| *start <= index) - 1;
        let (start, first) = &self.parts[part];
        first.with_index(index - start)
    }

    fn span(&self, range: Range<usize>) -> Span {
        let is_empty = range.is_empty();
        let beside = [Some(range.start), range.start.checked_sub(1)];
        let beside = beside.into_iter().flatten().find(|own| *own < self.paragraphs.len());
        Span {
            beside: beside.filter(|_| is_empty).map(|own| self.path(own)),
            paragraphs: range.map(|own| self.path(own)).collect(),
        }
    }
}

fn compare(old: &List<'_>, new: &List<'_>, out: &mut Vec<Change>) {
    let (a, b) = (&old.paragraphs, &new.paragraphs);
    let head = shared(a.iter().copied().zip(b.iter().copied()));
    let rest = a.len().min(b.len()) - head;
    let tail = shared(a.iter().rev().copied().zip(b.iter().rev().copied()).take(rest));
    let (old_end, new_end) = (a.len() - tail, b.len() - tail);
    let mut tell = |before: Range<usize>, after: Range<usize>| {
        if before.len() != after.len() {
            out.push(Change {
                before: old.span(before),
                after: new.span(after),
            });
            return;
        }
        // 수가 같으면 하나씩 짝이다. 안이 바뀐 것이면 바뀐 칸까지 들어간다.
        for (at, to) in before.zip(after).filter(|(at, to)| a[*at] != b[*to]) {
            if !inside((&old.path(at), a[at]), (&new.path(to), b[to]), out) {
                out.push(Change {
                    before: old.span(at..at + 1),
                    after: new.span(to..to + 1),
                });
            }
        }
    };
    // 가운데에서도 나누어 가진 문단은 바뀌지 않은 것이다. 그것들을 말뚝으로 삼아 사이만 견준다.
    let places: HashMap<*const Paragraph, usize> = (head..new_end).map(|at| (Arc::as_ptr(b[at]), at)).collect();
    let (mut from, mut to) = (head, head);
    for (at, own) in a.iter().enumerate().take(old_end).skip(head) {
        let Some(&place) = places.get(&Arc::as_ptr(own)).filter(|place| **place >= to) else {
            continue;
        };
        if from < at || to < place {
            tell(from..at, to..place);
        }
        (from, to) = (at + 1, place + 1);
    }
    if from < old_end || to < new_end {
        tell(from..old_end, to..new_end);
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
    let lists = |(at, own): (usize, &Arc<Control>)| (at, own.lists.len());
    let same_shape = old.controls().map(lists).eq(new.controls().map(lists));
    if !same_shape || hollow(old) != hollow(new) {
        return false;
    }
    let told = out.len();
    for ((offset, a), (_, b)) in old.controls().zip(new.controls()) {
        if Arc::ptr_eq(a, b) {
            continue;
        }
        let owner = |path: &ParagraphPath| Position {
            path: path.clone(),
            offset,
        };
        for (list, (a, b)) in a.lists.iter().zip(&b.lists).enumerate() {
            compare(
                &List::inside(&owner(old_path), list, &a.paragraphs),
                &List::inside(&owner(new_path), list, &b.paragraphs),
                out,
            );
        }
    }
    out.len() > told
}
