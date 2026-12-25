//! 두컴 AI가 고친 곳들. 결과를 넣을 때마다 어디를 어떻게 고쳤는지와 앞의 문단을 적어 두고, 곳마다 확인하거나 되돌린다.
//!
//! 표시는 문서의 것이 아니라 되돌리기 기록의 것이다(`Moment`). 부탁을 되돌리면 함께 사라지고, 다시 실행하면 돌아온다. 사람이 그 문단을 직접 고치면 AI가 만든 그대로가 아니므로 걷힌다. 그래서 '있는가'는 적어 두지 않고 볼 때마다 지금 문서와 견준다.

use crate::{
    address::Address,
    clip::transplant,
    differ::{Hunk, hunks},
    edit::{Draft, is_character, is_visible},
    follow::{Trail, Walk, hollow, likeness, stand},
    format::{char::CharFormat, json, para::ParaFormat},
    formats::ListFormat,
    marked::shape,
    quantities::changed,
    queries::page_of,
    registry::CommandError,
    session::Session,
    settings::{SettingKey, settings_changed},
};
use doocom_model::{
    document::Document,
    paragraph::{Control, Paragraph, has_inline},
    position::{ParagraphPath, Position},
    step::{Moved, Side, Step, map_through},
    style::{CharShapeId, ParaShapeId, StyleId, Styles},
};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

/// 고친 곳 하나의 이름표. 앱이 켜져 있는 동안 겹치지 않는다.
pub type SpotId = u64;

fn new_id() -> SpotId {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// 아직 문서에 있는 AI의 고침들
#[derive(Clone, Debug)]
pub struct Review {
    /// 마지막 결과를 넣은 바로 뒤의 문서. 곳들의 길은 이 문서의 것이다.
    after: Document,
    entries: Vec<Entry>,
    settings: Vec<Setting>,
}

/// 문단 하나에 한 일
#[derive(Clone, Debug)]
struct Entry {
    id: SpotId,
    at: ParagraphPath,
    change: Change,
}

/// 앞의 문단과, 그 문단의 모양 번호가 가리키는 표
#[derive(Clone, Debug)]
struct Was {
    own: Arc<Paragraph>,
    styles: Arc<Styles>,
}

#[derive(Clone, Debug)]
enum Change {
    /// 글이나 모양을 바꿨다. `whole`이면 표의 줄을 더한 것처럼 안에 든 것의 틀까지 바뀌어, 안의 글도 함께 앞의 것으로 돌아간다.
    ///
    /// `borrowed`는 지운 이웃 문단에서 넘어온 구역 설정이나 머리말이다. 되돌려도 여기 남는다.
    Edited {
        was: Was,
        whole: bool,
        borrowed: Vec<Arc<Control>>,
    },
    /// `borrowed`는 옆 문단에서 넘어온 것이라, 이 문단을 없애면 다시 옆 문단으로 간다.
    Added { borrowed: Vec<Arc<Control>> },
    /// `at`의 앞(`before`)이나 뒤에 있던 문단들을 없앴다.
    Removed { was: Vec<Was>, before: bool },
    /// `beside`의 앞(`before`)이나 뒤에서 옮겨 왔다. 함께 옮긴 `count`개 가운데 `nth`번째다.
    Moved {
        beside: ParagraphPath,
        before: bool,
        nth: usize,
        count: usize,
    },
}

/// 문단이 아닌 것을 바꾼 일
#[derive(Clone, Debug)]
struct Setting {
    id: SpotId,
    key: SettingKey,
    was: Document,
}

/// 구역 설정, 머리말, 책갈피처럼 글에 보이지 않는 것. 문단을 지우거나 옮기면 이웃 문단으로 넘어간다.
fn unseen(own: &Paragraph) -> impl Iterator<Item = &Arc<Control>> {
    own.controls()
        .map(|(_, own)| own)
        .filter(|own| !is_visible(own) && !is_character(own))
}

/// 한 문서의 보이지 않는 것들. 문서가 살아 있는 동안만 뜻이 있다.
struct Unseen(HashSet<*const Control>);

impl Unseen {
    fn of(document: &Document) -> Unseen {
        let every = document.every_paragraph();
        Unseen(every.flat_map(|(_, own)| unseen(own)).map(Arc::as_ptr).collect())
    }

    /// 이 문단의 보이지 않는 것 가운데 이 문서에도 있던 것들
    fn all(&self, own: &Paragraph) -> Vec<Arc<Control>> {
        unseen(own)
            .filter(|own| self.0.contains(&Arc::as_ptr(own)))
            .cloned()
            .collect()
    }

    /// `own`에 있고 `other`에 없지만 이 문서의 다른 문단에는 있는 것들
    fn passed_in<'a>(&self, own: &'a Paragraph, other: &Paragraph) -> Vec<&'a Arc<Control>> {
        let has = |control: &Arc<Control>| unseen(other).any(|own| Arc::ptr_eq(own, control));
        unseen(own)
            .filter(|own| self.0.contains(&Arc::as_ptr(own)) && !has(own))
            .collect()
    }
}

/// 이것들을 뺀 문단
fn without(own: &Paragraph, taken: &[&Arc<Control>]) -> Paragraph {
    let mut out = own.clone();
    let places = own
        .controls()
        .filter(|(_, own)| taken.iter().any(|other| Arc::ptr_eq(own, other)));
    let places: Vec<usize> = places.map(|(at, _)| at).collect();
    for at in places.into_iter().rev() {
        out.remove(at..at + 1);
    }
    out
}

fn style_name(own: &Paragraph, styles: &Styles) -> Option<String> {
    styles.named.get(own.style.0 as usize).map(|own| own.name.clone())
}

/// 사람이 보기에 같은 문단인가. 안에 든 글은 보지 않는다. 스타일은 이름으로 견준다. 스타일을 지우면 뒤의 번호가 밀린다.
fn looks_same((old, from): (&Paragraph, &Styles), (new, to): (&Paragraph, &Styles)) -> bool {
    old.units() == new.units()
        && (old.para_shape, old.breaks.page, old.breaks.column) == (new.para_shape, new.breaks.page, new.breaks.column)
        && (old.style == new.style && std::ptr::eq(from, to) || style_name(old, from) == style_name(new, to))
        && old.shapes() == new.shapes()
        && hollow(old).inlines() == hollow(new).inlines()
}

fn ancestors(path: &ParagraphPath) -> impl Iterator<Item = ParagraphPath> + use<> {
    std::iter::successors(path.owner(), |(owner, _)| owner.path.owner()).map(|(owner, _)| owner.path)
}

/// 안에 든 것의 틀이 같은가: 놓인 것의 갈래와 글의 수, 표의 줄과 칸
fn same_frame(old: &Paragraph, new: &Paragraph) -> bool {
    let frame = |own: &Paragraph| -> Vec<_> {
        let own = own.controls().map(|(_, own)| {
            let cells = own.table.iter().flat_map(|own| &own.cells);
            let cells: Vec<_> = cells
                .map(|own| (own.row, own.column, own.row_span, own.column_span))
                .collect();
            (own.kind, own.lists.len(), cells)
        });
        own.collect()
    };
    frame(old) == frame(new)
}

impl Review {
    /// `from`에서 `steps`를 거쳐 `to`가 됐다. `older`는 아직 확인하지 않은 앞의 고침들이다. 같은 문단을 또 고쳤으면 앞의 글은 확인하지 않은 가장 앞의 것이다.
    pub(crate) fn next(older: Option<&Review>, from: &Document, to: &Document, steps: &[Step]) -> Review {
        let mut settings: Vec<Setting> = older.map_or(vec![], |own| own.live_settings(from));
        for key in settings_changed(from, to) {
            if !settings.iter().any(|own| own.key == key) {
                settings.push(Setting {
                    id: new_id(),
                    key,
                    was: from.clone(),
                });
            }
        }
        settings.sort_by(|a, b| a.key.cmp(&b.key));
        // 앞의 고침들: 문단을 바꾸거나 더한 것은 그 문단으로 찾고, 없애거나 옮긴 것은 달린 문단을 따라간다.
        let (mut kept, mut known) = (vec![], HashMap::new());
        for (path, own) in older.map_or(vec![], |own| own.placed(from)) {
            match own.change {
                Change::Removed { .. } | Change::Moved { .. } => kept.push(Entry { at: path, ..own }),
                _ => _ = known.insert(path, own),
            }
        }
        let pairs = Pairs::of(from, to, steps, &known);
        let mut entries = pairs.edited(&known);
        entries.extend(pairs.removed(&known));
        entries.extend(pairs.moves.iter().map(|own| Entry {
            id: new_id(),
            at: own.at.clone(),
            change: Change::Moved {
                beside: own.beside.clone(),
                before: own.before,
                nth: own.nth,
                count: own.count,
            },
        }));
        let place = pairs.place();
        entries.extend(kept.into_iter().filter_map(|own| {
            Some(Entry {
                at: (*place.get(&own.at)?).clone(),
                ..own
            })
        }));
        entries.sort_by(|a, b| (&a.at, a.order()).cmp(&(&b.at, b.order())));
        Review {
            settings,
            entries,
            after: to.clone(),
        }
    }
}

/// 통째로 옮긴 문단 하나
struct Landed {
    at: ParagraphPath,
    beside: ParagraphPath,
    before: bool,
    nth: usize,
    count: usize,
}

/// 두 문서의 같은 문단들. 사람이 보기에 같은 것이라, 걸음이 말하는 것과 조금 다르다.
struct Pairs<'a> {
    from: &'a Document,
    to: &'a Document,
    /// 지금 문단에서 옛 문단으로
    image: HashMap<ParagraphPath, ParagraphPath>,
    gone: HashSet<ParagraphPath>,
    moves: Vec<Landed>,
    /// 되돌리면 안에 든 글까지 통째로 바뀌는 문단들. 새로 생긴 것도 든다. 그 안의 것은 따로 세지 않는다.
    whole: HashSet<ParagraphPath>,
    /// `whole` 가운데, 안의 글이 모두 새것으로 갈려 되살린 글을 놓을 이웃이 없는 것
    replaced: HashSet<ParagraphPath>,
    here: Unseen,
    there: Unseen,
}

impl<'a> Pairs<'a> {
    fn of(from: &'a Document, to: &'a Document, steps: &[Step], known: &HashMap<ParagraphPath, Entry>) -> Pairs<'a> {
        let walk = Walk::of(steps);
        let mut out = Pairs {
            from,
            to,
            image: HashMap::new(),
            gone: HashSet::new(),
            moves: vec![],
            whole: HashSet::new(),
            replaced: HashSet::new(),
            here: Unseen::of(from),
            there: Unseen::of(to),
        };
        for (path, _) in from.every_paragraph() {
            match walk.path(&path) {
                Some(new) => _ = out.image.insert(new, path),
                None => _ = out.gone.insert(path),
            }
        }
        out.straighten();
        let mut lonely = vec![];
        for (index, step) in steps.iter().enumerate() {
            let Step::Move {
                from: first,
                count,
                to: landed,
            } = step
            else {
                continue;
            };
            // 옮기기 전의 바로 뒤나 앞의 문단
            let next = first.with_index(first.index() + count);
            let side = [
                Some((next, true)),
                first.index().checked_sub(1).map(|own| (first.with_index(own), false)),
            ];
            let side = side.into_iter().flatten().find_map(|(own, before)| {
                let own = walk.path_before(index, own)?;
                to.paragraph(&own).is_some().then_some((own, before))
            });
            for nth in 0..*count {
                let at = walk.path_since(index, landed.with_index(landed.index() + nth));
                let Some(at) = at.filter(|own| to.paragraph(own).is_some()) else {
                    continue;
                };
                match &side {
                    Some((beside, before)) => out.moves.push(Landed {
                        at,
                        beside: beside.clone(),
                        before: *before,
                        nth,
                        count: *count,
                    }),
                    None => lonely.push(at),
                }
            }
        }
        // 글이 표의 칸으로 들어가거나 칸에서 나온 것은 같은 문단이 아니다. 품은 것이 달라 따로 되돌릴 수 없다. 옮기는 명령이 옮긴 것만 빼고, 없어지고 새로 생긴 것으로 본다.
        let landed: HashSet<ParagraphPath> = out.moves.iter().map(|own| own.at.clone()).collect();
        let nested = out.image.iter().filter(|(new, old)| !(new.is_body() && old.is_body()));
        let mut nested: Vec<_> = nested.map(|(new, old)| (new.clone(), old.clone())).collect();
        nested.sort_by_key(|(new, _)| ancestors(new).count());
        let holder = |own: &ParagraphPath| own.owner().map(|(owner, _)| owner.path);
        for (new, old) in nested {
            let fits = holder(&new)
                .zip(holder(&old))
                .is_some_and(|(new, old)| out.image.get(&new) == Some(&old));
            if !fits && !landed.contains(&new) {
                out.part(&new);
            }
        }
        lonely.iter().for_each(|own| out.part(own));
        out.recognize();
        // 통째로 되돌아갈 표로 들어가거나 거기서 나온 문단은 옮긴 것으로 되돌릴 수 없다. 그렇게 가르면 통째로 볼 것이 늘 수 있어 되풀이한다.
        loop {
            out.whole = out.wholes(known);
            let place = out.place();
            let is_in_whole = |own: &ParagraphPath| ancestors(own).any(|own| out.whole.contains(&own));
            let came_from_whole = |own: &ParagraphPath| {
                ancestors(own).any(|own| place.get(&own).is_none_or(|own| out.whole.contains(own)))
            };
            let stuck = |own: &Landed| {
                is_in_whole(&own.at) || is_in_whole(&own.beside) || out.image.get(&own.at).is_none_or(came_from_whole)
            };
            let parted: Vec<ParagraphPath> = out
                .moves
                .iter()
                .filter(|own| stuck(own))
                .map(|own| own.at.clone())
                .collect();
            let emptied = out.emptied(&place);
            let done = parted.is_empty() && emptied.is_subset(&out.replaced);
            out.moves.retain(|own| !parted.contains(&own.at));
            parted.iter().for_each(|own| out.part(own));
            out.replaced.extend(emptied);
            if done {
                return out;
            }
        }
    }

    /// 옛 문단에서 지금 문단으로
    fn place(&self) -> HashMap<ParagraphPath, ParagraphPath> {
        self.image.iter().map(|(new, old)| (old.clone(), new.clone())).collect()
    }

    /// 짝을 가른다. 옛것은 없어졌고 지금 것은 새것이다.
    fn part(&mut self, new: &ParagraphPath) {
        self.gone.extend(self.image.remove(new));
    }

    /// 안의 글이 모두 새것인 글을 품은 문단들
    fn emptied(&self, place: &HashMap<ParagraphPath, ParagraphPath>) -> HashSet<ParagraphPath> {
        let first = self.gone.iter().filter(|own| own.index() == 0);
        let own = first.filter_map(|path| {
            let (owner, _) = path.owner()?;
            let mut beside = (0..)
                .map(|index| path.with_index(index))
                .take_while(|own| self.from.paragraph(own).is_some());
            beside
                .all(|own| self.gone.contains(&own))
                .then(|| place.get(&owner.path).cloned())?
        });
        own.collect()
    }

    fn wholes(&self, known: &HashMap<ParagraphPath, Entry>) -> HashSet<ParagraphPath> {
        let mut out: HashSet<ParagraphPath> = HashSet::new();
        for (path, own) in self.to.every_paragraph() {
            if ancestors(&path).any(|own| out.contains(&own)) {
                continue;
            }
            let old = self
                .image
                .get(&path)
                .and_then(|old| Some((old, self.from.paragraph(old)?)));
            let is_whole = old.is_none_or(|(old_path, old)| {
                let change = known.get(old_path).map(|own| &own.change);
                self.replaced.contains(&path)
                    || matches!(change, Some(Change::Added { .. }))
                    || !Arc::ptr_eq(old, own) && self.reframed(&was_of(change, old, self.from).own, own)
            });
            if is_whole {
                out.insert(path);
            }
        }
        out
    }

    /// 다른 문단에서 넘어왔거나 다른 문단으로 넘어간 설정을 빼고, 안에 든 것의 틀이 달라졌는가
    fn reframed(&self, was: &Paragraph, own: &Paragraph) -> bool {
        let (came, left) = (self.here.passed_in(own, was), self.there.passed_in(was, own));
        !same_frame(&without(was, &left), &without(own, &came))
    }

    fn is_same(&self, was: &Arc<Paragraph>, styles: &Styles, own: &Arc<Paragraph>) -> bool {
        if Arc::ptr_eq(was, own) {
            return true;
        }
        // 다른 문단에서 넘어왔거나 다른 문단으로 넘어간 설정은 이 문단을 고친 것이 아니다.
        let (came, left) = (self.here.passed_in(own, was), self.there.passed_in(was, own));
        looks_same((&without(was, &left), styles), (&without(own, &came), &self.to.styles))
    }

    /// 바꾸거나 더한 문단들
    fn edited(&self, known: &HashMap<ParagraphPath, Entry>) -> Vec<Entry> {
        let mut entries = vec![];
        for (path, own) in self.to.every_paragraph() {
            if ancestors(&path).any(|own| self.whole.contains(&own)) {
                continue;
            }
            let Some((old_path, old)) = self
                .image
                .get(&path)
                .and_then(|old| Some((old, self.from.paragraph(old)?)))
            else {
                entries.push(Entry {
                    id: new_id(),
                    at: path,
                    change: Change::Added {
                        borrowed: self.here.all(own),
                    },
                });
                continue;
            };
            let known = known.get(old_path);
            if let Some(Entry {
                id,
                change: Change::Added { borrowed },
                ..
            }) = known
            {
                // 이 문단이 스스로 갖고 있던 것은 앞의 고침이 만든 것이다.
                let is_mine = |control: &Arc<Control>| {
                    unseen(old).any(|own| Arc::ptr_eq(own, control))
                        && !borrowed.iter().any(|own| Arc::ptr_eq(own, control))
                };
                let mut borrowed = self.here.all(own);
                borrowed.retain(|own| !is_mine(own));
                entries.push(Entry {
                    id: *id,
                    at: path,
                    change: Change::Added { borrowed },
                });
                continue;
            }
            let was = was_of(known.map(|own| &own.change), old, self.from);
            let is_replaced = self.replaced.contains(&path);
            let is_new = is_replaced || !self.is_same(old, &self.from.styles, own);
            if known.is_none() && !is_new || !is_replaced && self.is_same(&was.own, &was.styles, own) {
                continue;
            }
            let mut borrowed: Vec<Arc<Control>> = self.here.passed_in(own, &was.own).into_iter().cloned().collect();
            if let Some(Change::Edited { borrowed: older, .. }) = known.map(|own| &own.change) {
                let is_in = |control: &Arc<Control>| unseen(own).any(|own| Arc::ptr_eq(own, control));
                let older: Vec<_> = older
                    .iter()
                    .filter(|control| is_in(control) && !borrowed.iter().any(|own| Arc::ptr_eq(own, control)))
                    .cloned()
                    .collect();
                borrowed.extend(older);
            }
            entries.push(Entry {
                id: known.filter(|_| !is_new).map_or_else(new_id, |own| own.id),
                change: Change::Edited {
                    was,
                    whole: self.whole.contains(&path),
                    borrowed,
                },
                at: path,
            });
        }
        entries
    }

    /// 없앤 문단들. 이어진 것은 한 곳이다.
    fn removed(&self, known: &HashMap<ParagraphPath, Entry>) -> Vec<Entry> {
        let place = self.place();
        let mut runs: Vec<(ParagraphPath, Vec<Was>)> = vec![];
        for (path, own) in self.from.every_paragraph().filter(|(path, _)| self.gone.contains(path)) {
            let hidden = ancestors(&path).any(|own| place.get(&own).is_none_or(|own| self.whole.contains(own)));
            let change = known.get(&path).map(|own| &own.change);
            if hidden || matches!(change, Some(Change::Added { .. })) {
                continue;
            }
            let was = was_of(change, own, self.from);
            match runs
                .last_mut()
                .filter(|(first, own)| path == first.with_index(first.index() + own.len()))
            {
                Some((_, run)) => run.push(was),
                None => runs.push((path, vec![was])),
            }
        }
        // 옮겨 간 문단은 이웃이 아니다.
        let moved: HashSet<&ParagraphPath> = self.moves.iter().map(|own| &own.at).collect();
        let still = |own: ParagraphPath| place.get(&own).filter(|own| !moved.contains(own)).cloned();
        let beside = |first: &ParagraphPath, count: usize| {
            let next = (first.index() + count..).map(|index| first.with_index(index));
            let next = next
                .take_while(|own| self.from.paragraph(own).is_some())
                .find_map(still);
            let back = (0..first.index())
                .rev()
                .find_map(|index| still(first.with_index(index)));
            next.map(|own| (own, true)).or(back.map(|own| (own, false)))
        };
        let own = runs.into_iter().filter_map(|(first, was)| {
            let (at, before) = beside(&first, was.len())?;
            Some(Entry {
                id: new_id(),
                at,
                change: Change::Removed { was, before },
            })
        });
        own.collect()
    }
}

/// 되돌릴 때 놓을 문단. 앞에서 고친 것을 아직 확인하지 않았으면 그 앞의 것이다.
fn was_of(change: Option<&Change>, own: &Arc<Paragraph>, from: &Document) -> Was {
    match change {
        Some(Change::Edited { was, .. }) => was.clone(),
        _ => Was {
            own: own.clone(),
            styles: from.styles.clone(),
        },
    }
}

impl Review {
    /// 지금 문서에도 AI가 만든 그대로 있는 곳들과 그 자리
    fn placed(&self, now: &Document) -> Vec<(ParagraphPath, Entry)> {
        let trail = (self.after != *now).then(|| Trail::between(&self.after, now));
        let to = |own: &ParagraphPath| match &trail {
            Some(trail) => trail.path(own).cloned(),
            None => Some(own.clone()),
        };
        let own = self.entries.iter().filter_map(|own| {
            let at = to(&own.at)?;
            let (made, here) = (self.after.paragraph(&own.at)?, now.paragraph(&at)?);
            let change = match &own.change {
                Change::Moved {
                    beside,
                    before,
                    nth,
                    count,
                } => Change::Moved {
                    beside: to(beside)?,
                    before: *before,
                    nth: *nth,
                    count: *count,
                },
                other => other.clone(),
            };
            let is_alike = looks_same((made, &self.after.styles), (here, &now.styles));
            let stands = match &change {
                Change::Edited { whole: false, .. } => Arc::ptr_eq(made, here) || is_alike,
                Change::Edited { .. } | Change::Added { .. } => made == here,
                // 없앤 문단들이 그 자리에 다시 있으면 되돌린 것이다. 이웃도 함께 돌아가 어느 쪽인지 흐려졌으면 그 둘레를 본다.
                Change::Removed { was, before } => {
                    let index = at.index();
                    let home = if *before {
                        index.checked_sub(was.len())
                    } else {
                        Some(index + 1)
                    };
                    let around = index.saturating_sub(was.len())..=index + 1;
                    let is_back = |first: usize| {
                        let mut own = was.iter().enumerate();
                        own.all(|(nth, own)| {
                            let place = now.paragraph(&at.with_index(first + nth));
                            place.is_some_and(|back| {
                                back.units() == own.own.units() && every_text(back) == every_text(&own.own)
                            })
                        })
                    };
                    match is_alike {
                        true => !home.is_some_and(is_back),
                        false => !around.into_iter().any(is_back),
                    }
                }
                Change::Moved {
                    beside,
                    before,
                    nth,
                    count,
                } => {
                    let home = if *before {
                        (beside.index() + nth).checked_sub(*count)
                    } else {
                        Some(beside.index() + 1 + nth)
                    };
                    at.same_list(beside).then_some(at.index()) != home || !at.same_list(beside)
                }
            };
            stands.then_some((at, Entry { change, ..own.clone() }))
        });
        own.collect()
    }

    /// `from`에서 `steps`를 거쳐 `to`가 된 뒤의 것. 그 걸음들이 되돌린 것은 `reverted`다. 새 고침은 세지 않는다.
    fn after_revert(&self, from: &Document, to: &Document, steps: &[Step], reverted: &HashSet<SpotId>) -> Review {
        let walk = Walk::of(steps);
        let left = self
            .placed(from)
            .into_iter()
            .filter(|(_, own)| !reverted.contains(&own.id));
        let moved = left.filter_map(|(path, own)| {
            let change = match own.change {
                Change::Moved {
                    beside,
                    before,
                    nth,
                    count,
                } => Change::Moved {
                    beside: walk.path(&beside)?,
                    before,
                    nth,
                    count,
                },
                other => other,
            };
            Some(Entry {
                id: own.id,
                at: walk.path(&path)?,
                change,
            })
        });
        let settings = self
            .live_settings(from)
            .into_iter()
            .filter(|own| !reverted.contains(&own.id));
        Review {
            entries: moved.collect(),
            settings: settings.collect(),
            after: to.clone(),
        }
    }

    /// 확인한 것을 뺀 나머지
    pub(crate) fn without(&self, confirmed: &HashSet<SpotId>) -> Review {
        Review {
            after: self.after.clone(),
            entries: self
                .entries
                .iter()
                .filter(|own| !confirmed.contains(&own.id))
                .cloned()
                .collect(),
            settings: self
                .settings
                .iter()
                .filter(|own| !confirmed.contains(&own.id))
                .cloned()
                .collect(),
        }
    }

    /// 이 문서에 확인할 것이 남아 있지 않은가
    pub(crate) fn is_done(&self, now: &Document, confirmed: &HashSet<SpotId>) -> bool {
        let own = self.without(confirmed);
        own.placed(now).is_empty() && own.live_settings(now).is_empty()
    }

    /// 지금도 AI가 바꾼 그대로인 설정들
    fn live_settings(&self, now: &Document) -> Vec<Setting> {
        let own = self.settings.iter().filter(|own| own.key.is_same(&self.after, now));
        own.cloned().collect()
    }
}

impl Change {
    /// 되돌리면 돌아올 문단들
    fn was(&self) -> &[Was] {
        match self {
            Change::Edited { was, .. } => std::slice::from_ref(was),
            Change::Removed { was, .. } => was,
            _ => &[],
        }
    }
}

impl Entry {
    /// 같은 문단에 달린 것들의 차례
    fn order(&self) -> u8 {
        match self.change {
            Change::Removed { before: true, .. } => 0,
            Change::Removed { .. } => 2,
            _ => 1,
        }
    }
}

/// 이만큼까지만 옆의 새 문단을 살핀다.
const NEAR: usize = 50;

impl Pairs<'_> {
    /// 문단을 나누면 앞 조각이 옛 문단의 것이 되고, 이으면 앞 문단의 것이 된다. 사람이 보기에는 글이 남은 쪽이 옛 문단이다. "셋" 앞에 "새 줄"을 끼우면 "셋"이 "새 줄"로 바뀐 것이 아니다.
    fn straighten(&mut self) {
        let changed: Vec<(ParagraphPath, ParagraphPath)> = self
            .image
            .iter()
            .filter(|(new, old)| match (self.to.paragraph(new), self.from.paragraph(old)) {
                (Some(new), Some(old)) => !Arc::ptr_eq(new, old),
                _ => false,
            })
            .map(|(new, old)| (new.clone(), old.clone()))
            .collect();
        let (from, to) = (self.from, self.to);
        let score = |old: &ParagraphPath, new: &ParagraphPath| {
            let (Some(old), Some(new)) = (from.paragraph(old), to.paragraph(new)) else {
                return 0;
            };
            // 똑같으면 닮은 것보다 앞선다.
            likeness(old, new, false).unwrap_or(0) + usize::from(looks_same((old, &from.styles), (new, &to.styles)))
        };
        let best = |own: Vec<(usize, ParagraphPath)>, least: usize| {
            let own = own
                .into_iter()
                .max_by_key(|(score, own)| (*score, std::cmp::Reverse(own.index())));
            own.filter(|(score, _)| *score > least).map(|(_, own)| own)
        };
        for (new, old) in changed {
            let own = score(&old, &new);
            let after = (1..NEAR).map(|own| new.with_index(new.index() + own));
            let made = after.take_while(|own| to.paragraph(own).is_some() && !self.image.contains_key(own));
            if let Some(better) = best(made.map(|own| (score(&old, &own), own)).collect(), own) {
                self.image.remove(&new);
                self.image.insert(better, old);
                continue;
            }
            let after = (1..NEAR).map(|own| old.with_index(old.index() + own));
            let lost = after.take_while(|own| self.gone.contains(own));
            if let Some(better) = best(lost.map(|own| (score(&own, &new), own)).collect(), own) {
                self.gone.remove(&better);
                self.gone.insert(old);
                self.image.insert(new, better);
            }
        }
    }

    /// 없어진 자리에 똑같은 문단이 있으면 그 문단이다. 글을 표로 바꿨다가 다시 글로 바꾼 것처럼, 명령들이 지우고 새로 만들었어도 사람이 보기에는 바뀐 것이 없다.
    fn recognize(&mut self) {
        let mut lost: Vec<ParagraphPath> = self.gone.iter().cloned().collect();
        lost.sort();
        let mut place = self.place();
        for path in lost {
            // 품은 문단과 함께 이미 알아보았다.
            if !self.gone.contains(&path) {
                continue;
            }
            let expected = match (path.index().checked_sub(1), path.owner()) {
                (Some(above), _) => place
                    .get(&path.with_index(above))
                    .map(|own| own.with_index(own.index() + 1)),
                (None, None) => Some(path.clone()),
                (None, Some((owner, list))) => place.get(&owner.path).map(|own| {
                    let owner = Position {
                        path: own.clone(),
                        offset: owner.offset,
                    };
                    ParagraphPath::inside(&owner, list, 0)
                }),
            };
            let Some(expected) = expected.filter(|own| !self.image.contains_key(own)) else {
                continue;
            };
            let (Some(old), Some(new)) = (self.from.paragraph(&path), self.to.paragraph(&expected)) else {
                continue;
            };
            if !looks_same((old, &self.from.styles), (new, &self.to.styles)) || every_text(old) != every_text(new) {
                continue;
            }
            let mut pairs = vec![(path, expected)];
            while let Some((old, new)) = pairs.pop() {
                if let (Some(a), Some(b)) = (self.from.paragraph(&old), self.to.paragraph(&new)) {
                    pairs.extend(a.inside(&old).zip(b.inside(&new)).map(|((a, _), (b, _))| (a, b)));
                }
                self.gone.remove(&old);
                place.insert(old.clone(), new.clone());
                self.image.insert(new, old);
            }
        }
    }
}

/// 고친 곳들을 사람에게 보일 꼴로
#[derive(Clone, Debug, Serialize)]
pub struct ReviewReport {
    /// 문서에 나오는 차례다. 번호는 1부터고 확인하거나 되돌리면 다시 매긴다.
    pub spots: Vec<Spot>,
    /// 원래 있던 숫자 가운데 달라지거나 없어진 것
    pub figures: Vec<FigureChange>,
    /// 있던 문단의 모양이 하나도 바뀌지 않았는가
    pub looks_kept: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct FigureChange {
    pub at: Address,
    pub before: String,
    /// 없어졌으면 `null`이다.
    pub after: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SpotKind {
    /// 있던 문단의 글을 고쳤다. 모양도 함께 바뀌었을 수 있다.
    Text,
    /// 글은 그대로고 모양만 바꿨다. 같은 변화는 문단이 몇이든 한 곳이다.
    Look,
    Added,
    Removed,
    /// 문단을 나누거나 이었거나, 표의 줄과 칸이 달라졌다.
    Rebuilt,
    Moved,
    /// 용지, 문서 정보, 스타일
    Setting,
}

/// 확인할 곳 하나
#[derive(Clone, Debug, Serialize)]
pub struct Spot {
    /// 수락하거나 되돌릴 때 준다.
    pub ids: Vec<SpotId>,
    pub number: usize,
    pub kind: SpotKind,
    /// 지금 문서에서 보일 곳
    pub at: Address,
    pub page: Option<usize>,
    /// 표의 칸이면 앞 칸이나 머리 칸의 글
    pub label: Option<String>,
    /// 앞의 글과 지금 글. 길면 앞부분만이다. 문단 여럿이면 줄바꿈으로 잇는다.
    pub before: Option<String>,
    pub after: Option<String>,
    /// 지금 문서에서 새로 쓴 글의 구간들
    pub written: Vec<(Address, Address)>,
    /// 지금 문서에서 글이 빠진 자리들
    pub cut: Vec<Address>,
    /// 바뀐 문단들. 모양만 바뀐 곳은 여럿이고, 많으면 앞의 것만이다. 모두의 수는 `count`다.
    pub paragraphs: Vec<Address>,
    pub count: usize,
    /// 바뀐 모양: 명령에 주는 것과 같은 이름과 새 값
    pub look: Option<Look>,
    /// 문단 밖의 것이면 그 이름
    pub setting: Option<&'static str>,
    /// 이곳만 되돌릴 수 있는가. 구역을 나눈 것은 문단들과 얽혀 있어 되돌리기로만 돌아간다.
    pub can_revert: bool,
}

/// 문단들에서 똑같이 바뀐 모양
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Look {
    pub char: Value,
    pub para: Value,
    /// 새 스타일의 이름. 스타일이 바뀌었을 때만이다.
    pub style: Option<String>,
    /// 표나 그림의 바뀐 속성들의 이름
    pub object: Vec<&'static str>,
    /// 바뀐 문단이 본문에 몇, 표나 글상자 안에 몇인가
    pub body: usize,
    pub inside: usize,
    /// 글이 있는 나머지 문단 가운데 이 모양이 아닌 것
    pub others_body: usize,
    pub others_inside: usize,
}

/// 한 곳의 문단은 이만큼까지만 늘어놓는다. 문서 전체의 글꼴을 바꾸면 수만 개다.
const MOST: usize = 100;
/// 이보다 긴 글은 잘라 보인다. 잘랐으면 끝이 `…`다.
const LONGEST: usize = 400;

fn shown(own: &[&Paragraph]) -> String {
    let text: Vec<String> = own.iter().map(|own| own.plain_text().trim().to_owned()).collect();
    let text = text.join("\n");
    match text.char_indices().nth(LONGEST) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text,
    }
}

/// 두 모양에서 값이 다른 것만, 뒤의 값으로
fn differing(before: &Value, after: &Value) -> Map<String, Value> {
    let (Some(before), Some(after)) = (before.as_object(), after.as_object()) else {
        return Map::new();
    };
    let changed = after.iter().filter(|(name, own)| before.get(*name) != Some(own));
    let mut out: Map<String, Value> = changed.map(|(name, own)| (name.clone(), own.clone())).collect();
    // 없어진 것은 빈 값으로 말한다.
    out.extend(
        before
            .keys()
            .filter(|name| !after.contains_key(*name))
            .map(|name| (name.clone(), Value::Null)),
    );
    out
}

/// 모양을 풀어 적는 일은 비싸고 같은 짝이 수천 번 나온다.
#[derive(Default)]
struct Described {
    chars: HashMap<(usize, CharShapeId), Value>,
    paras: HashMap<(usize, ParaShapeId), Value>,
    /// 같은 두 모양의 짝이면 답도 같다.
    looks: HashMap<ShapePair, Arc<Look>>,
}

/// 앞의 표, 두 문단의 (문단 모양, 스타일)과, 글자 모양의 짝들
type ShapePair = (usize, [(ParaShapeId, StyleId); 2], Vec<(CharShapeId, CharShapeId)>);

impl Described {
    fn char(&mut self, styles: &Arc<Styles>, id: CharShapeId) -> &Value {
        let own = self.chars.entry((Arc::as_ptr(styles) as usize, id));
        own.or_insert_with(|| json(&CharFormat::of(&shape(styles, id), styles)))
    }

    fn para(&mut self, styles: &Arc<Styles>, id: ParaShapeId) -> &Value {
        let own = self.paras.entry((Arc::as_ptr(styles) as usize, id));
        own.or_insert_with(|| {
            let mut out = json(&ParaFormat::of(
                &styles.para_shape(id).cloned().unwrap_or_default(),
                styles,
            ));
            out["list"] = json!(ListFormat::of(id, styles));
            out
        })
    }

    /// 글이 같은 두 문단에서 달라진 모양. 글자마다 다르게 바뀌었으면 모두에서 같게 바뀐 것만이다.
    fn difference(&mut self, was: &Was, own: &Paragraph, styles: &Arc<Styles>) -> Arc<Look> {
        let mut pairs: Vec<(CharShapeId, CharShapeId)> = vec![];
        for (range, id) in was.own.shapes_in(was.own.text_start()..was.own.len()) {
            pairs.extend(own.shapes_in(range).map(|(_, new)| (id, new)));
        }
        if pairs.is_empty() {
            pairs.push((was.own.shape_at(was.own.len()), own.shape_at(own.len())));
        }
        pairs.sort_unstable_by_key(|(a, b)| (a.0, b.0));
        pairs.dedup();
        let shapes = [(was.own.para_shape, was.own.style), (own.para_shape, own.style)];
        let key: ShapePair = (Arc::as_ptr(&was.styles) as usize, shapes, pairs.clone());
        // 표나 그림이 놓였으면 그 속성까지 보아야 한다.
        let is_plain = own.controls().next().is_none();
        if let Some(known) = self.looks.get(&key).filter(|_| is_plain) {
            return known.clone();
        }
        let para = differing(
            &self.para(&was.styles, was.own.para_shape).clone(),
            self.para(styles, own.para_shape),
        );
        let mut all: Option<Map<String, Value>> = None;
        for (a, b) in pairs {
            let new = differing(&self.char(&was.styles, a).clone(), self.char(styles, b));
            all = Some(match all {
                None => new,
                // 이미 그 모양이던 글자는 바뀌지 않았을 뿐이다.
                Some(all) if new.is_empty() => all,
                Some(all) if all.is_empty() => new,
                Some(all) => all
                    .into_iter()
                    .filter(|(name, own)| new.get(name) == Some(own))
                    .collect(),
            });
        }
        let style = style_name(own, styles);
        let objects = was
            .own
            .controls()
            .zip(own.controls())
            .flat_map(|((_, a), (_, b))| a.changed_settings(b));
        let mut object: Vec<_> = objects.collect();
        object.sort_unstable();
        object.dedup();
        let look = Arc::new(Look {
            char: Value::Object(all.unwrap_or_default()),
            para: Value::Object(para),
            style: style.filter(|own| style_name(&was.own, &was.styles).as_ref() != Some(own)),
            object,
            body: 0,
            inside: 0,
            others_body: 0,
            others_inside: 0,
        });
        if is_plain {
            self.looks.insert(key, look.clone());
        }
        look
    }
}

/// 지금 문서에서 한 묶음으로 보이고 함께 되돌아가는 것들
struct Group {
    kind: SpotKind,
    /// 길은 지금 문서의 것이다.
    entries: Vec<(ParagraphPath, Entry)>,
    look: Option<Arc<Look>>,
}

impl Review {
    /// 있는 곳들을 묶는다. 문서에 나오는 차례다.
    fn groups(&self, now: &Document, confirmed: &HashSet<SpotId>, described: &mut Described) -> Vec<Group> {
        let mut placed = self.placed(now);
        placed.retain(|(_, own)| !confirmed.contains(&own.id));
        placed.sort_by(|(a, one), (b, other)| (a, one.order()).cmp(&(b, other.order())));
        let mut out: Vec<Group> = vec![];
        let mut looks: HashMap<*const Look, usize> = HashMap::new();
        for (path, entry) in placed {
            let own = now.paragraph(&path);
            let (kind, look) = match &entry.change {
                Change::Added { .. } => (SpotKind::Added, None),
                Change::Removed { .. } => (SpotKind::Removed, None),
                Change::Moved { .. } => (SpotKind::Moved, None),
                Change::Edited { whole: true, .. } => (SpotKind::Rebuilt, None),
                Change::Edited { was, .. } => match own.filter(|own| own.units() == was.own.units()) {
                    Some(own) => (SpotKind::Look, Some(described.difference(was, own, &now.styles))),
                    None => (SpotKind::Text, None),
                },
            };
            let joins = out.last().is_some_and(|last| last.takes(kind, &path, &entry, now));
            // 같은 모양으로 바뀐 문단은 떨어져 있어도 한 곳이다.
            let same = look.as_ref().and_then(|look| {
                let known = looks.get(&Arc::as_ptr(look)).copied();
                let at = known.or_else(|| out.iter().position(|own| own.look.as_ref() == Some(look)))?;
                looks.insert(Arc::as_ptr(look), at);
                Some(at)
            });
            match (joins, same) {
                (_, Some(at)) => out[at].entries.push((path, entry)),
                (true, None) => {
                    let Some(last) = out.last_mut() else { continue };
                    if last.kind != kind {
                        last.kind = SpotKind::Rebuilt;
                    }
                    last.entries.push((path, entry));
                }
                _ => out.push(Group {
                    kind,
                    entries: vec![(path, entry)],
                    look,
                }),
            }
        }
        out
    }
}

impl Group {
    /// 바로 뒤의 것이 이 묶음에 드는가: 이어서 더한 문단, 이어서 옮긴 문단, 한 문단을 나눈 것, 두 문단을 이은 것
    fn takes(&self, kind: SpotKind, path: &ParagraphPath, entry: &Entry, now: &Document) -> bool {
        let Some((last, before)) = self.entries.last() else {
            return false;
        };
        let follows = *path == last.with_index(last.index() + 1);
        let first = match &self.entries[0].1.change {
            Change::Edited { was, whole: false, .. } => Some((&self.entries[0].0, was)),
            _ => None,
        };
        match (self.kind, kind) {
            (SpotKind::Added, SpotKind::Added) | (SpotKind::Moved, SpotKind::Moved) => follows,
            // 나눈 것: 앞 조각은 옛 글의 앞이고, 새 문단은 옛 글의 뒤로 끝난다.
            (SpotKind::Text | SpotKind::Rebuilt, SpotKind::Added) if follows => first.is_some_and(|(at, was)| {
                let (Some(head), Some(tail)) = (now.paragraph(at), now.paragraph(path)) else {
                    return false;
                };
                let old = was.own.units();
                head.len() < old.len()
                    && old.starts_with(head.units())
                    && !tail.is_empty()
                    && old.ends_with(tail.units())
            }),
            // 이은 것: 지금 글이 옛 문단의 글로 시작하고 없앤 문단의 글로 끝난다.
            (SpotKind::Text, SpotKind::Removed) => {
                let Change::Removed { was: gone, .. } = &entry.change else {
                    return false;
                };
                // 없앤 문단에 있던 짝의 반쪽을 넘겨받았으면, 하나만 되돌릴 때 짝의 앞뒤가 뒤집힌다.
                let lent_half = match &before.change {
                    Change::Edited { borrowed, .. } => {
                        let halves = gone
                            .iter()
                            .flat_map(|own| unseen(&own.own))
                            .filter(|own| own.pair.is_some());
                        halves
                            .into_iter()
                            .any(|own| borrowed.iter().any(|other| Arc::ptr_eq(own, other)))
                    }
                    _ => false,
                };
                if lent_half {
                    return true;
                }
                let is_next = *path == *last || follows;
                is_next
                    && matches!(before.change, Change::Edited { .. })
                    && first.zip(gone.last()).is_some_and(|((at, was), gone)| {
                        let joined = now.paragraph(at).map_or(&[][..], |own| own.units());
                        joined.starts_with(was.own.units())
                            && !gone.own.is_empty()
                            && joined.ends_with(gone.own.units())
                    })
            }
            _ => false,
        }
    }
}

/// 되돌린 결과
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Reverted {
    /// 되돌린 곳의 수
    pub done: usize,
    /// 그대로 둔 곳의 수. 사람이 그 뒤에 고쳤다.
    pub left: usize,
}

impl Session {
    /// 아직 확인하지 않은 AI의 고침들. 없으면 `None`이다.
    pub fn review(&mut self) -> Option<ReviewReport> {
        let review = self.review.clone()?;
        if self.is_trying() {
            return None;
        }
        let starts = self.page_starts();
        let document = self.document().clone();
        let own = review.report(&document, &self.confirmed, |path, offset| {
            page_of(&starts, path, offset)
        });
        (!own.spots.is_empty()).then_some(own)
    }

    /// 이 고침들을 확인했다. 문서는 그대로고 표시만 걷힌다.
    pub fn accept(&mut self, ids: &[SpotId]) {
        self.confirmed.extend(ids);
    }

    pub fn accept_all(&mut self) {
        if let Some(own) = &self.review {
            self.confirmed.extend(own.entries.iter().map(|own| own.id));
            self.confirmed.extend(own.settings.iter().map(|own| own.id));
        }
    }

    /// 이 고침들만 앞의 것으로 되돌린다. 되돌리기 한 번이다. 안에 든 표의 칸을 사람이 고쳤으면 그 글은 지금 것을 둔다.
    pub fn revert(&mut self, ids: &[SpotId]) -> Result<Reverted, CommandError> {
        self.refuse_trying()?;
        self.commit_composing();
        let Some(review) = self.review.clone() else {
            return Ok(Reverted {
                done: 0,
                left: ids.len(),
            });
        };
        let chosen: HashSet<SpotId> = ids.iter().copied().collect();
        let mut draft = Draft::new(self.document());
        let done = review.put_back(&mut draft, &chosen);
        let caret = stand(&draft.steps, &draft.document, self.caret(), Side::Before);
        let caret = caret.unwrap_or_else(|| self.caret().clone());
        let left = review.after_revert(self.document(), &draft.document, &draft.steps, &chosen);
        self.adopt_reviewed("두컴 AI의 편집 되돌리기", draft, caret, Arc::new(left));
        self.end_typing();
        Ok(Reverted {
            done,
            left: chosen.len() - done,
        })
    }

    /// 확인하지 않은 것을 모두 되돌린다. 그 뒤에 아무것도 고치지 않았으면 되돌리기와 같은 길이라 고친 표시까지 돌아온다.
    pub fn revert_all(&mut self) -> Result<Reverted, CommandError> {
        self.refuse_trying()?;
        self.commit_composing();
        let Some(review) = self.review.clone() else {
            return Ok(Reverted { done: 0, left: 0 });
        };
        let every: Vec<SpotId> = review
            .entries
            .iter()
            .map(|own| own.id)
            .chain(review.settings.iter().map(|own| own.id))
            .collect();
        let is_untouched = every.iter().all(|own| !self.confirmed.contains(own));
        if is_untouched && self.undo_reviewed(&review) {
            return Ok(Reverted {
                done: every.len(),
                left: 0,
            });
        }
        let left: Vec<_> = every.into_iter().filter(|own| !self.confirmed.contains(own)).collect();
        self.revert(&left)
    }
}

impl Review {
    /// 고른 고침들을 초안에서 되돌리고, 되돌린 수를 준다.
    fn put_back(&self, draft: &mut Draft, chosen: &HashSet<SpotId>) -> usize {
        let now = draft.document.clone();
        let mut placed = self.placed(&now);
        placed.retain(|(_, own)| chosen.contains(&own.id));
        let mut done = placed.len();
        placed.sort_by(|(a, one), (b, other)| (a, one.order()).cmp(&(b, other.order())));
        // 되살릴 문단들. 모양을 지금의 표로 옮기는 일은 한 번에 한다. 표를 고칠 때마다 통째로 베끼므로 문단마다 하면 긴 문서에서 몇십 초가 걸린다.
        let mut ready: HashMap<SpotId, Vec<Paragraph>> = HashMap::new();
        let mut from: HashMap<SpotId, &[Was]> = HashMap::new();
        for (_, own) in &placed {
            let was = own.change.was();
            ready.insert(own.id, was.iter().map(|own| Paragraph::clone(&own.own)).collect());
            from.insert(own.id, was);
        }
        draft.with_styles(|styles| {
            let own = ready.iter_mut().flat_map(|(id, own)| from[id].iter().zip(own));
            transplant(own.map(|(was, own)| (&*was.styles, own)), styles);
        });
        // 모양만 바꾼 걸음은 자리를 옮기지 않으므로 따라갈 때 뺀다.
        let (mut moving, mut seen) = (vec![], draft.steps.len());
        let mut now_at = |draft: &Draft, own: &ParagraphPath| {
            let new = draft.steps[seen..]
                .iter()
                .filter(|own| !matches!(own, Step::Format { .. }));
            moving.extend(new.cloned());
            seen = draft.steps.len();
            let own = Position {
                path: own.clone(),
                offset: 0,
            };
            match map_through(&moving, &own, Side::Before) {
                Moved::To(own) => Some(own.path),
                Moved::Deleted(_) => None,
            }
        };
        // 옮긴 것을 먼저 제자리로 보낸다. 옮겨 온 문단이 새 문단의 이웃이거나, 떠난 자리에 빈 문단을 채웠을 수 있다.
        let mut last: Option<&ParagraphPath> = None;
        for (path, entry) in &placed {
            let Change::Moved { beside, before, .. } = &entry.change else {
                continue;
            };
            // 이어서 옮긴 문단들은 앞의 것 바로 뒤에 놓아야 차례가 남는다.
            let after = last.filter(|own| *path == own.with_index(own.index() + 1));
            let near = |own: ParagraphPath, before: bool| own.with_index(own.index() + usize::from(!before));
            let target = match after {
                Some(own) => now_at(draft, own).map(|own| near(own, false)),
                None => now_at(draft, beside).map(|own| near(own, *before)),
            };
            let source = now_at(draft, path);
            let moved = target.zip(source).and_then(|(target, source)| {
                let stays = target == source || target == near(source.clone(), false);
                if stays {
                    Some(source)
                } else {
                    draft.move_whole(&source, 1, &target, false)
                }
            });
            match moved {
                Some(_) => last = Some(path),
                None => done -= 1,
            }
        }
        // 되살아날 문단들이 스스로 갖고 있던 것. 더한 문단이 나누어 가졌으면 이웃에 넘기지 않고 그 문단에서 되살린다.
        let restored: HashSet<*const Control> = placed
            .iter()
            .flat_map(|(_, own)| own.change.was())
            .flat_map(|own| unseen(&own.own).map(Arc::as_ptr))
            .collect();
        // 더한 것을 먼저 없앤다. 그래야 되살릴 문단이 거기 있던 것을 제 것으로 갖고 돌아온다.
        let (added, others): (Vec<_>, Vec<_>) = placed
            .iter()
            .rev()
            .partition(|(_, own)| matches!(own.change, Change::Added { .. }));
        for (path, entry) in added.into_iter().chain(others) {
            let Some(path) = now_at(draft, path) else {
                done -= usize::from(!matches!(entry.change, Change::Moved { .. }));
                continue;
            };
            match &entry.change {
                Change::Edited { whole, borrowed, .. } => {
                    let own = ready.remove(&entry.id).unwrap_or_default();
                    own.into_iter()
                        .for_each(|own| draft.put_back(&path, own, *whole, borrowed));
                }
                Change::Added { borrowed } => {
                    let left = borrowed.iter().filter(|own| !restored.contains(&Arc::as_ptr(own)));
                    draft.remove_added(&path, &left.cloned().collect::<Vec<_>>());
                }
                Change::Removed { before, .. } => {
                    let own = ready.remove(&entry.id).unwrap_or_default();
                    draft.bring_back(&path.with_index(path.index() + usize::from(!before)), own);
                }
                Change::Moved { .. } => {}
            }
        }
        for own in self.live_settings(&now).iter().filter(|own| chosen.contains(&own.id)) {
            done += usize::from(own.key.put_back(draft, &own.was));
        }
        done
    }

    fn report(
        &self,
        now: &Document,
        confirmed: &HashSet<SpotId>,
        page: impl Fn(&ParagraphPath, usize) -> Option<usize>,
    ) -> ReviewReport {
        let mut described = Described::default();
        let groups = self.groups(now, confirmed, &mut described);
        let mut spots = vec![];
        let mut figures = vec![];
        for mut group in groups {
            let paths: Vec<ParagraphPath> = group.entries.iter().map(|(path, _)| path.clone()).collect();
            let mut look = group.look.take().map(|own| Look::clone(&own));
            if let Some(look) = &mut look {
                count_others(now, &paths, look, &mut described);
            }
            let mut before: Vec<&Paragraph> = vec![];
            let mut after: Vec<&Paragraph> = vec![];
            let (mut written, mut cut) = (vec![], vec![]);
            let at = |path: &ParagraphPath, offset: usize| {
                Address::at(
                    now,
                    &Position {
                        path: path.clone(),
                        offset,
                    },
                )
            };
            for (path, entry) in &group.entries {
                let own = now.paragraph(path);
                match &entry.change {
                    Change::Edited { was, .. } => {
                        before.push(&was.own);
                        after.extend(own.map(|own| &**own));
                        let Some(own) = own else { continue };
                        for Hunk { old, new } in hunks(was.own.units(), own.units()) {
                            if new.is_empty() {
                                cut.extend((!old.is_empty()).then(|| at(path, new.start)));
                            } else {
                                written.push((at(path, new.start), at(path, new.end)));
                            }
                        }
                    }
                    Change::Added { .. } => {
                        after.extend(own.map(|own| &**own));
                        written.extend(own.map(|own| (at(path, own.text_start()), at(path, own.len()))));
                    }
                    Change::Removed { was, before: ahead } => {
                        before.extend(was.iter().map(|own| &*own.own));
                        let offset = own.map_or(0, |own| if *ahead { own.text_start() } else { own.len() });
                        cut.push(at(path, offset));
                    }
                    Change::Moved { .. } => after.extend(own.map(|own| &**own)),
                }
            }
            let first = &paths[0];
            let texts = |own: &[&Paragraph]| own.iter().map(|own| every_text(own)).collect::<Vec<_>>().join("\n");
            if !matches!(group.kind, SpotKind::Look | SpotKind::Moved | SpotKind::Added) {
                let own = changed(&texts(&before), &texts(&after)).into_iter();
                figures.extend(own.map(|(before, after)| FigureChange {
                    at: Address::of(now, first),
                    before,
                    after,
                }));
            }
            let is_look = group.kind == SpotKind::Look;
            let start = now.paragraph(first).map_or(0, |own| own.text_start());
            spots.push(Spot {
                ids: group.entries.iter().map(|(_, own)| own.id).collect(),
                number: spots.len() + 1,
                kind: group.kind,
                at: Address::of(now, first),
                page: page(first, start),
                label: label(now, first),
                before: (!before.is_empty() && !is_look).then(|| shown(&before)),
                after: (!after.is_empty()).then(|| shown(&after)),
                written: if is_look { vec![] } else { written },
                cut,
                paragraphs: paths.iter().take(MOST).map(|own| Address::of(now, own)).collect(),
                count: paths.len(),
                look,
                setting: None,
                can_revert: true,
            });
        }
        for own in self
            .live_settings(now)
            .iter()
            .filter(|own| !confirmed.contains(&own.id))
        {
            let at = ParagraphPath::body(own.key.section(), 0);
            spots.push(Spot {
                ids: vec![own.id],
                number: spots.len() + 1,
                kind: SpotKind::Setting,
                page: page(&at, 0),
                at: Address::of(now, &at),
                label: match &own.key {
                    SettingKey::Style(name) => Some(name.clone()),
                    _ => None,
                },
                can_revert: own.key != SettingKey::Sections,
                before: None,
                after: None,
                written: vec![],
                cut: vec![],
                paragraphs: vec![],
                count: 0,
                look: None,
                setting: Some(own.key.name()),
            });
        }
        ReviewReport {
            looks_kept: !spots
                .iter()
                .any(|own| matches!(own.kind, SpotKind::Look | SpotKind::Setting))
                && self.texts_keep_looks(now, confirmed),
            figures,
            spots,
        }
    }

    /// 글을 고친 문단들이 문단 모양과 쓰던 글자 모양을 지켰는가
    fn texts_keep_looks(&self, now: &Document, confirmed: &HashSet<SpotId>) -> bool {
        let shapes = |own: &Paragraph| {
            own.shapes_in(own.text_start()..own.len())
                .map(|(_, id)| id)
                .collect::<HashSet<_>>()
        };
        self.placed(now)
            .iter()
            .filter(|(_, own)| !confirmed.contains(&own.id))
            .all(|(path, own)| match (&own.change, now.paragraph(path)) {
                (Change::Edited { was, .. }, Some(own)) => {
                    let (old, new) = (shapes(&was.own), shapes(own));
                    (was.own.para_shape, was.own.style) == (own.para_shape, own.style)
                        && (old == new || old.is_empty() || new.is_empty())
                }
                _ => true,
            })
    }
}

/// 안에 든 표와 글상자의 글까지
fn every_text(own: &Paragraph) -> String {
    let mut out = own.plain_text();
    for (_, own) in own.inside(&ParagraphPath::body(0, 0)) {
        out.push('\n');
        out.push_str(&every_text(own));
    }
    out
}

/// 묶음이 바꾼 모양이 아닌 나머지 문단을 센다. "표 안 349문단은 그대로"라고 말하는 데 쓴다.
fn count_others(now: &Document, paths: &[ParagraphPath], look: &mut Look, described: &mut Described) {
    let changed: HashSet<&ParagraphPath> = paths.iter().collect();
    look.body = paths.iter().filter(|own| own.is_body()).count();
    look.inside = paths.len() - look.body;
    let has = |own: &Value, wanted: &Value| {
        wanted.as_object().is_some_and(|wanted| {
            wanted
                .iter()
                .all(|(name, value)| own.get(name).unwrap_or(&Value::Null) == value)
        })
    };
    let mut known: HashMap<(ParaShapeId, CharShapeId), bool> = HashMap::new();
    for (path, own) in now.every_paragraph() {
        if changed.contains(&path) || !own.units().iter().any(|own| !has_inline(*own)) {
            continue;
        }
        let shape = own.shape_at(own.text_start());
        let same = *known.entry((own.para_shape, shape)).or_insert_with(|| {
            has(described.para(&now.styles, own.para_shape), &look.para)
                && has(described.char(&now.styles, shape), &look.char)
        });
        if !same {
            *(if path.is_body() {
                &mut look.others_body
            } else {
                &mut look.others_inside
            }) += 1;
        }
    }
}

/// 표의 칸을 부르는 말: 같은 줄의 바로 앞 칸, 없으면 같은 열의 맨 위 칸의 글. 길면 이름이 아니다.
fn label(now: &Document, path: &ParagraphPath) -> Option<String> {
    let (owner, list) = path.owner()?;
    let paragraph = now.paragraph(&owner.path)?;
    let (_, control) = paragraph.controls().find(|(at, _)| *at == owner.offset)?;
    let table = control.table.as_deref()?;
    let cell = table.cells.get(list)?;
    let text = |list: usize| -> Option<String> {
        let own = control.lists.get(list)?;
        let text: Vec<String> = own.paragraphs.iter().map(|own| own.plain_text()).collect();
        let text = text.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
        (!text.is_empty() && text.chars().count() <= 20).then_some(text)
    };
    let left = (0..cell.column)
        .rev()
        .find_map(|column| table.cell_at(cell.row, column));
    let top = (cell.row > 0).then(|| table.cell_at(0, cell.column)).flatten();
    let own = [left, top].into_iter().flatten().filter(|own| *own != list);
    own.into_iter().find_map(text)
}
