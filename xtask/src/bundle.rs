//! `dist/`에 앱 묶음을 만든다. Xcode 없이 Command Line Tools만으로 된다.

use anyhow::{Context, Result, bail};
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};

const LIBRARY: &str = "target/release/libdoocom_ffi.a";

/// 훑어보기 확장마다의 폴더 이름과, Info.plist가 가리키는 클래스와, 시스템이 그 클래스를 부르는 틀. 틀의 규약만 쓰면 링커가 틀을 빼 버리므로 이름을 말해야 한다.
const EXTENSIONS: [[&str; 3]; 2] = [
    ["Preview", "PreviewController", "QuickLookUI"],
    ["Thumbnail", "ThumbnailProvider", "QuickLookThumbnailing"],
];

/// 다른 앱이 같은 확장자에 붙인 이름. 그 앱이 깔린 Mac에서는 파일의 형식이 이 이름이 되므로, 우리도 이 이름을 연다고 적어야 Finder가 우리 앱과 확장을 부른다. 근거: 한컴 뷰어와 HOP와 LibreOffice가 깔린 Mac의 `lsregister -dump`(2026-12-25).
const HWPX_ELSEWHERE: [&str; 3] = [
    "com.haansoft.hancomofficeviewer.mac.hwpx",
    "com.hancom.hwpx",
    "net.golbin.hop.hwpx",
];
const HWP_ELSEWHERE: [&str; 4] = [
    "com.haansoft.hancomofficeviewer.mac.hwp",
    "com.hancom.hwp",
    "net.golbin.hop.hwp",
    "org.libreoffice.hwp-document",
];

pub fn bundle() -> Result<()> {
    build_library()?;
    let package = ["--package-path", "mac", "--configuration", "release"];
    let built = products("release")?.join("Doocom");
    forget_older(&built)?;
    swift("build", &package)?;

    let brand = Brand::read()?;
    let app = Path::new("dist").join(format!("{}.app", brand.name));
    let contents = app.join("Contents");
    if app.exists() {
        fs::remove_dir_all(&app)?;
    }
    fs::create_dir_all(contents.join("MacOS"))?;
    fs::create_dir_all(contents.join("Resources"))?;
    fs::copy(&built, contents.join("MacOS/Doocom")).with_context(|| format!("{}가 없다", built.display()))?;
    brand.fill("mac/Resources/Info.plist", &contents.join("Info.plist"))?;
    icon(&contents.join("Resources/AppIcon.icns"))?;
    // 두컴 AI가 띄운 AI는 이것으로 열린 문서에 닿는다.
    let helper = contents.join("Helpers").join(&brand.cli_name);
    run(Command::new(env!("CARGO")).args(["build", "--release", "--locked", "--package", "doocom-cli"]))?;
    fs::create_dir_all(contents.join("Helpers"))?;
    fs::copy(Path::new("target/release").join(&brand.cli_name), &helper)?;
    sign(&helper, None)?;
    // 안에 든 것부터 서명해야 바깥의 서명이 그것을 담는다.
    std::thread::scope(|scope| {
        let building = EXTENSIONS.map(|own| {
            let (extension, brand) = (contents.join(format!("PlugIns/{}.appex", own[0])), &brand);
            scope.spawn(move || {
                build_extension(own, &extension, brand)?;
                sign(&extension, Some("mac/QuickLook/Extension.entitlements"))
            })
        });
        building.into_iter().try_for_each(|own| match own.join() {
            Ok(built) => built,
            Err(_) => bail!("확장을 만들다 죽었다"),
        })
    })?;
    sign(&app, None)?;
    run(Command::new("codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(&app))?;
    eprintln!("{}", app.display());
    Ok(())
}

/// brand.toml에서 읽은 값
pub(crate) struct Brand {
    pub name: String,
    pub cli_name: String,
    /// 꼬리표까지 든 버전
    pub full_version: String,
    bundle_id: String,
    version: String,
}

impl Brand {
    pub fn read() -> Result<Self> {
        let brand: toml::Table = fs::read_to_string("brand.toml")?.parse()?;
        let value = |key: &str| {
            let own = brand.get(key).and_then(|v| v.as_str());
            own.map(str::to_owned)
                .with_context(|| format!("brand.toml에 {key}가 없다"))
        };
        Ok(Brand {
            name: value("name")?,
            cli_name: value("cli_name")?,
            full_version: value("version")?,
            bundle_id: value("bundle_id")?,
            // Apple은 숫자 세 개만 받는다. `0.1.0-dev`의 꼬리표는 앱 정보 창이 brand.toml에서 직접 읽어 보여 준다.
            version: value("version")?.split('-').next().unwrap_or_default().to_owned(),
        })
    }

    /// `template`의 `@…@`를 채워 `to`에 쓴다.
    fn fill(&self, template: &str, to: &Path) -> Result<()> {
        let types = |own: &str, others: &[&str]| -> String {
            let own = format!("{}.{own}", self.bundle_id);
            let all = std::iter::once(&own[..]).chain(others.iter().copied());
            all.map(|name| format!("<string>{name}</string>")).collect()
        };
        let info = fs::read_to_string(template)?
            .replace("@name@", &self.name)
            .replace("@bundle_id@", &self.bundle_id)
            .replace("@version@", &self.version)
            .replace("@hwpx_types@", &types("hwpx", &HWPX_ELSEWHERE))
            .replace("@hwp_types@", &types("hwp", &HWP_ELSEWHERE));
        fs::write(to, info)?;
        run(Command::new("plutil").args(["-lint", "-s"]).arg(to))
    }
}

/// 훑어보기 확장 하나. SwiftPM은 `.appex`를 만들지 못해 `swiftc`를 직접 부른다.
///
/// 확장의 시작점은 `main`이 아니라 시스템의 `NSExtensionMain`이고, 이것이 Info.plist에 적힌 이름의 클래스를 찾아 부른다. DoocomKit은 소스째 한 모듈로 컴파일한다.
fn build_extension([name, class, framework]: [&str; 3], extension: &Path, brand: &Brand) -> Result<()> {
    let contents = extension.join("Contents");
    fs::create_dir_all(contents.join("MacOS"))?;
    brand.fill(
        &format!("mac/QuickLook/{name}/Info.plist"),
        &contents.join("Info.plist"),
    )?;
    let executable = contents.join("MacOS").join(name);
    let mut sources = vec![];
    for folder in ["Sources/DoocomKit", "QuickLook/Shared", &format!("QuickLook/{name}")] {
        for entry in fs::read_dir(Path::new("mac").join(folder))? {
            sources.push(entry?.path());
        }
    }
    sources.retain(|path| path.extension().is_some_and(|own| own == "swift"));
    sources.sort();
    run(swiftc()
        .args([
            "-application-extension",
            "-parse-as-library",
            "-module-name",
            &format!("QuickLook{name}"),
        ])
        .args(["-I", "mac/Sources/CDoocom/include"])
        .args(sources)
        .arg(LIBRARY)
        .args(["-framework", framework])
        .args([
            "-Xlinker",
            "-e",
            "-Xlinker",
            "_NSExtensionMain",
            "-Xlinker",
            "-dead_strip",
            "-o",
        ])
        .arg(&executable))?;
    // 이 이름이 없으면 확장은 등록되고도 아무것도 보이지 않는다.
    let symbols = Command::new("nm").arg("-U").arg(&executable).output()?;
    if !String::from_utf8_lossy(&symbols.stdout).contains(&format!("_OBJC_CLASS_$_{class}\n")) {
        bail!("{}에 {class}가 없다", executable.display());
    }
    run(Command::new("strip").args(["-S", "-x"]).arg(&executable))
}

/// 그림은 앱과 같은 `Logo.swift`가 그린다.
fn icon(to: &Path) -> Result<()> {
    let folder = tempfile::tempdir()?;
    let (tool, set) = (folder.path().join("icon"), folder.path().join("AppIcon.iconset"));
    run(swiftc()
        .args(["mac/Icon/main.swift", "mac/Sources/DesignSystem/Logo.swift"])
        .arg("-o")
        .arg(&tool))?;
    run(Command::new(&tool).arg(&set))?;
    run(Command::new("iconutil")
        .args(["--convert", "icns", "--output"])
        .arg(to)
        .arg(&set))
}

/// Package.swift와 같은 언어 판과 최소 버전으로 컴파일한다.
fn swiftc() -> Command {
    let mut command = Command::new("swiftc");
    command.args(["-O", "-wmo", "-swift-version", "6", "-target", "arm64-apple-macosx14.0"]);
    command
}

/// 서명이 없으면 Apple Silicon에서 실행되지 않는다. 임시 서명이고, 정식 서명은 여기서 신원만 바꾸면 된다.
fn sign(target: &Path, entitlements: Option<&str>) -> Result<()> {
    let mut command = Command::new("codesign");
    command.args(["--sign", "-", "--force", "--timestamp=none"]);
    if let Some(entitlements) = entitlements {
        command.args(["--entitlements", entitlements]);
    }
    run(command.arg(target))
}

/// 오래 걸려 함수마다 나누어 돌리는 묶음. 나머지는 묶음째 돌린다.
const LONG_SUITES: [&str; 3] = ["DialogKeepTests", "DialogTests", "WanderTests"];

/// 창 없이 도는 화면·입력 시험
///
/// 화면의 시험은 모두 주 스레드에서 돌아 한 프로세스로는 CPU 하나만 쓴다. 한 번 빌드한 뒤 묶음마다 프로세스를 나누어 함께 돌린다. 시험은 저마다의 임시 폴더와 클립보드를 써서 서로 기대지 않는다.
pub fn test() -> Result<()> {
    build_library()?;
    // 두컴 AI의 시험은 가짜 AI가 진짜 `doocom mcp`로 문서에 닿는다.
    run(Command::new(env!("CARGO")).args(["build", "--release", "--locked", "--package", "doocom-cli"]))?;
    forget_older(&products("debug")?.join("DoocomPackageTests.xctest/Contents/MacOS/DoocomPackageTests"))?;
    let mut package = vec!["--package-path".to_owned(), "mac".into()];
    package.extend(testing_framework()?);
    run(swift_command("build", &package)?.arg("--build-tests"))?;
    let units = test_units(&test_list(&package)?);
    if units.is_empty() {
        bail!("시험이 하나도 없다");
    }
    // 저마다 문서와 글꼴을 메모리에 올리므로 CPU를 다 채우지 않는다.
    let workers = std::thread::available_parallelism().map_or(2, |own| own.get().saturating_sub(2).clamp(2, 6));
    let queue = Mutex::new(units.into_iter());
    let failed = Mutex::new(vec![]);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(unit) = queue.lock().ok().and_then(|mut own| own.next()) {
                    let result = test_unit(&unit, &package);
                    if let (Err(error), Ok(mut failed)) = (result, failed.lock()) {
                        failed.push(format!("{unit}: {error:#}"));
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap_or_else(|own| own.into_inner());
    if !failed.is_empty() {
        bail!("화면 시험 실패\n{}", failed.join("\n"));
    }
    Ok(())
}

/// 따로 돌릴 것들의 이름. `list`는 `swift test list`의 답으로, 한 줄이 `DoocomAppTests.묶음/함수(인자)`다. 긴 묶음을 앞에 두어 끝에 혼자 남지 않게 한다.
fn test_units(list: &str) -> Vec<String> {
    let mut long = BTreeSet::new();
    let mut short = BTreeSet::new();
    for line in list.lines().filter(|line| line.starts_with("DoocomAppTests.")) {
        let suite = line.split('/').next().unwrap_or(line);
        let name = suite.trim_start_matches("DoocomAppTests.");
        match LONG_SUITES.contains(&name) {
            true => long.insert(line.split('(').next().unwrap_or(line).to_owned()),
            false => short.insert(suite.to_owned()),
        };
    }
    long.into_iter().chain(short).collect()
}

/// 시험의 목록. 한 줄이 시험 하나고 `이름(인자)`로 끝난다. GitHub에서 드물게 줄의 뒤가 잘려 와서 없는 이름의 시험을 돌리려다 실패했다. 온전하지 않은 줄이 있으면 다시 받는다.
fn test_list(package: &[String]) -> Result<String> {
    for _ in 0..5 {
        let options = [&["list".to_owned()][..], package, &["--skip-build".into()]].concat();
        let listed = swift_command("test", &options)?.output()?;
        if !listed.status.success() {
            bail!("시험의 목록을 받지 못했다: {}", String::from_utf8_lossy(&listed.stderr));
        }
        let list = String::from_utf8_lossy(&listed.stdout).into_owned();
        let broken = list.lines().find(|own| !own.trim().is_empty() && !own.ends_with(')'));
        match broken {
            Some(line) => println!("시험의 목록이 잘려 다시 받는다: {line}"),
            None => return Ok(list),
        }
    }
    bail!("시험의 목록이 다섯 번 모두 잘려 왔다")
}

/// 이름이 `unit`인 묶음이나 함수의 시험을 프로세스 하나에서 돌리고, 끝나면 말한 것을 한꺼번에 보인다.
fn test_unit(unit: &str, package: &[String]) -> Result<()> {
    // 이름이 다른 이름의 앞부분이어도 섞이지 않게 뒤를 막는다.
    let filter = format!("^{}[/(]", unit.replace('.', "\\."));
    let output = swift_command("test", package)?
        .args(["--skip-build", "--ignore-lock", "--filter", &filter])
        .output()?;
    let said = [output.stdout, output.stderr].concat();
    let said = String::from_utf8_lossy(&said);
    let is_noise = |line: &&str| line.contains(" started.") || line.contains("Test case passing");
    // 시험이 실행 고리를 멈추면 남은 시험을 돌리지 않고도 성공으로 끝난다. 그래서 끝까지 갔다는 줄을 따로 확인한다.
    let ended = said.lines().find(|line| line.contains("Test run with "));
    match (output.status.success(), ended) {
        (true, Some(line)) if !line.contains("with 0 tests") => {
            println!(
                "{unit}: {}",
                line.trim_start_matches(|own: char| !own.is_ascii_alphanumeric())
            );
            Ok(())
        }
        (true, _) => bail!("시험이 끝까지 돌지 않았다"),
        (false, _) => {
            let lines: Vec<&str> = said.lines().filter(|line| !is_noise(line)).collect();
            println!("{unit}\n{}", lines.join("\n"));
            bail!("{}", output.status)
        }
    }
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

/// SwiftPM이 만든 것을 두는 폴더
fn products(configuration: &str) -> Result<PathBuf> {
    let args = [
        "--package-path",
        "mac",
        "--configuration",
        configuration,
        "--show-bin-path",
    ];
    let shown = swift_command("build", &args)?.output()?;
    if !shown.status.success() {
        bail!(
            "swift build --show-bin-path 실패: {}",
            String::from_utf8_lossy(&shown.stderr)
        );
    }
    Ok(String::from_utf8(shown.stdout)?.trim().into())
}

/// 엔진보다 먼저 만든 실행 파일을 지운다. SwiftPM은 엔진의 라이브러리가 바뀐 것을 몰라, Swift 소스가 그대로면 옛 엔진이 든 실행 파일을 그대로 둔다.
fn forget_older(executable: &Path) -> Result<()> {
    let made = |path: &Path| fs::metadata(path).and_then(|own| own.modified());
    match made(executable) {
        Ok(built) if built < made(Path::new(LIBRARY))? => Ok(fs::remove_file(executable)?),
        _ => Ok(()),
    }
}

fn swift(action: &str, args: &[&str]) -> Result<()> {
    run(&mut swift_command(action, args)?)
}

fn swift_command(action: &str, args: &[impl AsRef<OsStr>]) -> Result<Command> {
    let library = fs::canonicalize(LIBRARY).with_context(|| format!("{LIBRARY}가 없다"))?;
    let mut command = Command::new("swift");
    command.arg(action).args(args).env("DOOCOM_LIB", library);
    Ok(command)
}

pub(crate) fn run(command: &mut Command) -> Result<()> {
    let status = command
        .status()
        .with_context(|| format!("{command:?}를 실행하지 못했다"))?;
    if !status.success() {
        bail!("{command:?} 실패 ({status})");
    }
    Ok(())
}
