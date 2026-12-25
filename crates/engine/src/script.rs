use crate::{
    address::Address,
    edit::Draft,
    registry::{CommandError, Outcome, find},
    session::{Session, apply, changed},
};
use doocom_model::position::Position;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// 한 묶음으로 실행할 명령들. 하나라도 실패하면 아무것도 바뀌지 않는다.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Script {
    /// `inspect`가 준 `rev`. 그사이 파일이 바뀌었으면 주소가 다른 문단을 가리키므로 실행하지 않는다.
    pub rev: String,
    /// 차례로 실행할 명령. 주소는 모두 문서를 연 시점의 것이고, 앞 명령이 문단을 늘리거나 줄여도 다시 계산하지 않는다.
    pub ops: Vec<Operation>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    /// 명령 이름
    #[serde(rename = "do")]
    pub command: String,
    /// 그 명령의 인자. 꼴은 `doocom commands 이름`이 알려 준다.
    pub with: Value,
}

#[derive(Debug, Error)]
pub enum ScriptError {
    #[error(
        "파일이 스크립트를 만들 때와 다르다. `doocom inspect`로 지금 내용과 새 rev를 받아 주소를 확인한다. 지금 rev: {now}"
    )]
    StaleRevision { now: String },
    #[error("저장하지 않은 변경이 있어 주소가 다른 문단을 가리킬 수 있다. 저장하거나 되돌린 뒤 실행한다")]
    Unsaved,
    #[error("{index}번째 명령 `{command}`: {source}")]
    Command {
        index: usize,
        command: String,
        source: CommandError,
    },
}

#[derive(Debug, Serialize)]
pub struct ScriptOutcome {
    pub pages_before: usize,
    pub pages_after: usize,
    /// 내용이 바뀌거나 새로 생긴 문단. 저장한 파일에서의 주소다.
    pub changed: Vec<Address>,
    /// 이 결과로는 알 수 없는 것
    pub unknown: Vec<&'static str>,
}

impl Session {
    /// 여러 명령을 되돌리기 한 번으로 실행한다. 하나라도 실패하면 아무것도 바뀌지 않는다. 주소는 모두 부르기 전의 것이고, 저장하지 않은 문서에서도 쓴다.
    pub fn run_all(&mut self, ops: Vec<Operation>) -> Result<Outcome, ScriptError> {
        self.commit_composing();
        let (draft, caret) = self.drafted(ops)?;
        let outcome = Outcome {
            caret: Address::at(&draft.document, &caret),
            changed: changed(&draft),
        };
        self.adopt(draft, caret, None);
        self.end_typing();
        Ok(outcome)
    }

    /// 명령들을 차례로 적용한 초안과 마지막 커서
    fn drafted(&self, ops: Vec<Operation>) -> Result<(Draft, Position), ScriptError> {
        let original = self.document();
        let mut draft = Draft::new(original);
        let mut done = vec![];
        let mut caret = self.caret().clone();
        for (index, operation) in ops.into_iter().enumerate() {
            let start = draft.steps.len();
            let result = find(&operation.command)
                .and_then(|command| apply(command, &mut draft, (original, &done, &caret), operation.with));
            caret = result.map_err(|source| ScriptError::Command {
                index: index + 1,
                command: operation.command.clone(),
                source,
            })?;
            done.push(start..draft.steps.len());
        }
        Ok((draft, caret))
    }

    /// 스크립트를 실행한다. 되돌리기 한 번으로 묶인다.
    pub fn run_script(&mut self, script: Script) -> Result<ScriptOutcome, ScriptError> {
        if script.rev != self.revision() {
            return Err(ScriptError::StaleRevision {
                now: self.revision().to_owned(),
            });
        }
        // `rev`는 파일의 것이라, 연 뒤에 고친 문서에는 그 주소가 맞지 않는다. 조합 중인 글자도 곧 문서를 고칠 것이다.
        if self.is_modified() || self.composing().is_some() {
            return Err(ScriptError::Unsaved);
        }
        let pages_before = self.pages().iter().len();
        let (draft, caret) = self.drafted(script.ops)?;
        let changed = changed(&draft);
        let mut unknown = vec!["쪽수는 이 엔진의 계산이다. 한컴 편집기에서 실제로 나뉘는 자리는 확인하지 못한다"];
        if draft.steps.iter().any(|step| !step.path().is_body()) {
            unknown.push("표 칸이나 글상자 안의 글이 바뀌어 표가 커지거나 작아지는 것은 쪽수에 들어 있지 않다. 한글은 열 때 다시 배치한다");
        }
        self.adopt(draft, caret, None);
        Ok(ScriptOutcome {
            pages_before,
            pages_after: self.pages().iter().len(),
            changed,
            unknown,
        })
    }
}
