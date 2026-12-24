//! `dist/`에 앱 묶음을 만든다. Xcode 없이 Command Line Tools만으로 된다.

use anyhow::{Context, Result, bail};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const LIBRARY: &str = "target/release/libdoocom_ffi.a";

pub fn bundle() -> Result<()> {
    build_library()?;
    let package = ["--package-path", "mac", "--configuration", "release"];
    swift("build", &package)?;
    let shown = Command::new("swift")
        .arg("build")
        .args(package)
        .arg("--show-bin-path")
        .output()?;
    let built = PathBuf::from(String::from_utf8(shown.stdout)?.trim()).join("Doocom");

    let brand: toml::Table = fs::read_to_string("brand.toml")?.parse()?;
    let value = |key: &str| {
        brand
            .get(key)
            .and_then(|v| v.as_str())
            .with_context(|| format!("brand.toml에 {key}가 없다"))
    };
    let app = Path::new("dist").join(format!("{}.app", value("name")?));
    let contents = app.join("Contents");
    if app.exists() {
        fs::remove_dir_all(&app)?;
    }
    fs::create_dir_all(contents.join("MacOS"))?;
    fs::create_dir_all(contents.join("Resources"))?;
    fs::copy(&built, contents.join("MacOS/Doocom")).with_context(|| format!("{}가 없다", built.display()))?;
    // Apple은 숫자 세 개만 받는다. `0.1.0-dev`의 꼬리표는 앱 정보 창이 brand.toml에서 직접 읽어 보여 준다.
    let version = value("version")?.split('-').next().unwrap_or_default().to_owned();
    let info = fs::read_to_string("mac/Resources/Info.plist")?
        .replace("@name@", value("name")?)
        .replace("@bundle_id@", value("bundle_id")?)
        .replace("@version@", &version);
    fs::write(contents.join("Info.plist"), info)?;
    // 서명이 없으면 Apple Silicon에서 실행되지 않는다. 임시 서명이고, 정식 서명은 여기서 신원만 바꾸면 된다.
    run(Command::new("codesign").args(["--sign", "-", "--force"]).arg(&app))?;
    eprintln!("{}", app.display());
    Ok(())
}

/// 창 없이 도는 화면·입력 시험
pub fn test() -> Result<()> {
    build_library()?;
    let mut args = vec!["--package-path".to_owned(), "mac".into()];
    args.extend(testing_framework()?);
    swift("test", &args.iter().map(String::as_str).collect::<Vec<_>>())
}

/// Xcode 없이 명령줄 도구만 있으면 `swift test`가 그 안의 Testing 틀을 스스로 찾지 못한다. 찾을 곳을 컴파일할 때와 실행할 때 모두 알려 준다.
fn testing_framework() -> Result<Vec<String>> {
    let output = Command::new("xcode-select").arg("--print-path").output()?;
    let tools = String::from_utf8(output.stdout)?;
    let tools = Path::new(tools.trim()).join("Library/Developer");
    let frameworks = tools.join("Frameworks");
    if !frameworks.join("Testing.framework").exists() {
        return Ok(vec![]);
    }
    let frameworks = frameworks.display().to_string();
    let libraries = tools.join("usr/lib").display().to_string();
    let compiler = ["-F", &frameworks];
    let linker = ["-F", &frameworks, "-rpath", &frameworks, "-rpath", &libraries];
    let pass = |to: &'static str, args: &[&str]| {
        args.iter()
            .flat_map(move |arg| [to.to_owned(), (*arg).to_owned()])
            .collect::<Vec<_>>()
    };
    Ok([pass("-Xswiftc", &compiler), pass("-Xlinker", &linker)].concat())
}

fn build_library() -> Result<()> {
    run(Command::new(env!("CARGO")).args(["build", "--release", "--locked", "--package", "doocom-ffi"]))
}

fn swift(action: &str, args: &[&str]) -> Result<()> {
    let library = fs::canonicalize(LIBRARY).with_context(|| format!("{LIBRARY}가 없다"))?;
    run(Command::new("swift").arg(action).args(args).env("DOOCOM_LIB", library))
}

fn run(command: &mut Command) -> Result<()> {
    let status = command
        .status()
        .with_context(|| format!("{command:?}를 실행하지 못했다"))?;
    if !status.success() {
        bail!("{command:?} 실패 ({status})");
    }
    Ok(())
}
