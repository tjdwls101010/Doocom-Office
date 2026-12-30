//! 저장해 둔 엔진은 온전할 때만 쓴다. 가짜 파일로 실제 명령을 부르고, 진짜로 빌드하는 길은 GitHub의 검사가 지난다.

#![allow(clippy::unwrap_used)]

use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

/// 두 파일과 그 해시가 든 폴더
fn kept() -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("libdoocom_ffi.a"), "library").unwrap();
    fs::write(folder.path().join("doocom"), "tool").unwrap();
    let sums = Command::new("shasum")
        .args(["-a", "256", "libdoocom_ffi.a", "doocom"])
        .current_dir(&folder)
        .output()
        .unwrap();
    fs::write(folder.path().join("SHA256SUMS"), sums.stdout).unwrap();
    folder
}

fn run(args: &[&str], folder: &Path) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(args)
        .arg(folder)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
        .output()
        .unwrap();
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn 온전하면_다시_빌드하지_않는다() {
    let folder = kept();
    let (ok, said) = run(&["test-engine"], folder.path());
    assert!(ok, "{said}");
    assert!(said.contains("저장한 엔진을 쓴다"), "{said}");
    assert_eq!(
        fs::read_to_string(folder.path().join("libdoocom_ffi.a")).unwrap(),
        "library"
    );
}

#[test]
fn 하나라도_어긋나면_화면_시험을_시작하지_않는다() {
    let broken: [fn(&Path); 4] = [
        |own| fs::write(own.join("doocom"), "other").unwrap(),
        |own| fs::remove_file(own.join("libdoocom_ffi.a")).unwrap(),
        |own| fs::remove_file(own.join("SHA256SUMS")).unwrap(),
        // 하나의 해시만 남은 것도 온전한 한 쌍이 아니다.
        |own| {
            let sums = fs::read_to_string(own.join("SHA256SUMS")).unwrap();
            fs::write(own.join("SHA256SUMS"), sums.lines().next().unwrap()).unwrap();
        },
    ];
    for (index, break_it) in broken.into_iter().enumerate() {
        let folder = kept();
        break_it(folder.path());
        let (ok, said) = run(&["mac-test", "--engine"], folder.path());
        assert!(!ok, "{index}번째로 깨뜨린 것이 통과했다");
        assert!(said.contains("엔진이 온전하지 않다"), "{index}: {said}");
    }
}

/// 이 폴더를 비우고 시작하면, 이름을 잘못 적었을 때 거기 있던 것이 모두 사라진다.
#[test]
fn 폴더에_있던_다른_파일은_지우지_않는다() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("보고서.hwpx"), "report").unwrap();
    // 컴파일러가 없으면 빌드가 바로 끝난다.
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("test-engine")
        .arg(folder.path())
        .env("RUSTC", "/usr/bin/false")
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
        .output()
        .unwrap();
    assert!(!output.status.success());
    let kept = fs::read_to_string(folder.path().join("보고서.hwpx"));
    assert_eq!(kept.unwrap(), "report");
}
