//! 두 문서의 같은 문단을 사람이 보는 대로 짝지어, 무엇을 고치고 더하고 없앴는지 적는다.

use super::{
    Change, Entry, Review, Setting, Unseen, Was, ancestors, every_text, looks_same, new_id, same_frame, unseen, without,
};
use crate::{
    follow::{Walk, likeness},
    settings::settings_changed,
};
use doocom_model::{
    document::Document,
    paragraph::{Control, Paragraph},
    position::{ParagraphPath, Position},
    step::Step,
    style::Styles,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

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
