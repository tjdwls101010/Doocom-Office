//! 도구가 어디 있고 로그인돼 있는가

use crate::Kind;
use serde_json::Value;
use std::{
    ffi::{OsStr, OsString},
    os::unix::{ffi::OsStringExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::channel,
    time::{Duration, Instant},
};

/// 셸의 설정이 느리거나 무엇을 묻고 있으면 기다리지 않는다.
const PATIENCE: Duration = Duration::from_secs(10);
/// 끝난 명령의 남은 말을 기다리는 시간
const REST: Duration = Duration::from_millis(200);
const MARK: &str = "__DOOCOM_PATH__";

/// 도구가 스스로 말하는 로그인 상태. 디스크만 보고 답하므로 만료된 로그인도 됐다고 한다. 진짜 답은 부탁해 봐야 안다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// 요금제의 이름을 아는 연결이면 그것도. 계정의 이메일은 읽지 않는다.
    SignedIn(Option<String>),
    SignedOut,
    /// 답을 듣지 못했다.
    Unknown,
}

/// 로그인 셸의 `PATH`. Finder에서 켠 앱의 `PATH`에는 사용자가 깐 도구가 없다.
pub fn shell_path() -> Option<OsString> {
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
    // 셸이 켜지며 다른 말을 섞어 찍기도 하므로 표식 뒤만 읽는다.
    let script = format!("printf '\\n{MARK}%s\\n' \"$PATH\"");
    let mut command = Command::new(shell);
    command.args(["-i", "-l", "-c", &script]);
    // 셸 꾸러미가 업데이트하겠느냐고 물으며 멈추지 않게 한다.
    command.envs([
        ("DISABLE_AUTO_UPDATE", "true"),
        ("ZSH_DISABLE_COMPFIX", "true"),
        ("TERM", "dumb"),
    ]);
    let said = answer(command)?.1;
    let line = said
        .split(|own| *own == b'\n')
        .rev()
        .find_map(|line| line.strip_prefix(MARK.as_bytes()))?;
    (!line.is_empty()).then(|| OsString::from_vec(line.to_vec()))
}

/// 이 `PATH`에서 찾은 실행 파일
pub fn find(kind: Kind, path: &OsStr) -> Option<PathBuf> {
    let own = std::env::split_paths(path).map(|folder| folder.join(kind.program()));
    own.into_iter().find(|own| is_program(own))
}

fn is_program(own: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    own.metadata()
        .is_ok_and(|own| own.is_file() && own.permissions().mode() & 0o111 != 0)
}

/// 로그인돼 있는지 도구에 묻는다. 몇 초 걸리기도 하므로 주 스레드에서 부르지 않는다.
pub fn status(kind: Kind, program: &Path, path: Option<&OsStr>) -> Status {
    let mut command = Command::new(program);
    match kind {
        Kind::Claude => command.args(["auth", "status", "--json"]),
        Kind::Codex => command.args(["login", "status"]),
        Kind::Antigravity => command.args(["login", "--status"]),
    };
    path.map(|path| command.env("PATH", path));
    let Some((is_success, said)) = answer(command) else {
        return Status::Unknown;
    };
    if kind == Kind::Claude {
        // 로그아웃이면 끝 코드는 1이지만 JSON은 온다.
        let Ok(own) = serde_json::from_slice::<Value>(&said) else {
            return Status::Unknown;
        };
        return match own["loggedIn"].as_bool() {
            Some(true) => Status::SignedIn(own["subscriptionType"].as_str().map(str::to_owned)),
            Some(false) => Status::SignedOut,
            None => Status::Unknown,
        };
    }
    if is_success {
        Status::SignedIn(None)
    } else {
        Status::SignedOut
    }
}

/// 짧은 명령 하나의 성공 여부와 표준 출력. 시간을 넘기면 묶음째 끝내고 없다고 답한다.
fn answer(mut command: Command) -> Option<(bool, Vec<u8>)> {
    let own = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = own.spawn().ok()?;
    let mut output = child.stdout.take()?;
    let (put, heard) = channel();
    std::thread::spawn(move || {
        let mut chunk = [0; 4096];
        while let Ok(count @ 1..) = std::io::Read::read(&mut output, &mut chunk) {
            let _ = put.send(chunk[..count].to_vec());
        }
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            _ if start.elapsed() > PATIENCE => break None,
            _ => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    if let Some(group) = i32::try_from(child.id()).ok().and_then(rustix::process::Pid::from_raw) {
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    }
    let Some(status) = status else {
        let _ = child.wait();
        return None;
    };
    // 셸의 설정이 뒤에서 띄운 것이 출력을 쥐고 있으면 끝이 오지 않는다. 셸이 끝났으면 할 말은 다 했다.
    let mut said = vec![];
    while let Ok(own) = heard.recv_timeout(REST) {
        said.extend(own);
    }
    Some((status.success(), said))
}
