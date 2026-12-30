//! 두 표의 칸을 짝짓는다. 줄과 열을 따로 맞춘 뒤, 맞춘 자리에서 겹치는 칸끼리 한 묶음이다. 그래서 줄이나 열을 더하고 지우고, 칸을 합치고 나눈 것이 한 가지 길로 풀린다.

use super::every_text;
use doocom_model::{
    paragraph::{List, Paragraph},
    table::{Cell, Table},
};
use std::{collections::HashMap, sync::Arc};

/// 함께 견줄 칸들. 칸의 순번이고 읽는 차례다. 한쪽이 비면 새로 생겼거나 없어졌다.
#[derive(Debug, Default)]
pub(super) struct Block {
    pub old: Vec<usize>,
    pub new: Vec<usize>,
    /// 없어진 칸이면, 지금 표에서 그 자리를 가리킬 칸
    pub near: Option<Near>,
}

/// 없어진 칸의 이웃에 남은 칸
#[derive(Clone, Copy, Debug)]
pub(super) enum Near {
    Below(usize),
    Above(usize),
    Right(usize),
    Left(usize),
}

/// 맞추는 표의 크기. 걸리는 시간과 자리가 이것이다. 넘으면 하나뿐인 글을 먼저 맞추어 나눈다.
const MOST: usize = 250_000;
/// 자리마다 어느 칸인지 적을 표의 크기
const MOST_PLACES: usize = 2_000_000;

/// 줄(또는 열) 하나에서 시작하는 칸에 든, 글이 있는 문단. 칸의 글을 통째로 보면 합친 칸이 어느 칸과도 같지 않다.
struct Item {
    /// 칸이 놓인 맞춘 줄(열을 맞출 때만)과 글의 번호
    key: (usize, usize),
    /// 이 방향으로 합친 칸이 아니다.
    is_single: bool,
    /// 손대지 않은 칸은 두 문서가 문단을 나누어 가진다.
    first: *const Paragraph,
}

/// 두 표가 아주 크고 맞출 실마리가 없으면 `None`이다.
pub(super) fn pair(old: (&Table, &[List]), new: (&Table, &[List])) -> Option<Vec<Block>> {
    let mut names: HashMap<String, usize> = HashMap::new();
    let (from, to) = (named(old, &mut names), named(new, &mut names));
    let row = |own: &Cell| usize::from(own.row);
    let by_row = |own: &Cell| Some((row(own), 0, own.row_span == 1));
    let rows = align(
        &lines(old, &from, usize::from(old.0.rows), by_row),
        &lines(new, &to, usize::from(new.0.rows), by_row),
    )?;
    // 열은 맞춘 줄에서만 견준다.
    let from_row: HashMap<usize, usize> = rows.iter().copied().collect();
    let to_row: HashMap<usize, usize> = rows.iter().map(|own| (own.1, own.1)).collect();
    let by_column = |all: &HashMap<usize, usize>, own: &Cell| {
        // 합친 칸은 시작하던 줄을 지웠어도 남은 줄에 있다.
        let across = (row(own)..row(own) + usize::from(own.row_span).max(1)).find_map(|at| all.get(&at))?;
        Some((usize::from(own.column), *across, own.column_span == 1))
    };
    let columns = align(
        &lines(old, &from, usize::from(old.0.columns), |own| by_column(&from_row, own)),
        &lines(new, &to, usize::from(new.0.columns), |own| by_column(&to_row, own)),
    )?;
    let mut out = blocks(old.0, new.0, &rows, &columns)?;
    gather(&mut out, old, new);
    Some(out)
}

/// 옆 칸과 합친 뒤 제 줄이나 열이 지워진 칸은 자리를 잃었거나 빈칸이 되었지만, 글은 합친 칸에 있다. 그 칸과 함께 견준다.
fn gather(all: &mut Vec<Block>, old: (&Table, &[List]), new: (&Table, &[List])) {
    let texts = |list: &List| -> Vec<(String, *const Paragraph)> {
        let all = list.paragraphs.iter().map(|own| (every_text(own), Arc::as_ptr(own)));
        all.filter(|own| !own.0.trim().is_empty()).collect()
    };
    let mut gained: HashMap<String, (usize, *const Paragraph)> = HashMap::new();
    for (at, own) in all.iter().enumerate().filter(|(_, own)| !own.old.is_empty()) {
        let had: Vec<_> = own.old.iter().flat_map(|at| texts(&old.1[*at])).collect();
        let has: Vec<_> = own.new.iter().flat_map(|at| texts(&new.1[*at])).collect();
        if has.len() > had.len() {
            let more = has.into_iter().filter(|own| !had.iter().any(|had| had.0 == own.0));
            gained.extend(more.map(|own| (own.0, (at, own.1))));
        }
    }
    if gained.is_empty() {
        return;
    }
    for at in 0..all.len() {
        if all[at].new.iter().any(|at| !texts(&new.1[*at]).is_empty()) {
            continue;
        }
        // 자리는 남고 비기만 했으면, 옆 칸에 같은 글을 새로 쓴 것일 수 있다. 문단이 그대로 옮겨 간 것만 합친 것이다.
        let is_lost = all[at].new.is_empty();
        let homes: Vec<Option<usize>> = (all[at].old.iter())
            .flat_map(|at| texts(&old.1[*at]))
            .map(|own| gained.get(&own.0).filter(|to| is_lost || to.1 == own.1).map(|to| to.0))
            .collect();
        let home = homes.first().copied().flatten();
        if let Some(home) = home.filter(|home| homes.iter().all(|own| *own == Some(*home))) {
            let own = std::mem::take(&mut all[at].old);
            all[home].old.extend(own);
            all[home]
                .old
                .sort_unstable_by_key(|at| (old.0.cells[*at].row, old.0.cells[*at].column));
        }
    }
    all.retain(|own| !own.old.is_empty() || !own.new.is_empty());
}

/// 칸마다, 글이 있는 문단들의 번호. 같은 글이면 같다.
fn named<'a>(own: (&Table, &'a [List]), names: &mut HashMap<String, usize>) -> Vec<Vec<(usize, &'a Arc<Paragraph>)>> {
    let mut name = |own: &'a Arc<Paragraph>| {
        let text = every_text(own).trim().to_owned();
        let next = names.len();
        (!text.is_empty()).then(|| (*names.entry(text).or_insert(next), own))
    };
    let all = own.1.iter().take(own.0.cells.len());
    all.map(|own| own.paragraphs.iter().filter_map(&mut name).collect())
        .collect()
}

/// `place`는 칸이 든 줄(또는 열)과, 열을 맞출 때 그 칸이 놓인 맞춘 줄과, 합치지 않은 칸인가를 말한다.
fn lines(
    own: (&Table, &[List]),
    texts: &[Vec<(usize, &Arc<Paragraph>)>],
    count: usize,
    place: impl Fn(&Cell) -> Option<(usize, usize, bool)>,
) -> Vec<Vec<Item>> {
    let mut out: Vec<Vec<Item>> = (0..count).map(|_| vec![]).collect();
    for (cell, texts) in own.0.cells.iter().zip(texts) {
        let Some((line, across, is_single)) = place(cell) else {
            continue;
        };
        if let Some(own) = out.get_mut(line) {
            own.extend(texts.iter().map(|(name, paragraph)| Item {
                key: (across, *name),
                is_single,
                first: Arc::as_ptr(paragraph),
            }));
        }
    }
    out.iter_mut().for_each(|own| own.sort_by_key(|own| own.key));
    out
}

/// 글이 같은 칸이 많을수록 같은 줄이다. 빈칸이 같은 것은 근거가 아니다. 빈 줄을 더하면 빈칸이 많은 줄의 짝을 빼앗는다.
fn score(a: &[Item], b: &[Item]) -> u32 {
    let (mut i, mut j, mut out) = (0, 0, 0);
    while let (Some(x), Some(y)) = (a.get(i), b.get(j)) {
        match x.key.cmp(&y.key) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                out += match (x.is_single == y.is_single, x.first == y.first) {
                    (true, true) if x.is_single => UNTOUCHED,
                    (true, false) if x.is_single => SAME,
                    // 옆의 칸을 나누거나 합쳐 폭만 달라졌다.
                    (false, true) => SAME - 1,
                    // 여러 줄에 걸친 칸은 옆의 줄을 지우면 다음 줄에서 시작한다. 어느 줄인지는 조금만 말한다.
                    _ => 1,
                };
                (i, j) = (i + 1, j + 1);
            }
        }
    }
    out
}

/// 글만 같은 칸과, 손대지 않은 칸의 무게. 손대지 않은 것은 그 칸이라는 증거라, 우연히 같은 글보다 훨씬 무겁다.
const SAME: u32 = 4;
const UNTOUCHED: u32 = 12;

/// 두 표의 줄(또는 열)의 짝
fn align(a: &[Vec<Item>], b: &[Vec<Item>]) -> Option<Vec<(usize, usize)>> {
    let mut pairs = if a.len() * b.len() <= MOST {
        aligned(a.len(), b.len(), |i, j| score(&a[i], &b[j]))
    } else {
        let mut out = vec![];
        let (mut i, mut j) = (0, 0);
        for (to_i, to_j) in anchors(a, b).into_iter().chain([(a.len(), b.len())]) {
            if (to_i - i) * (to_j - j) > MOST {
                return None;
            }
            let part = aligned(to_i - i, to_j - j, |x, y| score(&a[i + x], &b[j + y]));
            out.extend(part.into_iter().map(|(x, y)| (i + x, j + y)));
            if to_i < a.len() {
                out.push((to_i, to_j));
            }
            (i, j) = (to_i + 1, to_j + 1);
        }
        out
    };
    let total = |own: &[(usize, usize)]| own.iter().map(|(i, j)| score(&a[*i], &b[*j])).sum::<u32>();
    if a.len() == b.len() {
        // 수가 그대로면 제자리가 먼저다. 두 칸의 글을 맞바꾼 것을 줄이 옮겨 간 것으로 보지 않는다.
        let still: Vec<(usize, usize)> = (0..a.len()).map(|at| (at, at)).collect();
        if total(&pairs) <= total(&still) + SAME {
            return Some(still);
        }
    }
    // 글이 모두 바뀐 줄은 짝을 고를 근거가 없다. 앞뒤가 정해진 사이에서 글이 있는 줄의 수나 줄의 수가 같으면 차례대로다.
    let (mut i, mut j, mut more) = (0, 0, vec![]);
    for &(to_i, to_j) in pairs.iter().chain([&(a.len(), b.len())]) {
        let written = |own: &[Vec<Item>], from: usize, to: usize| -> Vec<usize> {
            (from..to).filter(|at| !own[*at].is_empty()).collect()
        };
        let (olds, news) = (written(a, i, to_i), written(b, j, to_j));
        if olds.len() == news.len() {
            more.extend(olds.into_iter().zip(news));
        } else if to_i - i == to_j - j {
            more.extend((i..to_i).zip(j..to_j));
        }
        (i, j) = (to_i + 1, to_j + 1);
    }
    pairs.extend(more);
    pairs.sort_unstable();
    Some(pairs)
}

/// 두 표에 저마다 하나뿐인 글이 있는 줄들. 차례를 지키며 가장 많은 글이 맞는 것이다.
fn anchors(a: &[Vec<Item>], b: &[Vec<Item>]) -> Vec<(usize, usize)> {
    let single = |own: &[Vec<Item>]| {
        let mut out: HashMap<(usize, usize), Option<usize>> = HashMap::new();
        for (line, own) in own.iter().enumerate() {
            for own in own {
                out.entry(own.key).and_modify(|own| *own = None).or_insert(Some(line));
            }
        }
        out
    };
    let (from, to) = (single(a), single(b));
    let mut weights: HashMap<(usize, usize), u32> = HashMap::new();
    for (key, line) in from {
        if let (Some(i), Some(Some(j))) = (line, to.get(&key)) {
            *weights.entry((i, *j)).or_default() += 1;
        }
    }
    let mut all: Vec<((usize, usize), u32)> = weights.into_iter().collect();
    // 같은 줄에서는 뒤의 것부터 보아, 한 줄이 두 번 쓰이지 않는다.
    all.sort_unstable_by_key(|((i, j), _)| (*i, std::cmp::Reverse(*j)));
    // `j`까지의 가장 무거운 이음과 그 끝. 갈래의 크기가 2의 거듭제곱인 나무다.
    let mut tree: Vec<(u32, Option<usize>)> = vec![(0, None); b.len() + 1];
    let mut last: Vec<Option<usize>> = vec![];
    for (nth, ((_, j), weight)) in all.iter().enumerate() {
        let mut best = (0, None);
        let mut at = *j;
        while at > 0 {
            best = best.max(tree[at]);
            at &= at - 1;
        }
        last.push(best.1);
        let own = (best.0 + weight, Some(nth));
        let mut at = j + 1;
        while at < tree.len() {
            tree[at] = tree[at].max(own);
            at += at.isolate_lowest_one();
        }
    }
    let mut at = tree.iter().copied().max().and_then(|own| own.1);
    let mut out = vec![];
    while let Some(own) = at {
        out.push(all[own].0);
        at = last[own];
    }
    out.reverse();
    out
}

/// 차례를 지키며 점수의 합이 가장 큰 짝들. 점수가 0인 것은 짝이 아니다.
pub(super) fn aligned(a: usize, b: usize, score: impl Fn(usize, usize) -> u32) -> Vec<(usize, usize)> {
    let width = b + 1;
    let mut best = vec![0u32; (a + 1) * width];
    let mut own = vec![0u32; a * b];
    for i in (0..a).rev() {
        for j in (0..b).rev() {
            let here = score(i, j);
            own[i * b + j] = here;
            let paired = if here > 0 {
                here + best[(i + 1) * width + j + 1]
            } else {
                0
            };
            best[i * width + j] = paired.max(best[(i + 1) * width + j]).max(best[i * width + j + 1]);
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < a && j < b {
        let here = own[i * b + j];
        if here > 0 && best[i * width + j] == here + best[(i + 1) * width + j + 1] {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if best[i * width + j] == best[(i + 1) * width + j] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// 자리마다 놓인 칸
struct Places {
    columns: usize,
    all: Vec<Option<usize>>,
}

impl Places {
    fn of(own: &Table) -> Option<Places> {
        let (rows, columns) = (usize::from(own.rows), usize::from(own.columns));
        if rows * columns > MOST_PLACES {
            return None;
        }
        let mut all = vec![None; rows * columns];
        for (at, cell) in own.cells.iter().enumerate() {
            let (row, column) = (usize::from(cell.row), usize::from(cell.column));
            for row in row..(row + usize::from(cell.row_span)).min(rows) {
                for column in column..(column + usize::from(cell.column_span)).min(columns) {
                    all[row * columns + column] = Some(at);
                }
            }
        }
        Some(Places { columns, all })
    }

    fn at(&self, row: usize, column: usize) -> Option<usize> {
        self.all.get(row * self.columns + column).copied().flatten()
    }
}

/// 맞춘 자리에서 겹치는 칸끼리 묶는다.
fn blocks(old: &Table, new: &Table, rows: &[(usize, usize)], columns: &[(usize, usize)]) -> Option<Vec<Block>> {
    let (from, to) = (Places::of(old)?, Places::of(new)?);
    let count = old.cells.len();
    let mut roots: Vec<usize> = (0..count + new.cells.len()).collect();
    fn root(roots: &mut [usize], mut at: usize) -> usize {
        while roots[at] != at {
            roots[at] = roots[roots[at]];
            at = roots[at];
        }
        at
    }
    for (row, to_row) in rows {
        for (column, to_column) in columns {
            if let (Some(a), Some(b)) = (from.at(*row, *column), to.at(*to_row, *to_column)) {
                let (a, b) = (root(&mut roots, a), root(&mut roots, count + b));
                roots[a.max(b)] = a.min(b);
            }
        }
    }
    let mut out: HashMap<usize, Block> = HashMap::new();
    for at in 0..roots.len() {
        let own = out.entry(root(&mut roots, at)).or_default();
        if at < count {
            own.old.push(at)
        } else {
            own.new.push(at - count)
        }
    }
    let place = |own: &Cell| (own.row, own.column);
    let mut out: Vec<Block> = out.into_values().collect();
    for own in &mut out {
        own.old.sort_unstable_by_key(|at| place(&old.cells[*at]));
        own.new.sort_unstable_by_key(|at| place(&new.cells[*at]));
        if own.new.is_empty() {
            own.near = own.old.first().and_then(|at| near(&old.cells[*at], &to, rows, columns));
        }
    }
    // 읽는 차례. 지운 줄은 그 자리에 남은 줄의 앞에 한꺼번에 온다.
    let order = |own: &Block| {
        let cell = |at: usize| place(&new.cells[at]);
        let olds = own.old.first().map(|at| place(&old.cells[*at])).unwrap_or_default();
        let (at, group, column, side) = match (own.near, own.new.first()) {
            (_, Some(at)) => (cell(*at).0, 1, cell(*at).1, 1),
            (Some(Near::Below(at)), _) => (cell(at).0, 0, 0, 0),
            (Some(Near::Above(at)), _) => (cell(at).0, 2, 0, 0),
            (Some(Near::Right(at)), _) => (cell(at).0, 1, cell(at).1, 0),
            (Some(Near::Left(at)), _) => (cell(at).0, 1, cell(at).1, 2),
            (None, None) => (u16::MAX, 2, 0, 0),
        };
        (at, group, column, side, olds)
    };
    out.sort_by_key(order);
    Some(out)
}

/// 없어진 칸의 자리를 가리킬, 지금 표의 칸
fn near(gone: &Cell, to: &Places, rows: &[(usize, usize)], columns: &[(usize, usize)]) -> Option<Near> {
    let (row, column) = (usize::from(gone.row), usize::from(gone.column));
    let after = |all: &[(usize, usize)], at: usize| all.iter().find(|own| own.0 >= at).map(|own| own.1);
    let before = |all: &[(usize, usize)], at: usize| all.iter().rfind(|own| own.0 < at).map(|own| own.1);
    if let Some((_, row)) = rows.iter().find(|own| own.0 == row) {
        // 줄은 남았으니 열을 지웠다.
        let right = after(columns, column).and_then(|own| to.at(*row, own)).map(Near::Right);
        return right.or_else(|| before(columns, column).and_then(|own| to.at(*row, own)).map(Near::Left));
    }
    let column = after(columns, column).or_else(|| before(columns, column))?;
    let below = after(rows, row).and_then(|own| to.at(own, column)).map(Near::Below);
    below.or_else(|| before(rows, row).and_then(|own| to.at(own, column)).map(Near::Above))
}
