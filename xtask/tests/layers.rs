//! 계획의 입구 규칙을 일부러 어긴 작은 작업 공간을 만들어, 실제 명령이 막는지 본다.

#![allow(clippy::unwrap_used)]

use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

struct Workspace(TempDir);

impl Workspace {
    /// 규칙을 지키는 작업 공간: geom(L0) ← model(L1) ← hwpx(L2)
    fn clean() -> Self {
        let ws = Workspace(tempfile::tempdir().unwrap());
        ws.write(
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n",
        );
        ws.add_crate("geom", &[], "pub mod units;\n");
        ws.write("crates/geom/src/units.rs", "pub struct HwpUnit(pub i32);\n");
        ws.write("crates/geom/api.txt", "struct units::HwpUnit { 0 }\n");
        ws.add_crate("model", &["geom"], "");
        ws.add_crate("hwpx", &["model"], "mod package;\npub use package::Package;\n");
        ws.write(
            "crates/hwpx/src/package.rs",
            "pub struct Package { pub parts: u8, secret: u8 }\nimpl Package { pub fn open() {} fn hidden() {} }\npub struct NotExported;\n",
        );
        ws.write("crates/hwpx/api.txt", "fn Package::open\nstruct Package { parts }\n");
        ws
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn add_crate(&self, name: &str, deps: &[&str], lib: &str) {
        let deps: String = deps
            .iter()
            .map(|d| format!("doocom-{d} = {{ path = \"../{d}\" }}\n"))
            .collect();
        self.write(
            &format!("crates/{name}/Cargo.toml"),
            &format!("[package]\nname = \"doocom-{name}\"\nedition = \"2024\"\n[dependencies]\n{deps}"),
        );
        self.write(&format!("crates/{name}/src/lib.rs"), lib);
        self.write(&format!("crates/{name}/api.txt"), "");
    }

    fn run(&self, command: &str) -> (bool, String) {
        run(self.0.path(), command)
    }

    #[track_caller]
    fn assert_blocked(&self, expected: &[&str]) {
        let (ok, stderr) = self.run("layers");
        assert!(!ok, "어긴 예가 통과했다");
        for part in expected {
            assert!(stderr.contains(part), "`{part}`가 오류에 없다:\n{stderr}");
        }
    }
}

fn run(root: &Path, command: &str) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args([command, "--root"])
        .arg(root)
        .output()
        .unwrap();
    (out.status.success(), String::from_utf8(out.stderr).unwrap())
}

#[test]
fn 규칙을_지키면_통과한다() {
    let (ok, stderr) = Workspace::clean().run("layers");
    assert!(ok, "{stderr}");
}

#[test]
fn 위층을_쓰면_막는다() {
    let ws = Workspace::clean();
    ws.add_crate("layout", &[], "");
    ws.add_crate("model", &["layout"], "");
    ws.assert_blocked(&["model", "layout", "아래층"]);
}

#[test]
fn 같은_층을_쓰면_막는다() {
    let ws = Workspace::clean();
    ws.add_crate("hwp5", &["hwpx"], "");
    ws.assert_blocked(&["hwp5", "hwpx", "아래층"]);
}

#[test]
fn 시험용_의존도_아래로만_간다() {
    let ws = Workspace::clean();
    ws.add_crate("layout", &[], "");
    ws.write(
        "crates/model/Cargo.toml",
        "[package]\nname = \"doocom-model\"\nedition = \"2024\"\n[dev-dependencies]\ndoocom-layout = { path = \"../layout\" }\n",
    );
    ws.assert_blocked(&["model", "layout"]);
}

#[test]
fn 표에_없는_crate를_막는다() {
    let ws = Workspace::clean();
    ws.add_crate("mystery", &[], "");
    ws.assert_blocked(&["mystery", "layers.rs"]);
}

#[test]
fn 공용_어휘가_아닌_crate의_pub_mod를_막는다() {
    let ws = Workspace::clean();
    ws.write(
        "crates/hwpx/src/lib.rs",
        "pub mod package;\npub use package::Package;\n",
    );
    ws.assert_blocked(&["hwpx", "pub mod package"]);
}

#[test]
fn 모듈을_다시_내보내는_우회를_막는다() {
    let ws = Workspace::clean();
    ws.write(
        "crates/hwpx/src/lib.rs",
        "mod package;\npub use package::Package;\npub use package as inner;\n",
    );
    ws.assert_blocked(&["hwpx", "inner"]);
}

#[test]
fn 이름이_드러나지_않는_glob을_막는다() {
    let ws = Workspace::clean();
    ws.write("crates/hwpx/src/lib.rs", "mod package;\npub use package::*;\n");
    ws.assert_blocked(&["hwpx", "glob"]);
}

#[test]
fn doc_hidden을_막는다() {
    let ws = Workspace::clean();
    ws.write(
        "crates/hwpx/src/package.rs",
        "pub struct Package { pub parts: u8 }\nimpl Package { pub fn open() {}\n #[doc(hidden)] pub fn peek() {} }\n",
    );
    ws.assert_blocked(&["hwpx", "doc(hidden)"]);
}

#[test]
fn src_안의_시험을_막는다() {
    let ws = Workspace::clean();
    ws.write(
        "crates/hwpx/src/package.rs",
        "pub struct Package { pub parts: u8 }\nimpl Package { pub fn open() {} }\n#[cfg(test)]\nmod tests {}\n",
    );
    ws.assert_blocked(&["hwpx", "package.rs", "tests/"]);
}

#[test]
fn 입구가_넓어지면_막고_api로_갱신한다() {
    let ws = Workspace::clean();
    ws.write("crates/hwpx/src/lib.rs", "mod package;\npub use package::{NotExported, Package};\npub use doocom_model as m;\npub const LIMIT: u8 = 1;\n");
    ws.assert_blocked(&[
        "hwpx",
        "+ struct NotExported",
        "+ const LIMIT",
        "+ use doocom_model as m",
        "cargo xtask api",
    ]);
    let (ok, stderr) = ws.run("api");
    assert!(ok, "{stderr}");
    let (ok, stderr) = ws.run("layers");
    assert!(ok, "{stderr}");
}

#[test]
fn 화면이_c_함수를_직접_부르면_막는다() {
    let ws = Workspace::clean();
    ws.write("mac/Sources/DoocomKit/Engine.swift", "import CDoocom\n");
    let (ok, stderr) = ws.run("layers");
    assert!(ok, "{stderr}");
    ws.write(
        "mac/Sources/DoocomApp/Canvas/PageView.swift",
        "import AppKit\n@testable import CDoocom\n",
    );
    ws.assert_blocked(&["PageView.swift", "DoocomKit"]);
}
