//! 고친 곳마다 무엇이 무엇으로 바뀌었는지: 사람에게 보일 토막들과, 종이에서 그것이 놓인 자리들.
//!
//! 되돌리는 단위(곳)와 보일 토막은 다르다. 문단을 나누거나 이으면 옮겨 갔을 뿐인 글이 한 곳에서는 지운 글이고 옆 곳에서는 새 글이다. 그래서 맞닿은 곳들을 함께 견준 뒤, 나온 토막을 그 글을 가진 곳에 나누어 준다.

use super::{
    Change, Entry, Review,
    cells::{self, Near, aligned},
    every_text,
    spots::Compared,
};
use crate::{
    address::Address,
    differ::{Hunk, common, hunks_between, is_letter, narrowed, widened},
    edit::is_visible,
    queries::kind_of,
};
use doocom_model::{
    document::Document,
    paragraph::{Control, ControlKind, List, ListRole, OBJECT, Paragraph, Setting},
    position::{ParagraphPath, Position},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ops::Range,
    sync::Arc,
};
use unicode_segmentation::UnicodeSegmentation;

/// 사람에게 보일 토막 하나. 낱말과 수의 전체로 넓힌 것이라, 되돌리는 범위와 다르다.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ShownChange {
    /// 옛 글. 더하기만 했으면 비었다.
    pub before: String,
    /// 지금 글. 지우기만 했으면 비었다.
    pub after: String,
    /// 바로 앞과 뒤의, 바뀌지 않은 글. 어디인지 알 만큼이다.
    pub head: String,
    pub tail: String,
    /// 지금 문서에서 시작하는 자리
    pub at: Address,
    /// 길어서 잘랐다.
    pub is_cut: bool,
}

/// 종이에 표시할 자리 하나. 넓히지 않은 정확한 범위다.
#[derive(Clone, Debug)]
pub(crate) struct Touched {
    pub path: ParagraphPath,
    pub what: Touch,
    /// 이 자리를 만든 토막의 순번. 빈 문단을 지운 것처럼 보일 글이 없으면 없다.
    pub change: Option<usize>,
    /// 통째로 더한 문단 안에 든 표나 글상자의 글이다. 바깥 문단이 이미 새 글로 표시된다.
    pub is_inner: bool,
}

#[derive(Clone, Debug)]
pub(crate) enum Touch {
    /// 새로 쓴 글
    Written(Range<usize>),
    /// 글이 빠진 자리
    Cut(usize),
    /// 새로 쓴 글이 든 낱말의 전체. 종이에서 진하게 칠할 만큼이고, 줄과 되돌리는 범위에는 쓰지 않는다.
    Word(Range<usize>),
    /// 문단이 통째로 빠졌다. `path`의 문단 앞이면 참이다.
    Gone { above: bool },
}

/// 한 곳의 토막들과 자리들
#[derive(Default)]
pub(super) struct Told {
    pub changes: Vec<ShownChange>,
    pub touched: Vec<Touched>,
    /// 이으며 없앤 문단이거나 나누며 생긴 문단이고, 그 글을 주고받은 곳이 이것이다. 토막과 자리도 거기에 있다.
    pub held_by: Option<usize>,
}

/// 토막의 글 하나는 이만큼까지다.
const LONGEST: usize = 400;
/// 토막의 앞뒤에 보일 글의 길이
const AROUND: usize = 30;
/// 함께 견줄 두 글의 길이. 넘으면 곳마다 따로 견준다.
const MOST_JOINED: usize = 1_000_000;
/// 문단이나 개체를 짝지을 때 채울 표의 크기. 넘으면 짝짓지 않는다.
const MOST_PAIRED: usize = 250_000;

/// 견줄 글의 한 문단
#[derive(Clone, Copy)]
struct Part<'a> {
    /// 이 글을 가진 곳의 순번
    owner: usize,
    units: &'a [u16],
    /// 지금 문서의 문단이면 그 길
    path: Option<&'a ParagraphPath>,
    /// `units`의 글자마다 그 문단에서의 자리. 없으면 그대로다.
    places: Option<&'a [usize]>,
    /// 통째로 없앤 문단이면 그 자리: 이웃 문단과, 그 앞인가
    gone: Option<(&'a ParagraphPath, bool)>,
}

impl Part<'_> {
    fn place(&self, at: usize) -> usize {
        self.places.map_or(at, |own| own[at])
    }
}

/// 이어 붙인 문단들. 사이에 아무것도 넣지 않는다. 넣으면 나누고 이은 것이 글이 바뀐 것처럼 보인다.
struct Joined<'a> {
    units: Vec<u16>,
    parts: Vec<Part<'a>>,
    /// 문단마다 시작하는 자리
    starts: Vec<usize>,
}

impl<'a> Joined<'a> {
    fn new(parts: Vec<Part<'a>>) -> Joined<'a> {
        let (mut units, mut starts) = (vec![], vec![]);
        for own in &parts {
            starts.push(units.len());
            units.extend_from_slice(own.units);
        }
        Joined { units, parts, starts }
    }

    fn end(&self, part: usize) -> usize {
        self.starts.get(part + 1).copied().unwrap_or(self.units.len())
    }

    /// 이 범위가 걸친 문단마다의 순번과, 그 문단 안에서의 범위. 빈 범위면 없다.
    fn pieces(&self, range: &Range<usize>) -> Vec<(usize, Range<usize>)> {
        let all = (0..self.parts.len()).filter_map(|part| {
            let (start, end) = (self.starts[part], self.end(part));
            let own = range.start.max(start)..range.end.min(end);
            (own.start < own.end).then(|| (part, own.start - start..own.end - start))
        });
        all.collect()
    }

    /// 이 범위의 글. 문단이 바뀌는 곳은 줄바꿈이다.
    fn text(&self, range: &Range<usize>) -> String {
        let all = self.pieces(range).into_iter();
        let all = all.map(|(part, own)| plain(&self.parts[part].units[own]));
        all.collect::<Vec<_>>().join("\n")
    }
}

/// 문단에서 사람이 보는 글과, 글자마다의 자리. 구역 설정이나 책갈피처럼 보이지 않는 것은 문단을 지우면 이웃으로 넘어가므로, 두면 글이 바뀐 것처럼 보인다.
struct Seen {
    units: Vec<u16>,
    /// 끝에 문단의 끝을 하나 더 둔다.
    places: Vec<usize>,
}

impl Seen {
    fn of(own: &Paragraph) -> Seen {
        let hidden: Vec<usize> = own
            .controls()
            .filter(|(_, own)| !is_visible(own))
            .map(|(at, _)| at)
            .collect();
        let places: Vec<usize> = (0..own.len()).filter(|at| hidden.binary_search(at).is_err()).collect();
        Seen {
            units: places.iter().map(|at| own.units()[*at]).collect(),
            places: places.into_iter().chain([own.len()]).collect(),
        }
    }

    fn part<'a>(&'a self, owner: usize, path: Option<&'a ParagraphPath>) -> Part<'a> {
        Part {
            owner,
            units: &self.units,
            path,
            places: Some(&self.places),
            gone: None,
        }
    }
}

/// 개체 글자를 뺀 글. 캡션의 번호("표 1 이름")를 빼면 빈칸 둘이 남으므로 하나로 한다.
fn plain(units: &[u16]) -> String {
    const SPACE: u16 = b' ' as u16;
    let mut out: Vec<u16> = vec![];
    let mut after_object = false;
    for unit in units {
        if *unit != OBJECT {
            if !(after_object && *unit == SPACE && out.last() == Some(&SPACE)) {
                out.push(*unit);
            }
            after_object = false;
        } else {
            after_object = true;
        }
    }
    String::from_utf16_lossy(&out)
}

/// 앞부분만. 눈에 보이는 글자의 가운데에서 자르지 않는다.
fn shorten(text: String) -> (String, bool) {
    match text.grapheme_indices(true).nth(LONGEST) {
        Some((at, _)) => (text[..at].to_owned(), true),
        None => (text, false),
    }
}

/// 보이기 전의 토막
struct Raw {
    owner: usize,
    before: String,
    after: String,
    head: String,
    tail: String,
    at: Option<(ParagraphPath, usize)>,
    touched: Vec<(ParagraphPath, Touch, bool)>,
}

/// 두 글을 견준 결과와, 바뀐 글자의 수
struct Compare {
    raws: Vec<Raw>,
    size: usize,
    /// 두 글이 다른 자리 모두. 나누고 이은 자리의 빈칸까지다.
    hunks: Vec<Hunk>,
}

fn compare(old: &Joined, new: &Joined) -> Compare {
    let hunks = hunks_between(&old.units, &new.units, (&old.starts, &new.starts));
    // 문단이 나뉘거나 이어진 자리의 빈칸은 글이 아니다. 나누며 없어지고 이으며 생긴다. 문단 안의 띄어쓰기와, 두 글에 다 있는 경계의 띄어쓰기(들여 쓴 빈칸)는 글이다.
    let is_blank = |own: &[u16]| {
        own.iter()
            .all(|own| char::from_u32((*own).into()).is_some_and(char::is_whitespace))
    };
    let meets = |own: &Joined, range: &Range<usize>| {
        let mut inner = own.starts.iter().skip(1);
        inner.any(|at| (range.start..=range.end).contains(at))
    };
    let (mut joints, mut exact): (Vec<Hunk>, Vec<Hunk>) = (vec![], vec![]);
    for own in &hunks {
        // 한쪽이 통째로 비었으면 나누고 이은 것이 아니라 더하거나 없앤 것이다. 그 문단의 들여 쓴 빈칸은 글이다.
        let is_one_sided = old.parts.is_empty() || new.parts.is_empty();
        if is_one_sided || meets(old, &own.old) == meets(new, &own.new) {
            exact.push(own.clone());
            continue;
        }
        // 경계의 빈칸이 옆의 바뀐 낱말에 붙어 있으면 떼어 낸다.
        let bare = |text: &[u16], own: &Range<usize>| {
            let all = &text[own.clone()];
            let head = all.iter().take_while(|own| is_blank(&[**own])).count();
            let tail = all[head..].iter().rev().take_while(|own| is_blank(&[**own])).count();
            own.start + head..own.end - tail
        };
        let core = Hunk {
            old: bare(&old.units, &own.old),
            new: bare(&new.units, &own.new),
        };
        let sides = [
            (own.old.start..core.old.start, own.new.start..core.new.start),
            (core.old.end..own.old.end, core.new.end..own.new.end),
        ];
        joints.extend(
            sides
                .into_iter()
                .filter(|(old, new)| !old.is_empty() || !new.is_empty())
                .map(|(old, new)| Hunk { old, new }),
        );
        let core = narrowed(core, &old.units, &new.units);
        if !core.old.is_empty() || !core.new.is_empty() {
            exact.push(core);
        }
    }
    // 버린 것도 두 글이 다른 자리다. 거기를 넘어 넓히면 앞뒤의 길이가 어긋난다.
    let walls = |starts: &[usize], own: fn(&Hunk) -> &Range<usize>| -> Vec<usize> {
        let ends = joints.iter().flat_map(|at| [own(at).start, own(at).end]);
        starts.iter().copied().chain(ends).collect()
    };
    let walls = (walls(&old.starts, |own| &own.old), walls(&new.starts, |own| &own.new));
    let size = exact.iter().map(|own| own.old.len() + own.new.len()).sum();
    let mut wide: Vec<Hunk> = vec![];
    for own in widened(exact.clone(), &old.units, &new.units, (&walls.0, &walls.1)) {
        // 빈칸 하나를 사이에 둔 것은 사람에게 한 토막이다: '편집기를 → 작업'과 '+ 도구를'이 아니라 '편집기를 → 작업 도구를'이다.
        let is_near = |last: &&mut Hunk| {
            let between = last.old.end..own.old.start;
            let is_open = |walls: &[usize], from: usize, to: usize| !walls.iter().any(|at| (from..=to).contains(at));
            !between.is_empty()
                && is_blank(&old.units[between.clone()])
                && is_open(&walls.0, between.start, between.end)
                && is_open(&walls.1, last.new.end, own.new.start)
        };
        match wide.last_mut().filter(is_near) {
            Some(last) => {
                (last.old.end, last.new.end) = (own.old.end, own.new.end);
                // '도구를 '처럼 다음 낱말과의 빈칸까지 넣은 것이었으면, 잇고 나서는 두 글이 같은 빈칸으로 끝난다.
                let ends = |last: &Hunk| {
                    let (a, b) = (&old.units[last.old.clone()], &new.units[last.new.clone()]);
                    a.last().is_some_and(|own| is_blank(&[*own])) && a.last() == b.last()
                };
                while ends(last) {
                    (last.old.end, last.new.end) = (last.old.end - 1, last.new.end - 1);
                }
            }
            None => wide.push(own),
        }
    }
    let mut raws = vec![];
    let mut exact = exact.into_iter().peekable();
    for (nth, shown) in wide.iter().enumerate() {
        let before = nth.checked_sub(1).map_or(0, |at| wide[at].new.end);
        let after = wide.get(nth + 1).map_or(new.units.len(), |own| own.new.start);
        let part = |at: usize| new.starts.partition_point(|start| *start <= at).saturating_sub(1);
        // 앞뒤의 글은 같은 문단에서만 가져온다.
        let (first, last) = (
            part(shown.new.start),
            part(shown.new.end.saturating_sub(1).max(shown.new.start)),
        );
        let start = new.starts.get(first).copied().unwrap_or(0).max(before);
        let end = if new.parts.is_empty() {
            0
        } else {
            new.end(last).min(after)
        };
        let head = plain(&new.units[start.min(shown.new.start)..shown.new.start]);
        let head = head.rsplit('\n').next().unwrap_or_default().to_owned();
        let tail = plain(&new.units[shown.new.end..end.max(shown.new.end)]);
        let tail = tail.split('\n').next().unwrap_or_default().to_owned();
        let mut inside = vec![];
        // 끝의 빈칸을 뺀 토막은 정확한 덩어리보다 짧을 수 있다. 시작한 것은 다 든다.
        let is_inside = |own: &Hunk| {
            own.old.end <= shown.old.end && own.new.end <= shown.new.end
                || own.old.start < shown.old.end
                || own.new.start < shown.new.end
        };
        while let Some(own) = exact.next_if(is_inside) {
            inside.push(own);
        }
        raws.extend(divide(old, new, shown, &inside, last_of(&head), first_of(&tail)));
    }
    Compare { raws, size, hunks }
}

/// 뒤의 `AROUND`자. 더 있으면 낱말의 가운데에서 시작하지 않게 하고 `…`을 붙인다.
fn last_of(text: &str) -> String {
    let all: Vec<&str> = text.graphemes(true).collect();
    let Some(cut) = all.len().checked_sub(AROUND).filter(|own| *own > 0) else {
        return text.to_owned();
    };
    let is_blank = |own: &&str| own.trim().is_empty();
    // 띄어 쓰지 않은 긴 글이면 그냥 자른다.
    let word = all[cut..].iter().take(AROUND / 2).position(is_blank);
    format!("…{}", all[cut + word.map_or(0, |own| own + 1)..].concat())
}

fn first_of(text: &str) -> String {
    let all: Vec<&str> = text.graphemes(true).take(AROUND + 1).collect();
    if all.len() <= AROUND {
        return text.to_owned();
    }
    let is_blank = |own: &&str| own.trim().is_empty();
    let word = all[AROUND / 2..AROUND].iter().rposition(is_blank);
    format!("{}…", all[..word.map_or(AROUND, |own| AROUND / 2 + own)].concat())
}

/// 넓힌 덩어리 하나를 그 글을 가진 곳마다 나눈다. `inside`는 거기 든 정확한 덩어리들이다.
fn divide(old: &Joined, new: &Joined, shown: &Hunk, inside: &[Hunk], head: String, tail: String) -> Vec<Raw> {
    let mut out: Vec<Raw> = vec![];
    let mut put = |owner: usize, before: String, after: String, at: Option<(ParagraphPath, usize)>| -> usize {
        let known = out.iter().position(|own| own.owner == owner);
        let index = known.unwrap_or_else(|| {
            out.push(Raw {
                owner,
                before: String::new(),
                after: String::new(),
                head: String::new(),
                tail: String::new(),
                at,
                touched: vec![],
            });
            out.len() - 1
        });
        let add = |to: &mut String, own: String| {
            if !to.is_empty() && !own.is_empty() {
                to.push('\n');
            }
            to.push_str(&own);
        };
        add(&mut out[index].before, before);
        add(&mut out[index].after, after);
        index
    };
    let here = |part: usize, at: usize| {
        let own = &new.parts[part];
        own.path.map(|path| (path.clone(), own.place(at)))
    };
    // 새 글이 있으면 그 글을 가진 곳의 것이고, 옛 글은 맨 앞의 곳에 보인다.
    let news = new.pieces(&shown.new);
    let olds = old.pieces(&shown.old);
    for (nth, (part, range)) in news.iter().enumerate() {
        let before = if nth == 0 { old.text(&shown.old) } else { String::new() };
        let after = plain(&new.parts[*part].units[range.clone()]);
        put(new.parts[*part].owner, before, after, here(*part, range.start));
    }
    if news.is_empty() {
        for (part, range) in &olds {
            let own = &old.parts[*part];
            let place = cut_place(new, shown.new.start, own.owner).map(|(path, at, _)| (path, at));
            let place = place.or_else(|| own.gone.map(|(path, _)| (path.clone(), 0)));
            put(own.owner, plain(&own.units[range.clone()]), String::new(), place);
        }
    }
    let mut mark = |owner: usize, path: ParagraphPath, what: Touch| {
        // 나누며 뒷부분의 글을 지우면, 지운 글은 앞 곳의 것이지만 토막은 뒤의 곳이 갖는다.
        let at = out.iter().position(|own| own.owner == owner).unwrap_or(0);
        if let Some(own) = out.get_mut(at) {
            own.touched.push((path, what, false));
        }
    };
    // 글자의 뒤는 다음 글자의 자리가 아니라 그 글자의 다음이다. 사이에 뺀 설정이 있을 수 있다.
    let placed = |range: &Range<usize>| {
        let all = new.pieces(range).into_iter().filter_map(|(part, range)| {
            let part = &new.parts[part];
            Some((
                part.owner,
                part.path?.clone(),
                part.place(range.start)..part.place(range.end - 1) + 1,
            ))
        });
        all.collect::<Vec<_>>()
    };
    if inside.iter().any(|own| !own.new.is_empty()) {
        for (owner, path, range) in placed(&shown.new) {
            mark(owner, path, Touch::Word(range));
        }
    }
    for own in inside {
        for (owner, path, range) in placed(&own.new) {
            mark(owner, path, Touch::Written(range));
        }
        if !own.new.is_empty() {
            continue;
        }
        for (part, range) in old.pieces(&own.old) {
            let gone = &old.parts[part];
            // 문단이 통째로 빠졌으면 문단 사이의 선이고, 아니면 글 가운데의 자리다.
            match gone.gone.filter(|_| range.len() == gone.units.len()) {
                Some((path, above)) => mark(gone.owner, path.clone(), Touch::Gone { above }),
                None => {
                    if let Some((path, at, _)) = cut_place(new, own.new.start, gone.owner) {
                        mark(gone.owner, path, Touch::Cut(at));
                    }
                }
            }
        }
    }
    let whole = out.len();
    for (nth, own) in out.iter_mut().enumerate() {
        if nth == 0 {
            own.head.clone_from(&head);
        }
        if nth + 1 == whole {
            own.tail.clone_from(&tail);
        }
    }
    out
}

/// 이어 붙인 지금 글의 `at`에서 글이 빠졌다. 문단의 경계면 그 글을 가진 곳의 문단을 먼저 고른다.
fn cut_place(new: &Joined, at: usize, owner: usize) -> Option<(ParagraphPath, usize, usize)> {
    let holds = |part: &usize| (new.starts[*part]..=new.end(*part)).contains(&at) && new.parts[*part].path.is_some();
    let all: Vec<usize> = (0..new.parts.len()).filter(holds).collect();
    let own = all.iter().find(|part| new.parts[**part].owner == owner);
    let part = *own.or(all.first())?;
    let own = &new.parts[part];
    let inside = at - new.starts[part];
    // 문단의 끝은 마지막 글자의 다음이다.
    let place = match own.places {
        Some(places) if inside >= places.len() => places.last().copied().unwrap_or(0),
        _ => own.place(inside),
    };
    own.path.map(|path| (path.clone(), place, part))
}

// ---- 안에 든 것 ----

/// 한 목록이나 문단의 안을 견주며 모은 것
struct Inside<'a> {
    owner: usize,
    /// 통째로 더한 문단의 안이다.
    is_inner: bool,
    /// 없어진 칸의 글을 보는 중이면, 지금 문서에서 그 자리를 가리킬 곳
    near: Option<(ParagraphPath, Touch)>,
    out: &'a mut Vec<Raw>,
}

/// 안에 글이 있는, 화면에 보이는 것들
fn holders(own: &Paragraph) -> impl Iterator<Item = (usize, &Arc<Control>)> {
    own.controls()
        .filter(|(_, own)| is_visible(own) && !own.lists.is_empty())
}

impl Inside<'_> {
    /// 새로 생긴 문단의 글과 그 안의 글
    fn added(&mut self, path: &ParagraphPath, own: &Paragraph) {
        self.one(None, Some((path, own)));
        for (at, control) in holders(own) {
            self.control(None, Some((path, at, control)));
        }
    }

    /// 없어진 문단의 글과 그 안의 글. 지금 문서에는 자리가 없다.
    fn removed(&mut self, own: &Paragraph) {
        self.one(Some(own), None);
        for (_, control) in holders(own) {
            self.control(Some(control), None);
        }
    }

    /// 문단 하나의 글만
    fn one(&mut self, old: Option<&Paragraph>, new: Option<(&ParagraphPath, &Paragraph)>) {
        let (old, new) = (old.map(Seen::of), new.map(|(path, own)| (path, Seen::of(own))));
        let before = Joined::new(old.iter().map(|own| own.part(self.owner, None)).collect());
        let after = Joined::new(new.iter().map(|(path, own)| own.part(self.owner, Some(path))).collect());
        self.take(compare(&before, &after).raws);
    }

    fn take(&mut self, raws: Vec<Raw>) {
        for mut own in raws {
            own.touched.iter_mut().for_each(|own| own.2 = self.is_inner);
            if let Some((path, what)) = &self.near {
                own.at = Some((path.clone(), 0));
                own.touched
                    .push((path.clone(), what.clone(), !matches!(what, Touch::Cut(_))));
            }
            self.out.push(own);
        }
    }

    /// 표나 글상자나 각주 하나의 안. `new`는 그것이 놓인 문단과 자리다.
    fn control(&mut self, old: Option<&Control>, new: Option<(&ParagraphPath, usize, &Control)>) {
        let olds = old.map_or(&[][..], |own| &own.lists);
        let news = new.map_or(&[][..], |own| &own.2.lists);
        // 지금 목록의 문단들과 그 길
        let texts = |at: usize| -> Vec<(ParagraphPath, &Arc<Paragraph>)> {
            let Some((path, offset, _)) = new.filter(|_| is_shown(&news[at])) else {
                return vec![];
            };
            let owner = Position {
                path: path.clone(),
                offset,
            };
            let first = ParagraphPath::inside(&owner, at, 0);
            let all = news[at].paragraphs.iter().enumerate();
            all.map(|(at, own)| (first.with_index(at), own)).collect()
        };
        let gone = |at: usize| olds[at].paragraphs.iter().filter(move |_| is_shown(&olds[at]));
        let tables = (
            old.and_then(|own| own.table.as_deref()),
            new.and_then(|own| own.2.table.as_deref()),
        );
        let cells = |own: Option<&doocom_model::table::Table>| own.map_or(0, |own| own.cells.len());
        if let (Some(from), Some(to)) = tables {
            // 맞출 수 없으면 틀이 바뀌었다고만 말한다.
            for own in cells::pair((from, olds), (to, news)).unwrap_or_default() {
                self.near = own.near.and_then(|near| {
                    let mut all = texts(match near {
                        Near::Below(at) | Near::Above(at) | Near::Right(at) | Near::Left(at) => at,
                    })
                    .into_iter();
                    let is_first = matches!(near, Near::Below(_) | Near::Right(_));
                    let (path, own) = if is_first { all.next() } else { all.next_back() }?;
                    // 줄을 지웠으면 줄 사이의 선이고, 열을 지웠으면 옆 칸의 글에서 빠진 자리다.
                    let what = match near {
                        Near::Below(_) => Touch::Gone { above: true },
                        Near::Above(_) => Touch::Gone { above: false },
                        Near::Right(_) => Touch::Cut(own.text_start()),
                        Near::Left(_) => Touch::Cut(own.len()),
                    };
                    Some((path, what))
                });
                let from: Vec<&Arc<Paragraph>> = own.old.iter().flat_map(|at| gone(*at)).collect();
                let to: Vec<_> = own.new.iter().flat_map(|at| texts(*at)).collect();
                self.texts(&from, &to);
                self.near = None;
            }
        }
        // 캡션과 글상자의 글은 쓰임이 같은 것끼리다. 한쪽만 있으면 모든 목록이 여기로 온다.
        let skip = if tables.0.is_some() && tables.1.is_some() {
            (cells(tables.0), cells(tables.1))
        } else {
            (0, 0)
        };
        let (a, b): (Vec<usize>, Vec<usize>) = ((skip.0..olds.len()).collect(), (skip.1..news.len()).collect());
        let pairs = common(&a, &b, |a, b| olds[*a].role == news[*b].role);
        for (from, to) in all_of(&pairs, a.len(), b.len()) {
            let from: Vec<&Arc<Paragraph>> = from.into_iter().flat_map(|at| gone(a[at])).collect();
            let to: Vec<_> = to.into_iter().flat_map(|at| texts(b[at])).collect();
            self.texts(&from, &to);
        }
    }

    /// 한 목록이나, 합치고 나눈 칸들의 문단들. 같은 것끼리 먼저 맞추고 그 사이만 견준다.
    fn texts(&mut self, olds: &[&Arc<Paragraph>], news: &[(ParagraphPath, &Arc<Paragraph>)]) {
        if news.is_empty() {
            return olds.iter().for_each(|own| self.removed(own));
        }
        if olds.is_empty() {
            return news.iter().for_each(|(path, own)| self.added(path, own));
        }
        let is_same = |a: &Arc<Paragraph>, b: &Arc<Paragraph>| Arc::ptr_eq(a, b) || a == b;
        let head = olds.iter().zip(news).take_while(|(a, (_, b))| is_same(a, b)).count();
        let rest = olds.len().min(news.len()) - head;
        let tail = olds.iter().rev().zip(news.iter().rev()).take(rest);
        let tail = tail.take_while(|(a, (_, b))| is_same(a, b)).count();
        // 지운 문단의 자리를 가리킬, 남은 이웃. 뒤의 것이 있으면 그 위다.
        let beside = |from: usize, to: usize| {
            let next = news.get(to).map(|own| (&own.0, true));
            next.or_else(|| from.checked_sub(1).map(|at| (&news[at].0, false)))
        };
        let (olds, inner) = (&olds[head..olds.len() - tail], &news[head..news.len() - tail]);
        let pairs = if olds.len() * inner.len() <= MOST_PAIRED {
            common(olds, inner, |a, (_, b)| is_same(a, b))
        } else {
            vec![]
        };
        let (mut i, mut j) = (0, 0);
        for (a, b) in pairs.into_iter().chain([(olds.len(), inner.len())]) {
            self.between(&olds[i..a], &inner[j..b], beside(head + j, head + b));
            (i, j) = (a + 1, b + 1);
        }
    }

    /// 같은 문단이 하나도 없는 사이. 수가 같으면 차례대로고, 다르면 비슷한 것끼리다. `beside`는 그 바깥의 이웃이고, 참이면 그 위다.
    fn between(
        &mut self,
        olds: &[&Arc<Paragraph>],
        news: &[(ParagraphPath, &Arc<Paragraph>)],
        beside: Option<(&ParagraphPath, bool)>,
    ) {
        if olds.is_empty() && news.is_empty() {
            return;
        }
        let pairs: Vec<(usize, usize)> = if olds.len() == news.len() {
            (0..olds.len()).map(|at| (at, at)).collect()
        } else if olds.len() * news.len() <= MOST_PAIRED {
            let from: Vec<Words> = olds.iter().map(|own| Words::of(&own.plain_text())).collect();
            let to: Vec<Words> = news.iter().map(|(_, own)| Words::of(&own.plain_text())).collect();
            // 낱말의 셋에 하나가 같으면 고친 것이고, 비슷한 것이 없으면 앞에서부터 같은 자리의 것이다.
            aligned(olds.len(), news.len(), |i, j| match from[i].shared(&to[j]) {
                own if own >= 34 => 1_000 + own,
                _ => 1,
            })
        } else {
            vec![]
        };
        let from: Vec<Seen> = olds.iter().map(|own| Seen::of(own)).collect();
        let to: Vec<Seen> = news.iter().map(|(_, own)| Seen::of(own)).collect();
        let (mut a, mut b) = (vec![], vec![]);
        let all = all_of(&pairs, olds.len(), news.len());
        for (nth, (old, new)) in all.iter().copied().enumerate() {
            let next = all[nth..].iter().find_map(|own| own.1).map(|at| (&news[at].0, true));
            let last = all[..nth].iter().rev().find_map(|own| own.1);
            let gone = next.or(beside).or(last.map(|at| (&news[at].0, false)));
            a.push(
                old.map(|at| Part {
                    gone: gone.filter(|_| new.is_none()),
                    ..from[at].part(self.owner, None)
                })
                .into_iter()
                .collect(),
            );
            b.push(
                new.map(|at| to[at].part(self.owner, Some(&news[at].0)))
                    .into_iter()
                    .collect(),
            );
        }
        self.take(settle(&a, &b).0);
        let olds: Vec<&Paragraph> = olds.iter().map(|own| &***own).collect();
        let news: Vec<(&ParagraphPath, &Paragraph)> = news.iter().map(|(path, own)| (path, &***own)).collect();
        self.controls(&olds, &news);
    }

    /// 통째로 다시 쓴 머리말과 꼬리말. 본문에 보이지 않아 다른 것과 함께 견주지 않는다. 같은 쪽들에 쓰이는 것끼리 짝이고, 새로 넣고 지운 것은 개체로 말한다. `new`는 넘겨주고 넘겨받은 것을 뺀 문단이고, `places`는 그 글자마다 지금 문단에서의 자리다.
    fn headers(&mut self, old: &Paragraph, path: &ParagraphPath, new: &Paragraph, places: &[usize]) {
        let all = |own: &Paragraph| -> Vec<(usize, Arc<Control>)> {
            let all = own.controls().filter(|own| own.1.kind == ControlKind::HeaderFooter);
            all.map(|(at, own)| (at, own.clone())).collect()
        };
        let place = |own: &Control| match &own.setting {
            Some(Setting::HeaderFooter(own)) => Some((own.edge, own.pages)),
            _ => None,
        };
        let mut olds = all(old);
        for (at, own) in all(new) {
            let Some(nth) = olds.iter().position(|old| place(&old.1) == place(&own)) else {
                continue;
            };
            let old = olds.remove(nth).1;
            if Arc::ptr_eq(&old, &own) || old.lists == own.lists {
                continue;
            }
            let owner = Position {
                path: path.clone(),
                offset: places[at],
            };
            for (nth, (old, own)) in old.lists.iter().zip(&own.lists).enumerate() {
                let first = ParagraphPath::inside(&owner, nth, 0);
                let from: Vec<&Arc<Paragraph>> = old.paragraphs.iter().collect();
                let to = own.paragraphs.iter().enumerate();
                self.texts(
                    &from,
                    &to.map(|(at, own)| (first.with_index(at), own)).collect::<Vec<_>>(),
                );
            }
        }
    }

    /// 이 문단들에 놓인 것끼리 견준다. 손대지 않은 것, 글이 비슷한 것, 갈래만 같은 것의 차례로 짝이다. 갈래만 보면 앞에 각주 하나를 단 것이 뒤의 각주를 모두 고친 것이 된다.
    fn controls(&mut self, old: &[&Paragraph], new: &[(&ParagraphPath, &Paragraph)]) {
        let olds: Vec<&Arc<Control>> = old.iter().flat_map(|own| holders(own).map(|(_, own)| own)).collect();
        let news: Vec<(&ParagraphPath, usize, &Arc<Control>)> = new
            .iter()
            .flat_map(|(path, own)| holders(own).map(move |(at, own)| (*path, at, own)))
            .collect();
        let pairs = if olds.is_empty() || news.is_empty() || olds.len() * news.len() > MOST_PAIRED {
            vec![]
        } else {
            let words = |own: &Control| {
                let all = own.lists.iter().flat_map(|own| &own.paragraphs);
                Words::of(&all.map(|own| every_text(own)).collect::<Vec<_>>().join("\n"))
            };
            let from: Vec<Words> = olds.iter().map(|own| words(own)).collect();
            let to: Vec<Words> = news.iter().map(|own| words(own.2)).collect();
            aligned(olds.len(), news.len(), |i, j| {
                let is_kind = kind_of(olds[i]) == kind_of(news[j].2);
                if Arc::ptr_eq(olds[i], news[j].2) || is_kind && from[i].all == to[j].all {
                    // 비슷한 것 둘이 똑같은 것 하나를 이기지 못한다.
                    1_000
                } else if is_kind {
                    1 + from[i].shared(&to[j])
                } else {
                    0
                }
            })
        };
        for (old, new) in all_of(&pairs, olds.len(), news.len()) {
            let (old, new) = (old.map(|at| olds[at]), new.map(|at| news[at]));
            if !matches!((old, new), (Some(old), Some((_, _, new))) if Arc::ptr_eq(old, new)) {
                self.control(old.map(|own| &**own), new.map(|(path, at, own)| (path, at, &**own)));
            }
        }
    }
}

/// 본문에 보이는 글인가
fn is_shown(own: &List) -> bool {
    !matches!(own.role, ListRole::HeaderFooter | ListRole::MasterPage | ListRole::Memo)
}

/// 글이 얼마나 비슷한지 볼 낱말들
struct Words {
    all: Vec<String>,
    /// 빈칸을 뺀 글
    text: Vec<char>,
    letters: usize,
}

impl Words {
    fn of(text: &str) -> Words {
        let mut all: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
        all.sort_unstable();
        Words {
            text: text.chars().filter(|own| !own.is_whitespace()).collect(),
            letters: all.iter().map(|own| own.chars().count()).sum(),
            all,
        }
    }

    /// 함께 든 글자가 긴 쪽의 백에 얼마인가
    fn shared(&self, other: &Words) -> u32 {
        let (mut i, mut j, mut out) = (0, 0, 0);
        while let (Some(a), Some(b)) = (self.all.get(i), other.all.get(j)) {
            match a.cmp(b) {
                std::cmp::Ordering::Less => i += 1,
                std::cmp::Ordering::Greater => j += 1,
                std::cmp::Ordering::Equal => {
                    out += a.chars().count();
                    (i, j) = (i + 1, j + 1);
                }
            }
        }
        // 한 낱말짜리의 오타를 고쳤으면 함께 든 낱말이 없다. 앞뒤가 같은 글자도 본다.
        let same = |a: &(char, char)| a.0 == a.1;
        let head = self
            .text
            .iter()
            .copied()
            .zip(other.text.iter().copied())
            .take_while(same)
            .count();
        let rest = self.text.len().min(other.text.len()) - head;
        let tail = self.text.iter().rev().copied().zip(other.text.iter().rev().copied());
        let tail = tail.take(rest).take_while(same).count();
        let most = self.letters.max(other.letters).max(1);
        u32::try_from(out.max(head + tail) * 100 / most).unwrap_or(100)
    }
}

/// 짝과, 짝 없는 것들. 차례대로다.
fn all_of(pairs: &[(usize, usize)], a: usize, b: usize) -> Vec<(Option<usize>, Option<usize>)> {
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    for &(x, y) in pairs.iter().chain([&(a, b)]) {
        out.extend((i..x).map(|own| (Some(own), None)));
        out.extend((j..y).map(|own| (None, Some(own))));
        if x < a {
            out.push((Some(x), Some(y)));
        }
        (i, j) = (x + 1, y + 1);
    }
    out
}

/// 잇고 나눈 것을 찾은 결과
#[derive(Default)]
struct Joints {
    /// 함께 견준 고침들의 순번
    joined: HashSet<usize>,
    /// 글을 주고받아 다른 곳과 한 곳이 된 곳과, 그 곳
    held: HashMap<usize, usize>,
}

impl Joints {
    /// 이 곳이 드는 곳
    fn holder(&self, mut own: usize) -> usize {
        while let Some(by) = self.held.get(&own) {
            own = *by;
        }
        own
    }
}

/// 맞닿은 고침들의 토막. `olds`와 `news`의 같은 순번이 한 고침이고, 한쪽이 비면 더하거나 없앤 문단이다. 그 글이 옆의 고친 문단과 오갔으면 나누거나 이은 것이라, 그것들만 한 곳으로 묶어 함께 견준다.
fn settle<'a>(olds: &[Vec<Part<'a>>], news: &[Vec<Part<'a>>]) -> (Vec<Raw>, Joints) {
    let sizes = |own: &[Vec<Part>]| own.iter().flatten().map(|own| own.units.len()).sum::<usize>();
    let is_edited = |at: usize| !olds[at].is_empty() && !news[at].is_empty();
    let count = (0..olds.len()).filter(|at| is_edited(*at)).count();
    let may_join = count > 0 && count < olds.len() && sizes(olds).max(sizes(news)) <= MOST_JOINED;
    let mut apart: Vec<Compare> = olds
        .iter()
        .zip(news)
        .map(|(old, new)| compare(&Joined::new(old.clone()), &Joined::new(new.clone())))
        .collect();
    // 글을 주고받은 것끼리의 묶음. 저마다 묶음의 맨 앞을 가리킨다.
    let mut first: Vec<usize> = (0..olds.len()).collect();
    for ((one, by), own) in if may_join {
        moves(olds, news, &apart)
    } else {
        BTreeMap::new()
    } {
        let text = if olds[one].is_empty() { &news[one] } else { &olds[one] };
        let letters = text.iter().flat_map(|own| own.units).filter(|own| is_letter(**own));
        // 고친 문단의 옆에 비슷한 문단을 더한 것은 나눈 것이 아니다. 두 문단에 같은 조사가 있는 것도 글이 간 것이 아니다.
        if own.moved * 2 > own.shared && own.shared * 4 >= letters.count() {
            let (a, b) = (first[one].min(first[by]), first[one].max(first[by]));
            first.iter_mut().filter(|own| **own == b).for_each(|own| *own = a);
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (at, own) in first.into_iter().enumerate() {
        groups.entry(own).or_default().push(at);
    }
    let (mut raws, mut out) = (vec![], Joints::default());
    for all in groups.into_values() {
        let whole = all.iter().find(|at| all.len() > 1 && is_edited(**at)).map(|at| {
            let by = olds[*at][0].owner;
            let part = |own: &[Vec<Part<'a>>]| {
                let own = all.iter().flat_map(|at| own[*at].iter().copied());
                Joined::new(own.map(|own| Part { owner: by, ..own }).collect())
            };
            (by, compare(&part(olds), &part(news)))
        });
        let size: usize = all.iter().map(|at| apart[*at].size).sum();
        let Some((by, found)) = whole.filter(|own| own.1.size < size) else {
            raws.extend(all.into_iter().flat_map(|at| std::mem::take(&mut apart[at].raws)));
            continue;
        };
        raws.extend(found.raws);
        for own in all.iter().flat_map(|at| olds[*at].iter().chain(&news[*at])) {
            let (own, by) = (out.holder(own.owner), out.holder(by));
            if own != by {
                out.held.insert(own, by);
            }
        }
        out.joined.extend(all);
    }
    raws.iter_mut().for_each(|own| own.owner = out.holder(own.owner));
    (raws, out)
}

/// 더하거나 없앤 문단과 고친 문단에 함께 있는 글자의 수
#[derive(Default)]
struct Shift {
    shared: usize,
    /// 그 가운데 고친 문단에서 빠졌거나 거기로 들어온 것
    moved: usize,
}

/// 더하거나 없앤 문단마다, 고친 문단과 주고받은 글
fn moves(olds: &[Vec<Part>], news: &[Vec<Part>], apart: &[Compare]) -> BTreeMap<(usize, usize), Shift> {
    let (old, new) = (Joined::new(olds.concat()), Joined::new(news.concat()));
    let whole = compare(&old, &new);
    // 이어 붙인 글에서 고침마다 시작하는 자리
    let starts = |own: &[Vec<Part>]| -> Vec<usize> {
        let mut at = 0;
        let sizes = own
            .iter()
            .map(|own| own.iter().map(|own| own.units.len()).sum::<usize>());
        let start = |size| {
            at += size;
            at - size
        };
        sizes.map(start).collect()
    };
    let (from, to) = (starts(olds), starts(news));
    let is_edited = |at: usize| !olds[at].is_empty() && !news[at].is_empty();
    let part = |starts: &[usize], at: usize| starts.partition_point(|own| *own <= at).saturating_sub(1);
    let is_in = |all: &[Hunk], at: usize, side: fn(&Hunk) -> &Range<usize>| {
        let next = all.partition_point(|own| side(own).end <= at);
        all.get(next).is_some_and(|own| side(own).contains(&at))
    };
    let mut pairs: BTreeMap<(usize, usize), Shift> = BTreeMap::new();
    let (mut i, mut j) = (0, 0);
    let end = Hunk {
        old: old.units.len()..old.units.len(),
        new: new.units.len()..new.units.len(),
    };
    for own in whole.hunks.iter().chain([&end]) {
        for at in 0..own.old.start - i {
            let (x, y) = (i + at, j + at);
            let (a, b) = (part(&from, x), part(&to, y));
            if a == b || !is_letter(old.units[x]) {
                continue;
            }
            // 두 문단이 다 고친 것이거나 다 새것이면 나누거나 이은 것이 아니다.
            let (pair, is_moved) = match (is_edited(a), is_edited(b)) {
                (true, false) => ((b, a), is_in(&apart[a].hunks, x - from[a], |own| &own.old)),
                (false, true) => ((a, b), is_in(&apart[b].hunks, y - to[b], |own| &own.new)),
                _ => continue,
            };
            let own = pairs.entry(pair).or_default();
            own.shared += 1;
            own.moved += usize::from(is_moved);
        }
        (i, j) = (own.old.end, own.new.end);
    }
    pairs
}

// ---- 곳마다 ----

/// 토막을 구할 고침 하나. 길은 지금 문서의 것이다.
pub(super) struct Work<'a> {
    /// 이것이 든 곳의 순번
    pub spot: usize,
    pub path: &'a ParagraphPath,
    pub entry: &'a Entry,
    /// 옆의 것과 함께 견주지 않는다. 템플릿을 채운 묶음은 떨어진 문단들을 품는다.
    pub is_alone: bool,
}

/// 이어진 것을 가리는 자리. 문단 `i`는 `i`에서 `i + 1`까지고, 없앤 문단은 두 문단의 사이라 길이가 없다.
fn slot(own: &Work) -> (usize, usize) {
    let at = own.path.index();
    match &own.entry.change {
        Change::Removed { place, .. } => {
            let at = at + usize::from(!place.anchor().1);
            (at, at)
        }
        _ => (at, at + 1),
    }
}

/// 곳마다의 토막과 자리. `works`는 문서에 나오는 차례다.
pub(super) fn told(review: &Review, now: &Document, works: &[Work], spots: usize) -> Vec<Told> {
    let mut raws: Vec<Raw> = vec![];
    let mut held: Vec<(usize, usize)> = vec![];
    let mut start = 0;
    while start < works.len() {
        let mut end = start + 1;
        while end < works.len()
            && !works[end - 1].is_alone
            && !works[end].is_alone
            && works[end].path.same_list(works[end - 1].path)
            && slot(&works[end]).0 == slot(&works[end - 1]).1
        {
            end += 1;
        }
        held.extend(run(review, now, &works[start..end], &mut raws));
        start = end;
    }
    let mut out: Vec<Told> = (0..spots).map(|_| Told::default()).collect();
    for mut own in raws {
        let to = &mut out[own.owner];
        let Some((path, offset)) = own.at.or_else(|| {
            works
                .iter()
                .find(|work| work.spot == own.owner)
                .map(|work| (work.path.clone(), 0))
        }) else {
            continue;
        };
        // 개체 글자만 바뀐 것은 보일 글이 없다. 종이에는 그 자리를 남긴다.
        let is_shown = own.before.trim_matches('\n') != own.after.trim_matches('\n');
        let change = is_shown.then_some(to.changes.len());
        to.touched
            .extend(own.touched.into_iter().map(|(path, what, is_inner)| Touched {
                path,
                what,
                change,
                is_inner,
            }));
        if is_shown {
            // 한쪽만 있는 글의 앞뒤 빈칸은 바뀐 글이 아니라 옆의 글과의 사이다. 옆에 글이 없으면 뜻이 없다: 각주는 번호 뒤에 한 칸을 띄고 시작한다. 빈칸만 넣은 것이면 그대로 둔다.
            let text = if own.before.is_empty() { &own.after } else { &own.before };
            let is_single = own.before.is_empty() || own.after.is_empty();
            if is_single && !text.trim().is_empty() {
                let first = text.len() - text.trim_start().len();
                let (first, last) = (text[..first].to_owned(), text[text.trim_end().len()..].to_owned());
                if !own.head.is_empty() {
                    own.head.push_str(&first);
                }
                if !own.tail.is_empty() {
                    own.tail.insert_str(0, &last);
                }
                (own.before, own.after) = (own.before.trim().to_owned(), own.after.trim().to_owned());
            }
            let ((before, a), (after, b)) = (shorten(own.before), shorten(own.after));
            to.changes.push(ShownChange {
                before,
                after,
                head: own.head,
                tail: own.tail,
                at: Address::at(now, &Position { path, offset }),
                is_cut: a || b,
            });
        }
    }
    for (own, by) in held {
        out[own].held_by = Some(by);
    }
    out
}

/// 맞닿은 고침들. 문단을 고친 것 옆에 더하거나 없앤 문단이 있으면 나누거나 이은 것일 수 있다. 그러면 다른 곳에 든 곳과 그 곳의 짝을 준다.
fn run(review: &Review, now: &Document, works: &[Work], out: &mut Vec<Raw>) -> Vec<(usize, usize)> {
    let compared: Vec<Option<Compared>> = works
        .iter()
        .map(|own| match &own.entry.change {
            Change::Edited { was, .. } => Some(Compared::of(review, own.entry, was, now.paragraph(own.path)?)),
            _ => None,
        })
        .collect();
    // 더하거나 없앤 문단의 글
    let seen: Vec<Vec<Seen>> = works
        .iter()
        .map(|own| match &own.entry.change {
            Change::Added { .. } => now.paragraph(own.path).map(|own| Seen::of(own)).into_iter().collect(),
            Change::Removed { was, .. } => was.iter().map(|own| Seen::of(&own.own)).collect(),
            _ => vec![],
        })
        .collect();
    let mut olds: Vec<Vec<Part>> = vec![];
    let mut news: Vec<Vec<Part>> = vec![];
    for ((own, compared), seen) in works.iter().zip(&compared).zip(&seen) {
        let (mut old, mut new) = (vec![], vec![]);
        match (&own.entry.change, compared) {
            (Change::Edited { .. }, Some(compared)) => {
                let part = |units, path, places| Part {
                    owner: own.spot,
                    units,
                    path,
                    places,
                    gone: None,
                };
                old.push(part(compared.before.units(), None, None));
                new.push(part(compared.after.units(), Some(own.path), Some(&compared.places[..])));
            }
            (Change::Removed { place, .. }, _) => old.extend(seen.iter().map(|gone| Part {
                gone: Some(place.anchor()),
                ..gone.part(own.spot, None)
            })),
            _ => new.extend(seen.iter().map(|made| made.part(own.spot, Some(own.path)))),
        }
        olds.push(old);
        news.push(new);
    }
    let (raws, joints) = settle(&olds, &news);
    out.extend(raws);
    for (_, own) in works.iter().enumerate().filter(|own| !joints.joined.contains(&own.0)) {
        // 빈 문단을 없앤 것은 견줄 글이 없지만 자리는 있다.
        if let Change::Removed { was, place } = &own.entry.change
            && was.iter().all(|own| Seen::of(&own.own).units.is_empty())
        {
            let (path, above) = place.anchor();
            out.push(Raw {
                owner: joints.holder(own.spot),
                before: String::new(),
                after: String::new(),
                head: String::new(),
                tail: String::new(),
                at: Some((path.clone(), 0)),
                touched: vec![(path.clone(), Touch::Gone { above }, false)],
            });
        }
    }
    // 안에 든 글. 글만 고친 문단의 것은 거기서 따로 센다.
    for own in works {
        let mut inside = Inside {
            owner: joints.holder(own.spot),
            is_inner: false,
            near: None,
            out,
        };
        match (&own.entry.change, now.paragraph(own.path)) {
            (Change::Edited { was, whole: true, .. }, Some(new)) => {
                inside.controls(&[&was.own], &[(own.path, new)]);
                let Compared { before, after, places } = Compared::of(review, own.entry, was, new);
                inside.headers(&before, own.path, &after, &places);
            }
            (Change::Added { .. }, Some(new)) => {
                inside.is_inner = true;
                inside.controls(&[], &[(own.path, new)]);
            }
            (Change::Removed { was, .. }, _) => {
                let olds: Vec<&Paragraph> = was.iter().map(|own| &*own.own).collect();
                inside.controls(&olds, &[]);
            }
            _ => {}
        }
    }
    joints.held.into_iter().collect()
}

/// 한 곳에서 답에 적을 토막의 수와 글자의 수. 온 문서를 고친 것까지 다 적으면 답이 수십 MB다.
const MOST: usize = 50;
const MOST_LETTERS: usize = 4_000;

/// 답에 적을 앞의 토막들
pub(super) fn first_ones(own: &[ShownChange]) -> Vec<ShownChange> {
    let mut letters = 0;
    let fits = |own: &&ShownChange| {
        letters += own.before.chars().count() + own.after.chars().count();
        letters <= MOST_LETTERS
    };
    // 첫 토막은 길어도 보인다.
    own.iter()
        .take(1)
        .chain(own.iter().skip(1).take(MOST - 1).take_while(fits))
        .cloned()
        .collect()
}
