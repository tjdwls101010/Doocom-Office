//! 진짜 도구 대신 띄울 가짜 도구

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

/// 기록을 그대로 되풀이하는 가짜 도구. 우리가 보낼 차례에는 보낼 때까지 기다린다. 받은 것과 인자와 환경 변수를 옆에 적는다.
pub const REPLAY: &str = r#"echo $$ > "$HERE/own"; printf '%s\n' "$@" > "$HERE/args"; env > "$HERE/env"
while IFS= read -r line <&3; do
  case "$line" in
    '> '*) IFS= read -r got || exit 0; printf '%s\n' "$got" >> "$HERE/sent" ;;
    '< '*) printf '%s\n' "${line#< }" ;;
    '~ '*) sleep "${line#\~ }" ;;
  esac
done 3< "$HERE/record"
"#;

/// 실행할 파일은 다른 프로세스(`cp`)가 쓰게 한다. 여기서 바로 쓰면, 쓰는 동안 다른 시험이 띄운 프로세스가 그 파일을 쓰기로 연 채 물려받아 리눅스가 실행을 거절하기도 한다("Text file busy").
pub fn write_program(path: &Path, script: &str) {
    let draft = path.with_extension("draft");
    fs::write(&draft, format!("#!/bin/bash\n{script}")).unwrap();
    let copied = Command::new("cp").arg(&draft).arg(path).status().unwrap();
    assert!(copied.success());
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

pub fn files(folder: &Path) -> Vec<PathBuf> {
    let own = fs::read_dir(folder).unwrap().map(|own| own.unwrap().path());
    own.flat_map(|own| if own.is_dir() { files(&own) } else { vec![own] })
        .collect()
}
