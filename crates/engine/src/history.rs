use crate::{picked::Picked, review::Review};
use doocom_model::{document::Document, position::Position};
use std::{collections::VecDeque, sync::Arc, time::Duration};

/// 이어서 친 글자를 되돌리기 한 번으로 묶는 시간
const TYPING_PAUSE: Duration = Duration::from_secs(1);

/// 되돌릴 수 있는 횟수. 넘으면 가장 오래된 것부터 버린다. 문단은 나누어 갖지만 순간마다 문단 목록이 하나씩 있어서, 만 문단 문서의 순간 하나가 약 80KB다.
const LONGEST: usize = 1000;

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
    /// 사람에게 보일, 한 일의 이름. "되돌리기: 셀 합치기"처럼 쓴다.
    name: String,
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
    done: VecDeque<Entry>,
    undone: Vec<Entry>,
    /// 지금까지 남긴 기록의 수. 오래된 것을 버려도 줄지 않는다.
    recorded: u64,
}

impl History {
    /// 문서를 바꾼 일마다 달라지는 수. 이어 친 글자는 하나로 센다.
    pub fn recorded(&self) -> u64 {
        self.recorded
    }

    /// `name`은 한 일의 이름이다. `typed`는 글자 입력일 때만 준다. 앞 글자를 친 때부터 이 글자를 치기 시작한 때까지 쉰 시간으로 묶을지 정한다. 커서가 다른 곳으로 가면 `seal`을 불러야 다음 글자와 묶이지 않는다.
    pub fn record(&mut self, name: &str, before: Moment, after: Moment, typed: Option<Typed>) {
        self.undone.clear();
        if let (Some(typed), Some(last)) = (typed, self.done.back_mut())
            && let Some(then) = last.typed_at
            && typed.started.saturating_sub(then) < TYPING_PAUSE
        {
            last.after = after;
            last.typed_at = Some(typed.ended);
            return;
        }
        self.recorded += 1;
        self.done.push_back(Entry {
            name: name.to_owned(),
            before,
            after,
            typed_at: typed.map(|typed| typed.ended),
        });
        if self.done.len() > LONGEST {
            self.done.pop_front();
        }
    }

    /// 되돌리면 지나갈 순간들(앞, 뒤). 마지막 일부터다.
    pub fn past(&self) -> impl Iterator<Item = (&Moment, &Moment)> {
        self.done.iter().rev().map(|own| (&own.before, &own.after))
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
        // 되돌린 뒤에 치는 글이 남은 기록에 합쳐지면, 다시 되돌릴 때 그 기록까지 사라진다.
        self.seal();
        Some(moment)
    }

    pub fn redo(&mut self) -> Option<Moment> {
        let entry = self.undone.pop()?;
        let moment = entry.after.clone();
        self.done.push_back(entry);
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
}
