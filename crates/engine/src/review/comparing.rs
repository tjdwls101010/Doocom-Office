//! 지금 문서를 다른 때나 다른 파일과 견준다. AI의 고침과는 따로다: 확인하는 것이 아니라 보는 것이고, 되돌리기 기록에도 들지 않는다.

use super::{Reverted, Review, ReviewMark, ReviewReport, SpotId, broken, pairs::Names, unseen};
use crate::{
    clip::{pictures, transplant},
    edit::{Draft, belongs_to_place},
    follow::stand,
    history::Past,
    queries::page_of,
    registry::CommandError,
    session::Session,
    settings::renamed,
};
use doocom_model::{
    document::Document,
    paragraph::{Control, Paragraph},
    position::ParagraphPath,
    source_token::SourceToken,
    step::Side,
    style::{FromOne, ResourceId, Script, Styles},
};
use std::{collections::HashSet, ops::Range, sync::Arc};

/// 견주고 있는 것
pub(crate) struct Comparing {
    was: Document,
    /// 지금 문서가 이것일 때 `was`의 번호를 그 표들에 맞춘 것. 표가 그대로면 다시 맞추지 않는다.
    like_now: Option<(Document, Document)>,
    /// 곳마다 되돌릴 수 있는가. 다른 파일의 글을 이 문서로 가져오지는 않는다.
    can_revert: bool,
    counted: Option<Counted>,
}

/// 마지막으로 센 것
struct Counted {
    document: Document,
    review: Review,
    names: Names,
    report: Arc<ReviewReport>,
}

/// `from`의 문단들이 가리키는 모양의 번호를 `to`의 표에 맞춘다. 저장한 뒤 되돌리고 다르게 고쳤거나 다른 파일이면, 같은 번호가 다른 모양이고 같은 모양이 다른 번호다. 번호로만 견주면 바뀐 모양을 놓치거나 그대로인 것을 바뀌었다고 한다.
fn numbered_like(from: &Document, to: &Document) -> Document {
    let mut out = with_pictures_like(from, to);
    // 그 스타일을 쓰던 문단이 모두 다른 스타일이 된 것으로 보이지 않게 한다. 이름을 바꾼 것은 문서의 설정으로 따로 센다.
    let renamed = renamed(&from.styles, &to.styles);
    if !renamed.is_empty() {
        let named = &mut Arc::make_mut(&mut out.styles).named;
        renamed.into_iter().for_each(|(at, name)| named[at].name = name);
    }
    if continues(&from.styles, &to.styles) {
        return out;
    }
    let from = &out.clone();
    let mut styles = Styles::clone(&to.styles);
    let mut own: Vec<Paragraph> = from.paragraphs().map(|(_, own)| Paragraph::clone(own)).collect();
    transplant(own.iter_mut().map(|own| (&*from.styles, own)), &mut styles);
    out.styles = Arc::new(styles);
    // 달라지지 않은 문단은 나누어 가진 채로 둔다. 같은 문단인지를 거기서 안다.
    let mut own = own.into_iter();
    for section in &mut out.sections {
        for index in 0..section.paragraphs.len() {
            let Some(own) = own.next() else { break };
            if *section.paragraphs[index] != own {
                Arc::make_mut(section).paragraphs[index] = Arc::new(own);
            }
        }
    }
    out
}

/// `from`의 그림 번호를 `to`의 목록에 맞춘 것. 그림을 넣고 저장한 뒤 되돌리면 목록도 줄어, 다음에 넣은 그림이 같은 번호를 받는다. `to`에 없는 그림은 목록의 뒤에 더한다.
fn with_pictures_like(from: &Document, to: &Document) -> Document {
    let mut out = from.clone();
    let (old, new) = (from.resources.as_slice(), to.resources.as_slice());
    out.resources = to.resources.clone();
    if new.starts_with(old) {
        return out;
    }
    let mut all = FromOne::clone(&to.resources);
    let mut place = |at: usize| {
        let own = &old[at];
        let known = (new.get(at) == Some(own)).then_some(at);
        let known = known.or_else(|| new.iter().position(|other| other == own));
        ResourceId(known.map_or_else(|| all.push(own.clone()), |at| at as u32 + 1))
    };
    let places: Vec<ResourceId> = (0..old.len()).map(&mut place).collect();
    out.resources = Arc::new(all);
    let mut look = |id: &mut ResourceId| {
        if let Some(own) = (id.0 as usize).checked_sub(1).and_then(|at| places.get(at)) {
            *id = *own;
        }
    };
    let mut styles = Styles::clone(&out.styles);
    for own in styles.border_fills.iter_mut().filter_map(|own| own.fill.image.as_mut()) {
        look(&mut own.image.resource);
    }
    for own in styles.bullets.iter_mut().filter_map(|own| own.image.as_mut()) {
        look(&mut own.resource);
    }
    if styles != *out.styles {
        out.styles = Arc::new(styles);
    }
    for section in &mut out.sections {
        for at in 0..section.paragraphs.len() {
            let mut own = section.paragraphs[at].clone();
            if look_inside(&mut own, &mut look) {
                Arc::make_mut(section).paragraphs[at] = own;
            }
        }
    }
    out
}

/// 문단과 그 안에 든 문단들의 그림을 본다. 달라진 것이 있으면 참이다. 없으면 문단을 나누어 가진 채로 둔다.
fn look_inside(own: &mut Arc<Paragraph>, look: &mut impl FnMut(&mut ResourceId)) -> bool {
    let all: Vec<(usize, Arc<Control>)> = own.controls().map(|(at, own)| (at, own.clone())).collect();
    let mut changed = false;
    for (at, old) in all {
        let mut new = Control::clone(&old);
        pictures(&mut new, look);
        let mut differs = new.object != old.object;
        for own in new.lists.iter_mut().flat_map(|own| &mut own.paragraphs) {
            differs |= look_inside(own, look);
        }
        if differs && let Some(own) = Arc::make_mut(own).control_mut(at) {
            *own = new;
            changed = true;
        }
    }
    changed
}

/// `new`가 `old`에 더하기만 한 표인가. 그러면 번호의 뜻이 그대로다.
fn continues(old: &Arc<Styles>, new: &Arc<Styles>) -> bool {
    Arc::ptr_eq(old, new)
        || new.char_shapes.starts_with(&old.char_shapes)
            && new.para_shapes.starts_with(&old.para_shapes)
            && new.tab_stops.starts_with(&old.tab_stops)
            && new.border_fills.as_slice().starts_with(old.border_fills.as_slice())
            && new.numberings.as_slice().starts_with(old.numberings.as_slice())
            && new.bullets.as_slice().starts_with(old.bullets.as_slice())
            && Script::ALL
                .into_iter()
                .all(|script| new.fonts[script].starts_with(&old.fonts[script]))
}

impl Session {
    /// 지난 문서와 견주기 시작한다. 지금 문서는 그대로다. 없는 때면 거짓이고, 앞서 견주던 것이 남는다.
    pub fn compare_with_past(&mut self, past: Past) -> bool {
        let Some(was) = self.past_document(past).cloned() else {
            return false;
        };
        self.comparing = Some(Comparing {
            was,
            like_now: None,
            can_revert: true,
            counted: None,
        });
        true
    }

    pub fn end_comparing(&mut self) {
        self.comparing = None;
    }

    /// 견주는 문서에서 달라진 곳들. 견주지 않거나 모양을 입혀 보는 중이면 `None`이고, 달라진 것이 없으면 곳이 없다.
    ///
    /// 곳의 이름표는 다시 세어도 그대로다. 다른 곳을 고쳐도 펼쳐 둔 줄을 잃지 않는다.
    pub fn comparison(&mut self) -> Option<ReviewReport> {
        self.counted_comparison().map(|own| ReviewReport::clone(&own))
    }

    /// 이 쪽들(0부터)에 보이는 달라진 곳들
    pub fn comparison_marks(&mut self, on: Range<usize>) -> Vec<ReviewMark> {
        let own = self.counted_comparison();
        own.map_or(vec![], |own| self.marks_of(&own.spots, on))
    }

    fn counted_comparison(&mut self) -> Option<Arc<ReviewReport>> {
        if self.is_trying() {
            return None;
        }
        let known = self.comparing.as_ref()?.counted.as_ref();
        if let Some(own) = known.filter(|own| self.is_at(&own.document)) {
            return Some(own.report.clone());
        }
        let starts = self.page_starts();
        let document = self.document().clone();
        let own = self.comparing.as_mut()?;
        let names = own.counted.as_ref();
        let names = names.map_or_else(Names::default, |own| own.names.moved(&own.document, &document));
        let known = own.like_now.take();
        let known = known.filter(|(at, _)| {
            Arc::ptr_eq(&at.styles, &document.styles) && Arc::ptr_eq(&at.resources, &document.resources)
        });
        let like_now = known.map_or_else(|| numbered_like(&own.was, &document), |(_, own)| own);
        let (review, names) = Review::between(&own.was, &like_now, &document, &names);
        own.like_now = Some((document.clone(), like_now));
        let page = |path: &_, offset| page_of(&starts, path, offset);
        let mut report = review.report(&document, &HashSet::new(), page);
        if !own.can_revert {
            report.spots.iter_mut().for_each(|own| own.can_revert = false);
        }
        let report = Arc::new(report);
        own.counted = Some(Counted {
            document,
            review,
            names,
            report: report.clone(),
        });
        Some(report)
    }

    /// 견주어 찾은 곳을 그때의 것으로 되돌린다. 되돌리기 한 번이다. AI의 고침 표시는 그대로 둔다: AI의 것까지 이 일로 치면 'AI의 편집 모두 되돌리기'가 이것까지 되돌린다.
    pub fn revert_compared(&mut self, ids: &[SpotId]) -> Result<Reverted, CommandError> {
        self.refuse_trying()?;
        self.commit_composing();
        // 센 뒤에 문서가 달라졌으면 다시 센다.
        self.counted_comparison();
        let own = self.comparing.as_ref().filter(|own| own.can_revert);
        let Some(counted) = own.and_then(|own| own.counted.as_ref()) else {
            return Ok(Reverted {
                done: 0,
                left: ids.len(),
            });
        };
        let mut chosen: HashSet<SpotId> = ids.iter().copied().collect();
        let pictures = own
            .and_then(|own| own.like_now.as_ref())
            .map_or_else(|| self.document().resources.clone(), |(_, own)| own.resources.clone());
        let known = broken(self.document());
        let (draft, done) = loop {
            let mut draft = Draft::new(self.document());
            // 그때만 있던 그림을 되살리면 그 그림도 목록에 있어야 한다.
            if counted
                .review
                .needs_pictures(&chosen, draft.document.resources.as_slice().len())
            {
                draft.document.resources = pictures.clone();
            }
            let done = counted.review.put_back(&mut draft, &chosen);
            let torn: HashSet<_> = broken(&draft.document).difference(&known).copied().collect();
            // 문단을 나누었으면 책갈피는 한 조각에 있다. 다른 조각만 되돌려 그것까지 되살리면 둘이 된다.
            let doubled = &doubled(&draft.document) - &doubled(self.document());
            if torn.is_empty() && doubled.is_empty() {
                break (draft, done);
            }
            // 두 문단에 걸친 누름틀이나 하이퍼링크는 한쪽만 되돌리면 짝을 잃는다. 다른 쪽도 함께 되돌린다.
            let others: Vec<SpotId> = counted.review.holding(self.document(), &torn, &doubled).collect();
            let count = chosen.len();
            chosen.extend(others);
            if chosen.len() == count {
                return Err(CommandError::Refused(
                    "이 곳은 다른 곳과 얽혀 있어 따로 되돌릴 수 없다. 작업 기록에서 그때로 간다".into(),
                ));
            }
        };
        let caret = stand(&draft.steps, &draft.document, self.caret(), Side::Before);
        let caret = caret.unwrap_or_else(|| self.caret().clone());
        self.adopt("한 곳 되돌리기", draft, caret, None);
        self.end_typing();
        Ok(Reverted {
            done: done.len(),
            left: ids.iter().filter(|own| !done.contains(own)).count(),
        })
    }
}

/// 이 문단이나 그 안에 든 문단에 이런 것이 놓였는가
fn has_deep(own: &Paragraph, is_one: &impl Fn(&Arc<Control>) -> bool) -> bool {
    own.controls().any(|(_, own)| is_one(own))
        || own
            .inside(&ParagraphPath::body(0, 0))
            .any(|(_, own)| has_deep(own, is_one))
}

/// 두 곳에 있는, 글에 달린 보이지 않는 것(책갈피)
fn doubled(document: &Document) -> HashSet<*const Control> {
    let (mut seen, mut out) = (HashSet::new(), HashSet::new());
    let every = document.every_paragraph().flat_map(|(_, own)| unseen(own));
    for own in every.filter(|own| !belongs_to_place(own)).map(Arc::as_ptr) {
        if !seen.insert(own) {
            out.insert(own);
        }
    }
    out
}

impl Review {
    /// 이 곳들의 앞의 문단에 목록의 처음 `count`개에 없는 그림이 있는가
    fn needs_pictures(&self, chosen: &HashSet<SpotId>, count: usize) -> bool {
        let is_beyond = |own: &Arc<Control>| {
            let mut found = false;
            pictures(&mut Control::clone(own), &mut |id| found |= id.0 as usize > count);
            found
        };
        let own = self.entries.iter().filter(|own| chosen.contains(&own.id));
        own.flat_map(|own| own.change.was()).any(|own| {
            let fills = own.styles.border_fills.as_slice().iter();
            has_deep(&own.own, &is_beyond)
                || fills
                    .filter_map(|own| own.fill.image.as_ref())
                    .any(|own| own.image.resource.0 as usize > count)
        })
    }

    /// 앞의 문단이나 지금 문단에 이 짝의 한쪽이 든 곳들
    fn holding(
        &self,
        now: &Document,
        pairs: &HashSet<Option<SourceToken>>,
        doubled: &HashSet<*const Control>,
    ) -> impl Iterator<Item = SpotId> {
        let is_one =
            |own: &Arc<Control>| own.pair.is_some() && pairs.contains(&own.pair) || doubled.contains(&Arc::as_ptr(own));
        let has = move |own: &Paragraph| has_deep(own, &is_one);
        self.entries.iter().filter_map(move |own| {
            let mut was = own.change.was().iter().map(|own| &own.own);
            let holds = was.any(|own| has(own)) || now.paragraph(&own.at).is_some_and(|own| has(own));
            holds.then_some(own.id)
        })
    }
}
