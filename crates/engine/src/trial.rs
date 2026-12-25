//! 바로 보기. 모양 창에서 값을 고르는 동안 문서에 입혀 보고, 받으면 되돌리기 한 번으로 남기고 그만두면 처음으로 돌아간다.
//!
//! `undo`를 되풀이해 만들지 않는다. 다시 실행할 목록을 버리고, 기록의 수도 는다.

use crate::{
    history::Moment,
    registry::{CommandError, Outcome},
    repeated::Whereabouts,
    script::{Operation, ScriptError},
    session::{Session, Typing},
};
use doocom_layout::Pages;
use doocom_model::position::Position;
use serde_json::Value;

/// 입혀 보는 중의 것
pub struct Trial {
    /// 받으면 되돌리기가 말할 이름
    name: String,
    /// 시작할 때 붙든 것. 시도마다 여기로 돌아와서 입힌다.
    pub held: Held,
    /// 마지막 시도가 끝난 때의 것. 그 뒤에 커서만 옮겼으면 받을 때 여기로 돌아온다.
    shown: Held,
}

/// 한 순간의 모든 것
#[derive(Clone)]
pub struct Held {
    pub moment: Moment,
    pub typing: Option<Typing>,
    pub line_end: bool,
    pub began: Option<Position>,
    pub column: Option<f64>,
    pub whereabouts: Whereabouts,
    pub pages: Option<Pages>,
}

impl Session {
    /// 지금을 붙들고 입혀 보기를 시작한다. 끝낼 때까지 다른 편집과 되돌리기는 거절된다. `name`은 받았을 때 되돌리기가 말할 이름이다. 이미 시작했으면 그대로다.
    pub fn begin_trial(&mut self, name: &str) {
        self.commit_composing();
        if self.trial.is_none() {
            self.pages();
            self.trial = Some(Trial {
                name: name.to_owned(),
                held: self.hold(),
                shown: self.hold(),
            });
        }
    }

    pub fn is_trying(&self) -> bool {
        self.trial.is_some()
    }

    /// 붙든 문서에 명령들을 입힌 모습으로 바꾼다. 앞의 시도는 버린다. 주소는 붙든 문서의 것이고, 명령이 없으면 붙든 모습이다. 실패하면 앞의 시도가 남는다.
    pub fn try_out(&mut self, ops: Vec<Operation>) -> Result<Outcome, ScriptError> {
        self.attempt(|own| own.show(ops), |source| ScriptError::Refused { source })
    }

    /// 고른 글이 없을 때의 `char.format`: 붙든 때의 모양에서 이어 칠 글의 모양만 바꿔 본다. 문서는 그대로다.
    pub fn try_typing(&mut self, set: Value) -> Result<(), CommandError> {
        self.attempt(|own| own.shape_typing(set), |error| error)
    }

    /// 끝난 뒤에 늦게 온 시도가 기록 없이 문서를 고치지 못하게, 시작하지 않았으면 거절한다.
    fn attempt<T, E>(
        &mut self,
        work: impl FnOnce(&mut Self) -> Result<T, E>,
        refused: impl FnOnce(CommandError) -> E,
    ) -> Result<T, E> {
        let Some((held, shown)) = self.trial.as_ref().map(|own| (own.held.clone(), own.shown.clone())) else {
            let reason = "입혀 보기를 시작하지 않았거나 이미 끝냈다";
            return Err(refused(CommandError::Refused(reason.into())));
        };
        self.put(held);
        let result = work(self);
        if result.is_err() {
            self.put(shown);
        } else {
            let now = self.hold();
            if let Some(trial) = &mut self.trial {
                trial.shown = now;
            }
        }
        result
    }

    /// 보이는 것을 받는다. 붙든 때부터의 변화가 되돌리기 한 번이다. 문서가 바뀌지 않았으면 기록하지 않고 거짓을 준다.
    pub fn accept_trial(&mut self) -> bool {
        let Some(own) = self.trial.take() else { return false };
        self.put(own.shown);
        self.record(&own.name, own.held.moment)
    }

    /// 시작하기 전으로 돌아간다. 다시 실행할 것까지 그대로다.
    pub fn cancel_trial(&mut self) {
        if let Some(own) = self.trial.take() {
            self.put(own.held);
        }
    }
}
