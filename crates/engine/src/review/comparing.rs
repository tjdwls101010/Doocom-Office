//! 지금 문서를 다른 때나 다른 파일과 견준다. AI의 고침과는 따로다: 확인하는 것이 아니라 보는 것이고, 되돌리기 기록에도 들지 않는다.

use super::{Reverted, Review, ReviewMark, ReviewReport, SpotId, broken, pairs::Names, showing::firsts, unseen};
use crate::{
    clip::{pictures, transplant},
    edit::{Draft, belongs_to_place},
    files::contents,
    follow::stand,
    history::Past,
    queries::page_of,
    registry::CommandError,
    session::Session,
    settings::renamed,
};
use doocom_model::{
    document::Document,
    number::PageEdge,
    paragraph::{Control, ControlKind, Paragraph, Setting},
    position::ParagraphPath,
    resource::Resource,
    step::Side,
    style::{FromOne, ResourceId, Script, Styles},
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};

/// 견주고 있는 것
pub(crate) struct Comparing {
    was: Document,
    /// 지금 문서가 이것일 때 `was`의 번호를 그 표들에 맞춘 것. 표가 그대로면 다시 맞추지 않는다.
    like_now: Option<(Document, Document)>,
    /// 곳마다 되돌릴 수 있는가. 다른 파일의 글을 이 문서로 가져오지는 않는다.
    can_revert: bool,
    /// 파일과 견줄 때, 지금 문서의 그림마다 내용이 같은 첫 그림의 자리. 그림을 더하거나 빼면 다시 센다.
    pictures: Vec<usize>,
    counted_pictures: Arc<FromOne<Resource>>,
    counted: Option<Counted>,
}

/// 마지막으로 센 것
struct Counted {
    document: Document,
    review: Review,
    names: Names,
    report: Arc<Comparison>,
}

/// 견주는 문서에서 달라진 곳들. 곳마다의 꼴은 AI의 고침과 같다.
#[derive(Clone, Debug, Serialize)]
pub struct Comparison {
    #[serde(flatten)]
    pub report: ReviewReport,
    /// 파일끼리 견주며 뺀, 눈에 보이지 않는 차이의 수
    pub skipped: usize,
    /// 두 문서에 같은 글이 거의 없다. 곳마다 보아도 뜻이 없는, 서로 다른 문서다.
    pub is_unrelated: bool,
}

/// `from`의 문단들이 가리키는 모양의 번호를 `to`의 표에 맞춘다. 저장한 뒤 되돌리고 다르게 고쳤거나 다른 파일이면, 같은 번호가 다른 모양이고 같은 모양이 다른 번호다. 번호로만 견주면 바뀐 모양을 놓치거나 그대로인 것을 바뀌었다고 한다.
fn numbered_like(from: &Document, to: &Document) -> Document {
    let mut out = with_pictures_like(from, to);
    // 그 스타일을 쓰던 문단이 모두 다른 스타일이 된 것으로 보이지 않게 한다. 이름을 바꾼 것은 문서의 설정으로 따로 센다.
    let renamed = renamed(from, to);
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

/// `old`의 `at`번째 것이 그 안에서 같은 것 가운데 몇 번째인지 보고, `new`에서 그만큼째 같은 것의 자리. 모자라면 마지막 것이다.
fn nth_like<T: PartialEq>(old: &[T], new: &[T], at: usize, own: &T) -> Option<usize> {
    let nth = old[..at].iter().filter(|other| *other == own).count();
    let mut same = new
        .iter()
        .enumerate()
        .filter(|(_, other)| *other == own)
        .map(|(at, _)| at);
    let first = same.next()?;
    Some(same.take(nth).last().unwrap_or(first))
}

/// 다른 파일의 문서에서, 이 문서에도 있는 그림은 이 문서의 것으로 바꾼 것. 파일에 든 그림은 원본의 이름표로만 알아, 내용을 읽지 않으면 같은 사진인지 알 수 없다.
fn with_own_pictures(from: &Session, to: &Session) -> Document {
    let mut out = from.document().clone();
    let mine = to.document().resources.as_slice();
    let (old, new) = (contents(&out, from.origin()), contents(to.document(), to.origin()));
    // 같은 그림이 여럿이면 차례대로 잇는다. 내용을 읽지 못한 그림은 같은 번호의 것도 그러면 같은 것으로 본다.
    let known = |at: usize| match &old[at] {
        None => (new.get(at) == Some(&None)).then_some(at),
        own => nth_like(&old, &new, at, own),
    };
    let all = out.resources.as_slice().iter().enumerate();
    let all: Vec<Resource> = all
        .map(|(at, own)| known(at).map_or(own, |at| &mine[at]).clone())
        .collect();
    out.resources = Arc::new(all.into());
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
        let known = nth_like(old, new, at, own);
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

/// 두 문서에 같은 글이 거의 없는가. 잇단 여섯 글자마다 저쪽에도 있는지 센다. 문단으로 세면 문장부호만 고쳐도 모두 다른 문단이고, 세 글자로 세면 긴 한국어 문서끼리는 흔한 말만으로도 다섯에 하나가 겹친다.
fn are_unrelated(one: &Document, other: &Document) -> bool {
    /// 이보다 긴 문서는 앞부분만 본다.
    const LONGEST: usize = 200_000;
    let pieces = |own: &Document| -> HashMap<[char; 6], usize> {
        let all = own
            .every_paragraph()
            .flat_map(|(_, own)| own.plain_text().chars().collect::<Vec<_>>());
        let letters: Vec<char> = all.filter(|own| own.is_alphanumeric()).take(LONGEST).collect();
        let mut out = HashMap::new();
        for own in letters.windows(6).filter_map(|own| own.try_into().ok()) {
            *out.entry(own).or_default() += 1;
        }
        out
    };
    let (a, b) = (pieces(one), pieces(other));
    let least = a.values().sum::<usize>().min(b.values().sum());
    let shared: usize = a
        .iter()
        .map(|(own, count)| b.get(own).map_or(0, |other| *count.min(other)))
        .sum();
    // 몇 글자뿐이면 다르다고 할 것도 없다.
    least >= 15 && shared * 5 < least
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
            pictures: vec![],
            counted_pictures: Arc::default(),
            counted: None,
        });
        true
    }

    /// 다른 파일의 문서와 견주기 시작한다. 보기만 하고 곳마다 되돌리지 않는다. 그 파일은 쓰지 않는다.
    pub fn compare_with_file(&mut self, other: &Session) {
        self.comparing = Some(Comparing {
            was: with_own_pictures(other, self),
            like_now: None,
            can_revert: false,
            pictures: self.same_pictures(),
            counted_pictures: self.document().resources.clone(),
            counted: None,
        });
    }

    /// 그림마다 내용이 같은 첫 그림의 자리. 내용을 읽지 못한 그림은 저마다다.
    fn same_pictures(&self) -> Vec<usize> {
        let all = contents(self.document(), self.origin()).into_iter().enumerate();
        firsts(all.map(|(at, own)| own.ok_or(at)))
    }

    pub fn end_comparing(&mut self) {
        self.comparing = None;
    }

    /// 견주는 문서에서 달라진 곳들. 견주지 않거나 모양을 입혀 보는 중이면 `None`이고, 달라진 것이 없으면 곳이 없다.
    ///
    /// 곳의 이름표는 다시 세어도 그대로다. 다른 곳을 고쳐도 펼쳐 둔 줄을 잃지 않는다.
    pub fn comparison(&mut self) -> Option<Comparison> {
        self.counted_comparison().map(|own| Comparison::clone(&own))
    }

    /// 이 쪽들(0부터)에 보이는 달라진 곳들
    pub fn comparison_marks(&mut self, on: Range<usize>) -> Vec<ReviewMark> {
        let own = self.counted_comparison();
        own.map_or(vec![], |own| self.marks_of(&own.report.spots, on))
    }

    fn counted_comparison(&mut self) -> Option<Arc<Comparison>> {
        if self.is_trying() {
            return None;
        }
        let known = self.comparing.as_ref()?.counted.as_ref();
        if let Some(own) = known.filter(|own| self.is_at(&own.document)) {
            return Some(own.report.clone());
        }
        let starts = self.page_starts();
        let document = self.document().clone();
        let own = self.comparing.as_ref()?;
        let is_old = !own.can_revert && !Arc::ptr_eq(&own.counted_pictures, &document.resources);
        let pictures = is_old.then(|| self.same_pictures());
        let own = self.comparing.as_mut()?;
        if let Some(pictures) = pictures {
            (own.pictures, own.counted_pictures) = (pictures, document.resources.clone());
        }
        let names = own.counted.as_ref();
        let names = names.map_or_else(Names::default, |own| own.names.moved(&own.document, &document));
        let known = own.like_now.take();
        let known = known.filter(|(at, _)| {
            Arc::ptr_eq(&at.styles, &document.styles) && Arc::ptr_eq(&at.resources, &document.resources)
        });
        let like_now = known.map_or_else(|| numbered_like(&own.was, &document), |(_, own)| own);
        let (mut review, names) = Review::between(&own.was, &like_now, &document, &names);
        let skipped = match own.can_revert {
            true => 0,
            false => {
                // `like_now`의 표가 지금 표의 앞부분이면 지금 표가 둘을 모두 담고 있고, 아니면 지금 표에 더한 것이다.
                let is_part = continues(&like_now.styles, &document.styles);
                let all = if is_part { &document.styles } else { &like_now.styles };
                review.drop_unseen(&own.was, all, &own.pictures)
            }
        };
        own.like_now = Some((document.clone(), like_now));
        let page = |path: &_, offset| page_of(&starts, path, offset);
        let mut report = review.report(&document, &HashSet::new(), page);
        if !own.can_revert {
            report.spots.iter_mut().for_each(|own| own.can_revert = false);
        }
        let report = Arc::new(Comparison {
            report,
            skipped,
            is_unrelated: !own.can_revert && are_unrelated(&own.was, &document),
        });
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
        let was = own.and_then(|own| own.like_now.as_ref()).map(|(_, own)| own);
        let (placed_now, placed_was) = (placed(self.document()), was.map(placed).unwrap_or_default());
        let mine = every_placed(self.document()).map(Arc::as_ptr).collect::<HashSet<_>>();
        let theirs = was.map(|own| every_placed(own).map(Arc::as_ptr).collect::<HashSet<_>>());
        let is_shared = |own: &Arc<Control>| {
            let at = Arc::as_ptr(own);
            mine.contains(&at) && theirs.as_ref().is_some_and(|all| all.contains(&at))
        };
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
            // 문단을 지우며 옆 문단으로 간 머리말을 고치기까지 했으면 둘이 같은 것인 줄 모른다. 한쪽만 되돌리면 둘이 되거나 없어진다.
            let placed = placed(&draft.document);
            let count = |all: &HashMap<_, usize>, key| all.get(key).copied().unwrap_or(0);
            let strayed: HashSet<_> = placed_now
                .keys()
                .chain(placed_was.keys())
                .chain(placed.keys())
                .filter(|key| {
                    let (now, was) = (count(&placed_now, key), count(&placed_was, key));
                    !(now.min(was)..=now.max(was)).contains(&count(&placed, key))
                })
                .copied()
                .collect();
            if torn.is_empty() && doubled.is_empty() && strayed.is_empty() {
                break (draft, done);
            }
            // 두 문단에 걸친 누름틀이나 하이퍼링크는 한쪽만 되돌리면 짝을 잃는다. 다른 쪽도 함께 되돌린다.
            let is_one = |own: &Arc<Control>| {
                own.pair.is_some() && torn.contains(&own.pair)
                    || doubled.contains(&Arc::as_ptr(own))
                    || strayed.contains(&place_of(own)) && belongs_to_place(own) && !is_shared(own)
            };
            let others: Vec<SpotId> = counted.review.holding(self.document(), is_one).collect();
            let count = chosen.len();
            chosen.extend(others);
            if chosen.len() == count {
                return Err(CommandError::Refused(
                    "이 변경은 다른 변경과 이어져 있어 따로 되돌릴 수 없다. 작업 기록에서 이전 시점으로 이동한다"
                        .into(),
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

/// 글이 아니라 자리에 매인 것들. 구역과 단의 설정은 저마다의 규칙이 있어 뺀다.
fn every_placed(document: &Document) -> impl Iterator<Item = &Arc<Control>> {
    let every = document.every_paragraph().flat_map(|(_, own)| unseen(own));
    every.filter(|own| belongs_to_place(own) && !matches!(own.kind, ControlKind::SectionStart | ControlKind::Columns))
}

/// 무엇이 매인 것인가. 머리말과 꼬리말은 따로 센다.
fn place_of(own: &Control) -> (ControlKind, Option<bool>) {
    let is_header = match &own.setting {
        Some(Setting::HeaderFooter(own)) => Some(own.edge == PageEdge::Top),
        _ => None,
    };
    (own.kind, is_header)
}

fn placed(document: &Document) -> HashMap<(ControlKind, Option<bool>), usize> {
    let mut out = HashMap::new();
    every_placed(document).for_each(|own| *out.entry(place_of(own)).or_default() += 1);
    out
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

    /// 앞의 문단이나 지금 문단에 이런 것이 든 곳들
    fn holding(&self, now: &Document, is_one: impl Fn(&Arc<Control>) -> bool) -> impl Iterator<Item = SpotId> {
        let has = move |own: &Paragraph| has_deep(own, &is_one);
        self.entries.iter().filter_map(move |own| {
            let mut was = own.change.was().iter().map(|own| &own.own);
            let holds = was.any(|own| has(own)) || now.paragraph(&own.at).is_some_and(|own| has(own));
            holds.then_some(own.id)
        })
    }
}
