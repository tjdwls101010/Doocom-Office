use doocom_engine::{Affected, OpenError, SaveError, Session};
use serde_json::{Value, json};
use std::{io::Write, path::Path, process::ExitCode};

/// 실패의 이유와 종료 코드
pub struct Failure {
    kind: &'static str,
    code: u8,
    message: String,
    /// 저장하면 잃는 것들
    lost: Vec<Affected>,
}

impl Failure {
    pub fn run(message: String) -> Self {
        Failure {
            kind: "failed",
            code: 1,
            message,
            lost: vec![],
        }
    }

    /// 앞에 있었던 일을 덧붙인다.
    pub fn after(self, told: &str) -> Self {
        Failure {
            message: format!("{told}: {}", self.message),
            ..self
        }
    }

    pub fn usage(message: String) -> Self {
        Failure {
            kind: "usage",
            code: 2,
            message,
            lost: vec![],
        }
    }

    pub fn refused(message: String) -> Self {
        Failure {
            kind: "save-refused",
            code: 3,
            message,
            lost: vec![],
        }
    }

    /// 앱에 열린 문서에 지금은 할 수 없는 일
    pub fn not_now(message: String) -> Self {
        Failure {
            kind: "refused",
            code: 3,
            message,
            lost: vec![],
        }
    }

    pub fn open(file: &Path, error: &OpenError) -> Self {
        let hint = match error {
            OpenError::Encrypted => ". --password-env나 --password-file로 암호를 준다",
            _ => "",
        };
        let message = format!("{}: {error}{hint}", file.display());
        match error {
            OpenError::Encrypted | OpenError::WrongPassword => Failure {
                kind: "password",
                code: 4,
                message,
                lost: vec![],
            },
            _ => Failure::run(message),
        }
    }

    #[cfg(target_os = "macos")]
    pub fn export(session: &Session, error: &doocom_engine::ExportError) -> Self {
        use doocom_engine::ExportError;
        match error {
            ExportError::Save(error) => Failure::save(session, error),
            ExportError::NoPage(..) => Failure::usage(error.to_string()),
            ExportError::Distribution => Failure::refused(error.to_string()),
            ExportError::Drawing(_) | ExportError::Stopped => Failure::run(error.to_string()),
        }
    }

    /// 저장하면 `lost`를 잃어 저장하지 않았다.
    pub fn would_lose(lost: Vec<Affected>) -> Self {
        let refused = Failure::refused(format!(
            "저장하면 잃는 것이 {}가지 있어 멈췄다. 무엇인지는 lost에 있다. 잃어도 되면 --allow-loss를 붙인다",
            lost.len()
        ));
        Failure { lost, ..refused }
    }

    pub fn save(session: &Session, error: &SaveError) -> Self {
        let hint = match error {
            SaveError::AlreadyExists(_) => ". 덮어쓰려면 --overwrite를 붙인다",
            SaveError::ChangedOutside(_) => ". inspect로 지금 내용과 새 rev를 받아 다시 한다",
            _ => "",
        };
        let message = match error {
            SaveError::WouldLose(lost) => return Failure::would_lose(session.located(lost)),
            SaveError::Verification(reason) => {
                let own = session.located(std::slice::from_ref(reason));
                let own = own.iter().map(|own| match &own.at {
                    Some(at) => format!("{at}: {}", own.what),
                    None => own.what.clone(),
                });
                let own: Vec<String> = own.collect();
                SaveError::Verification(own.join(", ")).to_string()
            }
            _ => format!("{error}{hint}"),
        };
        match error {
            SaveError::Io(_) | SaveError::Verification(_) | SaveError::NoPath => Failure::run(message),
            // 거부한 것이 아니라 저장했고, 남이 쓴 것과 부딪쳤다.
            SaveError::ChangedDuringSave { .. } | SaveError::LostOutside { .. } => Failure {
                kind: "saved-with-conflict",
                ..Failure::refused(message)
            },
            _ => Failure::refused(message),
        }
    }
}

pub fn finish(result: Result<Value, Failure>) -> ExitCode {
    match result {
        Ok(value) => {
            say(&format!("{value:#}\n"));
            ExitCode::SUCCESS
        }
        Err(Failure {
            kind,
            code,
            message,
            lost,
        }) => {
            let mut error = json!({ "error": { "kind": kind, "message": message.trim_end() } });
            if !lost.is_empty() {
                error["error"]["lost"] = json!(lost);
            }
            say(&format!("{error:#}\n"));
            ExitCode::from(code)
        }
    }
}

/// 표준 출력에 적는다. 받는 쪽이 `head`처럼 다 읽지 않고 닫아도 할 일은 끝났으므로 실패가 아니다.
pub fn say(text: &str) {
    let _ = std::io::stdout().lock().write_all(text.as_bytes());
}

/// `run`의 결과에서 바뀐 문단과 다시 쓴 것을 여기까지만 적는다. `--full`이면 모두다.
pub const MOST_CHANGED: usize = 50;
pub const MOST_REWRITTEN: usize = 20;
/// 템플릿에서 남은 곳의 주소. 모두의 수는 `count`에 있다.
pub const MOST_UNFILLED: usize = 40;

/// `run`의 결과에서 바뀐 문단과 남은 곳을 줄인다. `full`이면 그대로 둔다.
pub fn shorten_outcome(value: &mut Value, full: bool) {
    if full {
        return;
    }
    shorten(value, "changed", MOST_CHANGED);
    for name in ["places", "samples"] {
        if let Some(own) = value
            .pointer_mut(&format!("/unfilled/{name}"))
            .and_then(Value::as_array_mut)
        {
            own.truncate(MOST_UNFILLED);
        }
    }
}

/// `value`의 목록 `name`을 `most`개까지 자르고, 잘랐으면 모두 몇인지 `이름_total`에 적는다.
pub fn shorten(value: &mut Value, name: &str, most: usize) {
    let Some(list) = value[name].as_array_mut().filter(|list| list.len() > most) else {
        return;
    };
    let total = list.len();
    list.truncate(most);
    value[format!("{name}_total")] = json!(total);
}

/// 다른 도구의 말로 부른 명령이 여기서는 무엇인가
fn known_as(name: &str) -> Option<&'static str> {
    Some(match name {
        "read" | "show" | "view" | "cat" | "text" | "info" | "open" | "search" | "list" => "inspect",
        "write" | "edit" | "new" | "create" | "set" | "fill" | "update" | "replace" | "apply" | "template"
        | "templates" => "run",
        "draw" | "image" | "png" | "screenshot" | "preview" => "render",
        "export" | "pdf" | "save" => "convert",
        "images" | "pictures" => "extract",
        _ => return None,
    })
}

/// `clap`의 오류를 우리말로. 영어 문장이 아니라 오류의 갈래와 거기 딸린 이름을 본다.
pub fn wrong_argument<'a>(error: &clap::Error, commands: impl Iterator<Item = &'a str>) -> String {
    use clap::error::{ContextKind, ContextValue, ErrorKind};
    let list = |kind| match error.get(kind) {
        Some(ContextValue::String(own)) => vec![own.clone()],
        Some(ContextValue::Strings(own)) => own.clone(),
        _ => vec![],
    };
    let quoted = |own: Vec<String>| own.iter().map(|own| format!("`{own}`")).collect::<Vec<_>>().join(", ");
    let name = quoted(list(ContextKind::InvalidArg));
    let value = list(ContextKind::InvalidValue).join(" ");
    match error.kind() {
        ErrorKind::InvalidValue if value.is_empty() => format!("{name}에 값을 적지 않았다"),
        ErrorKind::InvalidValue => {
            let known = quoted(list(ContextKind::ValidValue));
            format!("{name}에 `{value}`는 쓸 수 없다. 쓸 수 있는 것: {known}")
        }
        ErrorKind::ValueValidation => {
            let reason = std::error::Error::source(error).map(ToString::to_string);
            format!("{name}에 `{value}`는 쓸 수 없다. {}", reason.unwrap_or_default())
        }
        ErrorKind::UnknownArgument => {
            let near = match &name[..] {
                "`-o`" | "`-O`" => "`--out`".into(),
                _ => quoted(list(ContextKind::SuggestedArg)),
            };
            let near = if near.is_empty() {
                near
            } else {
                format!(". 비슷한 것: {near}")
            };
            format!("{name}은 받지 않는 인자다{near}")
        }
        ErrorKind::InvalidSubcommand => {
            let name = list(ContextKind::InvalidSubcommand);
            let near = name.first().and_then(|own| known_as(own));
            let near = near.map_or(String::new(), |own| format!(" 그 일은 `{own}`이 한다."));
            format!(
                "{}라는 명령은 없다.{near} 있는 명령: {}",
                quoted(name),
                commands.collect::<Vec<_>>().join(", ")
            )
        }
        ErrorKind::MissingRequiredArgument => format!("꼭 있어야 하는 인자가 빠졌다: {name}"),
        ErrorKind::ArgumentConflict => match quoted(list(ContextKind::PriorArg)) {
            prior if prior == name || prior.is_empty() => format!("{name}은 한 번만 적는다"),
            prior => {
                let is_new = [&name, &prior].iter().any(|own| own.contains("--new"));
                let hint = if is_new {
                    ". 새 문서는 --new와 함께 --out으로 만들 파일을 적는다"
                } else {
                    ""
                };
                format!("{name}은 {prior}와 함께 쓰지 못한다{hint}")
            }
        },
        _ => {
            let told = error.to_string();
            let told = told.split("\n\nFor more information").next().unwrap_or_default();
            told.trim().to_owned()
        }
    }
}

/// 앞의 `most`개와, 나머지가 몇인지
pub fn first(mut all: Vec<Affected>, most: usize) -> Vec<Affected> {
    let rest = all.len().saturating_sub(most);
    all.truncate(most);
    if rest > 0 {
        let what = format!("그 밖에 {rest}곳. 모두 보려면 --full을 붙인다");
        all.push(Affected { at: None, what });
    }
    all
}

/// 셸에 그대로 붙여 넣을 수 있는 파일 이름
pub fn quoted(file: &Path) -> String {
    let name = file.to_string_lossy();
    let plain = |c: char| c.is_alphanumeric() || "/._-+,=:@".contains(c);
    if !name.is_empty() && name.chars().all(plain) {
        return name.into_owned();
    }
    format!("'{}'", name.replace('\'', r"'\''"))
}

pub fn value(content: impl serde::Serialize) -> Result<Value, Failure> {
    serde_json::to_value(content).map_err(|error| Failure::run(error.to_string()))
}

/// 버전은 brand.toml에만 적는다.
pub fn version() -> &'static str {
    let brand: Option<toml::Table> = include_str!("../../../brand.toml").parse().ok();
    let version = brand
        .as_ref()
        .and_then(|brand| brand.get("version")?.as_str())
        .unwrap_or("?");
    Box::leak(version.to_owned().into_boxed_str())
}
