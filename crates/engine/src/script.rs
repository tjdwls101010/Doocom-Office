use crate::{
    address::{Address, ObjectAddress},
    cmd::start::Start,
    edit::Draft,
    inspect::{SubstitutedFont, Whereabouts},
    names::{MergedCell, Naming},
    queries::page_of,
    registry::{Command, CommandError, Outcome, find},
    session::{Session, changed},
    templates::Unfilled,
};
use doocom_model::{
    document::Document, paragraph::ControlKind, position::Position, protection::Protection, source_token::SourceToken,
    step::Step,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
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

#[derive(Clone, Debug, Deserialize, JsonSchema)]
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
            let Ok(command) = find(&operation.command) else {
                continue;
            };
            for name in command.files() {
                if let Some(file) = operation.with.get_mut(&name)
                    && let Some(path) = file.as_str()
                {
                    *file = Value::from(folder.join(path).to_string_lossy());
                }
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
    #[error("배포용 문서라 고칠 수 없다. 들여다보고 그리는 것만 된다")]
    Distribution,
    #[error("{source}")]
    Refused { source: CommandError },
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
    /// 명령들이 한 말: 몇 곳을 바꿨는지처럼 주소로는 알기 어려운 것. 없으면 적지 않는다.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub said: Vec<String>,
    /// 새로 생기거나, 틀이나 칸의 글이 바뀐 표
    pub changed_tables: Vec<ObjectAddress>,
    /// `as`로 붙인 이름마다, 만든 것의 저장한 파일에서의 주소. 여러 문단이면 첫 문단이고, 뒤 명령이 지웠으면 `null`이다.
    pub names: BTreeMap<String, Option<String>>,
    /// 있던 문단, 표, 그림 가운데 시작하는 쪽이 달라진 첫 것. 없으면 적지 않는다.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_moved: Option<PageMove>,
    /// 합친 칸에 가려진 자리로 부른 칸들. 없으면 적지 않는다.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub merged_cells: Vec<MergedCell>,
    /// 이 컴퓨터에 없어 다른 것으로 그리는 글꼴. 문서에 적힌 이름은 그대로다. 있던 문서면 고치기 전에는 없던 것만이다. 나머지는 요약이 이미 말했다.
    pub substituted_fonts: Vec<SubstitutedFont>,
    /// 템플릿에서 온 문서에 아직 남은 안내 문장, 빈 누름틀, 보기 그대로인 표. 없으면 적지 않는다.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unfilled: Option<Unfilled>,
    /// 이 결과로는 알 수 없는 것
    pub unknown: Vec<&'static str>,
}

/// 문단이나 표가 시작하는 쪽이 달라진 것
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PageMove {
    /// 고친 문서에서의 주소
    pub at: String,
    pub page_before: usize,
    pub page_after: usize,
}

/// 명령들을 차례로 적용한 것
struct Drafted {
    draft: Draft,
    caret: Position,
    /// 붙인 이름마다의 주소
    names: BTreeMap<String, Option<String>>,
    merged_cells: Vec<MergedCell>,
}

impl Session {
    /// 여러 명령을 되돌리기 한 번으로 실행한다. 하나라도 실패하면 아무것도 바뀌지 않는다. 주소는 모두 부르기 전의 것이고, 저장하지 않은 문서에서도 쓴다. `name`은 되돌리기가 말할 이름이고, 적지 않으면 첫 명령의 이름이다.
    pub fn run_all(&mut self, ops: Vec<Operation>, name: Option<&str>) -> Result<Outcome, ScriptError> {
        Ok(self.run_stepped(ops, name)?.0)
    }

    /// `run_all`과 같고, 명령들이 남긴 걸음도 준다.
    pub(crate) fn run_stepped(
        &mut self,
        ops: Vec<Operation>,
        name: Option<&str>,
    ) -> Result<(Outcome, Vec<Step>), ScriptError> {
        self.refuse_trying().map_err(|source| ScriptError::Refused { source })?;
        self.commit_composing();
        let name = name.unwrap_or_else(|| title_of(&ops)).to_owned();
        let Drafted { draft, caret, .. } = self.drafted(ops)?;
        let outcome = Outcome {
            caret: Address::at(&draft.document, &caret),
            changed: changed(&draft),
            said: draft.said.clone(),
        };
        let steps = draft.steps.clone();
        self.adopt(&name, draft, caret, None);
        self.end_typing();
        Ok((outcome, steps))
    }

    /// 명령들을 입힌 모습으로 바꾼다. 기록하지 않는다.
    pub(crate) fn show(&mut self, ops: Vec<Operation>) -> Result<Outcome, ScriptError> {
        let Drafted { draft, caret, .. } = self.drafted(ops)?;
        let outcome = Outcome {
            caret: Address::at(&draft.document, &caret),
            changed: changed(&draft),
            said: draft.said.clone(),
        };
        if draft.document != *self.document() {
            self.wear(draft, caret);
        }
        Ok(outcome)
    }

    /// 명령들을 입힌 초안. 문서는 그대로다.
    fn drafted(&mut self, ops: Vec<Operation>) -> Result<Drafted, ScriptError> {
        let (document, caret, mut lay) = self.workbench();
        let mut draft = Draft::new(document);
        let mut naming = Naming::new(document);
        let mut caret = caret.clone();
        // 이 명령은 문서를 통째로 바꾼다. 다른 명령의 주소는 부르기 전 문서의 것이라 가리킬 곳이 없다.
        let count = ops.len();
        if let Some(index) = ops
            .iter()
            .position(|own| own.command == Start::ID)
            .filter(|_| count > 1)
        {
            return Err(ScriptError::Command {
                index: index + 1,
                command: Start::ID.into(),
                source: CommandError::Refused(
                    "이 명령은 홀로 실행한다. 문서가 통째로 바뀌어 함께 적은 주소가 가리킬 곳이 없다. 먼저 이것만 실행하고, 바뀐 문서를 읽어 그 주소로 나머지를 실행한다".into(),
                ),
            });
        }
        for (index, Operation { command, name, with }) in ops.into_iter().enumerate() {
            let result = find(&command).and_then(|own| naming.apply(own, &mut draft, &caret, &mut lay, name, with));
            caret = result.map_err(|source| ScriptError::Command {
                index: index + 1,
                command,
                source,
            })?;
        }
        Ok(Drafted {
            names: naming.addresses(&draft),
            merged_cells: naming.merged_cells,
            draft,
            caret,
        })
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
        if self.is_modified() || self.composing().is_some() || self.is_trying() {
            return Err(ScriptError::Unsaved);
        }
        if matches!(self.document().protection, Protection::Distribution { .. }) {
            return Err(ScriptError::Distribution);
        }
        let pages_before = self.pages().iter().len();
        let known_fonts = match self.revision() {
            "" => vec![],
            _ => self.substituted_fonts(),
        };
        let starts = self.first_pages();
        let name;
        let Drafted {
            draft,
            caret,
            names,
            merged_cells,
        } = {
            name = title_of(&script.ops);
            self.drafted(script.ops)?
        };
        let changed = changed(&draft);
        let changed_tables = changed_tables(self.document(), &draft.document, &changed);
        let unknown = vec!["쪽수는 이 엔진의 계산이다. 한컴 편집기에서 실제로 나뉘는 자리는 확인하지 못한다"];
        let said = draft.said.clone();
        self.adopt(name, draft, caret, None);
        let pages_after = self.pages().iter().len();
        let mut substituted_fonts = self.substituted_fonts();
        substituted_fonts.retain(|own| !known_fonts.contains(own));
        Ok(ScriptOutcome {
            pages_before,
            pages_after,
            changed,
            said,
            changed_tables,
            names,
            first_moved: self.first_moved(starts),
            merged_cells,
            substituted_fonts,
            unfilled: self.unfilled().map(Unfilled::brief),
            unknown,
        })
    }

    /// 파일에서 온 본문의 문단과 거기 놓인 표와 그림마다 시작하는 쪽. 문서에 나오는 차례다.
    fn first_pages(&mut self) -> Vec<(Origin, usize)> {
        let starts = self.page_starts();
        let places = Whereabouts::of(self.pages());
        let mut out = vec![];
        for (path, own) in self.document().paragraphs() {
            let page = page_of(&starts, &path, own.text_start());
            out.extend(
                own.source
                    .zip(page)
                    .map(|(token, page)| (Origin::Paragraph(token), page)),
            );
            // 글자처럼 취급하는 표는 문단이 앞쪽에 남은 채 다음 쪽으로 넘어가기도 한다.
            for (offset, control) in own.controls().filter(|(_, own)| own.kind.is_object()) {
                let path = path.clone();
                let page = places.of_object(&Position { path, offset }).first().copied();
                out.extend(
                    control
                        .source
                        .zip(page)
                        .map(|(token, page)| (Origin::Object(token), page)),
                );
            }
        }
        out
    }

    /// `before`와 시작하는 쪽이 달라진 첫 문단이나 표. 새로 넣은 것은 견줄 것이 없다.
    fn first_moved(&mut self, before: Vec<(Origin, usize)>) -> Option<PageMove> {
        let mut before: HashMap<Origin, usize> = before.into_iter().collect();
        // 문단을 나누면 뒷문단에도 같은 이름표가 남을 수 있다. 있던 문단은 앞의 것이라 한 번 견준 것은 뺀다.
        let mut now = self.first_pages().into_iter();
        let (origin, page_before, page_after) = now.find_map(|(origin, after)| {
            let page = before.remove(&origin)?;
            (page != after).then_some((origin, page, after))
        })?;
        let document = self.document();
        let at = document.paragraphs().find_map(|(path, own)| match origin {
            Origin::Paragraph(token) => (own.source == Some(token)).then(|| Address::of(document, &path).to_string()),
            Origin::Object(token) => {
                let (offset, _) = own.controls().find(|(_, own)| own.source == Some(token))?;
                Some(ObjectAddress::of(document, &Position { path, offset })?.to_string())
            }
        })?;
        Some(PageMove {
            at,
            page_before,
            page_after,
        })
    }
}

/// 묶음의 이름: 첫 명령의 제목
fn title_of(ops: &[Operation]) -> &'static str {
    ops.first()
        .and_then(|own| find(&own.command).ok())
        .map_or("편집", |own| own.title)
}

/// 연 파일에 있던 것 하나
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Origin {
    Paragraph(SourceToken),
    Object(SourceToken),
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
