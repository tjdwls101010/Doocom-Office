//! 한 문서의 문단이 다른 문서의 어디인가. AI가 사본에서 일하는 동안 사람도 고쳤을 때, 두 문서의 같은 문단을 잇는다.
//!
//! 명령이 한 일은 명령이 남긴 걸음(`Step`)을 따라가므로 짐작이 없다. 사람이 한 일은 걸음이 남아 있지 않아 두 문서를 견준다. 고치지 않은 문단은 두 문서가 나누어 갖고 있어(`Arc`) 바로 알고, 고친 문단은 그 사이에서 글이 닮은 것끼리 잇는다. 어느 것인지 알 수 없으면 잇지 않는다.

use doocom_model::{
    document::Document,
    paragraph::{Control, Paragraph},
    position::{ParagraphPath, Position},
    step::{Moved, Side, Step, map_through},
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// 문단 하나를 부르는 수. 문단이 살아 있는 동안에만 뜻이 있으므로 문서를 빌리고 있는 함수 안에서만 쓴다.
fn key(own: &Arc<Paragraph>) -> usize {
    Arc::as_ptr(own) as usize
}

/// 길과 문단
type Placed = (ParagraphPath, Arc<Paragraph>);

/// 두 문서의 같은 문단들
#[derive(Clone)]
pub struct Trail {
    paths: HashMap<ParagraphPath, ParagraphPath>,
    /// 닮지 않아도 그 자리에 하나씩 남았으면 같은 문단으로 본다.
    is_loose: bool,
}

/// 두 문서에서 같은 명령이 다른 일을 했다.
#[derive(Debug, PartialEq, Eq)]
pub struct Differs;

impl Trail {
    /// 사람이 `from`을 고쳐 `to`가 됐다. 둘을 견주어 잇는다.
    pub fn between(from: &Document, to: &Document) -> Trail {
        Trail::paired(from, to, false)
    }

    /// 사람에게 어디인지 보일 때 쓴다. 칸의 `202`를 `357`로 새로 쓴 것처럼 닮은 데가 없어도, 앞뒤가 그대로인 곳에 하나씩 남았으면 그 자리다. 같은 문단이라고 믿고 고치는 데는 쓰지 않는다.
    pub fn loosely(from: &Document, to: &Document) -> Trail {
        Trail::paired(from, to, true)
    }

    fn paired(from: &Document, to: &Document, is_loose: bool) -> Trail {
        let mut own = Trail {
            paths: HashMap::new(),
            is_loose,
        };
        let body = |document: &Document| {
            document
                .paragraphs()
                .map(|(path, own)| (path, own.clone()))
                .collect::<Vec<_>>()
        };
        own.pair(&body(from), &body(to));
        own
    }

    pub fn path(&self, own: &ParagraphPath) -> Option<&ParagraphPath> {
        self.paths.get(own)
    }

    fn pair(&mut self, old: &[Placed], new: &[Placed]) {
        let places = |own: &[Placed]| {
            let mut out: HashMap<usize, Vec<usize>> = HashMap::new();
            for (at, (_, own)) in own.iter().enumerate() {
                out.entry(key(own)).or_default().push(at);
            }
            out
        };
        let (here, there) = (places(old), places(new));
        // 나누어 가진 문단. 한 문단이 여러 곳에 있으면 몇 번째인지로 가리고, 수가 다르면 알 수 없다.
        let mut same: Vec<(usize, usize)> = vec![];
        for (own, here) in &here {
            if let Some(there) = there.get(own).filter(|there| there.len() == here.len()) {
                same.extend(here.iter().copied().zip(there.iter().copied()));
            }
        }
        same.sort_unstable();
        for (a, b) in &same {
            self.same(&old[*a], &new[*b]);
        }
        // 차례가 그대로인 것들을 말뚝으로 삼아 그 사이의 고친 문단들을 짝짓는다. 사람이 다른 곳으로 옮긴 문단은 말뚝이 아니다.
        let known: (HashSet<usize>, HashSet<usize>) = same.iter().copied().unzip();
        let left = |range: std::ops::Range<usize>, known: &HashSet<usize>| {
            range.filter(|at| !known.contains(at)).collect::<Vec<_>>()
        };
        let (mut from, mut to) = (0, 0);
        for (a, b) in in_order(&same).into_iter().chain([(old.len(), new.len())]) {
            let (olds, news) = (left(from..a, &known.0), left(to..b, &known.1));
            for (a, b) in self.changed(old, &olds, new, &news) {
                self.paths.insert(old[a].0.clone(), new[b].0.clone());
                self.inside(&old[a], &new[b]);
            }
            (from, to) = (a + 1, b + 1);
        }
    }

    /// 고친 문단들을 차례를 지키며 짝짓는다. 한곳에 너무 많으면 글이 같은 것(모양만 바꾼 것)을 먼저 짝지어 그 사이로 나눈다.
    fn changed(&self, old: &[Placed], olds: &[usize], new: &[Placed], news: &[usize]) -> Vec<(usize, usize)> {
        if !self.is_loose && olds.len() <= MOST && news.len() <= MOST {
            return alike(old, olds, new, news);
        }
        let places = |all: &[Placed], own: &[usize]| {
            let mut out: HashMap<Vec<u16>, Vec<usize>> = HashMap::new();
            for at in own {
                out.entry(all_text(&all[*at].1)).or_default().push(*at);
            }
            out
        };
        let there = places(new, news);
        let mut same: Vec<(usize, usize)> = vec![];
        for (text, here) in places(old, olds) {
            if let Some(there) = there.get(&text).filter(|there| there.len() == here.len()) {
                same.extend(here.iter().copied().zip(there.iter().copied()));
            }
        }
        same.sort_unstable();
        let mut out = in_order(&same);
        for (olds, news) in gaps(&out, olds, news) {
            let near = match self.is_loose {
                true => alike_many(old, &olds, new, &news),
                false => alike(old, &olds, new, &news),
            };
            if self.is_loose {
                for (olds, news) in gaps(&near, &olds, &news) {
                    let pairs = olds.iter().copied().zip(news.iter().copied());
                    let fits = |(a, b): &(usize, usize)| has_box(&old[*a].1) == has_box(&new[*b].1);
                    out.extend(pairs.filter(|own| olds.len() == news.len() && fits(own)));
                }
            }
            out.extend(near);
        }
        out
    }

    /// 나누어 가진 문단이면 안에 든 것도 모두 같다.
    fn same(&mut self, old: &Placed, new: &Placed) {
        self.paths.insert(old.0.clone(), new.0.clone());
        let inner = old.1.inside(&old.0).zip(new.1.inside(&new.0));
        for ((a, own), (b, other)) in inner {
            self.same(&(a, own.clone()), &(b, other.clone()));
        }
    }

    /// 고친 문단에 놓인 것들의 안을 짝짓는다.
    fn inside(&mut self, old: &Placed, new: &Placed) {
        let (olds, news) = (boxes(old), boxes(new));
        if olds.len() == news.len() {
            for (a, b) in olds.iter().zip(&news) {
                let (cells, others) = (lists(a), lists(b));
                // 칸의 수가 같으면 칸끼리 짝짓는다. 한데 이어 견주면 글을 지운 칸이 원래 빈칸이던 옆 칸과 짝이 된다.
                if cells.len() == others.len() {
                    cells.iter().zip(&others).for_each(|(a, b)| self.pair(a, b));
                } else {
                    self.pair(a, b);
                }
            }
            return;
        }
        // 사람이 표나 각주를 더하거나 뺐다. 안의 문단을 나누어 가진 것끼리 짝짓는다.
        let holds = |own: &[Placed]| own.iter().map(|(_, own)| key(own)).collect::<HashSet<_>>();
        let news: Vec<_> = news.iter().map(|own| (holds(own), own)).collect();
        for old in &olds {
            let mine = holds(old);
            let mut shared = news.iter().filter(|(own, _)| !own.is_disjoint(&mine));
            if let (Some((_, own)), None) = (shared.next(), shared.next()) {
                self.pair(old, own);
            }
        }
    }

    /// 이어진 두 문서에 같은 명령을 실행했다. 두 쪽의 걸음을 따라 길을 옮기고, 새로 생긴 문단은 같은 걸음이 만든 것끼리 잇는다.
    pub fn walk(&self, own: &Walked<'_>, other: &Walked<'_>) -> Result<Trail, Differs> {
        let (mine, theirs) = (Walk::of(own.steps), Walk::of(other.steps));
        let (made, others) = (mine.made(), theirs.made());
        let mut out = Trail {
            paths: HashMap::with_capacity(self.paths.len()),
            is_loose: self.is_loose,
        };
        for (a, b) in &self.paths {
            match (mine.path(a), theirs.path(b)) {
                (Some(a), Some(b)) => _ = out.paths.insert(a, b),
                (None, None) => {}
                _ => return Err(Differs),
            }
        }
        // 문단을 나누고, 지우고, 끼운 걸음은 두 쪽이 같은 차례여야 한다.
        if made.len() != others.len() {
            return Err(Differs);
        }
        for ((kind, a), (other, b)) in made.iter().zip(&others) {
            if kind != other || a.len() != b.len() {
                return Err(Differs);
            }
            for (a, b) in a.iter().zip(b) {
                match (a, b) {
                    (Some(a), Some(b)) => _ = out.paths.entry(a.clone()).or_insert_with(|| b.clone()),
                    (None, None) => {}
                    _ => return Err(Differs),
                }
            }
        }
        out.fill(own.after, other.after);
        Ok(out)
    }

    /// 이어진 문단에 새로 놓인 표나 각주의 안을 차례로 잇는다. 놓인 것의 갈래와 글의 수가 다르면 잇지 않는다.
    fn fill(&mut self, own: &Document, other: &Document) {
        let mut pending: Vec<_> = self.paths.iter().map(|(a, b)| (a.clone(), b.clone())).collect();
        while let Some((a, b)) = pending.pop() {
            let (Some(mine), Some(theirs)) = (own.paragraph(&a), other.paragraph(&b)) else {
                continue;
            };
            if !has_box(mine) {
                continue;
            }
            let (mine, theirs) = (boxes(&(a, mine.clone())), boxes(&(b, theirs.clone())));
            // 이미 이은 것은 어디로 갔는지 안다.
            let known: HashSet<&ParagraphPath> = mine
                .iter()
                .flatten()
                .filter_map(|(path, _)| self.paths.get(path))
                .collect();
            let new = mine
                .iter()
                .filter(|own| own.iter().all(|(path, _)| !self.paths.contains_key(path)));
            let others = theirs
                .iter()
                .filter(|own| own.iter().all(|(path, _)| !known.contains(path)));
            let (new, others): (Vec<_>, Vec<_>) = (new.collect(), others.collect());
            let fits = new.len() == others.len() && new.iter().zip(&others).all(|(a, b)| a.len() == b.len());
            let new: Vec<_> = new.into_iter().flatten().map(|(path, _)| path.clone()).collect();
            let others: Vec<_> = others.into_iter().flatten().map(|(path, _)| path.clone()).collect();
            if fits {
                for (a, b) in new.into_iter().zip(others) {
                    self.paths.insert(a.clone(), b.clone());
                    pending.push((a, b));
                }
            }
        }
    }
}

/// 명령 묶음 하나가 한 일
pub struct Walked<'a> {
    pub steps: &'a [Step],
    pub after: &'a Document,
}

/// 걸음들을 문단의 길만 따라가기 좋게 묶은 것. 글자를 바꾼 걸음은 그 문단에 놓인 표의 자리만 바꾸므로 문단마다 모아 둔다. 문서 전체에서 말을 바꾸면 그런 걸음이 문단 수만큼 된다.
pub struct Walk {
    stages: Vec<Stage>,
    /// 걸음마다, 그 뒤에 일어난 첫 묶음
    after: Vec<usize>,
}

enum Stage {
    Texts(HashMap<ParagraphPath, Vec<Step>>),
    /// 문단이나 목록의 자리를 바꾸는 걸음
    Structure(Step),
}

/// 걸음의 갈래와, 그 걸음이 만든 문단들이 끝에 있는 곳. 뒤 걸음이 지웠으면 없다.
type Made = (std::mem::Discriminant<Step>, Vec<Option<ParagraphPath>>);

impl Walk {
    pub fn of(steps: &[Step]) -> Walk {
        let mut stages: Vec<Stage> = vec![];
        let mut after = vec![];
        // 뒤의 글자 걸음을 마지막 묶음에 더해도 되는가
        let mut open = false;
        for step in steps {
            // 표의 안과 밖을 한데 모으면, 밖에서 표가 밀린 뒤의 길로 안의 걸음을 찾지 못한다.
            let level = match stages.last() {
                Some(Stage::Texts(own)) if open => own.keys().next().map(depth),
                _ => None,
            };
            match step {
                // 모양을 바꾼 것은 자리를 옮기지 않는다. 바깥의 글자가 바뀐 뒤의 길이면 뒤에 올 바깥의 걸음과 섞지 않는다.
                Step::Format { path } => open &= level.is_some_and(|own| own >= depth(path)),
                Step::Text { path, .. } => {
                    if level != Some(depth(path)) {
                        stages.push(Stage::Texts(HashMap::new()));
                    }
                    if let Some(Stage::Texts(own)) = stages.last_mut() {
                        own.entry(path.clone()).or_default().push(step.clone());
                    }
                    open = true;
                }
                step => stages.push(Stage::Structure(step.clone())),
            }
            open &= !matches!(stages.last(), Some(Stage::Structure(_)));
            after.push(stages.len());
        }
        Walk { stages, after }
    }

    /// 자리를 바꾼 `step`번째 걸음 바로 앞에 `path`였던 문단이 끝에 있는 곳
    pub fn path_before(&self, step: usize, path: ParagraphPath) -> Option<ParagraphPath> {
        self.path_after(self.after[step] - 1, path)
    }

    /// `step`번째 걸음 바로 뒤에 `path`였던 문단이 끝에 있는 곳
    pub fn path_since(&self, step: usize, path: ParagraphPath) -> Option<ParagraphPath> {
        self.path_after(self.after[step], path)
    }

    /// 이 문단이 간 곳. 지워졌거나 앞 문단에 이어졌으면 없다.
    pub fn path(&self, path: &ParagraphPath) -> Option<ParagraphPath> {
        self.path_after(0, path.clone())
    }

    fn path_after(&self, stage: usize, mut path: ParagraphPath) -> Option<ParagraphPath> {
        for stage in &self.stages[stage..] {
            path = match stage {
                Stage::Texts(texts) => moved_inside(texts, path)?,
                Stage::Structure(Step::Join { path: above, .. }) if path == above.with_index(above.index() + 1) => {
                    return None;
                }
                Stage::Structure(step) => {
                    let start = Position { path, offset: 0 };
                    match step.map(&start, Side::Before) {
                        Moved::To(own) => own.path,
                        Moved::Deleted(_) => return None,
                    }
                }
            };
        }
        Some(path)
    }

    fn made(&self) -> Vec<Made> {
        let own = self.stages.iter().enumerate().filter_map(|(index, stage)| {
            let Stage::Structure(step) = stage else { return None };
            let new = match step {
                Step::Split { path, .. } => vec![path.with_index(path.index() + 1)],
                Step::Insert { path, count } => (0..*count).map(|at| path.with_index(path.index() + at)).collect(),
                Step::NewLists { owner, lists } => {
                    let paths = |(list, count): &(usize, usize)| {
                        let first = ParagraphPath::inside(owner, *list, 0);
                        (0..*count).map(move |index| first.with_index(index))
                    };
                    lists.iter().flat_map(paths).collect()
                }
                _ => vec![],
            };
            let new = new.into_iter().map(|own| self.path_after(index + 1, own));
            Some((std::mem::discriminant(step), new.collect()))
        });
        own.collect()
    }
}

/// 몇 겹 안의 문단인가
fn depth(path: &ParagraphPath) -> usize {
    std::iter::successors(path.owner(), |(owner, _)| owner.path.owner()).count()
}

/// 글자가 바뀐 문단에 놓인 표의 안에 있었으면, 그 표를 따라간 길
fn moved_inside(texts: &HashMap<ParagraphPath, Vec<Step>>, path: ParagraphPath) -> Option<ParagraphPath> {
    let Some((mut owner, list)) = path.owner() else {
        return Some(path);
    };
    owner.path = moved_inside(texts, owner.path)?;
    for step in texts.get(&owner.path).into_iter().flatten() {
        match step.map_character(&owner) {
            Moved::To(own) => owner = own,
            Moved::Deleted(_) => return None,
        }
    }
    Some(ParagraphPath::inside(&owner, list, path.index()))
}

/// 짝들 가운데 차례가 그대로인 가장 많은 것. 첫 수로 늘어서 있어야 한다.
pub fn in_order(own: &[(usize, usize)]) -> Vec<(usize, usize)> {
    // `ends[n]`은 길이가 n+1인 가장 좋은 줄의 끝이고, `before`는 그 앞의 것이다.
    let mut ends: Vec<usize> = vec![];
    let mut before: Vec<Option<usize>> = vec![];
    for (at, (_, own_at)) in own.iter().enumerate() {
        let length = ends.partition_point(|end| own[*end].1 < *own_at);
        before.push(length.checked_sub(1).map(|own| ends[own]));
        match ends.get_mut(length) {
            Some(end) => *end = at,
            None => ends.push(at),
        }
    }
    let mut out: Vec<_> = std::iter::successors(ends.last().copied(), |at| before[*at])
        .map(|at| own[at])
        .collect();
    out.reverse();
    out
}

/// 짝들 사이마다 남은 것들
fn gaps(pairs: &[(usize, usize)], olds: &[usize], news: &[usize]) -> Vec<(Vec<usize>, Vec<usize>)> {
    let (mut from, mut to, mut out) = (0, 0, vec![]);
    for (a, b) in pairs.iter().copied().chain([(usize::MAX, usize::MAX)]) {
        let within = |own: &[usize], from: usize, to: usize| {
            let start = own.partition_point(|own| *own < from);
            own[start..own.partition_point(|own| *own < to)].to_vec()
        };
        out.push((within(olds, from, a), within(news, to, b)));
        (from, to) = (a.saturating_add(1), b.saturating_add(1));
    }
    out
}

/// 이보다 많은 문단이 한곳에서 바뀌었으면 비슷한 것을 찾지 않는다. 걸리는 시간이 두 수의 곱이다.
const MOST: usize = 200;
/// 그만큼씩 나누어 견주는 일은 이만큼만 한다.
const WINDOWS: usize = 12;

fn seen<'a>(all: &'a [Placed], own: &[usize]) -> Vec<Seen<'a>> {
    own.iter().map(|at| Seen::of(&all[*at].1)).collect()
}

/// `alike`가 견주지 않을 만큼 많으면 먼저 양 끝에서 하나씩 짝짓고, 남은 것이 그래도 많으면 앞에서부터 나누어 견준다. 모든 문단의 말을 바꾸고 한 문단을 끼웠을 때 전부가 한 곳이 되지 않게 한다. 비슷한 줄이 되풀이되면 어긋날 수 있어, 보이는 데만 쓴다.
fn alike_many(old: &[Placed], olds: &[usize], new: &[Placed], news: &[usize]) -> Vec<(usize, usize)> {
    if olds.len() <= MOST && news.len() <= MOST {
        return alike(old, olds, new, news);
    }
    let (a, b) = (seen(old, olds), seen(new, news));
    let score = |at: usize, other: usize| match (a.get(at), b.get(other)) {
        (Some(own), Some(other)) => own.likeness(other, false).unwrap_or(0),
        _ => 0,
    };
    let most = olds.len().min(news.len());
    // 옆의 것과 더 닮았으면 거기서 어긋난 것이다.
    let head = (0..most).take_while(|at| {
        let own = score(*at, *at);
        own > 0 && own >= score(*at, at + 1) && own >= score(at + 1, *at)
    });
    let head = head.count();
    let back = |own: usize| (olds.len() - 1 - own, news.len() - 1 - own);
    let tail = (0..most - head).take_while(|own| {
        let (at, other) = back(*own);
        let own = score(at, other);
        let near = |at: Option<usize>, other: Option<usize>| at.zip(other).map_or(0, |(at, other)| score(at, other));
        own > 0 && own >= near(Some(at), other.checked_sub(1)) && own >= near(at.checked_sub(1), Some(other))
    });
    let tail = tail.count();
    let mut out: Vec<(usize, usize)> = (0..head).map(|at| (olds[at], news[at])).collect();
    let (mut from, mut to) = (head, head);
    let (last, end) = (olds.len() - tail, news.len() - tail);
    for _ in 0..WINDOWS {
        let window = |own: usize, last: usize| own..last.min(own + MOST);
        let near = alike(old, &olds[window(from, last)], new, &news[window(to, end)]);
        // 닮은 것이 없으면 뒤도 아주 다른 글이다.
        let Some(own) = near.last().copied() else { break };
        out.extend(near);
        from = olds.partition_point(|at| *at <= own.0);
        to = news.partition_point(|at| *at <= own.1);
    }
    out.extend((0..tail).rev().map(back).map(|(at, other)| (olds[at], news[other])));
    out
}

/// 두 무리에서 차례를 지키며 가장 많이 닮은 것끼리 짝짓는다. 반 넘게 닮지 않은 것은 짝이 아니다.
fn alike(old: &[Placed], olds: &[usize], new: &[Placed], news: &[usize]) -> Vec<(usize, usize)> {
    if olds.is_empty() || news.is_empty() || olds.len() > MOST || news.len() > MOST {
        return vec![];
    }
    let alone = olds.len() == 1 && news.len() == 1;
    let (a, b) = (seen(old, olds), seen(new, news));
    let score = |at: usize, other: usize| a[at].likeness(&b[other], alone);
    // `best[a][b]`는 `a`와 `b`부터 뒤로 짝지어 얻는 가장 큰 닮음이다.
    let mut best = vec![vec![0; news.len() + 1]; olds.len() + 1];
    for a in (0..olds.len()).rev() {
        for b in (0..news.len()).rev() {
            let paired = score(a, b).map_or(0, |own| own + best[a + 1][b + 1]);
            best[a][b] = paired.max(best[a + 1][b]).max(best[a][b + 1]);
        }
    }
    let (mut a, mut b, mut out) = (0, 0, vec![]);
    while a < olds.len() && b < news.len() {
        if best[a][b] == best[a + 1][b] {
            a += 1;
        } else if best[a][b] == best[a][b + 1] {
            b += 1;
        } else {
            out.push((olds[a], news[b]));
            (a, b) = (a + 1, b + 1);
        }
    }
    out
}

/// 두 문단이 얼마나 닮았는가(1000분의). 반이 안 되면 없다. 표가 든 문단은 바깥에 글이 거의 없으므로 안에 든 문단을 나누어 가졌는지로 본다.
pub fn likeness(old: &Arc<Paragraph>, new: &Arc<Paragraph>, alone: bool) -> Option<usize> {
    Seen::of(old).likeness(&Seen::of(new), alone)
}

/// 여러 문단과 견줄 문단. 표가 들었으면 안의 문단을 모으는 데 오래 걸려 한 번만 한다.
struct Seen<'a> {
    own: &'a Paragraph,
    /// 표나 글상자가 들었으면, 안의 문단들과 안팎의 글
    inner: Option<(HashSet<usize>, Vec<u16>)>,
}

impl<'a> Seen<'a> {
    fn of(own: &'a Arc<Paragraph>) -> Seen<'a> {
        let inner = has_box(own).then(|| {
            let all = boxes(&(ParagraphPath::body(0, 0), own.clone()));
            (all.iter().flatten().map(|(_, own)| key(own)).collect(), all_text(own))
        });
        Seen { own, inner }
    }

    fn likeness(&self, new: &Seen<'_>, alone: bool) -> Option<usize> {
        let (a, b) = (self.own.units(), new.own.units());
        match (&self.inner, &new.inner) {
            (Some((mine, text)), Some((theirs, other))) => {
                let shared = mine.intersection(theirs).count();
                if shared > 0 {
                    return Some(500 + 500 * shared / mine.len().max(theirs.len()));
                }
                // 안의 문단이 모두 새것이다. 칸이 하나인 표처럼 견줄 것이 적으면 안팎의 글로 본다.
                like_text(text, other).filter(|own| *own > 500)
            }
            (Some((_, text)), None) => like_text(text, &all_text(new.own)).filter(|own| *own > 500),
            (None, Some((_, other))) => like_text(&all_text(self.own), other).filter(|own| *own > 500),
            // 사이에 하나씩만 남았는데 빈 문단에 글을 쓴 것이면 그 문단이다.
            (None, None) if alone && (a.is_empty() || b.is_empty()) => Some(500),
            (None, None) => like_text(a, b),
        }
    }
}

fn like_text(a: &[u16], b: &[u16]) -> Option<usize> {
    let longest = a.len().max(b.len());
    let (head, tail) = around(a, b);
    let same = head + tail;
    // 짧은 문단에 길게 이어 쓴 것도 그 문단이다.
    let grown = same > 0 && same == a.len().min(b.len());
    let own = (same * 1000).checked_div(longest).unwrap_or(500);
    (own >= 500 || grown).then_some(own.max(500))
}

/// 앞과 뒤에서 같은 글자의 수
fn around(a: &[u16], b: &[u16]) -> (usize, usize) {
    let head = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let rest = a.len().min(b.len()) - head;
    let tail = a.iter().rev().zip(b.iter().rev()).take(rest);
    (head, tail.take_while(|(a, b)| a == b).count())
}

fn all_text(own: &Paragraph) -> Vec<u16> {
    let mut out: Vec<u16> = own
        .units()
        .iter()
        .filter(|own| **own != doocom_model::paragraph::OBJECT)
        .copied()
        .collect();
    for (_, own) in own.inside(&ParagraphPath::body(0, 0)) {
        out.extend(all_text(own));
        out.push(u16::from(b'\n'));
    }
    out
}

fn has_box(own: &Paragraph) -> bool {
    own.controls().any(|(_, own)| !own.lists.is_empty())
}

/// 문단에 놓인, 글을 품은 것마다 바로 안의 문단들
fn boxes((path, own): &Placed) -> Vec<Vec<Placed>> {
    let mut out: Vec<(usize, Vec<Placed>)> = vec![];
    for (inner, own) in own.inside(path) {
        let Some((owner, _)) = inner.owner() else { continue };
        match out.last_mut() {
            Some((at, last)) if *at == owner.offset => last.push((inner, own.clone())),
            _ => out.push((owner.offset, vec![(inner, own.clone())])),
        }
    }
    out.into_iter().map(|(_, own)| own).collect()
}

/// 한 상자의 문단들을 칸마다 나눈 것
fn lists(own: &[Placed]) -> Vec<&[Placed]> {
    own.chunk_by(|(a, _), (b, _)| a.same_list(b)).collect()
}

/// 안에 든 글을 비운 문단. 바깥만 견줄 때 쓴다.
pub fn hollow(own: &Paragraph) -> Paragraph {
    let mut own = own.clone();
    let at: Vec<usize> = own.controls().map(|(at, _)| at).collect();
    for at in at {
        if let Some(control) = own.control_mut(at) {
            control.lists.iter_mut().for_each(|own| own.paragraphs.clear());
        }
    }
    own
}

pub fn same_outside(old: &Arc<Paragraph>, new: &Arc<Paragraph>) -> bool {
    Arc::ptr_eq(old, new) || old.units() == new.units() && hollow(old) == hollow(new)
}

/// 사람이 직접 고치거나 새로 넣은 문단 하나
struct Hand {
    /// 사람이 고친 문서에서의 자리. 부딪혔을 때 말한다.
    first: ParagraphPath,
    /// 지금까지의 명령들을 지난 자리와 내용
    now: ParagraphPath,
    own: Arc<Paragraph>,
    /// 글만 고쳤는가. 모양까지 고쳤으면 그 위에 다른 모양을 입히지 않는다.
    only_writes: bool,
    /// Return으로 떼어 낸 뒷부분이 있으면, 그것이 몇 번째 것인가. 둘은 한 문단이었으므로 모양을 함께 입거나 함께 입지 않는다.
    tail: Option<usize>,
}

/// `base`에서 `now`까지 사람이 직접 고치거나 새로 넣은 문단들. 안쪽 글만 바뀐 바깥 문단은 들지 않는다.
///
/// 명령이 이 문단들의 글을 바꾸면 결과를 넣을 수 없다. 사람이 글만 고친 문단에 모양만 입히는 것은 괜찮다. 문서 전체의 글꼴을 바꾸는 동안 아무 데나 한 글자를 쳤다고 모두 버리지 않는다.
pub struct Hands(Vec<Hand>);

impl Hands {
    pub fn between(base: &Document, now: &Document, trail: &Trail) -> Hands {
        let before: HashMap<&ParagraphPath, &ParagraphPath> = trail.paths.iter().map(|(a, b)| (b, a)).collect();
        // 짝을 잃은 옛 문단의 글이, 고친 문단에서 늘어난 글에 들어 있으면 그 문단을 이어 붙인 것이다. 이은 글에는 명령을 내린 적이 없다.
        let gone: Vec<&Arc<Paragraph>> = base
            .every_paragraph()
            .filter(|(path, own)| !own.is_empty() && trail.path(path).is_none())
            .map(|(_, own)| own)
            .collect();
        let mut joined: HashSet<usize> = HashSet::new();
        for (path, own) in now.every_paragraph() {
            let was = before.get(&path).and_then(|own| base.paragraph(own));
            if let Some(was) = was.filter(|was| !gone.is_empty() && was.units() != own.units()) {
                let (head, end) = around(was.units(), own.units());
                let grown = &own.units()[head..own.len() - end];
                if gone.iter().any(|gone| holds_text(grown, gone.units())) {
                    joined.insert(key(own));
                }
            }
        }
        let mut out = vec![];
        for (path, own) in now.every_paragraph() {
            let was = before.get(&path).and_then(|own| base.paragraph(own));
            if was.is_some_and(|was| same_outside(was, own)) {
                continue;
            }
            let only_writes = match was {
                Some(was) => writes_only(was, own),
                // 새 문단은 이웃과 같은 모양이면 글을 쓴 것이다. Return으로 나눈 문단이 그렇다.
                None => {
                    let beside = [path.index().checked_sub(1), Some(path.index() + 1)];
                    let mut beside = beside
                        .into_iter()
                        .flatten()
                        .filter_map(|index| now.paragraph(&path.with_index(index)));
                    beside.any(|other| looks_like(own, other))
                }
            };
            out.push(Hand {
                now: path.clone(),
                first: path,
                own: own.clone(),
                only_writes: only_writes && !joined.contains(&key(own)),
                tail: None,
            });
        }
        for index in 0..out.len() {
            let Some(was) = before.get(&out[index].first).and_then(|own| base.paragraph(own)) else {
                continue;
            };
            let next = out[index].first.with_index(out[index].first.index() + 1);
            let is_new = |own: &Hand| own.first == next && !before.contains_key(&own.first);
            let tail = out.iter().position(is_new);
            // 앞 조각에서 빠진 글이 새 문단에 있으면 둘로 나눈 것이다.
            let (head, end) = around(was.units(), out[index].own.units());
            let lost = &was.units()[head..was.len() - end];
            out[index].tail = tail.filter(|tail| !lost.is_empty() && holds_text(out[*tail].own.units(), lost));
        }
        Hands(out)
    }

    pub fn holds(&self, path: &ParagraphPath) -> bool {
        self.0.iter().any(|own| own.now == *path)
    }

    /// 명령 묶음 하나를 지난 뒤의 것들로 옮긴다. 사람의 글이 바뀌었거나 사라졌으면 그 자리를 준다.
    pub fn pass(&mut self, walked: &Walked<'_>) -> Result<(), ParagraphPath> {
        let walk = Walk::of(walked.steps);
        let mut dressed = vec![];
        for hand in &mut self.0 {
            let now = walk
                .path(&hand.now)
                .and_then(|path| Some((walked.after.paragraph(&path)?.clone(), path)));
            let keeps = |new: &Arc<Paragraph>| {
                same_outside(&hand.own, new)
                    || hand.only_writes
                        && new.units() == hand.own.units()
                        && hollow(new).inlines() == hollow(&hand.own).inlines()
            };
            let Some((new, path)) = now.filter(|(own, _)| keeps(own)) else {
                return Err(hand.first.clone());
            };
            dressed.push(!same_outside(&hand.own, &new));
            (hand.now, hand.own) = (path, new);
        }
        let torn = self
            .0
            .iter()
            .enumerate()
            .find(|(index, own)| own.tail.is_some_and(|tail| dressed[*index] != dressed[tail]));
        torn.map_or(Ok(()), |(_, own)| Err(own.first.clone()))
    }

    /// 새로 넣은 문단인데 `path`들 사이에 있는 것까지 더한다. 고른 문단들 사이에 사람이 끼운 문단은 고른 곳의 것이다.
    pub fn between_chosen(&self, trail: &Trail, chosen: &HashSet<ParagraphPath>) -> HashSet<ParagraphPath> {
        let known: HashSet<&ParagraphPath> = trail.paths.values().collect();
        let new: HashSet<&ParagraphPath> = self
            .0
            .iter()
            .map(|own| &own.first)
            .filter(|own| !known.contains(own))
            .collect();
        let is_chosen_beside = |path: &ParagraphPath, back: bool| {
            let mut at = path.clone();
            while new.contains(&at) {
                let Some(next) = (if back {
                    at.index().checked_sub(1)
                } else {
                    Some(at.index() + 1)
                }) else {
                    return false;
                };
                at = at.with_index(next);
            }
            chosen.contains(&at)
        };
        let between = new
            .iter()
            .filter(|own| is_chosen_beside(own, true) && is_chosen_beside(own, false));
        chosen.iter().chain(between.copied()).cloned().collect()
    }
}

/// 문단의 모양은 그대로고, 남은 글자들의 모양도 자리마다 그대로인가
fn writes_only(was: &Paragraph, own: &Paragraph) -> bool {
    if (was.para_shape, was.style, was.breaks) != (own.para_shape, own.style, own.breaks) {
        return false;
    }
    let (head, tail) = around(was.units(), own.units());
    let shapes = |own: &Paragraph, range: std::ops::Range<usize>| -> Vec<_> {
        let start = range.start;
        own.shapes_in(range)
            .map(|(at, id)| (at.start - start, at.end - start, id))
            .collect()
    };
    let old: HashSet<_> = was.shapes().iter().map(|own| own.shape).collect();
    let (a, b) = (was.len(), own.len());
    shapes(was, 0..head) == shapes(own, 0..head)
        && shapes(was, a - tail..a) == shapes(own, b - tail..b)
        && own.shapes().iter().all(|own| old.contains(&own.shape))
}

fn holds_text(own: &[u16], text: &[u16]) -> bool {
    !text.is_empty() && own.windows(text.len()).any(|own| own == text)
}

fn looks_like(own: &Paragraph, other: &Paragraph) -> bool {
    let shapes = |own: &Paragraph| own.shapes().iter().map(|own| own.shape).collect::<HashSet<_>>();
    (own.para_shape, own.style) == (other.para_shape, other.style) && shapes(own).is_subset(&shapes(other))
}

/// 고쳐도 되는 곳. 고른 글이나 칸들이다.
pub struct Scope {
    start: Document,
    /// 고칠 수 있는 문단들. 그 안에 든 것도 고칠 수 있다.
    inside: HashSet<ParagraphPath>,
    /// 고칠 수 있는 문단을 품은 바깥 문단들
    holding: HashSet<ParagraphPath>,
}

impl Scope {
    pub fn new(document: &Document, inside: HashSet<ParagraphPath>) -> Scope {
        let outward = |own: &ParagraphPath| {
            let own = std::iter::successors(own.owner(), |(owner, _)| owner.path.owner());
            own.map(|(owner, _)| owner.path).collect::<Vec<_>>()
        };
        Scope {
            start: document.clone(),
            holding: inside.iter().flat_map(outward).collect(),
            inside,
        }
    }

    pub fn inside(&self) -> &HashSet<ParagraphPath> {
        &self.inside
    }

    /// 바깥의 문단이 바뀌었거나 사라졌으면 그 자리. `after`에서의 길이다.
    pub fn broken(&self, after: &Document) -> Option<ParagraphPath> {
        if self.start.sections.len() != after.sections.len() {
            return Some(ParagraphPath::body(0, 0));
        }
        let sections = self.start.sections.iter().zip(&after.sections).enumerate();
        sections.into_iter().find_map(|(section, (old, new))| {
            let first = ParagraphPath::body(section, 0);
            self.broken_list(after, &old.paragraphs, &new.paragraphs, &first, &first)
        })
    }

    /// 바깥 문단은 빠짐없이 앞의 차례대로 남아 있고, 새 문단은 고칠 수 있는 문단이 있던 틈에만 있어야 한다.
    fn broken_list(
        &self,
        document: &Document,
        old: &[Arc<Paragraph>],
        new: &[Arc<Paragraph>],
        from: &ParagraphPath,
        to: &ParagraphPath,
    ) -> Option<ParagraphPath> {
        let (mut next, mut open) = (0, false);
        // 마지막으로 찾은 바깥 문단의 뒤
        let mut passed = 0;
        let skip = |next: &mut usize, open: &mut bool| {
            while *next < old.len() && self.inside.contains(&from.with_index(*next)) {
                (*next, *open) = (*next + 1, true);
            }
        };
        skip(&mut next, &mut open);
        for (index, own) in new.iter().enumerate() {
            let path = to.with_index(index);
            if let Some(expected) = old.get(next) {
                let here = from.with_index(next);
                let found = match Arc::ptr_eq(expected, own) {
                    true => Some(None),
                    false if self.holding.contains(&here) => {
                        self.broken_holder(document, (expected, &here), (own, &path))
                    }
                    false => None,
                };
                match found {
                    Some(None) => {
                        (next, open, passed) = (next + 1, false, index + 1);
                        skip(&mut next, &mut open);
                        continue;
                    }
                    Some(broken) => return broken,
                    None => {}
                }
            }
            if !open {
                return Some(path);
            }
        }
        // 바깥 문단 하나가 없다. 고친 것이면 새 문단으로 보여 틈을 지나왔으므로, 가장 닮은 것이 그 자리다.
        let gone = old.get(next)?;
        let alike = new.iter().enumerate().skip(passed);
        let alike = alike.filter_map(|(at, own)| Some((likeness(gone, own, false)?, at)));
        let at = alike.max().map_or(new.len().saturating_sub(1), |(_, at)| at);
        Some(to.with_index(at))
    }

    /// 고칠 수 있는 칸을 품은 문단. 같은 문단이 아니면 `None`이고, 같은 문단이면 그 안에서 바깥이 바뀐 자리를 준다.
    #[allow(clippy::option_option)]
    fn broken_holder(
        &self,
        document: &Document,
        (old, from): (&Arc<Paragraph>, &ParagraphPath),
        (new, to): (&Arc<Paragraph>, &ParagraphPath),
    ) -> Option<Option<ParagraphPath>> {
        let (mut a, mut b) = (hollow(old), hollow(new));
        let is_free = |at: usize, list: usize, own: &Control| {
            let owner = Position {
                path: from.clone(),
                offset: at,
            };
            let own = &own.lists[list].paragraphs;
            !own.is_empty()
                && (0..own.len()).all(|index| self.inside.contains(&ParagraphPath::inside(&owner, list, index)))
        };
        let places: Vec<(usize, Arc<Control>)> = old.controls().map(|(at, own)| (at, own.clone())).collect();
        let mut whole = HashSet::new();
        for (at, control) in &places {
            let (Some(a), Some(b)) = (a.control_mut(*at), b.control_mut(*at)) else {
                return None;
            };
            let Some(table) = &control.table else { continue };
            let free: Vec<bool> = (0..table.cells.len())
                .map(|list| list < control.lists.len() && is_free(*at, list, control))
                .collect();
            if free.iter().all(|own| *own) && a.kind == b.kind {
                // 칸을 모두 골랐으면 표를 고른 것이다.
                *b = a.clone();
                whole.insert(*at);
                continue;
            }
            let (Some(a), Some(b)) = (a.table.as_deref_mut(), b.table.as_deref_mut()) else {
                return None;
            };
            if a.cells.len() != b.cells.len() {
                return None;
            }
            for ((a, b), free) in a.cells.iter_mut().zip(&mut b.cells).zip(free) {
                let same_place =
                    (a.row, a.column, a.row_span, a.column_span) == (b.row, b.column, b.row_span, b.column_span);
                if free && same_place {
                    // 고른 칸의 배경과 여백은 고른 곳의 것이다.
                    *b = a.clone();
                } else if self.differs_in_lines_only(document, a.border_fill, b.border_fill) {
                    // 맞닿은 변은 옆 칸도 함께 갖는다.
                    b.border_fill = a.border_fill;
                }
            }
        }
        if a != b {
            return None;
        }
        for (at, control) in &places {
            if whole.contains(at) {
                continue;
            }
            let (_, other) = new.controls().find(|(own, _)| own == at)?;
            let owner = |path: &ParagraphPath| Position {
                path: path.clone(),
                offset: *at,
            };
            for (list, (a, b)) in control.lists.iter().zip(&other.lists).enumerate() {
                if is_free(*at, list, control) {
                    continue;
                }
                let first = |path| ParagraphPath::inside(&owner(path), list, 0);
                let broken = self.broken_list(document, &a.paragraphs, &b.paragraphs, &first(from), &first(to));
                if broken.is_some() {
                    return Some(broken);
                }
            }
        }
        Some(None)
    }

    fn differs_in_lines_only(
        &self,
        after: &Document,
        old: Option<doocom_model::style::BorderFillId>,
        new: Option<doocom_model::style::BorderFillId>,
    ) -> bool {
        let of = |document: &Document, id: Option<doocom_model::style::BorderFillId>| {
            let own = id
                .and_then(|id| document.styles.border_fills.get(id.0))
                .cloned()
                .unwrap_or_default();
            doocom_model::style::BorderFill {
                left: None,
                right: None,
                top: None,
                bottom: None,
                ..own
            }
        };
        of(&self.start, old) == of(after, new)
    }
}

/// 문단에 놓인 것을 따라간다. 몇 번째 것인지로 찾고, 수나 종류가 달라졌으면 `None`이다.
pub fn follow_object(old: &Paragraph, new: &Paragraph, at: &Position, path: ParagraphPath) -> Option<Position> {
    let nth = old.controls().position(|(own, _)| own == at.offset)?;
    let kinds = |own: &Paragraph| own.controls().map(|(_, own)| own.kind).collect::<Vec<_>>();
    if kinds(old) != kinds(new) {
        return None;
    }
    let (offset, _) = new.controls().nth(nth)?;
    Some(Position { path, offset })
}

/// 걸음들을 따라간 자리. 지워진 곳에 있었으면 그 자리에 올라온 글의 앞이고, 거기 아무것도 없으면 바로 앞이나 바깥의 문단이다. 바로 그 자리에 글이 들어왔으면 `side`가 어느 쪽에 설지 정한다.
pub fn stand(steps: &[Step], document: &Document, own: &Position, side: Side) -> Option<Position> {
    let (Moved::To(at) | Moved::Deleted(at)) = map_through(steps, own, side);
    let mut at = Some(at);
    while let Some(own) = at {
        if document.paragraph(&own.path).is_some() {
            return Some(own);
        }
        let above = (0..own.path.index()).rev().map(|index| own.path.with_index(index));
        for path in above {
            if let Some(paragraph) = document.paragraph(&path) {
                let offset = paragraph.len();
                return Some(Position { path, offset });
            }
        }
        at = own.path.owner().map(|(owner, _)| owner);
    }
    None
}
