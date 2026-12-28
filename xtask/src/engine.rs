//! 엔진을 쓰는 명령을 `xtask-engine`에 넘긴다. 이 crate가 엔진에 기대면 `mac-test`와 `bundle`이 쓰지도 않을 엔진을 개발용으로 한 번 더 빌드한다.

use anyhow::{Context, Result};
use std::{
    ffi::{OsStr, OsString},
    process::Command,
};

/// `xtask-engine`이 받는 명령. 뜻은 그쪽의 `--help`에 있다.
const COMMANDS: [&str; 8] = [
    "corpus",
    "corpus-list",
    "lines",
    "roundtrip",
    "requests",
    "probe",
    "holdout",
    "corpus-strip",
];

pub fn help() -> String {
    let shown: Vec<&str> = COMMANDS.into_iter().filter(|name| *name != "probe").collect();
    format!(
        "엔진을 쓰는 명령(xtask-engine): {}\n뜻은 `cargo xtask <명령> --help`로 본다.",
        shown.join(", ")
    )
}

pub fn knows(args: &[OsString]) -> bool {
    args.first()
        .is_some_and(|name| COMMANDS.iter().any(|own| OsStr::new(own) == name))
}

/// 끝난 상태까지 그대로 넘긴다. 채점의 합격과 불합격이 종료 코드에 있다.
pub fn run(args: &[OsString]) -> Result<()> {
    let status = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--package", "xtask-engine", "--"])
        .args(args)
        .status()
        .context("cargo를 실행하지 못했다")?;
    std::process::exit(status.code().unwrap_or(1));
}
