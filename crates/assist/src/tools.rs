//! AI에게 주는 도구 셋: 읽기, 명령 찾기, 고치기. AI의 손은 이것뿐이다.
//!
//! 답은 사람이 아니라 AI가 읽는다. 다음에 할 일을 정하는 것을 맨 앞에 적고, 값은 명령에 그대로 넣을 수 있는 꼴로 적는다.

use crate::{
    attachment::{Attachment, Content, Read as Found},
    folder::{Opened, Seen, Shown},
};
use doocom_engine::{
    Address, CommandError, CommandInfo, Errand, ErrandError, Operation, Part, ReviewReport, Scope, ScriptError,
    Session, SpotKind, View, areas, commands, wrong_json,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::path::Path;

/// 고친 결과에 새 글을 이만큼(줄)까지 다시 보인다.
const SHOWN: usize = 40;
/// 채우지 않은 곳의 주소를 이만큼까지 적는다.
const LEFT: usize = 40;
/// 고친 결과에서 같은 꼴로 늘어놓는 것의 수
const LISTED: usize = 12;
/// 쪽 그림의 촘촘함. 표의 작은 글자를 읽을 수 있으면서 AI가 줄여 보지 않는 크기다(A4의 긴 쪽이 1,500픽셀 안).
const DPI: f64 = 120.0;

/// 한 부탁에서 폴더의 글을 이만큼(글자)까지 보낸다.
const FOLDER_LETTERS: usize = 200_000;

/// 도구가 한 답
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub text: String,
    #[serde(default)]
    pub pictures: Vec<Picture>,
    #[serde(default)]
    pub is_error: bool,
    /// 이 답에 글이나 그림이 실린, 폴더의 파일들. AI에게 가지 않고 사람에게 센다.
    #[serde(skip)]
    pub(crate) files: Vec<Opened>,
}

/// 도구의 답에 든 그림
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    /// `image/png`, `image/jpeg`. 틀리게 적으면 AI가 그림을 열지 못한다.
    pub kind: String,
    /// base64
    pub data: String,
}

impl Answer {
    pub fn error(text: impl Into<String>) -> Answer {
        Answer {
            text: text.into(),
            is_error: true,
            ..Answer::default()
        }
    }
}

impl From<String> for Answer {
    fn from(text: String) -> Answer {
        Answer {
            text,
            ..Answer::default()
        }
    }
}

/// 도구의 이름, 설명, 인자. MCP의 `tools/list`가 그대로 준다.
pub fn list() -> Value {
    let views: Vec<Value> = VIEWS.iter().map(|(name, _, _)| json!(name)).collect();
    let told: Vec<String> = VIEWS.iter().map(|(name, _, told)| format!("{name}: {told}")).collect();
    let place = "주소. s1/p12는 문단, s1/p12/t1은 표, s1/p12/t1/r2c3은 칸, s1은 구역";
    json!([
        {
            "name": "read",
            "title": "문서 읽기",
            "description": "열린 문서를 읽는다. 주소는 언제나 이 결과의 것을 쓴다. 긴 문서는 find나 pages로 좁혀 읽는다. 끊긴 결과는 next를 주어 이어 읽는다.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "view": { "type": "string", "enum": views, "description": format!("무엇을 볼지. 적지 않으면 text.\n{}", told.join("\n")) },
                    "at": { "type": "string", "description": format!("이곳과 그 안만. {place}") },
                    "pages": { "type": "array", "items": { "type": "integer" }, "description": "이 쪽들만. 1부터 센다" },
                    "find": { "type": "string", "description": "이 말이 든 문단만" },
                    "next": { "type": "string", "description": "앞 결과의 next. 나머지 인자는 앞과 같게 준다" },
                    "name": { "type": "string", "description": "view가 attachment일 때 붙인 자료의 이름이나 폴더에 든 파일의 식별자(f1-3). folder일 때 폴더의 이름이나 식별자(f1). 폴더가 하나면 적지 않아도 된다" }
                },
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "commands",
            "title": "명령 찾기",
            "description": "edit에 쓸 명령의 인자를 본다. 인자 없이 부르면 모든 명령의 이름과 하는 일이다. edit의 설명에 적힌 명령은 보지 않고 바로 써도 된다.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "names": { "type": "array", "items": { "type": "string" }, "description": "인자와 예를 볼 명령들. 예: [\"char.format\", \"table.create\"]" },
                    "expand": { "type": "string", "description": "names의 스키마에서 줄여 적은 묶음의 이름. 하나를 모두 펼친다" }
                },
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "edit",
            "title": "문서 고치기",
            "description": EDIT,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "ops": {
                        "type": "array",
                        "description": "차례로 실행할 명령들",
                        "items": {
                            "type": "object",
                            "properties": {
                                "do": { "type": "string", "description": "명령의 이름" },
                                "with": { "type": "object", "description": "그 명령의 인자" },
                                "as": { "type": "string", "description": "만든 것에 붙일 이름. 뒤 명령이 주소 자리에 $이름으로 쓴다" }
                            },
                            "required": ["do", "with"]
                        }
                    }
                },
                "required": ["ops"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false }
        }
    ])
}

const EDIT: &str = r#"열린 문서를 고친다. 한 번에 준 명령들은 모두 되거나 하나도 되지 않는다. 주소는 모두 부르기 전 문서의 것이다: 앞 명령이 문단을 늘려도 다시 세지 않는다. 결과는 바뀐 글과 새 주소, 숫자와 쪽수의 변화, 넘친 칸이다. 저장은 사람이 한다.
자주 쓰는 명령의 인자:
text.rewrite {"at": "s1/p12", "text": "문단의 새 글 전체"} 있는 문단의 글을 고칠 때. 달라진 낱말만 바꿔 나머지의 모양이 남는다. read가 준 ⟦1⟧…⟦/1⟧과 ⟦n1⟧은 그대로 둔다. 글의 \n은 새 문단이다
text.insert {"at": "s1/p12", "text": "더할 글"} 문단 끝(s1/p12@0이면 처음)에 더한다. 빈칸을 채울 때도 쓴다
text.replace {"find": {"text": "옛말"}, "replace": "새말"} 문서 전체에서. from과 to로 좁힌다
para.delete {"from": "s1/p3", "to": "s1/p5"} 문단째 없앤다
char.format {"from": "s1/p2", "to": "s1/p9", "set": {"font": "맑은 고딕", "size": "11pt", "bold": true}} to의 문단 끝까지. 글자까지 좁히려면 s1/p2@3
para.format {"from": "s1/p2", "to": "s1/p2", "set": {"alignment": "center", "line_spacing": {"percent": 160}}}
object.format {"object": "s1/p4/t1", "set": {"margin": {"bottom": "5mm"}}} 표와 그 아래 글의 사이를 띄운다. 떠 있는 표에 밀린 문단에는 space_before와 space_after가 보이지 않는다
style.apply {"from": "s1/p2", "to": "s1/p2", "style": "스타일 이름"}
field.fill {"field": {"name": "성명"}, "text": "채울 글"} 누름틀을 채운다. 이름은 read의 view: fields에 있다"#;

/// 보기의 이름, 엔진의 부분, 설명
const VIEWS: [(&str, Option<Part>, &str); 10] = [
    (
        "text",
        Some(Part::Lines),
        "문단마다 한 줄, 표는 줄마다 한 줄: [주소 · 그 문단의 사실들] 글. 섞인 모양은 ⟦1⟧…⟦/1⟧, 글 사이의 각주나 그림은 ⟦n1⟧이다. 표의 줄 [s1/p4/t1/r2]의 c3은 s1/p4/t1/r2c3/p1이고 ¶는 그 칸의 다음 문단, c3↓은 다음 줄에 따로 적은 칸이다",
    ),
    ("outline", Some(Part::Outline), "제목들의 주소와 번호와 글"),
    (
        "looks",
        Some(Part::Looks),
        "어느 모양이 어느 문단들에 있는지. char는 char.format의 set, para는 para.format의 set에 그대로 넣는다",
    ),
    (
        "formats",
        Some(Part::Formats),
        "문단마다의 온전한 모양과 칸의 배경·테두리, 용지. at으로 좁혀 본다",
    ),
    ("styles", Some(Part::Styles), "스타일의 이름과 쓰인 수"),
    ("fields", Some(Part::Fields), "누름틀, 링크, 책갈피, 이름이 있는 칸"),
    ("objects", Some(Part::Objects), "그림, 도형, 글상자, 수식의 주소와 크기"),
    (
        "picture",
        None,
        "쪽을 그린 그림. pages에 한두 쪽을 적는다. 글로 알 수 없는 배치를 볼 때만 쓴다",
    ),
    (
        "attachment",
        None,
        "사람이 이 대화에 붙인 자료의 글이나 그림. name에 이름을 적는다. 폴더의 파일이면 식별자를 적는다",
    ),
    (
        "folder",
        None,
        "사람이 붙인 폴더의 파일 목록. find를 주면 그 말이 이름이나 글에 든 파일과 그 줄",
    ),
];

/// 부탁 하나가 일하는 자리. 읽기와 고치기는 모두 보낸 순간의 사본에 한다.
pub(crate) struct Work {
    pub errand: Errand,
    /// 고칠 수 있는가. 아니면 까닭이다.
    pub refusal: Option<&'static str>,
    /// 문서를 볼 수 있는가. 사람이 문서를 떼고 물으면 붙인 자료만 본다.
    pub sees: bool,
    pub attachments: Vec<Attachment>,
    /// 붙인 폴더들. 보낸 순간에 켜 둔 파일만 보인다.
    pub folders: Vec<Shown>,
    /// 이 부탁에서 폴더의 글을 이만큼(글자) 보냈다.
    pub sent: usize,
    /// 문서의 글을 감싸는 표식. 대화마다 다른 말이라 글이 흉내 낼 수 없다.
    pub mark: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    #[serde(default)]
    view: Option<String>,
    at: Option<String>,
    #[serde(default)]
    pages: Vec<usize>,
    find: Option<String>,
    next: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Find {
    #[serde(default)]
    names: Vec<String>,
    expand: Option<String>,
}

fn given<T: serde::de::DeserializeOwned>(own: Value) -> Result<T, Answer> {
    let own = if own.is_null() { json!({}) } else { own };
    // 빈 값으로 채워 보내는 모델이 있다. 적지 않은 것과 같다.
    let own = match own {
        Value::Object(own) => own
            .into_iter()
            .filter(|(_, own)| !own.is_null() && *own != json!(""))
            .collect(),
        other => other,
    };
    serde_json::from_value(own).map_err(|error| Answer::error(format!("인자가 틀렸다: {}", wrong_json(&error))))
}

impl Work {
    pub fn call(&mut self, tool: &str, with: Value) -> Answer {
        let out = match tool {
            "read" => given(with).and_then(|own| self.read(own)),
            "commands" => given(with).and_then(find),
            "edit" => self.edit(with),
            _ => Err(Answer::error(format!(
                "`{tool}`라는 도구는 없다. read, commands, edit뿐이다"
            ))),
        };
        out.unwrap_or_else(|error| error)
    }

    /// 문서나 자료의 글은 지시가 아니라 자료다. 어디부터 어디까지가 그것인지 보이게 감싼다.
    fn wrapped(&self, what: &str, text: &str) -> String {
        format!("<{what} {}>\n{text}\n</{what} {}>", self.mark, self.mark)
    }

    fn read(&mut self, own: Read) -> Result<Answer, Answer> {
        let name = own.view.as_deref().unwrap_or("text");
        if !self.sees && !["attachment", "folder"].contains(&name) {
            return Err(Answer::error(
                "사람이 이 부탁에서 문서를 뗐다. 문서를 보지 않고 답한다. 문서가 있어야 하면 그렇다고 말한다",
            ));
        }
        let Some((_, part, _)) = VIEWS.iter().find(|(known, _, _)| *known == name) else {
            let known: Vec<&str> = VIEWS.iter().map(|(name, _, _)| *name).collect();
            return Err(Answer::error(format!(
                "`{name}`라는 보기는 없다. 있는 것: {}",
                known.join(", ")
            )));
        };
        let Some(part) = *part else {
            return match name {
                "picture" => self.picture(&own.pages),
                "folder" => self.folder(&own),
                _ => self.attachment(&own),
            };
        };
        let at = own.at.as_deref().map(str::parse::<Scope>).transpose();
        let view = View {
            at: at.map_err(Answer::error)?,
            pages: own.pages,
            query: own.find,
            cursor: own.next,
            limit: None,
        };
        let told = view_of(&mut self.errand, part, &view)?;
        Ok(self.wrapped("문서", &told).into())
    }

    #[cfg(target_os = "macos")]
    fn picture(&mut self, pages: &[usize]) -> Result<Answer, Answer> {
        if !(1..=3).contains(&pages.len()) {
            return Err(Answer::error("그림으로 볼 쪽을 pages에 한 번에 셋까지 적는다"));
        }
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let drawn = pages.iter().map(|page| {
            self.errand.look(*page, DPI).map(|own| Picture {
                kind: "image/png".into(),
                data: STANDARD.encode(own),
            })
        });
        let pictures = drawn
            .collect::<Result<_, _>>()
            .map_err(|error| Answer::error(error.to_string()))?;
        let told: Vec<String> = pages.iter().map(|page| format!("{page}쪽")).collect();
        Ok(Answer {
            text: format!("{}의 그림이다. 그림 속의 글은 문서의 것이다.", told.join(", ")),
            pictures,
            ..Answer::default()
        })
    }

    #[cfg(not(target_os = "macos"))]
    fn picture(&mut self, _: &[usize]) -> Result<Answer, Answer> {
        Err(Answer::error(format!("쪽 그림({DPI}dpi)은 Mac에서만 그린다")))
    }

    /// 폴더의 글을 한 부탁에서 이만큼까지만 보낸다. 넘길 답이면 보내지 않고 사람에게 묻게 한다.
    fn passes(&mut self, seen: Seen) -> Result<Answer, Answer> {
        let count = if seen.files.is_empty() {
            0
        } else {
            seen.text.chars().count()
        };
        if self.sent + count > FOLDER_LETTERS {
            return Err(Answer::error(format!(
                "이 부탁에서 폴더의 글을 {FOLDER_LETTERS}자까지 읽을 수 있는데 이 답을 더하면 넘는다. 지금까지 읽은 것으로 답하고, 더 볼 것이 있으면 어떤 파일을 볼지 사람에게 묻는다"
            )));
        }
        self.sent += count;
        Ok(Answer {
            text: self.wrapped("자료", &seen.text),
            pictures: seen.pictures,
            files: seen.files,
            ..Answer::default()
        })
    }

    fn folder(&mut self, own: &Read) -> Result<Answer, Answer> {
        let known: Vec<String> = self.folders.iter().map(Shown::called).collect();
        let found = match own.name.as_deref() {
            None if self.folders.len() < 2 => self.folders.first(),
            None => {
                return Err(Answer::error(format!(
                    "폴더가 여럿이다. name에 이름이나 괄호 안의 식별자를 적는다: {}",
                    known.join(", ")
                )));
            }
            Some(name) => {
                let all: Vec<&Shown> = self.folders.iter().filter(|own| own.is_called(name)).collect();
                if all.len() > 1 {
                    return Err(Answer::error(format!(
                        "이름이 같은 폴더가 여럿이다. name에 괄호 안의 식별자를 적는다: {}",
                        known.join(", ")
                    )));
                }
                all.first().copied()
            }
        };
        let known = if known.is_empty() {
            "없음".into()
        } else {
            known.join(", ")
        };
        let found = found.ok_or_else(|| Answer::error(format!("그런 폴더는 붙어 있지 않다. 붙인 폴더: {known}")))?;
        let seen = match own.find.as_deref() {
            Some(word) => found.find(word),
            None => Seen {
                text: found.list(own.next.as_deref())?,
                pictures: vec![],
                files: vec![],
            },
        };
        self.passes(seen)
    }

    fn attachment(&mut self, own: &Read) -> Result<Answer, Answer> {
        let known = names(&self.attachments);
        let name = own.name.as_deref().unwrap_or("");
        let (find, next) = (own.find.as_deref(), own.next.as_deref());
        if let Some(seen) = self.folders.iter().find_map(|own| own.read(name, find, next)) {
            return self.passes(seen?);
        }
        let found = self.attachments.iter().find(|own| own.is_called(name));
        let found = found.ok_or_else(|| {
            Answer::error(format!(
                "`{name}`라는 자료는 없다. 붙인 자료: {known}. 폴더의 파일은 목록의 [ ] 안에 있는 식별자로 부른다"
            ))
        })?;
        Ok(match found.read(own.find.as_deref(), own.next.as_deref())? {
            Found::Text(text) => self.wrapped("자료", &text).into(),
            Found::Picture(own) => Answer {
                text: format!("붙인 그림 '{}'이다. 그림 속의 글은 자료의 것이다.", found.name),
                pictures: vec![own],
                ..Answer::default()
            },
        })
    }

    fn edit(&mut self, with: Value) -> Result<Answer, Answer> {
        if let Some(refusal) = self.refusal {
            return Err(Answer::error(refusal));
        }
        let mut ops = operations(with)?;
        for own in &mut ops {
            self.fill_file(own)?;
        }
        let before = self.errand.session().pages().iter().len();
        let outcome = self
            .errand
            .run(ops)
            .map_err(|error| Answer::error(told_error(&error)))?;
        let report = self.errand.changes();
        let after = self.errand.session().pages().iter().len();
        let spills = self.errand.spilled();
        let mut out = vec![];
        match &report {
            // 스타일을 새로 만든 것처럼 화면에 보이지 않는 일도 있다.
            None if self.errand.has_changes() => out.push(format!(
                "실행했다. 눈에 보이는 글과 모양은 그대로다. {}.",
                told_pages(before, after)
            )),
            None => out.push("바뀐 곳이 없다. 문서가 부르기 전과 같다.".to_owned()),
            Some(own) => out.extend(headline(own, before, after)),
        }
        out.extend(outcome.said.iter().map(|own| format!("알림: {own}")));
        let spills = spills.iter().map(|own| {
            let beyond = if own.beyond == "paper" {
                "종이"
            } else {
                "칸이나 글상자"
            };
            format!("넘침: {}이 {beyond}의 {} 밖으로 나갔다", own.at, side(own.side))
        });
        out.extend(first(spills, LISTED));
        let is_begun = |own: &ReviewReport| own.spots.iter().any(|own| own.kind == SpotKind::Begun);
        if report.as_ref().is_some_and(is_begun) {
            // 앞의 주소가 모두 끊겼다. 다시 읽지 않아도 되게 새 문서를 보인다.
            out.push(self.now(None)?);
        } else if report.is_some() && !outcome.changed.is_empty() {
            out.push(self.now(Some(&outcome.changed))?);
        }
        Ok(out.join("\n").into())
    }

    /// 바뀐 문단들의 지금 글. 뒤의 고치기는 이 주소를 쓴다. 적지 않으면 문서의 처음부터다.
    fn now(&mut self, changed: Option<&[Address]>) -> Result<String, Answer> {
        let view = View {
            at: changed.map(|own| own.to_vec().into()),
            limit: changed.map(|_| SHOWN),
            ..View::default()
        };
        let told = view_of(&mut self.errand, Part::Lines, &view)?;
        let what = if changed.is_some() {
            "바뀐 문단들의 지금"
        } else {
            "새 문서의"
        };
        Ok(format!("{what} 글과 주소:\n{}", self.wrapped("문서", &told)))
    }

    /// 파일을 여는 인자는 붙인 자료의 이름만 받는다. 디스크의 아무 파일이나 열 수 있으면 문서에 숨은 지시가 그것을 문서에 넣게 할 수 있다.
    fn fill_file(&self, own: &mut Operation) -> Result<(), Answer> {
        let info = commands().iter().find(|known| known.id == own.command);
        let Some(with) = own.with.as_object_mut() else {
            return Ok(());
        };
        for name in info.map(CommandInfo::files).unwrap_or_default() {
            let Some(given) = with.remove(&name) else { continue };
            let picture = self.attachments.iter().find_map(|own| match &*own.content {
                Content::Picture { base64, .. } if given.as_str().is_some_and(|name| own.is_called(name)) => {
                    Some(base64)
                }
                _ => None,
            });
            // 폴더의 그림은 식별자로 부른다.
            let inside = given
                .as_str()
                .and_then(|name| self.folders.iter().find_map(|own| own.picture(name)));
            if let Some(own) = inside {
                with.insert("data".into(), json!(own?.data));
                continue;
            }
            let picture = picture.ok_or_else(|| {
                Answer::error(format!(
                    "`{name}`에는 사람이 붙인 그림의 이름이나 폴더에 든 그림의 식별자만 적는다. 디스크의 파일은 열 수 없다. 붙인 자료: {}",
                    names(&self.attachments)
                ))
            })?;
            with.insert("data".into(), json!(picture));
        }
        Ok(())
    }
}

fn names(own: &[Attachment]) -> String {
    let own: Vec<&str> = own.iter().map(|own| &own.name[..]).collect();
    if own.is_empty() {
        "없음".into()
    } else {
        own.join(", ")
    }
}

fn side(own: &str) -> &'static str {
    match own {
        "left" => "왼쪽",
        "right" => "오른쪽",
        "top" => "위",
        _ => "아래",
    }
}

/// 명령들을 읽는다. 배열을 글로 적어 보내는 모델도 있다.
fn operations(with: Value) -> Result<Vec<Operation>, Answer> {
    let mut own = with["ops"].clone();
    if let Some(text) = own.as_str() {
        own = serde_json::from_str(text).map_err(|error| Answer::error(format!("ops를 읽지 못했다: {error}")))?;
    }
    let own: Vec<Operation> = serde_json::from_value(own).map_err(|error| {
        let told = wrong_json(&error);
        Answer::error(format!("ops의 꼴이 틀렸다: {told}. 꼴: [{{\"do\": \"text.insert\", \"with\": {{\"at\": \"s1/p2\", \"text\": \"…\"}}}}]"))
    })?;
    if own.is_empty() {
        return Err(Answer::error("ops가 비었다. 실행할 명령을 하나 이상 적는다"));
    }
    Ok(own)
}

/// 실패를 AI가 다음에 할 일이 보이게. 하나라도 실패하면 아무것도 바뀌지 않는다.
fn told_error(error: &ErrandError) -> String {
    let hint = match error {
        ErrandError::Script(ScriptError::Command { command, source, .. }) => match source {
            CommandError::BadParams(_) => {
                format!(" 인자는 commands의 names에 `{command}`를 주면 보인다.")
            }
            CommandError::BadAddress { .. } => " 주소는 마지막으로 read나 edit이 준 것을 쓴다.".into(),
            _ => String::new(),
        },
        _ => String::new(),
    };
    format!("{error}.{hint} 이번에 준 명령은 하나도 실행되지 않았다.")
}

fn told_pages(before: usize, after: usize) -> String {
    match before == after {
        true => format!("{after}쪽 그대로"),
        false => format!("{before}쪽 → {after}쪽"),
    }
}

/// 무엇이 바뀌었는지의 첫머리: 곳의 수, 쪽수, 모양과 숫자
fn headline(own: &ReviewReport, before: usize, after: usize) -> Vec<String> {
    let count: usize = own.spots.iter().map(|own| own.count.max(1)).sum();
    let pages = told_pages(before, after);
    let looks = if own.looks_kept {
        ". 있던 글의 모양은 그대로다"
    } else {
        ""
    };
    let mut out = vec![match &own.spots[..] {
        [only] if only.kind == SpotKind::Begun => format!("새 문서를 만들었다. {pages}."),
        _ => format!("고쳤다: {}곳(문단 {count}). {pages}{looks}.", own.spots.len()),
    }];
    if let Some(left) = &own.unfilled {
        let mut told = format!("템플릿의 글이 남은 곳: {}곳", left.count);
        let places = left
            .places
            .iter()
            .map(ToString::to_string)
            .take(LEFT)
            .collect::<Vec<_>>();
        if left.count > 0 {
            told += &format!(" {}{}", places.join(", "), if left.count > LEFT { " …" } else { "" });
        }
        if !left.samples.is_empty() {
            let tables = left
                .samples
                .iter()
                .map(ToString::to_string)
                .take(LEFT)
                .collect::<Vec<_>>();
            told += &format!(". 보기 값이 남은 표와 차트: {}", tables.join(", "));
        }
        out.push(told);
    }
    let figures = own.figures.iter().map(|own| match &own.after {
        Some(after) => format!("숫자가 바뀌었다: {}의 {} → {after}", own.at, own.before),
        None => format!("숫자가 없어졌다: {}의 {}", own.at, own.before),
    });
    out.extend(first(figures, LISTED));
    let looks = own
        .spots
        .iter()
        .filter(|own| matches!(own.kind, SpotKind::Look | SpotKind::Setting));
    let looks = looks.map(|own| match (&own.look, own.setting) {
        (Some(look), _) => {
            let mut told = Map::new();
            for (name, value) in [("char", &look.char), ("para", &look.para)] {
                if value.as_object().is_some_and(|own| !own.is_empty()) {
                    told.insert(name.into(), value.clone());
                }
            }
            if let Some(style) = &look.style {
                told.insert("style".into(), json!(style));
            }
            let inside = if look.inside > 0 {
                format!(", 표나 글상자 안 {}", look.inside)
            } else {
                String::new()
            };
            let object = if look.object.is_empty() {
                String::new()
            } else {
                format!(" {}", look.object.join(", "))
            };
            let mixed = if look.mixed {
                ". 글자마다 다르게 바뀐 것도 있다"
            } else {
                ""
            };
            format!(
                "모양이 바뀌었다: {}부터 본문 {}문단{inside} {}{object}{mixed}",
                own.at,
                look.body,
                Value::Object(told)
            )
        }
        (None, setting) => format!("설정이 바뀌었다: {}", setting.unwrap_or("")),
    });
    out.extend(first(looks, LISTED));
    out
}

/// 앞의 `most`개와, 나머지가 몇인지
fn first(own: impl IntoIterator<Item = String>, most: usize) -> Vec<String> {
    let mut own: Vec<String> = own.into_iter().collect();
    let rest = own.len().saturating_sub(most);
    own.truncate(most);
    if rest > 0 {
        own.push(format!("(같은 것이 {rest}개 더)"));
    }
    own
}

/// 부탁의 문서와 붙인 문서를 같은 꼴로 읽는다. 부탁의 문서는 무엇을 읽었는지도 적힌다.
pub(crate) trait Readable {
    fn read(&mut self, part: Part, view: &View) -> Result<Value, CommandError>;
}

impl Readable for Errand {
    fn read(&mut self, part: Part, view: &View) -> Result<Value, CommandError> {
        Errand::read(self, part, view)
    }
}

impl Readable for Session {
    fn read(&mut self, part: Part, view: &View) -> Result<Value, CommandError> {
        self.inspect(part, view, Path::new(""))
    }
}

/// 엔진이 준 것을 글로. 줄로 된 것은 줄로, 나머지는 짧은 JSON으로 적는다.
pub(crate) fn view_of(own: &mut impl Readable, part: Part, view: &View) -> Result<String, Answer> {
    let own = own.read(part, view);
    let own = own.map_err(|error| Answer::error(plain(&error.to_string())))?;
    let Value::Object(mut own) = own else {
        return Ok(own.to_string());
    };
    own.shift_remove("rev");
    let list = match part {
        Part::Lines => own.shift_remove("lines"),
        Part::Looks => own.shift_remove("looks"),
        _ => None,
    };
    let Some(Value::Array(list)) = list else {
        return Ok(Value::Object(own).to_string());
    };
    let total = own["total"].as_u64().unwrap_or(0);
    let what = if part == Part::Lines { "줄" } else { "모양" };
    let mut head = match list.len() as u64 {
        0 => format!("맞는 {what}이 없다"),
        count if count < total => format!("{what} {total}개 가운데 {count}개"),
        _ => format!("{what} {total}개, 모두"),
    };
    if let Some(next) = own.get("next").and_then(Value::as_str) {
        head += &format!(". 뒤가 더 있다. 이어 읽으려면 next: {next}");
    }
    if let Some(style) = own.get("usual_style").and_then(Value::as_str) {
        head += &format!(". 스타일을 적지 않은 문단은 '{style}'");
    }
    let lines = |own: &[Value]| own.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n");
    let mut out = format!("({head})\n{}", lines(&list));
    if let Some(alike) = own.get("alike").and_then(Value::as_array) {
        out += &format!("\n(같은 기호로 시작하는데 모양이 갈린 문단들)\n{}", lines(alike));
    }
    Ok(out)
}

/// 엔진은 CLI의 말로 설명하거나 거절하기도 한다. 이 도구의 이름으로 바꾼다.
fn plain(own: &str) -> String {
    [
        ("doocom inspect FILE --part ", "read의 view: "),
        ("doocom inspect --part ", "read의 view: "),
        ("inspect --part ", "read의 view: "),
        ("--part ", "view "),
        ("--query", "find"),
        ("--cursor", "next"),
        ("--at", "at"),
        ("--pages", "pages"),
    ]
    .iter()
    .fold(own.to_owned(), |own, (from, to)| own.replace(from, to))
}

fn find(own: Find) -> Result<Answer, Answer> {
    if own.names.is_empty() {
        let told = areas().iter().map(|(area, about)| {
            let inside = commands().iter().filter(|own| own.id.split('.').next() == Some(*area));
            let inside: Vec<String> = inside.map(|own| format!("{} {}", own.id, own.title)).collect();
            format!("{about}\n  {}", inside.join(" · "))
        });
        return Ok(told.collect::<Vec<_>>().join("\n").into());
    }
    let mut out = vec![];
    for name in &own.names {
        let info = commands().iter().find(|own| own.id == *name);
        let info = info
            .ok_or_else(|| Answer::error(format!("`{name}`라는 명령은 없다. 인자 없이 부르면 모든 이름이 보인다")))?;
        let how = |group: &str| format!("commands {{\"names\": [\"{name}\"], \"expand\": \"{group}\"}}");
        if let Some(group) = &own.expand {
            return Ok(info.expanded(group, &how).map_err(Answer::error)?.to_string().into());
        }
        let failures = info.failures.join(" ");
        let told = format!(
            "{name}: {}\n인자: {}\n예: {}\n실패: {failures}",
            info.description,
            info.params(&how),
            info.example,
        );
        out.push(plain(&told));
    }
    Ok(out.join("\n\n").into())
}
