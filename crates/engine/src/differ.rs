//! 두 글을 견주어 달라진 곳만 찾는다. 낱말로 먼저 맞추고 달라진 낱말 안에서만 글자로 좁힌다. 글자로만 맞추면 전혀 다른 두 문장에서도 우연히 같은 글자들이 이어져, 모양이 글자마다 섞인다.

use crate::quantities;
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
    hunks_between(old, new, (walls, &[]))
}

/// `hunks`와 같되, 두 글 저마다의 벽(이어 붙인 문단이 시작하는 자리)에서 낱말을 끊는다.
pub(crate) fn hunks_between(old: &[u16], new: &[u16], walls: (&[usize], &[usize])) -> Vec<Hunk> {
    let (a, b) = (words(old, walls.0), words(new, walls.1));
    let same = |(a, b): &(&Range<usize>, &Range<usize>)| old[(*a).clone()] == new[(*b).clone()];
    let head = a.iter().zip(&b).take_while(same).count();
    let rest = a.len().min(b.len()) - head;
    let tail = a.iter().rev().zip(b.iter().rev()).take(rest).take_while(same).count();
    let (a, b) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let start = |own: &[Range<usize>], nth: usize, after: usize| own.get(nth).map_or(after, |own| own.start);
    let end = |text: &[u16], count: usize| {
        let own = if std::ptr::eq(text, old) {
            words(text, walls.0)
        } else {
            words(text, walls.1)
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
        let is_open = |last: &Hunk, own: &Hunk| {
            let meets = |walls: &[usize], from: usize, to: usize| walls.iter().any(|wall| (from..=to).contains(wall));
            !meets(walls.0, last.old.end, own.old.start) && !meets(walls.1, last.new.end, own.new.start)
        };
        match out.last_mut() {
            Some(last)
                if replaces(last)
                    && replaces(&own)
                    && !has_letter(&old[last.old.end..own.old.start])
                    && is_open(last, &own) =>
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
pub(crate) fn common<A, B>(a: &[A], b: &[B], same: impl Fn(&A, &B) -> bool) -> Vec<(usize, usize)> {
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
pub(crate) fn narrowed(own: Hunk, old: &[u16], new: &[u16]) -> Hunk {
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

/// 사람에게 보일 덩어리들. 낱말이나 수의 가운데에서 잘린 것을 그 전체로 넓힌다: `0 → 5`가 아니라 `3,000 → 3,500`이다. 넓혀서 만나는 것은 하나로 잇는다. 되돌리는 범위에는 쓰지 않는다.
///
/// `hunks`가 준 것이거나, 두 글의 앞뒤에서 같은 것만 뗀 하나여야 한다: 덩어리 사이의 글은 두 글에서 같다. `walls`는 이어 붙인 문단이 시작하는 자리들로, 이것을 넘어 넓히지 않는다.
pub(crate) fn widened(mut own: Vec<Hunk>, old: &[u16], new: &[u16], walls: (&[usize], &[usize])) -> Vec<Hunk> {
    let numbers = (quantities::places(old), quantities::places(new));
    loop {
        let count = own.len();
        let mut out: Vec<Hunk> = vec![];
        // 덩어리마다 앞뒤로 넓힐 수 있는 것은 이웃까지다. 이웃에 닿으면 하나가 된다.
        let mut joins = false;
        for (nth, hunk) in own.iter().enumerate() {
            let before = nth.checked_sub(1).map_or(0, |at| own[at].old.end);
            let after = own.get(nth + 1).map_or(old.len(), |next| next.old.start);
            let room = |walls: &[usize], own: &Range<usize>, whole: usize| {
                let from = walls.iter().copied().filter(|at| *at <= own.start).max().unwrap_or(0);
                let to = walls.iter().copied().filter(|at| *at >= own.end).min().unwrap_or(whole);
                (own.start - from, to - own.end)
            };
            let (a, b) = (room(walls.0, &hunk.old, old.len()), room(walls.1, &hunk.new, new.len()));
            let (left, right) = (
                (hunk.old.start - before).min(a.0).min(b.0),
                (after - hunk.old.end).min(a.1).min(b.1),
            );
            // 벽에 막힌 것은 이웃에 닿은 것이 아니다.
            let meets = (left == hunk.old.start - before, right == after - hunk.old.end);
            let head = head_of(&hunk.old, old, &numbers.0).max(head_of(&hunk.new, new, &numbers.1));
            let tail = tail_of(&hunk.old, old, &numbers.0).max(tail_of(&hunk.new, new, &numbers.1));
            let wide = Hunk {
                old: hunk.old.start - head.min(left)..hunk.old.end + tail.min(right),
                new: hunk.new.start - head.min(left)..hunk.new.end + tail.min(right),
            };
            joins |= nth > 0 && meets.0 && head >= left && head > 0;
            match out.last_mut().filter(|_| joins) {
                Some(last) => (last.old.end, last.new.end) = (wide.old.end, wide.new.end),
                None => out.push(wide),
            }
            joins = nth + 1 < count && meets.1 && tail >= right && tail > 0;
        }
        if out == own {
            return out;
        }
        own = out;
    }
}

/// 낱말이나 수의 가운데에서 시작하면, 그 처음까지의 길이. 수에 붙은 조사("3,500이다")는 수가 아니라, 수이면 수의 끝까지만 본다.
fn head_of(own: &Range<usize>, text: &[u16], numbers: &[Range<usize>]) -> usize {
    if let Some(at) = numbers.iter().find(|at| at.start <= own.start && own.start < at.end) {
        return own.start - at.start;
    }
    if !text.get(own.start).is_some_and(|own| is_word(*own)) {
        return 0;
    }
    text[..own.start].iter().rev().take_while(|own| is_word(**own)).count()
}

/// 낱말이나 수의 가운데에서 끝나면, 그 끝까지의 길이
fn tail_of(own: &Range<usize>, text: &[u16], numbers: &[Range<usize>]) -> usize {
    if let Some(at) = numbers.iter().find(|at| at.start < own.end && own.end <= at.end) {
        return at.end - own.end;
    }
    if !own.end.checked_sub(1).is_some_and(|last| is_word(text[last])) {
        return 0;
    }
    text[own.end..].iter().take_while(|own| is_word(**own)).count()
}

/// 이어 붙어 한 낱말이 되는 글자인가. 이모지는 옆의 글자와 한 낱말이 아니다.
fn is_word(own: u16) -> bool {
    !(0xD800..0xE000).contains(&own) && is_letter(own)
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
    let mut walls = walls.to_vec();
    walls.sort_unstable();
    for (at, own) in text.iter().enumerate() {
        let letter = is_letter(*own);
        match out
            .last_mut()
            .filter(|_| letter && inside && walls.binary_search(&at).is_err())
        {
            Some(last) => last.end = at + 1,
            None => out.push(at..at + 1),
        }
        inside = letter;
    }
    out
}
