//! 두 글을 견주어 달라진 곳만 찾는다. 낱말로 먼저 맞추고 달라진 낱말 안에서만 글자로 좁힌다. 글자로만 맞추면 전혀 다른 두 문장에서도 우연히 같은 글자들이 이어져, 모양이 글자마다 섞인다.

use std::ops::Range;

/// `old`의 이 범위가 `new`의 이 범위로 바뀌었다. 한쪽이 비면 넣거나 지운 것이다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hunk {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

/// 두 글의 낱말 수를 곱한 것이 이보다 크면 가운데를 통째로 바뀐 것으로 본다. 걸리는 시간과 자리가 그 곱이다.
const MOST: usize = 4_000_000;

/// 달라진 곳들. 앞에서부터고 서로 닿지 않는다.
pub(crate) fn hunks(old: &[u16], new: &[u16]) -> Vec<Hunk> {
    hunks_within(old, new, &[])
}

/// `hunks`와 같되, `old`의 `walls`(링크가 시작하고 끝나는 자리)를 넘어 한 덩어리로 묶지 않는다.
pub(crate) fn hunks_within(old: &[u16], new: &[u16], walls: &[usize]) -> Vec<Hunk> {
    let (a, b) = (words(old, walls), words(new, &[]));
    let same = |(a, b): &(&Range<usize>, &Range<usize>)| old[(*a).clone()] == new[(*b).clone()];
    let head = a.iter().zip(&b).take_while(same).count();
    let rest = a.len().min(b.len()) - head;
    let tail = a.iter().rev().zip(b.iter().rev()).take(rest).take_while(same).count();
    let (a, b) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let start = |own: &[Range<usize>], nth: usize, after: usize| own.get(nth).map_or(after, |own| own.start);
    let end = |text: &[u16], count: usize| {
        let own = if std::ptr::eq(text, old) {
            words(text, walls)
        } else {
            words(text, &[])
        };
        own.len()
            .checked_sub(count)
            .and_then(|at| own.get(at))
            .map_or(text.len(), |own| own.start)
    };
    let (old_end, new_end) = (end(old, tail), end(new, tail));
    let mut out: Vec<Hunk> = vec![];
    let mut push = |from: (usize, usize), to: (usize, usize)| {
        let own = Hunk {
            old: start(a, from.0, old_end)..start(a, to.0, old_end),
            new: start(b, from.1, new_end)..start(b, to.1, new_end),
        };
        // 빈칸이나 문장 부호 하나만 같은 것은 같은 자리의 글이 아니다. 앞뒤를 한 덩어리로 본다.
        let replaces = |own: &Hunk| !own.old.is_empty() && !own.new.is_empty();
        let is_open = |from: usize, to: usize| !walls.iter().any(|wall| (from..=to).contains(wall));
        match out.last_mut() {
            Some(last)
                if replaces(last)
                    && replaces(&own)
                    && !has_letter(&old[last.old.end..own.old.start])
                    && is_open(last.old.end, own.old.start) =>
            {
                (last.old.end, last.new.end) = (own.old.end, own.new.end);
            }
            _ => out.push(own),
        }
    };
    if a.len() * b.len() > MOST {
        push((0, 0), (a.len(), b.len()));
    } else {
        let (mut from, mut x, mut y) = ((0, 0), 0, 0);
        for (i, j) in common(a, b, |a, b| old[a.clone()] == new[b.clone()]) {
            if (x, y) != (i, j) {
                push(from, (i, j));
            }
            (x, y) = (i + 1, j + 1);
            from = (x, y);
        }
        if (x, y) != (a.len(), b.len()) {
            push(from, (a.len(), b.len()));
        }
    }
    out.into_iter().map(|own| narrowed(own, old, new)).collect()
}

/// 차례를 지키며 가장 많이 같은 것끼리의 짝
pub(crate) fn common<T>(a: &[T], b: &[T], same: impl Fn(&T, &T) -> bool) -> Vec<(usize, usize)> {
    let width = b.len() + 1;
    let mut best = vec![0u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            best[i * width + j] = match same(&a[i], &b[j]) {
                true => best[(i + 1) * width + j + 1] + 1,
                false => best[(i + 1) * width + j].max(best[i * width + j + 1]),
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < a.len() && j < b.len() {
        if same(&a[i], &b[j]) {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if best[(i + 1) * width + j] >= best[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// 덩어리의 앞뒤에서 같은 글자를 뺀다. "결과를"과 "결과가"는 끝 글자만 다르다.
fn narrowed(own: Hunk, old: &[u16], new: &[u16]) -> Hunk {
    let (a, b) = (&old[own.old.clone()], &new[own.new.clone()]);
    let mut head = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    // 두 단위로 된 글자의 가운데에서 끊지 않는다.
    head -= usize::from(head > 0 && (0xD800..0xDC00).contains(&a[head - 1]));
    let rest = a.len().min(b.len()) - head;
    let mut tail = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(rest)
        .take_while(|(a, b)| a == b)
        .count();
    tail -= usize::from(tail > 0 && (0xDC00..0xE000).contains(&a[a.len() - tail]));
    Hunk {
        old: own.old.start + head..own.old.end - tail,
        new: own.new.start + head..own.new.end - tail,
    }
}

/// 낱말을 이루는 글자인가
pub(crate) fn is_letter(own: u16) -> bool {
    // 두 단위로 된 글자는 이모지나 드문 한자다. 나누지 않도록 낱말로 본다.
    (0xD800..0xE000).contains(&own) || char::from_u32(own.into()).is_some_and(char::is_alphanumeric)
}

fn has_letter(own: &[u16]) -> bool {
    own.iter().any(|own| is_letter(*own))
}

/// 잇달은 글자는 한 낱말, 빈칸과 부호는 하나씩. `walls`에서는 늘 끊는다.
fn words(text: &[u16], walls: &[usize]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = vec![];
    let mut inside = false;
    for (at, own) in text.iter().enumerate() {
        let letter = is_letter(*own);
        match out.last_mut().filter(|_| letter && inside && !walls.contains(&at)) {
            Some(last) => last.end = at + 1,
            None => out.push(at..at + 1),
        }
        inside = letter;
    }
    out
}
