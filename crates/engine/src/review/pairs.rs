//! 두 문서의 같은 문단을 사람이 보는 대로 짝지어, 무엇을 고치고 더하고 없앴는지 적는다.

use super::{
    Begun, Change, Entry, Place, Review, Setting, SpotId, Unseen, Was, ancestors, every_text, is_split, looks_same,
    new_id, same_frame, unseen, without,
};
use crate::{
    edit::Draft,
    follow::{Walk, likeness},
    settings::{SettingKey, settings_changed},
    templates::{Filling, is_blank},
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
        // 앞에서 지운 글을 아직 확인하지 않았으면 빈 문서여도 새 문서가 아니다.
        let is_clear = older.is_none_or(|own| own.placed(from).is_empty() && own.live_settings(from).is_empty());
        if is_clear && is_blank(from) && from != to {
            return Review {
                after: to.clone(),
                entries: vec![],
                settings: vec![],
                fills: HashSet::new(),
                template: None,
                begun: Some(Begun {
                    id: new_id(),
                    was: from.clone(),
                    made: to.clone(),
                }),
                made: vec![],
            };
        }
        // 앞의 고침들: 문단을 바꾸거나 더한 것은 그 문단으로 찾고, 없애거나 옮긴 것은 이웃을 따라간다.
        let (mut kept, mut known) = (vec![], HashMap::new());
        for (path, own) in older.map_or(vec![], |own| own.placed(from)) {
            match own.change {
                Change::Removed { .. } | Change::Moved { .. } => kept.push(own),
                _ => _ = known.insert(path, own),
            }
        }
        let known_controls: &[Arc<Control>] = older.map_or(&[], |own| &own.made);
        let mut pairs = Pairs::of(from, to, steps, &known, known_controls);
        // 통째로 되돌아갈 문단과 없앤 문단은 앞의 부탁이 그 안에 한 일까지 모두 되돌린 것을 옛 문단으로 삼는다. 안의 표시는 이제 따로 세지 않는다.
        if let Some(older) = older {
            pairs.look_further_back(older, &known, &kept);
        }
        let place = pairs.place();
        let to_now = |own: &ParagraphPath| place.get(own).cloned();
        let mut runs = pairs.removed(&known);
        let mut entries = pairs.edited(&known);
        for own in kept {
            let is_inside = pairs.is_swallowed(&own.at);
            let change = match own.change {
                Change::Removed { .. } if is_inside => continue,
                // 옮긴 문단을 이번에 없앴다. 처음 있던 자리에서 없앤 것이다.
                Change::Moved { place, .. } if pairs.gone.contains(&own.at) && !is_inside => {
                    let run = runs.iter_mut().find(|run| run.holds(&own.at));
                    let was = run.and_then(|run| {
                        let at = run
                            .own
                            .iter()
                            .position(|((index, order), _)| (*index, *order) == (own.at.index(), 1))?;
                        Some(run.own.remove(at).1)
                    });
                    was.and_then(|was| {
                        Some(Change::Removed {
                            was,
                            place: place.moved(to_now, to)?,
                        })
                    })
                }
                // 옮긴 곳이나 떠난 곳이 통째로 되돌아가면, 거기서는 저절로 제 모습이 된다. 다른 한쪽만 되돌리면 된다.
                Change::Moved { place, .. } if is_inside || pairs.is_swallowed(place.anchor().0) => {
                    let gone = from.paragraph(&own.at).filter(|_| is_inside);
                    match (is_inside && pairs.is_swallowed(place.anchor().0), gone) {
                        (true, _) => continue,
                        (false, Some(gone)) => place.moved(to_now, to).map(|place| Change::Removed {
                            was: vec![Was {
                                own: gone.clone(),
                                styles: from.styles.clone(),
                            }],
                            place,
                        }),
                        (false, None) => {
                            // 떠난 곳에 되살아나므로 여기 있는 것은 새것이다.
                            let at = to_now(&own.at);
                            entries.retain(|own| Some(&own.at) != at.as_ref());
                            Some(Change::Added { borrowed: vec![] })
                        }
                    }
                }
                Change::Removed { was, place } => {
                    // 이번에 없앤 문단과 맞닿은 자리면 이어서 없앤 것이다. 따로 두면 한 이웃에 자리가 둘이 되어 어느 것이 앞인지 알 수 없다.
                    let (beside, before) = place.anchor();
                    let at = beside.with_index(beside.index() + usize::from(!before));
                    if let Some(run) = runs.iter_mut().find(|run| run.touches(&at)) {
                        run.own.push(((at.index(), 0), was));
                        continue;
                    }
                    place.moved(to_now, to).map(|place| Change::Removed { was, place })
                }
                Change::Moved { place, batch, nth } => {
                    place.moved(to_now, to).map(|place| Change::Moved { place, batch, nth })
                }
                other => Some(other),
            };
            let at = match &change {
                Some(Change::Removed { place, .. }) => Some(place.anchor().0.clone()),
                _ => to_now(&own.at),
            };
            entries.extend(change.zip(at).map(|(change, at)| Entry {
                id: own.id,
                renews: own.renews,
                made: at.clone(),
                at,
                change,
            }));
        }
        entries.extend(runs.into_iter().filter(|run| !run.own.is_empty()).map(Run::entry));
        entries.extend(pairs.moves.iter().map(|own| Entry {
            id: new_id(),
            renews: false,
            at: own.at.clone(),
            made: own.at.clone(),
            change: Change::Moved {
                place: own.place.clone(),
                batch: own.batch,
                nth: own.nth,
            },
        }));
        entries.sort_by(|a, b| (&a.at, a.order()).cmp(&(&b.at, b.order())));
        let template = older.and_then(|own| own.template).or_else(|| Filling::of(from));
        let was_fill = |own: &Entry| {
            let known = pairs.image.get(&own.at).and_then(|old| known.get(old));
            older.is_some_and(|older| {
                older.fills.contains(&own.id) || known.is_some_and(|own| older.fills.contains(&own.id))
            })
        };
        let fills = template.map_or_else(HashSet::new, |own| {
            filled(own, (from, to), &entries, &pairs.image, was_fill)
        });
        let mut made = known_controls.to_vec();
        let before = Unseen::of(from);
        let every = to.every_paragraph().flat_map(|(_, own)| unseen(own));
        made.extend(every.filter(|own| !before.0.contains(&Arc::as_ptr(own))).cloned());
        Review {
            made,
            settings: settings(older, from, to, to_now),
            begun: older.and_then(|own| own.begun.clone()),
            template,
            fills,
            entries,
            after: to.clone(),
        }
    }
}

/// 고친 것들 가운데 템플릿을 채운 것. 사람이 손댄 글이 조금이라도 든 것은 아니다. 숫자가 바뀐 것을 놓치는 것보다 한 줄 더 보이는 것이 낫다.
fn filled(
    template: Filling,
    (from, to): (&Document, &Document),
    entries: &[Entry],
    image: &HashMap<ParagraphPath, ParagraphPath>,
    was_fill: impl Fn(&Entry) -> bool,
) -> HashSet<SpotId> {
    let mut out: HashSet<SpotId> = HashSet::new();
    // 앞에서 채운 것을 또 고쳤어도, 그사이 사람이 손댔을 수 있어 되돌아갈 글을 늘 본다.
    let sure = entries.iter().filter(|own| match &own.change {
        Change::Edited { was, .. } => {
            let around = || image.get(&own.at).is_some_and(|old| template.holds_around(from, old));
            template.holds(&was.own) && (was_fill(own) || template.is_place(&was.own) || around())
        }
        Change::Removed { was, .. } => was
            .iter()
            .all(|gone| template.holds(&gone.own) && (!own.at.is_body() || template.has_body(&gone.own))),
        Change::Added { .. } => was_fill(own),
        Change::Moved { .. } => false,
    });
    out.extend(sure.map(|own| own.id));
    let is_cut = |own: &Entry| {
        let Some(above) = own.at.index().checked_sub(1).map(|index| own.at.with_index(index)) else {
            return false;
        };
        let whole = entries
            .iter()
            .find(|own| own.at == above)
            .and_then(|own| own.change.was().first());
        whole.is_some_and(|was| is_split(&was.own, to.paragraph(&above), to.paragraph(&own.at)))
    };
    // 채운 문단에 이어서 더한 문단도 채운 것이다. 앞에서 뒤로, 뒤에서 앞으로 본다.
    let mut spread = |own: &mut dyn Iterator<Item = &Entry>| {
        let mut last: Option<&Entry> = None;
        for own in own {
            let is_beside = last.is_some_and(|last| {
                last.at.same_list(&own.at) && last.at.index().abs_diff(own.at.index()) <= 1 && out.contains(&last.id)
            });
            // 사람의 문단을 나눈 뒤쪽 조각은 그 문단의 것이다.
            if is_beside && matches!(own.change, Change::Added { .. }) && !is_cut(own) {
                out.insert(own.id);
            }
            last = Some(own);
        }
    };
    spread(&mut entries.iter());
    spread(&mut entries.iter().rev());
    out
}

/// 문단이 아닌 것들. 앞에서 바꾼 것이 아직 그대로면 앞의 값을 지킨다.
fn settings(
    older: Option<&Review>,
    from: &Document,
    to: &Document,
    to_now: impl Fn(&ParagraphPath) -> Option<ParagraphPath>,
) -> Vec<Setting> {
    let recut = from.sections.len() != to.sections.len();
    let mut out: Vec<Setting> = vec![];
    for own in older.map_or(vec![], |own| own.live_settings(from)) {
        let key = if recut {
            own.key.moved(&to_now)
        } else {
            Some(own.key.clone())
        };
        out.extend(key.map(|key| Setting { key, ..own }));
    }
    let mut put = |key: SettingKey, section: usize| {
        if !out.iter().any(|own| own.key == key) {
            out.push(Setting {
                id: new_id(),
                key,
                was: from.clone(),
                section,
            });
        }
    };
    for key in settings_changed(from, to) {
        let section = key.section();
        put(key, section);
    }
    // 구역의 수가 달라졌으면 첫 문단을 따라가 같은 구역끼리 견준다.
    let sections = if recut { 0..from.sections.len() } else { 0..0 };
    for section in sections {
        for key in [SettingKey::Page(section), SettingKey::Section(section)] {
            if let Some(there) = key.moved(&to_now).filter(|there| !key.is_same_as(there, from, to)) {
                put(there, section);
            }
        }
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

/// 이어서 없앤 문단들
struct Run {
    first: ParagraphPath,
    count: usize,
    /// 옛 문서에서의 차례와 문단들. 앞의 부탁이 없앤 것이 사이에 끼기도 한다.
    own: Vec<((usize, u8), Vec<Was>)>,
    place: Place,
}

impl Run {
    fn holds(&self, path: &ParagraphPath) -> bool {
        path.same_list(&self.first) && (self.first.index()..self.first.index() + self.count).contains(&path.index())
    }

    /// 이 자리가 없앤 문단들의 사이거나 바로 옆인가
    fn touches(&self, path: &ParagraphPath) -> bool {
        path.same_list(&self.first) && (self.first.index()..=self.first.index() + self.count).contains(&path.index())
    }

    fn entry(mut self) -> Entry {
        self.own.sort_by_key(|(order, _)| *order);
        Entry {
            id: new_id(),
            renews: false,
            at: self.place.anchor().0.clone(),
            made: self.place.anchor().0.clone(),
            change: Change::Removed {
                was: self.own.into_iter().flat_map(|(_, own)| own).collect(),
                place: self.place,
            },
        }
    }
}

/// 이웃을 이만큼까지 적어 둔다.
const NEIGHBORS: usize = 8;

/// 통째로 옮긴 문단 하나
struct Landed {
    at: ParagraphPath,
    place: Place,
    batch: SpotId,
    nth: usize,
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
    /// 앞의 부탁들이 안에 한 일까지 되돌린 옛 문단들. 옛 문서에서의 길로 찾는다.
    further: HashMap<ParagraphPath, Was>,
}

impl<'a> Pairs<'a> {
    fn of(
        from: &'a Document,
        to: &'a Document,
        steps: &[Step],
        known: &HashMap<ParagraphPath, Entry>,
        made: &[Arc<Control>],
    ) -> Pairs<'a> {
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
            further: HashMap::new(),
        };
        for own in made {
            out.here.0.remove(&Arc::as_ptr(own));
        }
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
            // 옮기기 전의 이웃들. 뒤의 것부터다.
            let ahead = (0..NEIGHBORS).map(|own| (first.with_index(first.index() + count + own), true));
            let behind = (0..first.index())
                .rev()
                .take(NEIGHBORS)
                .map(|own| (first.with_index(own), false));
            let near = ahead.chain(behind).filter_map(|(own, before)| {
                let own = walk.path_before(index, own)?;
                to.paragraph(&own).is_some().then_some((own, before))
            });
            let near: Vec<_> = near.collect();
            let batch = new_id();
            for nth in 0..*count {
                let at = walk.path_since(index, landed.with_index(landed.index() + nth));
                let Some(at) = at.filter(|own| to.paragraph(own).is_some()) else {
                    continue;
                };
                match near.first() {
                    Some((own, _)) => out.moves.push(Landed {
                        at,
                        place: Place {
                            list: own.with_index(0),
                            near: near.clone(),
                        },
                        batch,
                        nth,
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
                is_in_whole(&own.at)
                    || is_in_whole(own.place.anchor().0)
                    || out.image.get(&own.at).is_none_or(came_from_whole)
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

    /// 통째로 바뀐 문단이나 없앤 문단의 안에 있던 것인가. 길은 옛 문서의 것이다.
    fn is_swallowed(&self, path: &ParagraphPath) -> bool {
        ancestors(path).any(|own| self.further.contains_key(&own))
    }

    fn look_further_back(&mut self, older: &Review, known: &HashMap<ParagraphPath, Entry>, kept: &[Entry]) {
        let whole = self.whole.iter().filter_map(|own| self.image.get(own));
        let taken: HashSet<ParagraphPath> = whole.chain(&self.gone).cloned().collect();
        let mut ids = HashSet::new();
        let mut paths = HashSet::new();
        let mut take = |own: &Entry, path: &ParagraphPath, itself: bool| {
            let around = itself.then(|| path.clone()).into_iter().chain(ancestors(path));
            let around: Vec<_> = around.filter(|own| taken.contains(own)).collect();
            if !around.is_empty() {
                ids.insert(own.id);
                paths.extend(around);
            }
        };
        for (path, own) in known {
            // 앞에서 더한 문단은 되돌리면 없어지므로 옛것이 없다.
            take(own, path, matches!(own.change, Change::Edited { .. }));
        }
        for own in kept {
            match &own.change {
                // 없앤 문단에 넘겨준 짝의 반쪽이 있으면 돌려받아야 한다.
                Change::Removed { .. } => take(own, &own.at, true),
                Change::Moved { place, .. } => {
                    take(own, &own.at, false);
                    take(own, place.anchor().0, false);
                }
                _ => {}
            }
        }
        if paths.is_empty() {
            return;
        }
        let mut draft = Draft::new(self.from);
        older.put_back(&mut draft, &ids);
        let walk = Walk::of(&draft.steps);
        for path in paths {
            if let Some(own) = walk.path(&path).and_then(|own| draft.paragraph(&own)) {
                let was = Was {
                    own: own.clone(),
                    styles: draft.document.styles.clone(),
                };
                self.further.insert(path, was);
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
                    || matches!(change, Some(Change::Added { .. } | Change::Edited { whole: true, .. }))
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
                    renews: false,
                    made: path.clone(),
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
                renews,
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
                    renews: *renews,
                    made: path.clone(),
                    at: path,
                    change: Change::Added { borrowed },
                });
                continue;
            }
            let further = self.further.get(old_path).cloned();
            let was = further.unwrap_or_else(|| was_of(known.map(|own| &own.change), old, self.from));
            let is_replaced = self.replaced.contains(&path);
            let is_new = is_replaced || !self.is_same(old, &self.from.styles, own);
            // 통째로 세는 문단은 안의 글까지 견준다.
            let is_whole = self.whole.contains(&path);
            let is_new = is_new || is_whole && old != own;
            let is_back = match is_whole {
                true => was.own == *own,
                false => self.is_same(&was.own, &was.styles, own),
            };
            if known.is_none() && !is_new || is_back {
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
            let lent = self.there.passed_in(&was.own, own).into_iter().cloned().collect();
            entries.push(Entry {
                id: known.filter(|_| !is_new).map_or_else(new_id, |own| own.id),
                renews: known.is_some_and(|own| is_new || own.renews),
                change: Change::Edited {
                    was,
                    whole: self.whole.contains(&path),
                    borrowed,
                    lent,
                },
                made: path.clone(),
                at: path,
            });
        }
        entries
    }

    /// 없앤 문단들. 이어진 것은 한 곳이다.
    fn removed(&self, known: &HashMap<ParagraphPath, Entry>) -> Vec<Run> {
        let place = self.place();
        // 옮겨 간 문단은 이웃이 아니다.
        let moved: HashSet<&ParagraphPath> = self.moves.iter().map(|own| &own.at).collect();
        let still = |own: &ParagraphPath| place.get(own).filter(|own| !moved.contains(own)).cloned();
        let mut runs: Vec<(ParagraphPath, Vec<Was>)> = vec![];
        for (path, own) in self.from.every_paragraph().filter(|(path, _)| self.gone.contains(path)) {
            let hidden = ancestors(&path).any(|own| place.get(&own).is_none_or(|own| self.whole.contains(own)));
            let change = known.get(&path).map(|own| &own.change);
            if hidden || matches!(change, Some(Change::Added { .. })) {
                continue;
            }
            let further = self.further.get(&path).cloned();
            let was = further.unwrap_or_else(|| was_of(change, own, self.from));
            match runs
                .last_mut()
                .filter(|(first, own)| path == first.with_index(first.index() + own.len()))
            {
                Some((_, run)) => run.push(was),
                None => runs.push((path, vec![was])),
            }
        }
        let own = runs.into_iter().filter_map(|(first, was)| {
            let next = (first.index() + was.len()..).map(|index| first.with_index(index));
            let next = next.take_while(|own| self.from.paragraph(own).is_some());
            let ahead = next
                .filter_map(|own| still(&own))
                .take(NEIGHBORS)
                .map(|own| (own, true));
            let back = (0..first.index())
                .rev()
                .filter_map(|index| still(&first.with_index(index)));
            let near: Vec<_> = ahead.chain(back.take(NEIGHBORS).map(|own| (own, false))).collect();
            let from_here = Place {
                near: vec![],
                list: first.with_index(0),
            };
            let place = match near.first() {
                Some((own, _)) => Place {
                    list: own.with_index(0),
                    near,
                },
                // 남은 이웃이 하나도 없다. 품은 것을 따라가 그 목록의 처음에 단다.
                None => from_here.moved(|own| place.get(own).cloned(), self.to)?,
            };
            let count = was.len();
            let own = was
                .into_iter()
                .enumerate()
                .map(|(nth, was)| ((first.index() + nth, 1), vec![was]));
            Some(Run {
                own: own.collect(),
                count,
                first,
                place,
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
