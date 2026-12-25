use crate::{
    address::{Address, ObjectAddress},
    edit::Draft,
    inspect::SubstitutedFont,
    names::Naming,
    registry::{CommandError, Outcome, find},
    session::{Session, changed},
};
use doocom_model::{document::Document, paragraph::ControlKind, position::Position};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
    sync::Arc,
};
use thiserror::Error;

/// 한 묶음으로 실행할 명령들. 하나라도 실패하면 아무것도 바뀌지 않는다.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Script {
    /// `inspect`가 준 `rev`. 있는 파일을 고칠 때 반드시 적는다. 그사이 파일이 바뀌었으면 주소가 다른 문단을 가리키므로 실행하지 않는다. 새 문서에는 적지 않는다.
    pub rev: Option<String>,
    /// 차례로 실행할 명령. 주소는 모두 문서를 연 시점의 것이고, 앞 명령이 문단을 늘리거나 줄여도 다시 계산하지 않는다.
    pub ops: Vec<Operation>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    /// 명령 이름
    #[serde(rename = "do")]
    pub command: String,
    /// 만든 것에 붙일 이름. 뒤 명령이 주소 자리에 `$이름`으로 쓴다. 글자, 숫자, `_`, `-`만 쓴다.
    #[serde(rename = "as")]
    pub name: Option<String>,
    /// 그 명령의 인자. 꼴은 `doocom commands 이름`이 알려 준다.
    pub with: Value,
}

impl Script {
    /// 상대 경로로 적은 파일을 `folder`에서 찾게 한다.
    pub fn find_files_in(&mut self, folder: &Path) {
        for operation in &mut self.ops {
            let takes_file =
                |command: &crate::registry::CommandInfo| command.schema()["properties"]["file"].is_object();
            if let Some(file) = operation.with.get_mut("file")
                && let Some(path) = file.as_str()
                && find(&operation.command).is_ok_and(takes_file)
            {
                *file = Value::from(folder.join(path).to_string_lossy());
            }
        }
    }
}

#[derive(Debug, Error)]
pub enum ScriptError {
    #[error(
        "파일이 스크립트를 만들 때와 다르다. `doocom inspect`로 지금 내용과 새 rev를 받아 주소를 확인한다. 지금 rev: {now}"
    )]
    StaleRevision { now: String },
    #[error("있는 파일을 고치는 스크립트에는 `rev`가 있어야 한다. `doocom inspect`가 준 `rev`를 `ops`와 나란히 적는다")]
    NoRevision,
    #[error("새 문서에는 `rev`가 없다. 있는 파일을 고치려던 것이면 그 파일을 주고, 새 문서면 `rev`를 뺀다")]
    NewDocument,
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
    /// 새로 생기거나, 틀이나 칸의 글이 바뀐 표
    pub changed_tables: Vec<ObjectAddress>,
    /// `as`로 붙인 이름마다, 만든 것의 저장한 파일에서의 주소. 여러 문단이면 첫 문단이고, 뒤 명령이 지웠으면 `null`이다.
    pub names: BTreeMap<String, Option<String>>,
    /// 이 컴퓨터에 없어 다른 것으로 그리는 글꼴. 문서에 적힌 이름은 그대로다.
    pub substituted_fonts: Vec<SubstitutedFont>,
    /// 이 결과로는 알 수 없는 것
    pub unknown: Vec<&'static str>,
}

impl Session {
    /// 여러 명령을 되돌리기 한 번으로 실행한다. 하나라도 실패하면 아무것도 바뀌지 않는다. 주소는 모두 부르기 전의 것이고, 저장하지 않은 문서에서도 쓴다.
    pub fn run_all(&mut self, ops: Vec<Operation>) -> Result<Outcome, ScriptError> {
        self.commit_composing();
        let (draft, caret, _) = self.drafted(ops)?;
        let outcome = Outcome {
            caret: Address::at(&draft.document, &caret),
            changed: changed(&draft),
        };
        self.adopt(draft, caret, None);
        self.end_typing();
        Ok(outcome)
    }

    /// 명령들을 차례로 적용한 초안과 마지막 커서, 붙인 이름마다의 주소
    #[allow(clippy::type_complexity)]
    fn drafted(&self, ops: Vec<Operation>) -> Result<(Draft, Position, BTreeMap<String, Option<String>>), ScriptError> {
        let mut draft = Draft::new(self.document());
        let mut naming = Naming::new(self.document());
        let mut caret = self.caret().clone();
        for (index, Operation { command, name, with }) in ops.into_iter().enumerate() {
            let result = find(&command).and_then(|own| naming.apply(own, &mut draft, &caret, name, with));
            caret = result.map_err(|source| ScriptError::Command {
                index: index + 1,
                command,
                source,
            })?;
        }
        let names = naming.addresses(&draft);
        Ok((draft, caret, names))
    }

    /// 스크립트를 실행한다. 되돌리기 한 번으로 묶인다.
    pub fn run_script(&mut self, script: Script) -> Result<ScriptOutcome, ScriptError> {
        match (script.rev, self.revision()) {
            (None, "") => {}
            (None, _) => return Err(ScriptError::NoRevision),
            (Some(_), "") => return Err(ScriptError::NewDocument),
            (Some(rev), now) if rev == now => {}
            (Some(_), now) => return Err(ScriptError::StaleRevision { now: now.to_owned() }),
        }
        // `rev`는 파일의 것이라, 연 뒤에 고친 문서에는 그 주소가 맞지 않는다. 조합 중인 글자도 곧 문서를 고칠 것이다.
        if self.is_modified() || self.composing().is_some() {
            return Err(ScriptError::Unsaved);
        }
        let pages_before = self.pages().iter().len();
        let (draft, caret, names) = self.drafted(script.ops)?;
        let changed = changed(&draft);
        let changed_tables = changed_tables(self.document(), &draft.document, &changed);
        let unknown = vec!["쪽수는 이 엔진의 계산이다. 한컴 편집기에서 실제로 나뉘는 자리는 확인하지 못한다"];
        self.adopt(draft, caret, None);
        let pages_after = self.pages().iter().len();
        Ok(ScriptOutcome {
            pages_before,
            pages_after,
            changed,
            changed_tables,
            names,
            substituted_fonts: self.substituted_fonts(),
            unknown,
        })
    }
}

/// 바뀐 문단에 놓인 표와 바뀐 문단을 품은 표 가운데, 고치기 전의 것과 다른 것. 고치지 않은 표는 두 문서가 나누어 갖는다.
fn changed_tables(before: &Document, after: &Document, changed: &[Address]) -> Vec<ObjectAddress> {
    let old: HashSet<_> = before
        .every_paragraph()
        .flat_map(|(_, own)| own.controls())
        .map(|(_, control)| Arc::as_ptr(control))
        .collect();
    let mut found = vec![];
    for path in changed.iter().filter_map(|own| own.resolve(after).ok()) {
        let around = std::iter::successors(path.owner(), |(owner, _)| owner.path.owner()).map(|(owner, _)| owner);
        found.extend(around);
        let paragraph = after.paragraph(&path);
        found.extend(
            paragraph
                .into_iter()
                .flat_map(|own| own.controls())
                .map(|(offset, _)| Position {
                    path: path.clone(),
                    offset,
                }),
        );
    }
    found.sort();
    found.dedup();
    let is_changed_table = |at: &Position| {
        let paragraph = after.paragraph(&at.path);
        let control = paragraph.and_then(|own| own.controls().find(|(offset, _)| *offset == at.offset));
        control.is_some_and(|(_, own)| own.kind == ControlKind::Table && !old.contains(&Arc::as_ptr(own)))
    };
    let found = found.iter().filter(|at| is_changed_table(at));
    found.filter_map(|at| ObjectAddress::of(after, at)).collect()
}
