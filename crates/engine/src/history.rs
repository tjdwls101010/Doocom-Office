use doocom_model::{document::Document, position::Position};
use std::time::Duration;

/// 이어서 친 글자를 되돌리기 한 번으로 묶는 시간
const TYPING_PAUSE: Duration = Duration::from_secs(1);

/// 되돌아갈 수 있는 한 순간. 문단을 공유하므로 문서를 통째로 들고 있어도 싸다.
#[derive(Clone, Debug)]
pub struct Moment {
    pub document: Document,
    pub caret: Position,
}

struct Entry {
    before: Moment,
    after: Moment,
    /// 글자 입력이면 마지막으로 친 때. 이어서 치면 이 기록에 합친다.
    typed_at: Option<Duration>,
}

#[derive(Default)]
pub struct History {
    done: Vec<Entry>,
    undone: Vec<Entry>,
}

impl History {
    /// `typed_at`은 글자 입력일 때만 준다. 앱이 켜진 뒤로 흐른 시간이다. 커서가 다른 곳으로 가면 `seal`을 불러야 다음 글자와 묶이지 않는다.
    pub fn record(&mut self, before: Moment, after: Moment, typed_at: Option<Duration>) {
        self.undone.clear();
        if let (Some(now), Some(last)) = (typed_at, self.done.last_mut())
            && let Some(then) = last.typed_at
            && now.saturating_sub(then) < TYPING_PAUSE
        {
            last.after = after;
            last.typed_at = Some(now);
            return;
        }
        self.done.push(Entry {
            before,
            after,
            typed_at,
        });
    }

    /// 다음에 치는 글자를 앞의 기록과 묶지 않는다.
    pub fn seal(&mut self) {
        if let Some(last) = self.done.last_mut() {
            last.typed_at = None;
        }
    }

    pub fn undo(&mut self) -> Option<Moment> {
        let mut entry = self.done.pop()?;
        entry.typed_at = None;
        let moment = entry.before.clone();
        self.undone.push(entry);
        Some(moment)
    }

    pub fn redo(&mut self) -> Option<Moment> {
        let entry = self.undone.pop()?;
        let moment = entry.after.clone();
        self.done.push(entry);
        Some(moment)
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }
}
