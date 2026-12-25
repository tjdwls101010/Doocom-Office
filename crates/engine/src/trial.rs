//! 바로 보기. 모양 창에서 값을 고르는 동안 문서에 입혀 보고, 받으면 되돌리기 한 번으로 남기고 그만두면 처음으로 돌아간다.
//!
//! `undo`를 되풀이해 만들지 않는다. 다시 실행할 목록을 버리고, 기록의 수도 는다.

use crate::{
    history::Moment,
    registry::{CommandError, Outcome},
    script::{Operation, ScriptError},
    session::{Session, Typing},
};
use doocom_layout::Pages;
use serde_json::Value;

/// 시작할 때 붙든 모든 것. 시도마다 여기로 돌아와서 입힌다.
#[derive(Clone)]
pub struct Held {
    pub moment: Moment,
    pub typing: Option<Typing>,
    pub pages: Option<Pages>,
}

impl Session {
    /// 지금을 붙들고 입혀 보기를 시작한다. 끝낼 때까지 다른 편집과 되돌리기는 거절된다. 이미 시작했으면 그대로다.
    pub fn begin_trial(&mut self) {
        self.commit_composing();
        if self.trial.is_none() {
            self.pages();
            self.trial = Some(self.hold());
        }
    }

    pub fn is_trying(&self) -> bool {
        self.trial.is_some()
    }

    /// 붙든 문서에 명령들을 입힌 모습으로 바꾼다. 앞의 시도는 버린다. 주소는 붙든 문서의 것이고, 명령이 없으면 붙든 모습이다. 실패하면 앞의 시도가 남는다.
    pub fn try_out(&mut self, ops: Vec<Operation>) -> Result<Outcome, ScriptError> {
        let last = self.hold();
        self.go_back();
        self.show(ops).inspect_err(|_| self.put(last))
    }

    /// 고른 글이 없을 때의 `char.format`: 붙든 때의 모양에서 이어 칠 글의 모양만 바꿔 본다. 문서는 그대로다.
    pub fn try_typing(&mut self, set: Value) -> Result<(), CommandError> {
        let last = self.hold();
        self.go_back();
        self.shape_typing(set).inspect_err(|_| self.put(last))
    }

    /// 보이는 것을 받는다. 붙든 때부터의 변화가 되돌리기 한 번이고, 이름은 `name`이다. 바뀐 것이 없으면 기록하지 않고 거짓을 준다.
    pub fn accept_trial(&mut self, name: &str) -> bool {
        let Some(held) = self.trial.take() else { return false };
        self.record(name, held.moment)
    }

    /// 시작하기 전으로 돌아간다. 다시 실행할 것까지 그대로다.
    pub fn cancel_trial(&mut self) {
        self.go_back();
        self.trial = None;
    }

    fn go_back(&mut self) {
        if let Some(held) = self.trial.clone() {
            self.put(held);
        }
    }
}
