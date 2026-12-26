//! 고른 고침들을 앞의 것으로 되돌린다.

use super::{Change, Review, SpotId, Was, unseen};
use crate::{clip::transplant, edit::Draft};
use doocom_model::{
    paragraph::{Control, Paragraph},
    position::{ParagraphPath, Position},
    step::{Moved, Side, Step, map_through},
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

impl Review {
    pub(super) fn put_back(&self, draft: &mut Draft, chosen: &HashSet<SpotId>) -> usize {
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
}
