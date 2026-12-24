use doocom_engine::{OpenError, SaveError};
use serde_json::{Value, json};
use std::{path::Path, process::ExitCode};

/// 실패의 이유와 종료 코드
pub struct Failure {
    kind: &'static str,
    code: u8,
    message: String,
}

impl Failure {
    pub fn run(message: String) -> Self {
        Failure {
            kind: "failed",
            code: 1,
            message,
        }
    }

    pub fn usage(message: String) -> Self {
        Failure {
            kind: "usage",
            code: 2,
            message,
        }
    }

    pub fn refused(message: String) -> Self {
        Failure {
            kind: "save-refused",
            code: 3,
            message,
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
            },
            _ => Failure::run(message),
        }
    }

    #[cfg(target_os = "macos")]
    pub fn export(error: &doocom_engine::ExportError) -> Self {
        use doocom_engine::ExportError;
        match error {
            ExportError::Save(error) => Failure::save(error),
            ExportError::NoPage(..) => Failure::usage(error.to_string()),
            ExportError::Distribution => Failure::refused(error.to_string()),
            ExportError::Drawing(_) => Failure::run(error.to_string()),
        }
    }

    pub fn save(error: &SaveError) -> Self {
        let hint = match error {
            SaveError::AlreadyExists(_) => ". 덮어쓰려면 --overwrite를 붙인다",
            SaveError::ChangedOutside(_) => ". inspect로 지금 내용과 새 rev를 받아 다시 한다",
            SaveError::WouldLose(_) => ". 잃어도 되면 --allow-loss를 붙인다",
            _ => "",
        };
        let message = format!("{error}{hint}");
        match error {
            SaveError::Io(_) | SaveError::Verification(_) | SaveError::NoPath => Failure::run(message),
            _ => Failure::refused(message),
        }
    }
}

pub fn finish(result: Result<Value, Failure>) -> ExitCode {
    match result {
        Ok(value) => {
            println!("{value:#}");
            ExitCode::SUCCESS
        }
        Err(Failure { kind, code, message }) => {
            println!(
                "{:#}",
                json!({ "error": { "kind": kind, "message": message.trim_end() } })
            );
            ExitCode::from(code)
        }
    }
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
