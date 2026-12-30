use crate::{picked::Picked, review::Review};
use doocom_model::{document::Document, position::Position};
use serde::Serialize;
use std::{
    cell::Cell,
    collections::VecDeque,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// 이어서 친 글자를 되돌리기 한 번으로 묶는 시간
const TYPING_PAUSE: Duration = Duration::from_secs(1);

/// 되돌릴 수 있는 횟수. 넘으면 가장 오래된 것부터 버린다. 문단은 나누어 갖지만 순간마다 문단 목록이 하나씩 있어서, 만 문단 문서의 순간 하나가 약 80KB다.
const LONGEST: usize = 1000;

/// 버린 작업을 되살릴 수 있는 수. 기록 목록으로 돌아가 버린 것과 되돌리기로 버린 것을 저마다 이만큼 쥔다. 함께 세면 오타를 다섯 번 고치는 사이에 크게 잃은 것이 밀려난다.
const KEPT: usize = 5;

/// 명령이 아닌 고치기의, 되돌리기가 말할 이름. 같은 문단에서 이어 한 것은 기록 목록에서 한 줄이다.
pub(crate) const TYPING: &str = "입력";
pub(crate) const DELETING: &str = "지우기";

/// 되돌아갈 수 있는 한 순간. 문단을 공유하므로 문서를 통째로 들고 있어도 싸다.
#[derive(Clone, Debug)]
pub struct Moment {
    pub document: Document,
    /// 선택의 처음. 커서와 같으면 선택이 없다.
    pub anchor: Position,
    pub caret: Position,
    /// 고른 칸이나 개체
    pub picked: Option<Picked>,
    /// 아직 문서에 있는 AI의 고침들
    pub review: Option<Arc<Review>>,
}

struct Entry {
    /// `recorded`가 이 기록을 남길 때의 수. 앱이 켜져 있는 동안 겹치지 않는다.
    id: u64,
    /// 사람에게 보일, 한 일의 이름. "되돌리기: 셀 합치기"처럼 쓴다.
    name: String,
    /// 마지막으로 여기에 더한 때
    at: SystemTime,
    before: Moment,
    after: Moment,
    /// 글자를 치거나 하나씩 지웠으면 마지막으로 누른 때. 같은 일을 이어서 하면 이 기록에 합친다.
    typed_at: Option<Duration>,
    /// AI의 결과를 넣은 것이면 그 부탁이 고친 곳의 수. 앞뒤의 `review`가 다른 것만으로는 모른다. 버린 작업을 되살린 것도 그렇게 보인다.
    taken: Option<usize>,
}

impl Entry {
    /// 손으로 쓰거나 지운 것
    fn is_writing(&self) -> bool {
        self.name == TYPING || self.name == DELETING
    }

    /// 기록 목록에서 `next`와 한 줄에 놓이는가. 줄을 바꾸거나 문단이나 그림을 지운 것은 저마다 한 줄이다. 글과 묶으면 무엇을 잃었는지도, 어디로 돌아갈지도 보이지 않는다.
    fn joins(&self, next: &Entry) -> bool {
        let is_small = |own: &Entry| own.is_writing() && !own.changes_more_than_text();
        self.before.caret.path == next.before.caret.path && is_small(self) && is_small(next)
    }

    fn changes_more_than_text(&self) -> bool {
        let at = &self.before.caret.path;
        // 표의 칸 안이면 그 칸의 문단을 센다.
        let paragraphs = |own: &Moment| match at.is_body() {
            true => own
                .document
                .sections
                .iter()
                .map(|own| own.paragraphs.len())
                .sum::<usize>(),
            false => (0..)
                .take_while(|index| own.document.paragraph(&at.with_index(*index)).is_some())
                .count(),
        };
        let controls = |own: &Moment| own.document.paragraph(at).map_or(0, |own| own.controls().count());
        self.before.anchor.path != *at
            || paragraphs(&self.after) != paragraphs(&self.before)
            || controls(&self.after) < controls(&self.before)
    }
}

/// 글자를 친 때. 시간은 앱이 켜진 뒤로 흐른 것이다.
#[derive(Clone, Copy, Debug)]
pub struct Typed {
    /// 조합을 시작한 때. 조합하지 않는 글자면 `ended`와 같다.
    pub started: Duration,
    pub ended: Duration,
}

/// 기록 목록의 한 줄
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HistoryStep {
    /// 이 줄까지 한 문서로 갈 때 쓰는 번호. 여럿을 묶었으면 마지막 것의 번호고, 맨 앞은 0이다.
    pub id: u64,
    pub name: String,
    /// 1970년부터의 밀리초
    pub at: u64,
    pub kind: HistoryStepKind,
    /// 되돌려서 지금 문서에는 없는 것
    pub is_undone: bool,
    /// 지금 문서가 이 줄까지 한 것인가
    pub is_now: bool,
    /// 이 줄까지 한 채로 마지막으로 저장했으면 그때(1970년부터의 밀리초)
    pub saved: Option<u64>,
    /// 두컴 AI가 한 일이면 그 부탁이 고친 곳의 수. 앞 부탁에서 남은 것은 들지 않는다.
    pub taken: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryStepKind {
    /// 연 때의 문서
    Opened,
    /// 오래된 것을 버려, 연 때가 아니라 남은 것 가운데 가장 오래된 문서
    Oldest,
    Done,
}

/// 지난 문서 하나를 가리키는 말
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Past {
    /// `HistoryStep`의 번호. 0이면 처음의 문서다.
    Step(u64),
    /// 마지막으로 저장한 때
    Saved,
}

/// 되돌린 채로 새 일을 해서 버린 것들
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DroppedWork {
    pub id: u64,
    /// 기록 목록에서 몇 줄이었는가
    pub count: usize,
    /// 버린 때(1970년부터의 밀리초)
    pub at: u64,
    /// 기록 목록에서 돌아간 뒤에 버렸는가. 아니면 되돌리기로 돌아간 것이다.
    pub by_travel: bool,
}

/// 기록 목록에서 지난 때로 가 있는 동안 그 뒤에 있는 줄의 수. 되돌리기로 돌아간 것이면 모두 0이다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LeftBehind {
    /// 파일에도 없어, 지금 닫으면 사라질 것
    pub lost: usize,
    /// 저장한 파일에는 있는 것. 지금 문서를 저장하면 파일에서도 사라진다.
    pub in_file: usize,
}

impl LeftBehind {
    /// 뒤에 있는 줄 모두
    pub fn count(&self) -> usize {
        self.lost + self.in_file
    }
}

/// 기록 목록의 한 줄에 놓인 기록들의 처음과 끝, 그리고 이름
struct Row<'a> {
    first: &'a Entry,
    last: &'a Entry,
    name: &'a str,
}

struct Dropped {
    told: DroppedWork,
    /// 버린 것 가운데 가장 앞서 있던 순간
    moment: Moment,
}

/// 마지막으로 저장한 순간
struct Saved {
    document: Document,
    at: SystemTime,
    /// 그때 마지막으로 한 일의 번호. 한 일이 없었으면 `History::start`다.
    after: u64,
}

pub struct History {
    done: VecDeque<Entry>,
    undone: Vec<Entry>,
    /// 지금까지 남긴 기록의 수. 오래된 것을 버려도 줄지 않는다.
    recorded: u64,
    /// 무엇이든 달라질 때마다 달라지는 수. `recorded`는 되돌리거나 이어 쳐도 그대로다.
    version: u64,
    opened: SystemTime,
    /// 오래되어 버린 기록 가운데 마지막 것의 번호와 때
    forgotten: Option<(u64, SystemTime)>,
    /// 되돌린 것들이 기록 목록으로 돌아가며 생겼는가
    by_travel: bool,
    dropped: VecDeque<Dropped>,
    /// 지금까지 버린 횟수. 버린 작업의 번호다.
    dropped_count: u64,
    saved: Option<Saved>,
    /// `left_behind`를 마지막으로 센 때의 `version`과 그 답. 화면이 칠 때마다 묻는데, 세려면 기록을 다시 묶어야 한다.
    left: Cell<Option<(u64, LeftBehind)>>,
}

impl Default for History {
    fn default() -> History {
        History {
            done: VecDeque::new(),
            undone: vec![],
            recorded: 0,
            version: 0,
            opened: SystemTime::now(),
            forgotten: None,
            by_travel: false,
            dropped: VecDeque::new(),
            dropped_count: 0,
            saved: None,
            left: Cell::new(None),
        }
    }
}

fn millis(at: SystemTime) -> u64 {
    let since = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

impl History {
    /// 문서를 바꾼 일마다 달라지는 수. 이어 친 글자는 하나로 센다.
    pub fn recorded(&self) -> u64 {
        self.recorded
    }

    /// 기록 목록에 보일 것이 달라질 때마다 달라지는 수
    pub fn version(&self) -> u64 {
        self.version
    }

    /// `name`은 한 일의 이름이다. `typed`는 글자를 치거나 하나씩 지울 때만 준다. 이름이 같으면, 앞 글자를 친 때부터 이 글자를 치기 시작한 때까지 쉰 시간으로 묶을지 정한다. 커서가 다른 곳으로 가면 `seal`을 불러야 다음 글자와 묶이지 않는다.
    pub fn record(&mut self, name: &str, before: Moment, after: Moment, typed: Option<Typed>) {
        self.drop_undone();
        self.version += 1;
        if let (Some(typed), Some(last)) = (typed, self.done.back_mut())
            && let Some(then) = last.typed_at
            // 지운 글을 되살리려다 그 앞에 친 글까지 잃지 않게, 치기와 지우기는 따로 묶는다.
            && last.name == name
            && typed.started.saturating_sub(then) < TYPING_PAUSE
        {
            (last.after, last.at, last.typed_at) = (after, SystemTime::now(), Some(typed.ended));
            return;
        }
        self.recorded += 1;
        self.done.push_back(Entry {
            id: self.recorded,
            name: name.to_owned(),
            at: SystemTime::now(),
            before,
            after,
            typed_at: typed.map(|typed| typed.ended),
            taken: None,
        });
        if self.done.len() > LONGEST {
            self.forgotten = self.done.pop_front().map(|own| (own.id, own.at));
        }
    }

    /// `record`와 같고, AI의 결과를 넣은 것이라고 적는다. `spots`는 그 부탁이 고친 곳의 수로, 나중에 확인하거나 되돌려도 그대로다.
    pub fn record_taken(&mut self, name: &str, before: Moment, after: Moment, spots: usize) {
        self.record(name, before, after, None);
        if let Some(last) = self.done.back_mut() {
            last.taken = Some(spots);
        }
    }

    /// 방금 남긴 기록을 되돌리면 돌아갈 커서와 선택을 고친다.
    pub fn began_at(&mut self, anchor: Position, caret: Position) {
        if let Some(last) = self.done.back_mut() {
            (last.before.anchor, last.before.caret) = (anchor, caret);
        }
    }

    /// 되돌린 채로 새 일을 했다. 되돌린 것들은 다시 실행할 수 없게 되지만, 되살릴 수는 있게 쥐어 둔다.
    fn drop_undone(&mut self) {
        let by_travel = std::mem::take(&mut self.by_travel);
        let Some(last) = self.undone.first() else { return };
        // 목록에 보이던 줄의 수다. 저장한 자리에서 끊긴 것도 같다.
        let saved = self.saved.as_ref().map(|own| own.after);
        let count = Self::joined(self.undone.iter().rev(), |own| Some(own.id) == saved).len();
        self.dropped_count += 1;
        let told = DroppedWork {
            id: self.dropped_count,
            count,
            at: millis(SystemTime::now()),
            by_travel,
        };
        let moment = last.after.clone();
        self.dropped.push_back(Dropped { told, moment });
        if self
            .dropped
            .iter()
            .filter(|own| own.told.by_travel == by_travel)
            .count()
            > KEPT
            && let Some(oldest) = self.dropped.iter().position(|own| own.told.by_travel == by_travel)
        {
            self.dropped.remove(oldest);
        }
        self.undone.clear();
    }

    /// 되돌리면 지나갈 일들(앞, 뒤, AI의 결과를 넣은 것인가). 마지막 일부터다.
    pub fn past(&self) -> impl Iterator<Item = (&Moment, &Moment, bool)> {
        self.done
            .iter()
            .rev()
            .map(|own| (&own.before, &own.after, own.taken.is_some()))
    }

    /// 이어서 치면 합칠 기록이 있으면, 거기에 마지막으로 친 때
    pub fn typed_at(&self) -> Option<Duration> {
        self.done.back()?.typed_at
    }

    /// 다음에 치는 글자를 앞의 기록과 묶지 않는다.
    pub fn seal(&mut self) {
        if let Some(last) = self.done.back_mut() {
            last.typed_at = None;
        }
    }

    pub fn undo(&mut self) -> Option<Moment> {
        let mut entry = self.done.pop_back()?;
        entry.typed_at = None;
        let moment = entry.before.clone();
        self.undone.push(entry);
        self.version += 1;
        // 되돌린 뒤에 치는 글이 남은 기록에 합쳐지면, 다시 되돌릴 때 그 기록까지 사라진다.
        self.seal();
        Some(moment)
    }

    pub fn redo(&mut self) -> Option<Moment> {
        let entry = self.undone.pop()?;
        let moment = entry.after.clone();
        self.done.push_back(entry);
        self.version += 1;
        self.by_travel &= !self.undone.is_empty();
        Some(moment)
    }

    /// 되돌리면 없어질 일의 이름
    pub fn undo_name(&self) -> Option<&str> {
        self.done.back().map(|own| &own.name[..])
    }

    /// 다시 실행하면 돌아올 일의 이름
    pub fn redo_name(&self) -> Option<&str> {
        self.undone.last().map(|own| &own.name[..])
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    // ---- 기록 목록 ----

    /// 저장했다. 이어 치는 글은 새 기록이 된다. 합치면 저장한 때의 문서가 기록에서 사라진다.
    pub fn save(&mut self, document: Document) {
        self.seal();
        self.version += 1;
        self.saved = Some(Saved {
            document,
            at: SystemTime::now(),
            after: self.now(),
        });
    }

    /// 목록의 맨 앞에 보일 문서까지 한 일의 번호
    fn start(&self) -> u64 {
        self.forgotten.map_or(0, |(id, _)| id)
    }

    /// 지금 문서까지 한 일의 번호. 남은 한 일이 없으면 `start`다.
    pub fn now(&self) -> u64 {
        self.done.back().map_or(self.start(), |own| own.id)
    }

    /// 이 일을 되돌려 두었는가
    pub fn has_undone(&self, id: u64) -> bool {
        self.undone.iter().any(|own| own.id == id)
    }

    /// `travel`이 갈 곳이 있는가
    pub fn leads(&self, id: u64) -> bool {
        match id {
            0 => !self.done.is_empty(),
            _ => id != self.now() && self.done.iter().chain(&self.undone).any(|own| own.id == id),
        }
    }

    /// 한 줄에 놓일 것끼리 묶는다. `ends`가 참인 기록에서는 끊는다.
    fn joined<'a>(all: impl Iterator<Item = &'a Entry>, ends: impl Fn(&Entry) -> bool) -> Vec<Row<'a>> {
        let mut out: Vec<Row> = vec![];
        for own in all {
            match out.last_mut() {
                Some(row) if !ends(row.last) && row.first.joins(own) => {
                    // 지우고 고쳐 가며 쓴 것은 쓴 것이다.
                    row.name = if own.name == TYPING { TYPING } else { row.name };
                    row.last = own;
                }
                _ => out.push(Row {
                    first: own,
                    last: own,
                    name: &own.name,
                }),
            }
        }
        out
    }

    /// 묶은 줄들. 한 차례대로다.
    fn rows(&self) -> Vec<Row<'_>> {
        let (now, saved) = (self.now(), self.saved.as_ref().map(|own| own.after));
        let all = self.done.iter().chain(self.undone.iter().rev());
        Self::joined(all, |own| own.id == now || Some(own.id) == saved)
    }

    /// 처음부터 지금까지, 그리고 되돌린 것들까지 한 일의 목록. 맨 앞은 처음의 문서다.
    pub fn steps(&self) -> Vec<HistoryStep> {
        let now = self.now();
        let saved = |id: u64| {
            let own = self.saved.as_ref().filter(|own| own.after == id)?;
            Some(millis(own.at))
        };
        let undone = self.undone.last().map(|own| own.id);
        let first = HistoryStep {
            id: 0,
            name: String::new(),
            at: millis(self.forgotten.map_or(self.opened, |(_, at)| at)),
            kind: if self.forgotten.is_some() {
                HistoryStepKind::Oldest
            } else {
                HistoryStepKind::Opened
            },
            is_undone: false,
            is_now: self.done.is_empty(),
            saved: saved(self.start()),
            taken: None,
        };
        let mut is_undone = false;
        let rows = self.rows().into_iter().map(|Row { first, last, name }| {
            is_undone |= undone == Some(first.id);
            HistoryStep {
                id: last.id,
                name: name.to_owned(),
                at: millis(last.at),
                kind: HistoryStepKind::Done,
                is_undone,
                is_now: last.id == now,
                saved: saved(last.id),
                taken: last.taken,
            }
        });
        std::iter::once(first).chain(rows).collect()
    }

    /// 이 줄에서 한 일의 앞과 뒤
    pub fn row(&self, id: u64) -> Option<(&Moment, &Moment)> {
        let row = self.rows().into_iter().find(|own| own.last.id == id)?;
        Some((&row.first.before, &row.last.after))
    }

    /// 한 일도 되돌린 일도 없는가
    pub fn is_empty(&self) -> bool {
        self.done.is_empty() && self.undone.is_empty()
    }

    /// 그때의 문서. 0이면 처음의 문서고, 아무것도 한 적이 없으면 없다. 저장한 때의 것은 그 기록을 버렸어도 있다.
    pub fn document(&self, past: Past) -> Option<&Document> {
        match past {
            Past::Saved => self.saved.as_ref().map(|own| &own.document),
            Past::Step(0) => {
                let first = self.done.front().or(self.undone.last())?;
                Some(&first.before.document)
            }
            Past::Step(id) => {
                let mut all = self.done.iter().chain(&self.undone);
                all.find(|own| own.id == id).map(|own| &own.after.document)
            }
        }
    }

    /// 이 줄까지 한 문서로 간다. 되돌리기나 다시 실행을 그만큼 되풀이한 것과 같다. 이미 거기거나 없는 번호면 없다.
    pub fn travel(&mut self, id: u64) -> Option<Moment> {
        let back = if id == 0 {
            Some(self.done.len())
        } else {
            let at = self.done.iter().position(|own| own.id == id);
            at.map(|at| self.done.len() - 1 - at)
        };
        if let Some(count) = back {
            let moment = (0..count).filter_map(|_| self.undo()).last()?;
            self.by_travel = true;
            return Some(moment);
        }
        let at = self.undone.iter().position(|own| own.id == id)?;
        let moment = (at..self.undone.len()).filter_map(|_| self.redo()).last();
        self.by_travel = !self.undone.is_empty();
        moment
    }

    /// 기록 목록에서 돌아가 있는 동안, 지금 문서보다 뒤에 있는 것
    pub fn left_behind(&self) -> LeftBehind {
        match self.left.get() {
            Some((version, known)) if version == self.version => known,
            _ => {
                let own = self.count_left_behind();
                self.left.set(Some((self.version, own)));
                own
            }
        }
    }

    fn count_left_behind(&self) -> LeftBehind {
        if !self.by_travel {
            return LeftBehind::default();
        }
        let saved = self.saved.as_ref().map(|own| own.after);
        // 되돌린 것들 사이에 저장한 자리가 있으면 거기까지는 파일에 있다. 뒤집어 놓인 목록이라 앞이 나중 것이다.
        let last = self.undone.iter().position(|own| Some(own.id) == saved);
        let at = last.unwrap_or(self.undone.len());
        let count = |own: &[Entry]| Self::joined(own.iter().rev(), |_| false).len();
        LeftBehind {
            lost: count(&self.undone[..at]),
            in_file: count(&self.undone[at..]),
        }
    }

    /// 버린 작업들. 새것부터다.
    pub fn dropped(&self) -> impl Iterator<Item = &DroppedWork> {
        self.dropped.iter().rev().map(|own| &own.told)
    }

    /// 되살릴 순간을 꺼낸다. 되살린 것은 새 기록이 되므로 여기에 두지 않는다.
    pub fn take_dropped(&mut self, id: u64) -> Option<Moment> {
        let at = self.dropped.iter().position(|own| own.told.id == id)?;
        self.version += 1;
        self.dropped.remove(at).map(|own| own.moment)
    }
}
