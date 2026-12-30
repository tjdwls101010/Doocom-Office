//! 두컴 AI가 고친 곳들. 결과를 넣을 때마다 어디를 어떻게 고쳤는지와 앞의 문단을 적어 두고, 곳마다 확인하거나 되돌린다.
//!
//! 표시는 문서의 것이 아니라 되돌리기 기록의 것이다(`Moment`). 부탁을 되돌리면 함께 사라지고, 다시 실행하면 돌아온다. 사람이 그 문단을 직접 고치면 AI가 만든 그대로가 아니므로 걷힌다. 그래서 '있는가'는 적어 두지 않고 볼 때마다 지금 문서와 견준다.

mod cells;
mod changes;
mod comparing;
mod pairs;
mod restore;
mod showing;
mod spots;

use crate::{
    address::Address,
    edit::{Draft, belongs_to_place, is_character, is_visible},
    follow::{Trail, Walk, hollow, stand},
    queries::page_of,
    registry::CommandError,
    session::Session,
    settings::SettingKey,
    templates::Filling,
};
use doocom_layout::{Area, PageLine, Pages};
use doocom_model::{
    document::Document,
    paragraph::{Control, ControlKind, OBJECT, Paragraph},
    position::{ParagraphPath, Position},
    source_token::SourceToken,
    step::{Side, Step},
    style::Styles,
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

pub use changes::ShownChange;
use changes::{Touch, Touched};
pub(crate) use comparing::Comparing;
pub use comparing::Comparison;
pub use spots::{FigureChange, FilledPlace, Look, LookBefore, ReviewReport, Spot, SpotKind};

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
    /// 템플릿을 채운 것들. 사람의 글을 고친 것과 가려 한 곳으로 묶는다.
    fills: HashSet<SpotId>,
    /// 이 문서가 채우는 중이던 템플릿
    template: Option<Filling>,
    /// 빈 문서에서 시작해 만든 것. 그 부탁의 것은 문단마다 적지 않는다.
    begun: Option<Begun>,
    /// AI가 만든, 보이지 않는 것들(머리말, 책갈피). 이웃 문단으로 넘어가도 넘어온 것이 아니라 새로 생긴 것이다.
    made: Vec<Arc<Control>>,
    /// 걸음 없이 두 문서만 견준 것이다. 곳마다 되돌리므로 책갈피와 필드의 짝은 글과 함께 돌아간다.
    compares: bool,
}

/// 빈 문서를 통째로 새 문서로 만든 일
#[derive(Clone, Debug)]
struct Begun {
    id: SpotId,
    was: Document,
    /// 만든 바로 뒤의 문서. 그 뒤로 달라졌으면 이것만 되돌릴 수 없다. 사람이 이어 쓴 글까지 사라진다.
    made: Document,
}

/// 문단 하나에 한 일
#[derive(Clone, Debug)]
struct Entry {
    id: SpotId,
    /// 확인하지 않은 앞의 고침을 또 고친 것이다. 표시 없이 넣는 부탁이라도 이 표시는 남는다.
    renews: bool,
    /// 지금 있는 곳
    at: ParagraphPath,
    /// `Review::after`에서 있던 곳
    made: ParagraphPath,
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
    /// `borrowed`는 지운 이웃 문단에서 넘어온 구역 설정이나 머리말이고, `lent`는 이 문단에 있다가 이웃으로 넘어간 것이다. 되돌려도 지금 있는 곳에 남는다.
    Edited {
        was: Was,
        whole: bool,
        borrowed: Vec<Arc<Control>>,
        lent: Vec<Arc<Control>>,
    },
    /// `borrowed`는 옆 문단에서 넘어온 것이라, 이 문단을 없애면 다시 옆 문단으로 간다.
    Added { borrowed: Vec<Arc<Control>> },
    /// 여기 있던 문단들을 없앴다.
    Removed { was: Vec<Was>, place: Place },
    /// 여기 있던 것을 옮겨 왔다. 함께 옮긴 것(`batch`) 가운데 `nth`번째다.
    Moved { place: Place, batch: SpotId, nth: usize },
}

/// 지금은 비어 있는 자리. 가까운 이웃부터 적고, 이웃이 없어지면 다음 이웃으로 찾는다. 하나에만 매달면 사람이나 다음 부탁이 그 이웃을 지울 때 없앤 글을 되살릴 길까지 사라진다.
#[derive(Clone, Debug)]
struct Place {
    /// 이웃과, 이 자리가 그 앞인가
    near: Vec<(ParagraphPath, bool)>,
    /// 이웃이 모두 없어졌을 때 쓸, 이 목록의 첫 문단
    list: ParagraphPath,
}

impl Place {
    /// 이웃들을 다른 문서로 옮긴다. 품은 표까지 없어졌으면 자리도 없다.
    fn moved(&self, to: impl Fn(&ParagraphPath) -> Option<ParagraphPath>, there: &Document) -> Option<Place> {
        let near: Vec<_> = self
            .near
            .iter()
            .filter_map(|(own, before)| Some((to(own)?, *before)))
            .collect();
        let list = match (near.first(), self.list.owner()) {
            (Some((own, _)), _) => own.with_index(0),
            (None, None) => self.list.clone(),
            (None, Some((owner, list))) => {
                let owner = Position {
                    path: to(&owner.path)?,
                    offset: owner.offset,
                };
                ParagraphPath::inside(&owner, list, 0)
            }
        };
        there.paragraph(&list)?;
        Some(Place { near, list })
    }

    /// 보일 때 매달 문단과, 그 앞인가
    fn anchor(&self) -> (&ParagraphPath, bool) {
        self.near
            .first()
            .map_or((&self.list, true), |(own, before)| (own, *before))
    }
}

/// 문단이 아닌 것을 바꾼 일
#[derive(Clone, Debug)]
struct Setting {
    id: SpotId,
    /// 몇 번째 구역인지는 `Review::after`의 것이다.
    key: SettingKey,
    was: Document,
    /// `was`에서 몇 번째 구역이었는가
    section: usize,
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

    /// 글이 아니라 자리에 매인 것만
    fn of_places(document: &Document) -> Unseen {
        let every = document.every_paragraph().flat_map(|(_, own)| unseen(own));
        Unseen(every.filter(|own| belongs_to_place(own)).map(Arc::as_ptr).collect())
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

/// 이것들과, 구역을 시작하는 설정을 뺀 문단. 구역의 첫 문단이 되고 안 되고는 그 문단을 고친 것이 아니다.
fn without(own: &Paragraph, taken: &[&Arc<Control>]) -> Paragraph {
    let mut out = own.clone();
    for at in hidden_places(own, taken).into_iter().rev() {
        out.remove(at..at + 1);
    }
    out
}

/// 문단을 견줄 때 보지 않을 글자들의 자리
fn hidden_places(own: &Paragraph, taken: &[&Arc<Control>]) -> Vec<usize> {
    let start = own.text_start();
    let begins = own.breaks.section || own.controls().any(|(_, own)| own.kind == ControlKind::SectionStart);
    let is_lead = |at: usize, control: &Control| {
        control.kind == ControlKind::SectionStart || begins && at < start && control.kind == ControlKind::Columns
    };
    let places = own
        .controls()
        .filter(|(at, own)| is_lead(*at, own) || taken.iter().any(|other| Arc::ptr_eq(own, other)));
    places.map(|(at, _)| at).collect()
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

/// 안에 든 것의 틀이 같은가: 놓인 것의 갈래와 글마다의 쓰임, 표의 줄과 칸
fn same_frame(old: &Paragraph, new: &Paragraph) -> bool {
    let frame = |own: &Paragraph| -> Vec<_> {
        let own = own.controls().map(|(_, own)| {
            let cells = own.table.iter().flat_map(|own| &own.cells);
            let cells: Vec<_> = cells
                .map(|own| (own.row, own.column, own.row_span, own.column_span))
                .collect();
            // 글상자의 글과 그림의 캡션은 하나씩이어도 다른 것이다.
            let roles: Vec<_> = own.lists.iter().map(|own| own.role).collect();
            (own.kind, roles, cells)
        });
        own.collect()
    };
    frame(old) == frame(new)
}

impl Review {
    /// 지금 문서에도 AI가 만든 그대로 있는 곳들과 그 자리. 자리는 모두 지금 문서의 것이다.
    fn placed(&self, now: &Document) -> Vec<(ParagraphPath, Entry)> {
        let trail = (self.after != *now).then(|| Trail::between(&self.after, now));
        let to = |own: &ParagraphPath| match &trail {
            Some(trail) => trail.path(own).cloned(),
            None => Some(own.clone()),
        };
        let own = self.entries.iter().filter_map(|own| {
            if let Change::Removed { was, place } = &own.change {
                let place = place.moved(to, now)?;
                let at = place.anchor().0.clone();
                let change = Change::Removed {
                    was: was.clone(),
                    place,
                };
                return Some((
                    at.clone(),
                    Entry {
                        id: own.id,
                        renews: own.renews,
                        made: own.at.clone(),
                        at,
                        change,
                    },
                ));
            }
            let at = to(&own.at)?;
            let (made, here) = (self.after.paragraph(&own.at)?, now.paragraph(&at)?);
            let is_alike = || Arc::ptr_eq(made, here) || looks_same((made, &self.after.styles), (here, &now.styles));
            let change = match &own.change {
                Change::Moved { place, batch, nth } => Change::Moved {
                    place: place.moved(to, now)?,
                    batch: *batch,
                    nth: *nth,
                },
                other => other.clone(),
            };
            let stands = match &change {
                Change::Edited { whole: true, .. } | Change::Added { .. } => made == here,
                _ => is_alike(),
            };
            stands.then(|| {
                (
                    at.clone(),
                    Entry {
                        id: own.id,
                        renews: own.renews,
                        made: own.at.clone(),
                        at,
                        change,
                    },
                )
            })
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
            let to = |place: Place| place.moved(|own| walk.path(own), to);
            let (at, change) = match own.change {
                Change::Removed { was, place } => {
                    let place = to(place)?;
                    (place.anchor().0.clone(), Change::Removed { was, place })
                }
                Change::Moved { place, batch, nth } => {
                    let place = to(place)?;
                    (walk.path(&path)?, Change::Moved { place, batch, nth })
                }
                other => (walk.path(&path)?, other),
            };
            Some(Entry {
                id: own.id,
                renews: own.renews,
                made: at.clone(),
                at,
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
            fills: self.fills.clone(),
            template: self.template,
            begun: self.begun.clone().filter(|own| !reverted.contains(&own.id)),
            made: self.made.clone(),
            compares: self.compares,
            after: to.clone(),
        }
    }

    /// 확인한 것을 뺀 나머지
    pub(crate) fn without(&self, confirmed: &HashSet<SpotId>) -> Review {
        Review {
            after: self.after.clone(),
            made: self.made.clone(),
            compares: self.compares,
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
            fills: self.fills.clone(),
            template: self.template,
            begun: self.begun.clone().filter(|own| !confirmed.contains(&own.id)),
        }
    }

    /// 이 문서에 확인할 것이 남아 있지 않은가
    pub(crate) fn is_done(&self, now: &Document, confirmed: &HashSet<SpotId>) -> bool {
        let own = self.without(confirmed);
        own.begun.is_none() && own.placed(now).is_empty() && own.live_settings(now).is_empty()
    }

    /// 지금도 AI가 바꾼 그대로인 설정들. 구역의 번호는 지금 문서의 것이다.
    fn live_settings(&self, now: &Document) -> Vec<Setting> {
        if self.settings.is_empty() {
            return vec![];
        }
        let trail = (self.after.sections.len() != now.sections.len()).then(|| Trail::between(&self.after, now));
        let own = self.settings.iter().filter_map(|own| {
            let key = match &trail {
                None => own.key.clone(),
                Some(trail) => own.key.moved(|own| trail.path(own).cloned())?,
            };
            own.key
                .is_same_as(&key, &self.after, now)
                .then(|| Setting { key, ..own.clone() })
        });
        own.collect()
    }

    /// 이 가운데 사람이 확인한 것이 있는가
    pub(crate) fn has_any(&self, confirmed: &HashSet<SpotId>) -> bool {
        self.entries
            .iter()
            .map(|own| own.id)
            .chain(self.settings.iter().map(|own| own.id))
            .chain(self.begun.iter().map(|own| own.id))
            .any(|own| confirmed.contains(&own))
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
        match &self.change {
            Change::Removed { place, .. } => {
                if place.anchor().1 {
                    0
                } else {
                    2
                }
            }
            _ => 1,
        }
    }
}

impl Review {
    /// 고친 것들의 이름
    /// 확인하지 않은 앞의 고침이 든 것들
    pub(crate) fn renewed(&self) -> impl Iterator<Item = SpotId> + '_ {
        self.entries.iter().filter(|own| own.renews).map(|own| own.id)
    }

    pub fn ids(&self) -> impl Iterator<Item = SpotId> + '_ {
        let settings = self.settings.iter().map(|own| own.id);
        let begun = self.begun.iter().map(|own| own.id);
        self.entries.iter().map(|own| own.id).chain(settings).chain(begun)
    }
}

/// 마지막으로 센 것. 긴 문서에서는 세는 데 0.1초쯤 걸리는데, 화면은 굴릴 때마다 묻는다.
#[derive(Clone)]
pub(crate) struct Reviewed {
    pub(crate) review: Arc<Review>,
    pub(crate) confirmed: usize,
    pub(crate) document: Document,
    pub(crate) report: Option<Arc<ReviewReport>>,
}

/// 종이 위에 표시할 것 하나. 보이는 쪽에 있는 만큼만이다.
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewMark {
    pub id: SpotId,
    pub number: usize,
    pub kind: SpotKind,
    /// 처음 고친 자리가 있는 줄 전체. 번호를 글 위가 아니라 그 왼쪽의 여백에 둔다.
    pub line: Option<Area>,
    /// 표의 칸이나 글상자처럼 본문이 아닌 데 있는가. 거기에는 왼쪽의 여백이 없다.
    pub inside: bool,
    /// 문단의 처음부터 새로 썼는가. 그러면 그 줄에서 고친 말의 앞은 비어 있다.
    pub starts: bool,
    /// 새로 쓴 글이 덮는 자리
    pub written: Vec<Area>,
    /// 새로 쓴 글이 든 낱말의 전체. 낱말의 한 글자만 바뀌어도 그 낱말이다.
    pub words: Vec<Area>,
    /// 글이 빠진 자리. 너비가 없다.
    pub cut: Vec<Area>,
    /// 모양만 바뀐 문단의 줄들. 글이 바뀌지 않은 곳(문단을 나누거나 이은 것, 표의 틀)도 여기에 있다.
    pub lines: Vec<Area>,
    /// 바뀐 글이 놓인 줄들. 밀려 내려갔을 뿐인 줄은 들지 않는다.
    pub rows: Vec<ReviewRow>,
    /// 문단이 통째로 빠진 자리들
    pub gone: Vec<ReviewGap>,
    /// `rows`와 `gone`이 가리키는 토막들과 그 순번. 보고서는 앞의 것만 적으므로 보이는 것은 여기서 준다.
    pub changes: Vec<(usize, ShownChange)>,
}

/// 바뀐 글이 놓인 줄 하나. 네모는 줄의 전체 폭이고, 칸 안이면 그 칸의 폭이다.
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewRow {
    pub area: Area,
    /// 표의 칸이나 글상자나 각주에 있다. 왼쪽이 여백이 아니다.
    pub is_inside: bool,
    /// 새로 쓴 글이 있다. 아니면 글이 빠지기만 했다.
    pub is_written: bool,
    /// 이 줄에 놓인 토막들의 순번. 비었으면 글이 없는 개체(그림, 빈 표)를 놓은 줄이다.
    pub changes: Vec<usize>,
}

/// 문단이 통째로 빠진 자리: 남아 있는 이웃 문단의 줄과, 그 위인가 아래인가
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewGap {
    pub area: Area,
    /// 표의 칸이나 글상자나 각주에 있다. 왼쪽이 여백이 아니다.
    pub is_inside: bool,
    pub is_above: bool,
    pub changes: Vec<usize>,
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
    /// 아직 확인하지 않은 AI의 고침들. 없으면 `None`이다. 문서와 확인한 것이 그대로면 앞서 센 것을 준다.
    pub fn review(&mut self) -> Option<ReviewReport> {
        self.counted().map(|own| ReviewReport::clone(&own))
    }

    fn counted(&mut self) -> Option<Arc<ReviewReport>> {
        let review = self.review.clone()?;
        if let Some(known) = &self.reviewed
            && Arc::ptr_eq(&known.review, &review)
            && known.confirmed == self.confirmed.len()
            && !self.is_trying()
            && self.is_at(&known.document)
        {
            return known.report.clone();
        }
        let report = self.count_review(&review).map(Arc::new);
        if !self.is_trying() {
            self.reviewed = Some(Reviewed {
                review,
                confirmed: self.confirmed.len(),
                document: self.document().clone(),
                report: report.clone(),
            });
        }
        report
    }

    fn count_review(&mut self, review: &Review) -> Option<ReviewReport> {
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

    /// 이 쪽들(0부터)에 보이는 고친 곳들
    pub fn review_marks(&mut self, on: Range<usize>) -> Vec<ReviewMark> {
        let own = self.counted();
        own.map_or(vec![], |own| self.marks_of(&own.spots, on))
    }

    /// 이 곳들 가운데 이 쪽들(0부터)에 보이는 것의 자리
    fn marks_of(&mut self, spots: &[Spot], on: Range<usize>) -> Vec<ReviewMark> {
        let pages = self.active_pages();
        let document = self.document();
        let resolve = |own: &Address| {
            let path = own.resolve(document).ok()?;
            Some(Position {
                path,
                offset: own.offset?,
            })
        };
        // 보이는 줄마다의 문단. 모양만 바뀐 곳은 문단이 수만 개일 수 있어 거꾸로 찾는다.
        let mut lines: HashMap<&ParagraphPath, Vec<(Area, &PageLine)>> = HashMap::new();
        for (index, page) in pages.iter().enumerate().skip(on.start).take(on.len()) {
            for line in page.lines() {
                let frame = page.frames()[line.frame];
                let area = Area {
                    page: index,
                    x: f64::from(frame.left.0),
                    top: f64::from((frame.top + line.line.top).0),
                    width: f64::from(frame.width.0),
                    height: f64::from(line.line.height.0),
                };
                lines.entry(&line.path).or_default().push((area, line));
            }
        }
        let mark = |spot: &Spot| {
            let written = spot.written.iter().filter_map(|(from, to)| {
                // 여기도 보이는 쪽의 것만이다. 큰 표에서는 한 곳에 바뀐 칸이 수백이다.
                let from = resolve(from).filter(|own| lines.contains_key(&own.path))?;
                Some(from..resolve(to)?)
            });
            let written: Vec<Area> = written.flat_map(|range| pages.areas_on(&range, on.clone())).collect();
            let word = |own: &Touched| match &own.what {
                Touch::Word(range) if lines.contains_key(&own.path) => {
                    let at = |offset| Position {
                        path: own.path.clone(),
                        offset,
                    };
                    pages.areas_on(&(at(range.start)..at(range.end)), on.clone())
                }
                _ => vec![],
            };
            let caret = |at: &Address| {
                // 바뀐 곳이 수백이어도 보이는 쪽의 것만 자리를 구한다. 굴릴 때마다 하는 일이다.
                let position = resolve(at).filter(|own| lines.contains_key(&own.path))?;
                let own = pages.caret(&doocom_layout::Spot {
                    position,
                    line_end: false,
                })?;
                on.contains(&own.page).then_some(Area {
                    page: own.page,
                    x: own.x,
                    top: own.top,
                    width: 0.0,
                    height: own.height,
                })
            };
            // 표의 틀만 바뀌었거나 문단을 글 그대로 나누고 이었으면, 새로 쓴 곳도 빠진 곳도 없다.
            let shows_lines = spot.touched.is_empty() || matches!(spot.kind, SpotKind::Look | SpotKind::Moved);
            let of_lines = spot
                .paths
                .iter()
                .filter(|_| shows_lines)
                .filter_map(|own| lines.get(own))
                .flatten()
                .map(|(area, _)| *area);
            let cut: Vec<Area> = spot.cut.iter().filter_map(caret).collect();
            let line = written.first().or(cut.first()).and_then(|at| {
                let all = lines.values().flatten().map(|(area, _)| area).filter(|own| {
                    let (inside, below) = (own.x - 1.0 <= at.x && at.x <= own.x + own.width + 1.0, at.top - own.top);
                    own.page == at.page && inside && -1.0 <= below && below < own.height
                });
                // 표가 든 줄은 칸의 줄까지 품는다. 가장 좁은 것이 그 글의 줄이다.
                all.min_by(|a, b| a.width.total_cmp(&b.width)).copied()
            });
            let (mut rows, gone, objects) = placed_rows(&spot.touched, &lines);
            // 그림이나 빈 표만 놓았으면 바뀐 글이 놓인 줄이 없다. 놓은 줄이라도 가리킨다. 글도 함께 바뀌었으면 그 줄로 충분하다.
            let is_object = |own: &Touched| match &own.what {
                Touch::Written(range) => {
                    let units = document.paragraph(&own.path).map_or(&[][..], |own| own.units());
                    units
                        .get(range.clone())
                        .is_some_and(|own| own.iter().all(|own| *own == OBJECT))
                }
                // 낱말의 가운데에 놓았으면 낱말의 전체도 있다. 그 낱말이 바뀐 것은 아니다.
                Touch::Word(_) => true,
                Touch::Cut(_) | Touch::Gone { .. } => false,
            };
            if rows.is_empty() && !spot.touched.is_empty() && spot.touched.iter().all(is_object) {
                rows = placed_objects(&spot.touched, &pages, &on, &lines);
                if rows.is_empty() {
                    rows = objects;
                }
            }
            let mut shown: Vec<usize> = rows.iter().flat_map(|own| own.changes.iter().copied()).collect();
            shown.extend(gone.iter().flat_map(|own| own.changes.iter().copied()));
            shown.sort_unstable();
            shown.dedup();
            let changes = shown
                .into_iter()
                .filter_map(|at| Some((at, spot.every.get(at)?.clone())));
            // 표의 틀이 바뀐 곳은 바깥 문단의 것이어도 바뀐 글은 칸에 있다.
            let first = spot.touched.first().map(|own| &own.path).or(spot.paths.first());
            ReviewMark {
                id: spot.ids.first().copied().unwrap_or(0),
                number: spot.number,
                kind: spot.kind,
                line,
                inside: first.is_some_and(|own| !own.is_body()),
                starts: spot
                    .written
                    .first()
                    .and_then(|(from, _)| resolve(from))
                    .is_some_and(|own| {
                        document
                            .paragraph(&own.path)
                            .is_some_and(|text| own.offset <= text.text_start())
                    }),
                written,
                words: spot.touched.iter().flat_map(word).collect(),
                cut,
                lines: of_lines.collect(),
                rows,
                gone,
                changes: changes.collect(),
            }
        };
        let all = spots.iter().map(mark);
        let is_seen = |own: &ReviewMark| {
            !(own.written.is_empty()
                && own.cut.is_empty()
                && own.lines.is_empty()
                && own.rows.is_empty()
                && own.gone.is_empty())
        };
        all.filter(is_seen).collect()
    }

    /// 이 고침들을 확인했다. 문서는 그대로고 표시만 걷힌다.
    pub fn accept(&mut self, ids: &[SpotId]) {
        self.confirmed.extend(ids);
    }

    pub fn accept_all(&mut self) {
        if let Some(own) = &self.review {
            self.confirmed.extend(own.ids());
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
        let mut chosen: HashSet<SpotId> = ids.iter().copied().collect();
        if let Some(begun) = review.begun.as_ref().filter(|own| chosen.contains(&own.id)) {
            // 만든 뒤로 문서가 달라졌으면 새 문서를 만든 것만 두고 나머지를 되돌린다.
            if self.is_at(&begun.made) {
                return Ok(self.back_to_blank(begun, chosen.len()));
            }
            chosen.remove(&begun.id);
        }
        let mut draft = Draft::new(self.document());
        // 되돌리지 못한 곳은 표시도 남긴다.
        let done = review.put_back(&mut draft, &chosen);
        // 여러 부탁이 얽힌 곳을 되돌리다 짝이나 구역이 깨지면 열 수 없는 문서가 될 수 있다. 그럴 바에는 하지 않는다.
        if !broken(&draft.document).is_subset(&broken(self.document())) {
            return Err(CommandError::Refused(
                "다른 변경과 이어져 있어 따로 되돌릴 수 없다. 되돌리기(⌘Z)로 요청 전체를 되돌린다".into(),
            ));
        }
        let caret = stand(&draft.steps, &draft.document, self.caret(), Side::Before);
        let caret = caret.unwrap_or_else(|| self.caret().clone());
        let left = review.after_revert(self.document(), &draft.document, &draft.steps, &done);
        self.adopt_reviewed("두컴 AI의 편집 되돌리기", draft, caret, Arc::new(left));
        self.end_typing();
        Ok(Reverted {
            done: done.len(),
            left: ids.len() - done.len(),
        })
    }

    /// 새 문서를 만든 것을 되돌린다. 문서가 만든 그대로일 때만 부른다.
    fn back_to_blank(&mut self, begun: &Begun, count: usize) -> Reverted {
        let first = ParagraphPath::body(0, 0);
        let mut draft = Draft::new(&begun.was);
        // 새로 쓴 문단들이 지워지고 빈 문단이 들어왔다.
        let (new, old) = (self.document().sections.len(), begun.was.sections[0].paragraphs.len());
        draft.steps.push(Step::Insert {
            path: first.clone(),
            count: old,
        });
        for section in 0..new {
            let count = self.document().sections[section].paragraphs.len();
            let at = if section == 0 {
                first.with_index(old)
            } else {
                ParagraphPath::body(section, 0)
            };
            draft
                .steps
                .extend((0..count).map(|_| Step::Remove { path: at.clone() }));
        }
        let offset = begun.was.paragraph(&first).map_or(0, |own| own.text_start());
        let caret = Position { path: first, offset };
        let empty = Review::next(None, &begun.was, &begun.was, &[]);
        self.adopt_reviewed("두컴 AI의 편집 되돌리기", draft, caret, Arc::new(empty));
        self.end_typing();
        Reverted { done: count, left: 0 }
    }

    /// 확인하지 않은 것을 모두 되돌린다. 그 뒤에 아무것도 고치지 않았으면 되돌리기와 같은 길이라 고친 표시까지 돌아온다.
    pub fn revert_all(&mut self) -> Result<Reverted, CommandError> {
        self.refuse_trying()?;
        self.commit_composing();
        let Some(review) = self.review.clone() else {
            return Ok(Reverted { done: 0, left: 0 });
        };
        let every: Vec<SpotId> = review.ids().collect();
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

/// 새로 놓은 개체들이 있는 높이. 글자처럼 놓이지 않은 표와 그림은 그 글자가 있는 줄의 위나 옆에 있다. 폭은 띠를 둘 곳을 알게 그 문단의 것이고, 쪽을 넘는 표처럼 그 쪽에 문단의 줄이 없으면 개체의 것이다.
fn placed_objects(
    touched: &[Touched],
    pages: &Pages,
    on: &Range<usize>,
    lines: &HashMap<&ParagraphPath, Vec<(Area, &PageLine)>>,
) -> Vec<ReviewRow> {
    let is_new = |owner: &Position| {
        let mut all = touched.iter().filter(|own| own.path == owner.path);
        all.any(|own| matches!(&own.what, Touch::Written(range) if range.contains(&owner.offset)))
    };
    let shown = pages.iter().enumerate().skip(on.start).take(on.len());
    let all = shown.flat_map(|(page, own)| own.objects().iter().map(move |own| (page, own)));
    all.filter(|(_, own)| is_new(&own.owner))
        .map(|(page, own)| {
            let line = lines
                .get(&own.owner.path)
                .and_then(|all| all.iter().find(|line| line.0.page == page));
            let (x, width) = line.map_or((own.area.left.0.into(), own.area.width.0.into()), |own| {
                (own.0.x, own.0.width)
            });
            ReviewRow {
                area: Area {
                    page,
                    x,
                    top: own.area.top.0.into(),
                    width,
                    height: own.area.height.0.into(),
                },
                is_inside: !own.owner.path.is_body(),
                is_written: true,
                changes: vec![],
            }
        })
        .collect()
}

/// 바뀐 자리들이 놓인 줄과, 문단이 통째로 빠진 자리와, 개체 글자만 새로 놓인 줄. 보이는 줄에 있는 것만이다.
fn placed_rows(
    touched: &[Touched],
    lines: &HashMap<&ParagraphPath, Vec<(Area, &PageLine)>>,
) -> (Vec<ReviewRow>, Vec<ReviewGap>, Vec<ReviewRow>) {
    let mut rows: Vec<ReviewRow> = vec![];
    let mut objects: Vec<ReviewRow> = vec![];
    let mut gone: Vec<ReviewGap> = vec![];
    for own in touched {
        for (area, line) in lines.get(&own.path).into_iter().flatten() {
            let (start, end) = (line.line.start, line.end);
            let is_written = match &own.what {
                Touch::Written(range) => {
                    let shared = range.start.max(start)..range.end.min(end);
                    // 표만 놓인 줄은 표의 높이다. 바뀐 글은 그 안의 줄에 있다.
                    let has_text = |own: Range<usize>| line.paragraph.units()[own].iter().any(|own| *own != OBJECT);
                    if shared.start >= shared.end {
                        continue;
                    }
                    if !has_text(shared) {
                        if !objects.iter().any(|own| own.area == *area) {
                            objects.push(ReviewRow {
                                area: *area,
                                is_inside: !own.path.is_body(),
                                is_written: true,
                                changes: vec![],
                            });
                        }
                        continue;
                    }
                    true
                }
                // 줄이 바뀌는 자리에서 빠졌으면 뒤의 줄 하나에만 보인다.
                Touch::Cut(at) if (start..end).contains(at) || line.last && *at >= end => false,
                Touch::Cut(_) | Touch::Word(_) => continue,
                Touch::Gone { above } => {
                    if if *above { line.first } else { line.last } {
                        match gone.iter_mut().find(|own| own.area == *area && own.is_above == *above) {
                            Some(known) => known
                                .changes
                                .extend(own.change.filter(|own| known.changes.last() != Some(own))),
                            None => gone.push(ReviewGap {
                                area: *area,
                                is_inside: !own.path.is_body(),
                                is_above: *above,
                                changes: own.change.into_iter().collect(),
                            }),
                        }
                    }
                    continue;
                }
            };
            // 한 줄에 토막이 여럿이어도 줄은 하나다. 두 번 칠하면 진해진다.
            match rows.iter_mut().find(|own| own.area == *area) {
                Some(known) => {
                    known.is_written |= is_written;
                    if let Some(change) = own.change.filter(|own| !known.changes.contains(own)) {
                        known.changes.push(change);
                    }
                }
                None => rows.push(ReviewRow {
                    area: *area,
                    is_inside: !own.path.is_body(),
                    is_written,
                    changes: own.change.into_iter().collect(),
                }),
            }
        }
    }
    (rows, gone, objects)
}

/// 문서의 틀에서 어긋난 것들: 짝을 잃거나 끝이 시작보다 앞에 있는 표시, 첫 문단이 아닌 데 있는 구역 설정
fn broken(document: &Document) -> HashSet<Option<SourceToken>> {
    let mut seen: HashMap<SourceToken, (usize, bool)> = HashMap::new();
    let mut out = HashSet::new();
    for (path, own) in document.every_paragraph() {
        for (at, control) in own.controls() {
            if let Some(pair) = control.pair {
                let (count, begun) = seen.entry(pair).or_default();
                *count += 1;
                *begun |= *count == 1 && control.begins_pair();
            }
            let is_first = path.is_body() && path.index() == 0 && at < own.text_start();
            if control.kind == ControlKind::SectionStart && !is_first {
                out.insert(None);
            }
        }
    }
    out.extend(
        seen.into_iter()
            .filter(|(_, (count, begun))| *count != 2 || !begun)
            .map(|(own, _)| Some(own)),
    );
    out
}

/// 옛 문단을 두 조각으로 나눈 것인가: 앞 조각은 옛 글의 앞이고, 뒤 조각은 옛 글의 뒤로 끝난다.
fn is_split(old: &Paragraph, head: Option<&Arc<Paragraph>>, tail: Option<&Arc<Paragraph>>) -> bool {
    let (Some(head), Some(tail), old) = (head, tail, old.units()) else {
        return false;
    };
    head.len() < old.len() && old.starts_with(head.units()) && !tail.is_empty() && old.ends_with(tail.units())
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
