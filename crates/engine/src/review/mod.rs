//! 두컴 AI가 고친 곳들. 결과를 넣을 때마다 어디를 어떻게 고쳤는지와 앞의 문단을 적어 두고, 곳마다 확인하거나 되돌린다.
//!
//! 표시는 문서의 것이 아니라 되돌리기 기록의 것이다(`Moment`). 부탁을 되돌리면 함께 사라지고, 다시 실행하면 돌아온다. 사람이 그 문단을 직접 고치면 AI가 만든 그대로가 아니므로 걷힌다. 그래서 '있는가'는 적어 두지 않고 볼 때마다 지금 문서와 견준다.

mod pairs;
mod restore;
mod spots;

use crate::{
    edit::{Draft, is_character, is_visible},
    follow::{Trail, Walk, hollow, stand},
    queries::page_of,
    registry::CommandError,
    session::Session,
    settings::SettingKey,
};
use doocom_model::{
    document::Document,
    paragraph::{Control, Paragraph},
    position::ParagraphPath,
    step::{Side, Step},
    style::Styles,
};
use serde::Serialize;
use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

pub use spots::{FigureChange, Look, ReviewReport, Spot, SpotKind};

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

/// 안에 든 표와 글상자의 글까지
fn every_text(own: &Paragraph) -> String {
    let mut out = own.plain_text();
    for (_, own) in own.inside(&ParagraphPath::body(0, 0)) {
        out.push('\n');
        out.push_str(&every_text(own));
    }
    out
}
