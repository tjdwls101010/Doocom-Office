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

/// 글자를 친 때. 시간은 앱이 켜진 뒤로 흐른 것이다.
#[derive(Clone, Copy, Debug)]
pub struct Typed {
    /// 조합을 시작한 때. 조합하지 않는 글자면 `ended`와 같다.
    pub started: Duration,
    pub ended: Duration,
}

#[derive(Default)]
pub struct History {
    done: Vec<Entry>,
    undone: Vec<Entry>,
}

impl History {
    /// `typed`는 글자 입력일 때만 준다. 앞 글자를 친 때부터 이 글자를 치기 시작한 때까지 쉰 시간으로 묶을지 정한다. 커서가 다른 곳으로 가면 `seal`을 불러야 다음 글자와 묶이지 않는다.
    pub fn record(&mut self, before: Moment, after: Moment, typed: Option<Typed>) {
        self.undone.clear();
        if let (Some(typed), Some(last)) = (typed, self.done.last_mut())
            && let Some(then) = last.typed_at
            && typed.started.saturating_sub(then) < TYPING_PAUSE
        {
            last.after = after;
            last.typed_at = Some(typed.ended);
            return;
        }
        self.done.push(Entry {
            before,
            after,
            typed_at: typed.map(|typed| typed.ended),
        });
    }

    /// 이어서 치면 합칠 기록이 있으면, 거기에 마지막으로 친 때
    pub fn typed_at(&self) -> Option<Duration> {
        self.done.last()?.typed_at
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
        // 되돌린 뒤에 치는 글이 남은 기록에 합쳐지면, 다시 되돌릴 때 그 기록까지 사라진다.
        self.seal();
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
