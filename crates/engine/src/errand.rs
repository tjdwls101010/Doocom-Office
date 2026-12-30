//! 부탁 하나. 다른 스레드에서 문서의 사본에 명령을 실행하고, 끝나면 그 결과를 지금 문서에 넣는다.
//!
//! 그동안 사람은 계속 고친다. 아무것도 고치지 않았으면 사본을 그대로 넣고, 고쳤으면 지금 문서의 새 사본에 같은 명령을 다시 실행해 넣는다. 결과 문단을 하나씩 옮겨 넣지 않는다. 문단이 적은 모양 번호는 그 문서의 모양 표에서만 맞다.
//!
//! 사람이 그사이 고친 문단을 건드리게 되면 아무것도 넣지 않는다. 명령의 주소가 아니라 결과로 가린다. 스타일을 고치거나 문서 전체에서 바꾸는 명령에는 주소가 없고, 범위를 받는 명령은 사람이 끼운 문단까지 바꾼다.

#[cfg(target_os = "macos")]
use crate::ExportError;
use crate::{
    address::{Address, ObjectAddress},
    follow::{Hands, Scope, Trail, Walk, Walked, follow_object},
    inspect::Overflow,
    inspect::{Part, View},
    names::addresses_in,
    picked::Picked,
    queries::{page_of, page_starts},
    reading::{self, Outdated, Reading},
    registry::{CommandError, Outcome, find},
    review::{Review, ReviewReport, Reviewed},
    script::{Operation, ScriptError},
    session::Session,
    settings::{SettingKey, settings_changed},
};
use doocom_layout::{Layouter, Pages};
use doocom_model::{
    document::Document,
    position::{ParagraphPath, Position},
    step::{Moved, Step, map_object_through},
};
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashSet},
    path::Path,
    sync::{Arc, OnceLock},
};
use thiserror::Error;

/// 보낸 순간의 문서에서 시작한 일 하나
pub struct Errand {
    /// 보낸 순간의 문서
    start: Document,
    /// 명령을 실행하는 사본
    work: Session,
    batches: Vec<Batch>,
    /// 고칠 수 있는 곳. 없으면 문서 전체다.
    scope: Option<Scope>,
    reading: Reading,
}

/// 한 번에 실행한 명령들
struct Batch {
    ops: Vec<Operation>,
    /// 실행하기 전과 뒤의 문서. 주소는 앞의 것이다.
    before: Document,
    after: Document,
    steps: Vec<Step>,
    /// 바뀐 문단들. 뒤의 문서에서의 자리다.
    changed: Vec<ParagraphPath>,
    /// 실행하기 전에 이미 종이나 칸을 넘쳐 있던 곳들
    spilled: Vec<Overflow>,
}

#[derive(Debug, Error)]
pub enum ErrandError {
    #[error(transparent)]
    Script(#[from] ScriptError),
    /// 고른 곳 밖을 고치려 했다. 아무것도 바뀌지 않았다.
    #[error("{at}: 고른 곳의 밖이라 고칠 수 없다. 사람이 고른 곳만 고친다")]
    Outside { at: Address },
    /// 고른 곳만 고치는 부탁인데 문서 전체의 것을 바꾸려 했다. 아무것도 바뀌지 않았다.
    #[error("{what}은 고른 곳의 것이 아니라 고칠 수 없다. 사람이 고른 곳만 고친다")]
    Setting { what: &'static str },
}

/// 결과를 넣을 수 없는 까닭. 문서는 그대로다.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum Clash {
    /// 고치려던 곳을 사람이 그사이 고쳤다. 지금 문서의 주소다.
    #[error("{at}을 그사이 사람이 고쳤다")]
    Touched { at: Address },
    /// 고치려던 곳이 지금 문서에 없거나, 어디로 갔는지 알 수 없다. 보낸 순간의 주소다.
    #[error("고치려던 {at}이 그사이 없어졌거나 옮겨졌다")]
    Gone { at: String },
    /// 지금 문서에서는 같은 명령이 되지 않거나 다른 일을 한다.
    #[error("그사이 바뀐 문서에서는 같은 일을 할 수 없다: {reason}")]
    Different { reason: String },
}

/// 지금 문서에 맞춰 만든 결과. `Session::take`가 문서와 배치를 통째로 바꿔 넣는다.
pub struct Fitted {
    /// 이것을 만들 때의 문서. 그 뒤에 또 바뀌었으면 넣을 수 없다.
    from: Document,
    document: Document,
    layouter: Layouter,
    pages: Pages,
    pages_before: usize,
    /// `from`에서 `document`까지의 걸음들. 사람이 보던 곳이 어디로 갔는지 안다.
    steps: Vec<Step>,
    /// 이것을 만들 때 확인하지 않은 채 있던 고침들과, 거기에 이번 것을 더한 것
    older: Option<Arc<Review>>,
    review: Arc<Review>,
    /// 표시를 남기지 않고 넣는다.
    is_confirmed: bool,
    /// 넣은 뒤에 화면이 물을 것을 미리 센 것. 온 문서를 바꾼 결과를 주 스레드에서 세면 화면이 0.1초 넘게 멈춘다.
    counted: Reviewed,
    outdated: Outdated,
    /// 이번에 고친 곳의 수. `report`가 센다.
    spots: OnceLock<usize>,
}

impl Fitted {
    /// 넣을 때 이번에 고친 곳들을 이미 확인한 것으로 친다. 앞에서 확인하지 않은 것은 그대로 남는다.
    pub fn confirmed(self) -> Fitted {
        Fitted {
            is_confirmed: true,
            ..self
        }
    }

    /// 이 결과가 고친 곳들. 앞에서 확인하지 않은 것은 들지 않는다. 앞의 부탁이 바꾼 숫자를 이번 것이라고 말하면 안 된다.
    pub fn report(&self) -> Option<ReviewReport> {
        let starts = page_starts(&self.pages);
        let page = |path: &ParagraphPath, offset| page_of(&starts, path, offset);
        let review = Review::next(None, &self.from, &self.document, &self.steps);
        let own = review.report(&self.document, &HashSet::new(), page);
        // 넣을 때 기록에 남긴다. 그때 다시 세면 긴 문서에서 주 스레드가 0.1초 멈춘다.
        let _ = self.spots.set(own.spots.len());
        (!own.spots.is_empty()).then_some(own)
    }

    /// 넣기 바로 앞과 넣은 뒤의 쪽수. 기다리는 동안 사람이 늘린 쪽은 이 결과가 한 일이 아니다.
    pub fn pages(&self) -> (usize, usize) {
        (self.pages_before, self.pages.iter().len())
    }

    /// AI가 읽기만 한 문단 가운데 그사이 사람이 고친 곳들. 이 결과를 넣은 뒤의 쪽이다.
    pub fn outdated(&self) -> &Outdated {
        &self.outdated
    }

    /// 넣으면 문서가 이렇게 된다.
    pub fn document(&self) -> &Document {
        &self.document
    }
}

/// 만든 결과를 지금 넣을 수 없다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum NotNow {
    #[error("결과를 만든 뒤에 문서가 또 바뀌었다")]
    Stale,
    #[error("글자를 조합하거나 모양을 입혀 보는 중이다")]
    Busy,
}

impl Session {
    /// 지금 문서가 이것인가. 나누어 가진 문단은 견주지 않으므로 긴 문서도 바로 안다.
    pub fn is_at(&self, document: &Document) -> bool {
        is_same(self.document(), document)
    }

    /// `then`의 이 문단이 지금 문서의 어디인가. 없어졌거나 알 수 없으면 `None`이다.
    pub fn place_since(&self, then: &Document, at: &Address) -> Option<Address> {
        let path = at.resolve(then).ok()?;
        if self.is_at(then) {
            return Some(Address::of(then, &path));
        }
        let trail = Trail::loosely(then, self.document());
        Some(Address::of(self.document(), trail.path(&path)?))
    }

    /// 지금 문서에서 시작하는 일. `inside`를 주면 그 문단들과 그 안에 든 것만 고칠 수 있다. 입혀 보던 모양과 조합 중인 글자는 아직 문서의 것이 아니어서 빠진다.
    pub fn errand(&self, inside: Option<&[Address]>) -> Result<Errand, String> {
        let work = self.duplicate();
        let start = work.document().clone();
        let paths = inside.map(|own| own.iter().map(|own| own.resolve(&start)).collect::<Result<Vec<_>, _>>());
        Ok(Errand {
            scope: paths
                .transpose()?
                .map(|own| Scope::new(&start, own.into_iter().collect())),
            reading: Reading::new(start.clone()),
            start,
            work,
            batches: vec![],
        })
    }

    /// 만들어 둔 결과를 문서로 삼는다. 되돌리기 한 번이고 `name`은 그때 말할 이름이다. 커서, 고른 것, 이어 칠 글의 모양은 사람이 두었던 그 글에 그대로 있다.
    ///
    /// 문서가 바뀌지 않았는지 보고 통째로 바꿔 넣기만 한다. 배치도 이미 만들어 둔 것이라 긴 문서에서도 주 스레드를 붙들지 않는다.
    pub fn take(&mut self, fitted: Fitted, name: &str) -> Result<(), NotNow> {
        if self.composing().is_some() || self.is_trying() {
            return Err(NotNow::Busy);
        }
        let same_review = match (&self.review, &fitted.older) {
            (Some(own), Some(other)) => Arc::ptr_eq(own, other),
            (own, other) => own.is_none() && other.is_none(),
        };
        // 맞춘 뒤에 사람이 앞의 고침을 확인했으면, 되돌릴 글이 확인하기 전의 것이다.
        let same_confirmed = fitted.counted.confirmed == self.confirmed.len();
        if !same_review || !same_confirmed || !is_same(self.document(), &fitted.from) {
            return Err(NotNow::Stale);
        }
        if is_same(&fitted.document, &fitted.from) {
            return Ok(());
        }
        let object = |own: &Position| match map_object_through(&fitted.steps, own) {
            Moved::To(own) => Some(own),
            Moved::Deleted(_) => None,
        };
        let picked = |own: &Picked| -> Option<Picked> {
            Some(match own {
                Picked::Object(at) => Picked::Object(object(at)?),
                Picked::Cells { table, first, last } => {
                    let to = object(table)?;
                    // 줄이나 칸이 달라진 표에서는 순번이 다른 칸을 가리킨다.
                    (shape_of(&fitted.from, table)? == shape_of(&fitted.document, &to)?).then_some(Picked::Cells {
                        table: to,
                        first: *first,
                        last: *last,
                    })?
                }
            })
        };
        let spots = match fitted.spots.get() {
            Some(own) => *own,
            None => fitted.report().map_or(0, |own| own.spots.len()),
        };
        self.swap(
            (name, spots),
            fitted.document.clone(),
            fitted.layouter,
            fitted.pages,
            &fitted.steps,
            fitted.review.clone(),
            &picked,
        );
        if fitted.is_confirmed {
            let mut older: HashSet<_> = fitted.older.iter().flat_map(|own| own.ids()).collect();
            older.extend(fitted.review.renewed());
            self.confirmed
                .extend(fitted.review.ids().filter(|own| !older.contains(own)));
        }
        // 모두 확인한 것으로 넣었고 앞의 것도 없으면 남은 곳이 없다.
        let is_clear = fitted.is_confirmed && fitted.older.is_none();
        if is_clear || !fitted.is_confirmed {
            self.reviewed = Some(Reviewed {
                confirmed: self.confirmed.len(),
                report: fitted.counted.report.filter(|_| !is_clear),
                ..fitted.counted
            });
        }
        Ok(())
    }
}

impl Errand {
    /// 사본. AI에게 보일 글은 여기서 읽지 않고 `read`로 읽는다.
    pub fn session(&mut self) -> &mut Session {
        &mut self.work
    }

    /// 문서의 한 부분을 AI에게 보인다. `Session::inspect`와 같은 것을 주고, 거기 글이 든 문단을 읽은 것으로 적는다.
    pub fn read(&mut self, part: Part, view: &View) -> Result<Value, CommandError> {
        let (told, read) = self.work.inspect_read(part, view, Path::new(""))?;
        self.note(read);
        Ok(told)
    }

    /// 쪽의 그림을 AI에게 보인다. 거기 보이는 문단을 읽은 것으로 적는다.
    #[cfg(target_os = "macos")]
    pub fn look(&mut self, page: usize, dpi: f64) -> Result<Vec<u8>, ExportError> {
        let own = self.work.page_picture(page, dpi)?;
        let read = self.work.paragraphs_on(page);
        self.note(read);
        Ok(own)
    }

    /// 앞의 부탁에서 읽은 것을 이어받는다. 그 뒤로 문서가 바뀌지 않았으면 AI는 다시 읽지 않고 그때의 글로 답한다.
    pub fn recall(&mut self, known: Reading) {
        if self.batches.is_empty() && is_same(&self.start, known.start()) {
            self.reading = known;
        }
    }

    /// 이 일을 마친 AI가 아는 것. 사본에서 시작하는 다음 부탁이 이어받는다.
    pub fn known(&self) -> Reading {
        let walk = Walk::of(&self.steps());
        let mut own = Reading::new(self.work.document().clone());
        own.add(self.reading.paths().filter_map(|own| walk.path(own)).collect(), &[]);
        // 스스로 쓴 글도 안다. 뒤의 묶음이 밀어낸 만큼 옮긴다.
        for (at, batch) in self.batches.iter().enumerate() {
            let later: Vec<Step> = self.batches[at + 1..]
                .iter()
                .flat_map(|own| own.steps.clone())
                .collect();
            let walk = Walk::of(&later);
            own.add(batch.changed.iter().filter_map(|own| walk.path(own)).collect(), &[]);
        }
        own
    }

    fn note(&mut self, read: Vec<ParagraphPath>) {
        let steps = self.steps();
        self.reading.add(read, &steps);
    }

    fn steps(&self) -> Vec<Step> {
        self.batches.iter().flat_map(|own| own.steps.clone()).collect()
    }

    /// 지금까지 AI에게 보인 문단들. 고친 것이 없는 답은 `fit`을 지나지 않으므로 이것으로 묻는다.
    pub fn reading(&self) -> &Reading {
        &self.reading
    }

    /// 보낸 순간의 문서
    pub fn start(&self) -> &Document {
        &self.start
    }

    /// 마지막 묶음이 바꾼 곳들. 사람에게 보일 것과 같은 눈으로 센다. 바뀐 것이 없으면 `None`이다.
    pub fn changes(&mut self) -> Option<ReviewReport> {
        let last = self.batches.last()?;
        let own = Review::next(None, &last.before, &last.after, &last.steps);
        self.work.review = Some(Arc::new(own));
        let out = self.work.review();
        self.work.review = None;
        out
    }

    /// 마지막 묶음 때문에 새로 넘친 곳들. 전부터 넘쳐 있던 곳은 앞에 문단이 끼어 주소가 달라졌어도 빠진다.
    pub fn spilled(&mut self) -> Vec<Overflow> {
        let mut now = self.work.overflows();
        let Some(last) = self.batches.last() else { return now };
        let walk = Walk::of(&last.steps);
        let moved = |own: &Overflow| -> Option<(String, &'static str)> {
            let at = if let Ok(own) = own.at.parse::<Address>() {
                let path = walk.path(&own.resolve(&last.before).ok()?)?;
                Address::of(&last.after, &path).to_string()
            } else {
                let own = ObjectAddress::try_from(own.at.clone())
                    .ok()?
                    .resolve(&last.before)
                    .ok()?;
                let Moved::To(at) = map_object_through(&last.steps, &own) else {
                    return None;
                };
                ObjectAddress::of(&last.after, &at)?.to_string()
            };
            Some((at, own.side))
        };
        let old: HashSet<_> = last.spilled.iter().filter_map(moved).collect();
        now.retain(|own| !old.contains(&(own.at.clone(), own.side)));
        now
    }

    /// 고쳤다가 스스로 되돌린 것은 바뀐 것이 아니다.
    pub fn has_changes(&self) -> bool {
        !self.work.is_at(&self.start)
    }

    /// 명령들을 한 묶음으로 실행한다. 주소는 지금 사본의 것이다. 실패하면 사본은 그대로다.
    pub fn run(&mut self, ops: Vec<Operation>) -> Result<Outcome, ErrandError> {
        let before = self.work.document().clone();
        let spilled = self.work.overflows();
        let (outcome, steps) = self.work.run_stepped(ops.clone(), None)?;
        let after = self.work.document().clone();
        if let Some(broken) = self.scope.as_ref().and_then(|own| own.broken(&after)) {
            let at = Address::of(&after, &broken);
            self.work.undo();
            return Err(ErrandError::Outside { at });
        }
        if self.scope.is_some()
            && let Some(own) = settings_changed(&self.start, &after).first()
        {
            self.work.undo();
            return Err(ErrandError::Setting { what: own.name() });
        }
        let changed = outcome.changed.iter().filter_map(|own| own.resolve(&after).ok());
        self.batches.push(Batch {
            changed: changed.collect(),
            steps,
            ops,
            before,
            after,
            spilled,
        });
        Ok(outcome)
    }

    /// 지금 문서에 넣을 결과를 만든다. `now`는 지금 문서의 사본(`Session::twin`)이다. 오래 걸릴 수 있어 주 스레드에서 부르지 않는다.
    pub fn fit(&mut self, mut now: Session) -> Result<Fitted, Clash> {
        let from = now.document().clone();
        let pages_before = now.pages().iter().len();
        if is_same(&from, &self.start) {
            let pages = self.work.pages().clone();
            let steps = self.steps();
            let review = next_review(&now, &from, self.work.document(), &steps);
            return Ok(Fitted {
                counted: count_ahead(&now, &review, self.work.document(), &pages),
                review,
                outdated: Outdated::default(),
                older: now.review.clone(),
                steps,
                from,
                document: self.work.document().clone(),
                layouter: self.work.layouter().twin(),
                pages,
                pages_before,
                is_confirmed: false,
                spots: OnceLock::new(),
            });
        }
        let older = (now.review.clone(), now.confirmed.clone());
        let mut own = now;
        let mut trail = Trail::between(&self.start, &from);
        let changed = self.reading.changed(self.work.document(), &self.steps(), &from);
        let mut hands = Hands::between(&self.start, &from, &trail);
        let scope = self.scope.as_ref().map(|own| {
            let chosen = own.inside().iter().filter_map(|own| trail.path(own).cloned()).collect();
            Scope::new(&from, hands.between_chosen(&trail, &chosen))
        });
        let by_human = settings_changed(&self.start, &from);
        let mut all = vec![];
        for batch in &self.batches {
            let here = own.document().clone();
            let ops = moved(&batch.ops, &trail, &hands, &batch.before, &here)?;
            let (outcome, steps) = own.run_stepped(ops, None).map_err(|error| Clash::Different {
                reason: error.to_string(),
            })?;
            let after = own.document();
            let theirs = Walked { steps: &steps, after };
            let touched = |path| Clash::Touched {
                at: Address::of(&from, &path),
            };
            hands.pass(&theirs).map_err(touched)?;
            let mine = Walked {
                steps: &batch.steps,
                after: &batch.after,
            };
            let elsewhere = || Clash::Different {
                reason: "다른 곳이 바뀐다".into(),
            };
            trail = trail.walk(&mine, &theirs).map_err(|_| elsewhere())?;
            // 이름이나 쪽 번호로 부른 것은 사람이 고친 문서에서 다른 것을 가리킬 수 있다. 바뀐 문단이 사본에서 바뀐 그 문단인지 본다.
            let changed: HashSet<_> = outcome
                .changed
                .iter()
                .filter_map(|own| own.resolve(after).ok())
                .collect();
            let expected: HashSet<_> = batch
                .changed
                .iter()
                .filter_map(|own| trail.path(own).cloned())
                .collect();
            let mut different = changed.symmetric_difference(&expected);
            if different.any(|own| !hands.holds(own)) {
                return Err(elsewhere());
            }
            let by_batch = settings_changed(&here, after);
            // 한쪽이 구역을 나누거나 이었으면 몇 번째 구역이 어느 것인지 달라져, 같은 용지를 고쳤는지 알 수 없다.
            let recut = |own: &BTreeSet<SettingKey>| own.contains(&SettingKey::Sections);
            let of_section = |own: &&SettingKey| own.is_of_section();
            let both = by_batch.intersection(&by_human).next().or_else(|| {
                let mut batches = self.batches.iter();
                let torn = batches.any(|own| own.before.sections.len() != own.after.sections.len());
                let own = by_batch.iter().find(of_section)?;
                let other = by_human.iter().find(of_section);
                other.filter(|_| torn || recut(&by_human)).map(|_| own)
            });
            if let Some(own) = both {
                return Err(Clash::Different {
                    reason: format!("{}을 사람도 고쳤다", own.name()),
                });
            }
            if let Some(broken) = scope.as_ref().and_then(|own| own.broken(after)) {
                return Err(Clash::Different {
                    reason: format!("고른 곳의 밖이 바뀐다({})", Address::of(after, &broken)),
                });
            }
            all.extend(steps);
        }
        let pages = own.pages().clone();
        // 명령들이 실행되는 동안 사본의 표시도 함께 움직였다. 처음의 것에서 센다.
        (own.review, own.confirmed) = older;
        let review = next_review(&own, &from, own.document(), &all);
        Ok(Fitted {
            counted: count_ahead(&own, &review, own.document(), &pages),
            review,
            outdated: reading::told(reading::moved(changed, &all), &pages),
            older: own.review.clone(),
            steps: all,
            document: own.document().clone(),
            layouter: own.layouter().twin(),
            pages,
            pages_before,
            from,
            is_confirmed: false,
            spots: OnceLock::new(),
        })
    }
}

/// `review`를 넣은 뒤의 문서에서 확인하지 않은 곳들
fn count_ahead(now: &Session, review: &Arc<Review>, document: &Document, pages: &Pages) -> Reviewed {
    let starts = page_starts(pages);
    let own = review.report(document, &now.confirmed, |path, offset| page_of(&starts, path, offset));
    Reviewed {
        review: review.clone(),
        confirmed: now.confirmed.len(),
        document: document.clone(),
        report: (!own.spots.is_empty()).then(|| Arc::new(own)),
    }
}

/// 확인하지 않은 고침들에 `from`에서 `to`까지의 것을 더한 것
fn next_review(own: &Session, from: &Document, to: &Document, steps: &[Step]) -> Arc<Review> {
    let older = own.review.as_ref().map(|review| review.without(&own.confirmed));
    Arc::new(Review::next(older.as_ref(), from, to, steps))
}

/// 명령들의 주소를 `from`의 것에서 `to`의 것으로 옮긴다.
fn moved(
    ops: &[Operation],
    trail: &Trail,
    hands: &Hands,
    from: &Document,
    to: &Document,
) -> Result<Vec<Operation>, Clash> {
    let mut out = ops.to_vec();
    for own in &mut out {
        let Ok(command) = find(&own.command) else { continue };
        for (field, is_object) in addresses_in(command, &own.with) {
            let Some(given) = own.with.pointer(&field).and_then(Value::as_str).map(str::to_owned) else {
                continue;
            };
            let gone = || Clash::Gone { at: given.clone() };
            let new = if is_object {
                let object = ObjectAddress::try_from(given.clone()).map_err(|_| gone())?;
                let at = object.resolve(from).map_err(|_| gone())?;
                let path = trail.path(&at.path).ok_or_else(gone)?.clone();
                let (old, new) = (from.paragraph(&at.path), to.paragraph(&path));
                let place = old.zip(new).and_then(|(old, new)| follow_object(old, new, &at, path));
                let place = place.ok_or_else(gone)?;
                // 사람이 줄이나 칸을 더한 표에서는 `cells`와 줄의 번호가 다른 곳을 가리킨다.
                if shape_of(from, &at) != shape_of(to, &place) {
                    return Err(gone());
                }
                ObjectAddress::of(to, &place).ok_or_else(gone)?.to_string()
            } else {
                let address: Address = given.parse().map_err(|_| gone())?;
                let path = address.resolve(from).map_err(|_| gone())?;
                let path = trail.path(&path).ok_or_else(gone)?;
                // 글자 자리는 사람이 고친 글에서 다른 글자를 가리킨다.
                if address.offset.is_some() && hands.holds(path) {
                    let at = Address::of(to, path);
                    return Err(Clash::Touched { at });
                }
                let mut new = Address::of(to, path);
                new.offset = address.offset;
                new.to_string()
            };
            if let Some(own) = own.with.pointer_mut(&field) {
                *own = Value::from(new);
            }
        }
    }
    Ok(out)
}

/// 표의 칸들이 놓인 꼴. 표가 아니면 빈 것이다.
fn shape_of(document: &Document, at: &Position) -> Option<Vec<(u16, u16)>> {
    let paragraph = document.paragraph(&at.path)?;
    let (_, control) = paragraph.controls().find(|(own, _)| *own == at.offset)?;
    let cells = control.table.iter().flat_map(|own| &own.cells);
    Some(cells.map(|own| (own.row, own.column)).collect())
}

/// 같은 문서인가. 나누어 가진 문단은 견주지 않으므로 긴 문서도 바로 안다. 쳤다가 지운 것처럼 문단이 새것이어도 값이 같으면 같다.
fn is_same(one: &Document, other: &Document) -> bool {
    let sections = one.sections.iter().zip(&other.sections);
    let same_text = one.sections.len() == other.sections.len()
        && sections.into_iter().all(|(a, b)| {
            Arc::ptr_eq(a, b)
                || a.paragraphs.len() == b.paragraphs.len()
                    && a.paragraphs
                        .iter()
                        .zip(&b.paragraphs)
                        .all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
                    && (&a.page, &a.outline, &a.setup) == (&b.page, &b.outline, &b.setup)
        });
    same_text
        && (Arc::ptr_eq(&one.styles, &other.styles) || one.styles == other.styles)
        && (&one.setup, &one.information, &one.protection) == (&other.setup, &other.information, &other.protection)
        && (Arc::ptr_eq(&one.resources, &other.resources) || one.resources == other.resources)
}
