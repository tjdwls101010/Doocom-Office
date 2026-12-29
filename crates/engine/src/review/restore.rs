//! 고른 고침들을 앞의 것으로 되돌린다.

use super::{Change, Entry, Review, SpotId, Was, unseen};
use crate::{
    clip::transplant,
    edit::{Draft, leads},
};
use doocom_model::{
    document::Document,
    paragraph::{Breaks, Control, ControlKind, Paragraph},
    position::{ParagraphPath, Position},
    step::{Moved, Side, Step, map_through},
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

impl Review {
    pub(super) fn put_back(&self, draft: &mut Draft, chosen: &HashSet<SpotId>) -> HashSet<SpotId> {
        let now = draft.document.clone();
        let mut placed = self.placed(&now);
        placed.retain(|(_, own)| chosen.contains(&own.id));
        let mut done = HashSet::new();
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
        // 옮긴 문단을 고치기도 했으면 고친 것부터 되돌린다. 옮기면 거기 새로 단 머리말이 자리에 남는다.
        let moved: HashSet<&ParagraphPath> = placed
            .iter()
            .filter(|(_, own)| matches!(own.change, Change::Moved { .. }))
            .map(|(path, _)| path)
            .collect();
        for (path, entry) in placed
            .iter()
            .rev()
            .filter(|(path, own)| matches!(own.change, Change::Edited { .. }) && moved.contains(path))
        {
            let own = ready.remove(&entry.id).unwrap_or_default();
            self.put_back_edited(draft, &now, (path, entry), path, own);
            done.insert(entry.id);
        }
        let near = |own: ParagraphPath, before: bool| own.with_index(own.index() + usize::from(!before));
        // 옮긴 것을 먼저 제자리로 보낸다. 옮겨 온 문단이 새 문단의 이웃이거나, 떠난 자리에 빈 문단을 채웠을 수 있다. 함께 옮긴 것은 앞의 것 바로 뒤에 놓아야 차례가 남고, 따로 옮긴 것은 나중에 옮긴 것부터 보내야 그때의 이웃이 있다.
        let moved = placed.iter().filter_map(|(path, own)| match &own.change {
            Change::Moved { place, batch, nth } => Some((*batch, *nth, path, place, own.id)),
            _ => None,
        });
        let mut moved: Vec<_> = moved.collect();
        moved.sort_by_key(|(batch, nth, ..)| (std::cmp::Reverse(*batch), *nth));
        let mut last: Option<(SpotId, &ParagraphPath)> = None;
        for (batch, _, path, place, id) in moved {
            let target = match last.filter(|(own, _)| *own == batch) {
                Some((_, own)) => now_at(draft, own).map(|own| near(own, false)),
                None => {
                    let (own, before) = place.anchor();
                    now_at(draft, own).map(|own| near(own, before))
                }
            };
            let source = now_at(draft, path);
            let landed = target.zip(source).and_then(|(target, source)| {
                let stays = target == source || target == near(source.clone(), false);
                if stays {
                    Some(source)
                } else {
                    draft.move_whole(&source, 1, &target, false)
                }
            });
            if landed.is_some() {
                last = Some((batch, path));
                done.insert(id);
            }
        }
        // 되살아날 문단들이 스스로 갖고 있던 것. 더한 문단이 나누어 가졌으면 이웃에 넘기지 않고 그 문단에서 되살린다.
        let restored: HashSet<*const Control> = placed
            .iter()
            .flat_map(|(_, own)| own.change.was())
            .flat_map(|own| {
                // 구역의 설정은 문단이 아니라 자리의 것이다. 되살린 문단이 구역의 첫 문단이면 그때 받고, 아니면 지금의 첫 문단이 이웃에 넘긴다.
                let leads: Vec<_> = leads(&own.own).map(|(_, own)| Arc::as_ptr(own)).collect();
                let own = unseen(&own.own).map(Arc::as_ptr);
                own.filter(move |own| !leads.contains(own))
            })
            .collect();
        // 없앤 것을 되살리고, 더한 것을 없애고, 고친 것을 되돌린다. 더한 문단만 남은 곳에서 그것부터 없애면 되살릴 자리가 사라지고, 고친 문단은 더한 문단에 나누어 준 것을 돌려받아야 한다.
        let order = |own: &Entry| match own.change {
            Change::Removed { .. } => 0,
            Change::Added { .. } => 1,
            Change::Edited { .. } => 2,
            Change::Moved { .. } => 3,
        };
        // 뒤에서부터 고치면 앞의 길이 밀리지 않는다. 한 이웃의 앞에 되살릴 것이 여럿이면 앞의 것부터 넣어야 차례가 남는다.
        let ahead = |own: &Entry| matches!(&own.change, Change::Removed { place, .. } if place.anchor().1);
        let mut others: Vec<_> = placed.iter().filter(|(_, own)| ahead(own)).collect();
        others.extend(placed.iter().rev().filter(|(_, own)| order(own) < 3 && !ahead(own)));
        others.sort_by_key(|(_, own)| order(own));
        others.retain(|(_, own)| !done.contains(&own.id));
        for (path, entry) in others {
            let own = ready.remove(&entry.id).unwrap_or_default();
            match &entry.change {
                Change::Removed { place, .. } => {
                    let there = match (place.near.first(), place.list.owner()) {
                        (Some((beside, before)), _) => now_at(draft, beside).map(|own| near(own, *before)),
                        // 이웃이 없다. 첫 문단은 다른 데로 옮겨 갈 수 있으므로 품은 것을 따라간다.
                        (None, None) => Some(place.list.clone()),
                        (None, Some((owner, list))) => now_at(draft, &owner.path).map(|path| {
                            let owner = Position {
                                path,
                                offset: owner.offset,
                            };
                            ParagraphPath::inside(&owner, list, 0)
                        }),
                    };
                    let Some(there) = there else { continue };
                    draft.bring_back(&there, own);
                }
                Change::Added { borrowed } => {
                    let Some(path) = now_at(draft, path) else { continue };
                    let left = borrowed.iter().filter(|own| !restored.contains(&Arc::as_ptr(own)));
                    draft.remove_added(&path, &left.cloned().collect::<Vec<_>>());
                }
                Change::Edited { .. } => {
                    let Some(there) = now_at(draft, path) else { continue };
                    self.put_back_edited(draft, &now, (path, entry), &there, own);
                }
                Change::Moved { .. } => {}
            }
            done.insert(entry.id);
        }
        for own in self.live_settings(&now).iter().filter(|own| chosen.contains(&own.id)) {
            if own.key.put_back(draft, &own.was, own.section) {
                done.insert(own.id);
            }
        }
        done
    }

    /// 고친 문단 하나를 되돌린다. `there`는 초안에서 지금 있는 곳이다.
    fn put_back_edited(
        &self,
        draft: &mut Draft,
        now: &Document,
        (path, entry): (&ParagraphPath, &Entry),
        there: &ParagraphPath,
        own: Vec<Paragraph>,
    ) {
        let Change::Edited {
            whole, borrowed, lent, ..
        } = &entry.change
        else {
            return;
        };
        // 이웃으로 넘어간 설정은 거기 둔다. 이 문단이 표의 칸으로 옮겨졌으면 그 이웃은 다른 글에 있다.
        let here = |control: &Arc<Control>| {
            draft
                .paragraph(there)
                .is_some_and(|own| unseen(own).any(|own| Arc::ptr_eq(own, control)))
        };
        let mut lent: Vec<&Arc<Control>> = lent.iter().filter(|own| !here(own)).collect();
        if !lent.is_empty() {
            let every = draft
                .document
                .every_paragraph()
                .flat_map(|(_, own)| unseen(own).map(Arc::as_ptr));
            let every: HashSet<_> = every.collect();
            lent.retain(|own| every.contains(&Arc::as_ptr(own)));
        }
        let own: Vec<_> = own.into_iter().map(|own| without_these(&own, &lent)).collect();
        // 넘어온 머리말의 글을 사람이 고쳤으면 가리키는 곳이 달라졌다. AI가 만든 문단에서 몇 번째인지로 찾는다.
        let made = self.after.paragraph(&entry.made);
        let is_borrowed = |own: &Arc<Control>| borrowed.iter().any(|other| Arc::ptr_eq(own, other));
        let nth = made.into_iter().flat_map(|own| own.controls()).enumerate();
        let nth: Vec<usize> = nth
            .filter(|(_, (_, own))| is_borrowed(own))
            .map(|(nth, _)| nth)
            .collect();
        // 되살린 문단이 이미 돌려받은 것은 여기 없다.
        let here = now
            .paragraph(path)
            .into_iter()
            .flat_map(|own| own.controls())
            .enumerate();
        let kept: Vec<_> = here
            .filter(|(at, _)| nth.contains(at))
            .map(|(_, (_, own))| own.clone())
            .collect();
        own.into_iter()
            .for_each(|own| draft.put_back(there, own, *whole, &kept, self.compares));
    }
}

fn without_these(own: &Paragraph, taken: &[&Arc<Control>]) -> Paragraph {
    let mut out = own.clone();
    let places = own
        .controls()
        .filter(|(_, own)| taken.iter().any(|other| Arc::ptr_eq(own, other)));
    let places: Vec<usize> = places.map(|(at, _)| at).collect();
    if taken.iter().any(|own| own.kind == ControlKind::SectionStart) {
        out.breaks = Breaks::default();
    }
    for at in places.into_iter().rev() {
        out.remove(at..at + 1);
    }
    out
}
