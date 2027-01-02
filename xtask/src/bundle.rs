//! `dist/`에 앱 묶음을 만든다. Xcode 없이 Command Line Tools만으로 된다.

use anyhow::{Context, Result, bail};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Command,
    str::FromStr,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

/// 앱이 쓰는 엔진과 `doocom`을 만드는 프로필
#[derive(Clone, Copy)]
enum Profile {
    /// 내보내는 것
    Release,
    /// `release`에 증분만 켠 것. 맥북에서 한 줄을 고치고 다시 만드는 데 22초가 3초가 된다. 증분은 느린 코드를 만들 수 있어 내보내는 것과 속도를 재는 일에는 쓰지 않는다.
    Fast,
}

impl Profile {
    /// 화면 시험이 쓸 것. GitHub에서는 처음부터 빌드하므로 증분이 주는 것이 없다.
    fn for_tests() -> Self {
        match std::env::var_os("CI") {
            Some(_) => Profile::Release,
            None => Profile::Fast,
        }
    }

    /// cargo가 부르는 이름이고 `target` 아래의 폴더 이름
    fn name(self) -> &'static str {
        match self {
            Profile::Release => "release",
            Profile::Fast => "fast",
        }
    }

    fn library(self) -> PathBuf {
        Path::new("target").join(self.name()).join(LIBRARY)
    }
}

const LIBRARY: &str = "libdoocom_ffi.a";
/// 저장해 둔 엔진의 해시가 든 파일
const SUMS: &str = "SHA256SUMS";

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
    let profile = Profile::Release;
    build_engine(profile)?;
    let library = profile.library();
    let package = ["--package-path", "mac", "--configuration", "release"];
    let built = products(&library, "release")?.join("Doocom");
    forget_older(&built, &library)?;
    run(&mut swift_command(&library, "build", &package)?)?;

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
    icons(&contents.join("Resources"))?;
    updater(built.with_file_name("Sparkle.framework"), &contents)?;
    // 설정에서 켜면 앱이 이 폴더를 가리키는 링크를 둔다. 저장소의 플러그인과 같은 글이다.
    fs::create_dir_all(contents.join("Resources/Skills"))?;
    run(Command::new("ditto")
        .arg(Path::new("plugins/doocom/skills").join(&brand.cli_name))
        .arg(contents.join("Resources/Skills").join(&brand.cli_name)))?;
    // 두컴 AI가 띄운 AI는 이것으로 열린 문서에 닿는다.
    let helper = contents.join("Helpers").join(&brand.cli_name);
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

/// 새 판으로 바꾸는 틀을 앱 안에 넣는다. 안의 도구들이 앱이 꺼진 뒤에 앱을 바꾸고 다시 켠다.
fn updater(built: PathBuf, contents: &Path) -> Result<()> {
    let own = contents.join("Frameworks/Sparkle.framework");
    fs::create_dir_all(contents.join("Frameworks"))?;
    // 틀 안의 링크와 확장 속성까지 옮긴다.
    run(Command::new("ditto").arg(built).arg(&own))?;
    // 샌드박스에 든 앱만 쓰는 것이다. 우리 앱은 샌드박스에 들지 않는다.
    fs::remove_file(own.join("XPCServices"))?;
    let version = own.join("Versions/B");
    fs::remove_dir_all(version.join("XPCServices"))?;
    // 뺀 것이 있어 처음의 서명이 맞지 않는다. 안쪽부터 다시 서명한다.
    for inner in [version.join("Autoupdate"), version.join("Updater.app"), own] {
        sign(&inner, None)?;
    }
    Ok(())
}

/// brand.toml에서 읽은 값
pub(crate) struct Brand {
    pub name: String,
    pub cli_name: String,
    /// 꼬리표까지 든 버전
    pub full_version: String,
    pub bundle_id: String,
    /// 사람에게 보이는 버전. 꼬리표가 없다.
    pub version: String,
    /// 새 판인지 견주는 버전. 시험판이 같은 번호의 정식판보다 낮아야 정식판으로 올라간다.
    pub build: String,
    pub repository: String,
    /// 새 판의 목록이 있는 곳. 늘 마지막 릴리스의 것이다.
    feed: String,
    /// 새 판의 서명을 확인할 공개 열쇠
    pub update_key: String,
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
            build: build(&value("version")?),
            repository: value("repository")?,
            feed: format!("{}/releases/latest/download/appcast.xml", value("repository")?),
            update_key: value("update_key")?,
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
            .replace("@build@", &self.build)
            .replace("@feed@", &self.feed)
            .replace("@update_key@", &self.update_key)
            .replace("@hwpx_types@", &types("hwpx", &HWPX_ELSEWHERE))
            .replace("@hwp_types@", &types("hwp", &HWP_ELSEWHERE));
        fs::write(to, info)?;
        run(Command::new("plutil").args(["-lint", "-s"]).arg(to))
    }
}

/// `0.5.0-rc1`을 Apple이 아는 시험판의 꼴 `0.5.0fc1`로. 꼬리표를 떼기만 하면 시험판과 정식판이 같은 버전이 되어, 시험판을 쓰는 사람은 정식판을 받지 못한다.
fn build(version: &str) -> String {
    let Some((number, tag)) = version.split_once('-') else {
        return version.to_owned();
    };
    let stages = [("rc", "fc"), ("beta", "b"), ("alpha", "a")];
    let known = stages.iter().find_map(|(name, own)| {
        let count: u8 = tag.strip_prefix(name)?.parse().ok()?;
        Some(format!("{number}{own}{count}"))
    });
    known.unwrap_or_else(|| format!("{number}d1"))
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
        .arg(Profile::Release.library())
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

/// 앱과 문서의 아이콘. 그림은 앱과 같은 `Logo.swift`가 그린다.
fn icons(to: &Path) -> Result<()> {
    let folder = tempfile::tempdir()?;
    let tool = folder.path().join("icon");
    run(swiftc()
        .args(["mac/Icon/main.swift", "mac/Sources/DesignSystem/Logo.swift"])
        .arg("-o")
        .arg(&tool))?;
    run(Command::new(&tool).arg(folder.path()))?;
    for name in ["AppIcon", "Document"] {
        run(Command::new("iconutil")
            .args(["--convert", "icns", "--output"])
            .arg(to.join(name).with_extension("icns"))
            .arg(folder.path().join(name).with_extension("iconset")))?;
    }
    Ok(())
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
const LONG_SUITES: [&str; 5] = [
    "AssistTests",
    "DialogKeepTests",
    "DialogTests",
    "EditingTests",
    "WanderTests",
];

/// GitHub에서 재서 5초를 넘긴 것들의 초(2026-12-27). 기계 여럿에 비슷하게 나누고 긴 것부터 돌리는 데만 쓰므로 어긋나도 시험을 빠뜨리지 않는다. 여기 없는 것은 `USUAL_SECONDS`로 친다.
const SECONDS: [(&str, u32); 16] = [
    ("AppWindowTests", 13),
    ("ChromeTests", 38),
    ("DialogKeepTests/onlyOne", 94),
    ("DialogKeepTests/untouched", 21),
    ("DialogTests/changesOneThing", 31),
    ("DialogTests/faces", 17),
    ("FieldTests", 11),
    ("FileMenuTests", 10),
    ("HandsTests", 44),
    ("LivePanelTests", 17),
    ("LookTests", 11),
    ("NumberTests", 11),
    ("RecoveryTests", 23),
    ("SavingTests", 14),
    ("SlidingTests", 10),
    ("WindowTests", 9),
];
const USUAL_SECONDS: u32 = 3;

/// 나눈 시험 가운데 이 기계의 몫. `1/2`처럼 적는다.
#[derive(Clone, Copy)]
pub struct Part {
    /// 0부터
    own: usize,
    of: usize,
}

impl FromStr for Part {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let parsed = text
            .split_once('/')
            .and_then(|(own, of)| Some((own.parse::<usize>().ok()?, of.parse::<usize>().ok()?)));
        match parsed {
            Some((own, of)) if (1..=of).contains(&own) => Ok(Part { own: own - 1, of }),
            _ => Err("1/2처럼 적는다".into()),
        }
    }
}

/// 따로 돌릴 것 하나
#[derive(Clone)]
struct Unit {
    /// `DoocomAppTests.묶음`이나 `DoocomAppTests.묶음/함수`
    name: String,
    /// 이 안에 든 시험의 수
    tests: usize,
    seconds: u32,
}

/// 창 없이 도는 화면·입력 시험
///
/// `engine`은 `keep_engine`이 채운 폴더다. 없으면 여기서 엔진을 빌드한다.
///
/// 화면의 시험은 모두 주 스레드에서 돌아 한 프로세스로는 CPU 하나만 쓴다. 한 번 빌드한 뒤 묶음마다 프로세스를 나누어 함께 돌린다. 시험은 저마다의 임시 폴더와 클립보드를 써서 서로 기대지 않는다.
pub fn test(part: Part, engine: Option<&Path>) -> Result<()> {
    let library = match engine {
        Some(folder) if is_whole(folder)? => folder.join(LIBRARY),
        Some(folder) => bail!("{}의 엔진이 온전하지 않다", folder.display()),
        None => {
            let profile = Profile::for_tests();
            build_engine(profile)?;
            profile.library()
        }
    };
    let executable = products(&library, "debug")?.join("DoocomPackageTests.xctest/Contents/MacOS/DoocomPackageTests");
    if engine.is_some() && executable.exists() {
        // 저장해 둔 엔진은 지금 실행 파일보다 먼저 만든 다른 것일 수 있어, 만든 때로는 알 수 없다. 늘 새로 잇는다.
        fs::remove_file(executable)?;
    } else {
        forget_older(&executable, &library)?;
    }
    let mut package = vec!["--package-path".to_owned(), "mac".into()];
    package.extend(testing_framework()?);
    run(swift_command(&library, "build", &package)?.arg("--build-tests"))?;
    // 목록이 잘려 오면 빠진 시험을 아무도 돌리지 않는다. 나누어 돌리는 기계마다 같은 목록을 받았는지도 이것으로 안다. GitHub에서 가끔 끝이 잘려 와서 몇 번 다시 받는다.
    let written = written_tests(Path::new("mac/Tests"))?;
    let mut tries = 0..3;
    let units = loop {
        let units = test_units(&test_list(&library, &package)?);
        let all: usize = units.iter().map(|own| own.tests).sum();
        if all == written {
            break units;
        }
        println!("소스에는 시험이 {written}개인데 목록에는 {all}개다");
        if tries.next().is_none() {
            bail!("시험의 목록을 온전히 받지 못했다");
        }
    };
    let mine = share(units, part.of).swap_remove(part.own);
    let expected: usize = mine.iter().map(|own| own.tests).sum();
    // 저마다 문서와 글꼴을 메모리에 올리므로 CPU를 다 채우지 않는다.
    let workers = std::thread::available_parallelism().map_or(2, |own| own.get().saturating_sub(2).clamp(2, 6));
    let queue = Mutex::new(mine.into_iter());
    let failed = Mutex::new(vec![]);
    let ran = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(unit) = queue.lock().ok().and_then(|mut own| own.next()) {
                    match test_unit(&library, &unit, &package) {
                        Ok(()) => _ = ran.fetch_add(unit.tests, Ordering::Relaxed),
                        Err(error) => {
                            if let Ok(mut failed) = failed.lock() {
                                failed.push(format!("{}: {error:#}", unit.name));
                            }
                        }
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap_or_else(|own| own.into_inner());
    if !failed.is_empty() {
        bail!("화면 시험 실패\n{}", failed.join("\n"));
    }
    let ran = ran.into_inner();
    println!("화면 시험 {}/{}: {ran}개 통과, 모두 {written}개", part.own + 1, part.of);
    if ran != expected {
        bail!("이 기계의 시험은 {expected}개인데 {ran}개만 돌았다");
    }
    Ok(())
}

/// 소스에 적힌 시험의 수
fn written_tests(folder: &Path) -> Result<usize> {
    let mut count = 0;
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            count += written_tests(&path)?;
        } else if path.extension().is_some_and(|own| own == "swift") {
            let text = fs::read_to_string(&path)?;
            let is_test = |line: &&str| {
                // `@MainActor @Test func`처럼 앞에 다른 것이 붙기도 한다.
                let mut words = line.split_whitespace();
                !line.trim_start().starts_with("//") && words.any(|own| own == "@Test" || own.starts_with("@Test("))
            };
            count += text.lines().filter(is_test).count();
        }
    }
    Ok(count)
}

/// 따로 돌릴 것들. `list`는 `swift test list`의 답으로, 한 줄이 `DoocomAppTests.묶음/함수(인자)`다.
fn test_units(list: &str) -> Vec<Unit> {
    let mut units: BTreeMap<String, usize> = BTreeMap::new();
    for line in list.lines().filter(|line| line.starts_with("DoocomAppTests.")) {
        let suite = line.split('/').next().unwrap_or(line);
        let name = match LONG_SUITES.contains(&suite.trim_start_matches("DoocomAppTests.")) {
            true => line.split('(').next().unwrap_or(line),
            false => suite,
        };
        *units.entry(name.to_owned()).or_default() += 1;
    }
    let seconds = |name: &str| {
        let own = name.trim_start_matches("DoocomAppTests.");
        SECONDS
            .iter()
            .find(|(known, _)| *known == own)
            .map_or(USUAL_SECONDS, |(_, seconds)| *seconds)
    };
    units
        .into_iter()
        .map(|(name, tests)| Unit {
            seconds: seconds(&name),
            name,
            tests,
        })
        .collect()
}

/// 걸리는 시간이 비슷하게 `count`로 나눈다. 긴 것부터 그때까지 가장 가벼운 쪽에 담으므로, 저마다 긴 것이 앞에 있어 끝에 혼자 남지 않는다. 같은 목록이면 어느 기계에서나 같게 나뉜다.
fn share(mut units: Vec<Unit>, count: usize) -> Vec<Vec<Unit>> {
    units.sort_by(|a, b| b.seconds.cmp(&a.seconds).then_with(|| a.name.cmp(&b.name)));
    let mut parts = vec![(0, vec![]); count];
    for unit in units {
        if let Some(lightest) = parts.iter_mut().min_by_key(|(seconds, _)| *seconds) {
            lightest.0 += unit.seconds;
            lightest.1.push(unit);
        }
    }
    parts.into_iter().map(|(_, units)| units).collect()
}

/// 시험의 목록. 한 줄이 시험 하나고 `이름(인자)`로 끝난다. GitHub에서 드물게 줄의 뒤가 잘려 와서 없는 이름의 시험을 돌리려다 실패했다. 온전하지 않은 줄이 있으면 다시 받는다.
fn test_list(library: &Path, package: &[String]) -> Result<String> {
    for _ in 0..5 {
        let options = [&["list".to_owned()][..], package, &["--skip-build".into()]].concat();
        let listed = swift_command(library, "test", &options)?.output()?;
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

/// 묶음이나 함수 하나의 시험을 프로세스 하나에서 돌리고, 끝나면 말한 것을 한꺼번에 보인다.
fn test_unit(library: &Path, unit: &Unit, package: &[String]) -> Result<()> {
    // 이름이 다른 이름의 앞부분이어도 섞이지 않게 뒤를 막는다.
    let Unit { name, tests, .. } = unit;
    let filter = format!("^{}[/(]", name.replace('.', "\\."));
    let output = swift_command(library, "test", package)?
        .args(["--skip-build", "--ignore-lock", "--filter", &filter])
        .output()?;
    let said = [output.stdout, output.stderr].concat();
    let said = String::from_utf8_lossy(&said);
    let is_noise = |line: &&str| line.contains(" started.") || line.contains("Test case passing");
    // 시험이 실행 고리를 멈추면 남은 시험을 돌리지 않고도 성공으로 끝난다. 그래서 끝까지 갔다는 줄을 따로 확인한다.
    let ended = said.lines().find(|line| line.contains("Test run with "));
    match (output.status.success(), ended) {
        (true, Some(line)) if line.contains(&format!("Test run with {tests} test")) => {
            // 건너뛴 시험도 통과한 수에 든다. 이 Mac에 맞춤법 검사기가 없을 때처럼 조건이 맞지 않은 것이다. 지키는 것이 줄었으므로 말한다.
            for skipped in said
                .lines()
                .filter(|line| line.contains("Test ") && line.contains(" skipped"))
            {
                println!("{name}: 건너뜀: {}", skipped.trim());
            }
            println!(
                "{name}: {}",
                line.trim_start_matches(|own: char| !own.is_ascii_alphanumeric())
            );
            Ok(())
        }
        (true, Some(line)) => bail!("시험 {tests}개를 돌려야 하는데 다르게 돌았다: {line}"),
        (true, None) => bail!("시험이 끝까지 돌지 않았다"),
        (false, _) => {
            let lines: Vec<&str> = said.lines().filter(|line| !is_noise(line)).collect();
            println!("{name}\n{}", lines.join("\n"));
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

/// 앱이 쓰는 라이브러리와 `doocom`을 만든다. 두컴 AI는 `doocom mcp`로 문서에 닿으므로 앱도, 가짜 AI로 하는 화면 시험도 둘 다 있어야 한다. 따로 빌드하면 함께 쓰는 crate의 기능이 달라져 엔진을 두 번 컴파일하므로 한 명령으로 만든다.
fn build_engine(profile: Profile) -> Result<()> {
    let packages = ["--package", "doocom-ffi", "--package", "doocom-cli"];
    run(Command::new(env!("CARGO"))
        .args(["build", "--locked", "--profile", profile.name()])
        .args(packages))
}

/// 화면 시험이 쓸 엔진과 `doocom`을 `folder`에 둔다. 이미 온전한 한 쌍이 있으면 그대로 두고, 아니면 새로 빌드해 담는다. 폴더에 있던 다른 파일은 건드리지 않는다.
///
/// 폴더가 지금 소스의 것인지는 보지 않는다. 그것은 소스와 도구의 해시를 이름으로 저장하고 꺼내는 `.github/workflows/ci.yml`이 맡는다.
pub fn keep_engine(folder: &Path) -> Result<()> {
    if is_whole(folder)? {
        eprintln!("저장한 엔진을 쓴다: {}", folder.display());
        return Ok(());
    }
    fs::create_dir_all(folder)?;
    let profile = Profile::for_tests();
    build_engine(profile)?;
    for name in kept_files()? {
        fs::copy(profile.library().with_file_name(&name), folder.join(&name))
            .with_context(|| format!("{name}가 없다"))?;
    }
    fs::write(folder.join(SUMS), sums(folder)?)?;
    Ok(())
}

/// 라이브러리와, 앱이 그 옆에서 찾는 `doocom`
fn kept_files() -> Result<[String; 2]> {
    Ok([LIBRARY.to_owned(), Brand::read()?.cli_name])
}

/// 두 파일이 다 있고 담을 때의 해시와 같은가
fn is_whole(folder: &Path) -> Result<bool> {
    let all_here = kept_files()?.iter().all(|name| folder.join(name).is_file());
    Ok(all_here && fs::read(folder.join(SUMS)).is_ok_and(|kept| sums(folder).is_ok_and(|now| kept == now)))
}

fn sums(folder: &Path) -> Result<Vec<u8>> {
    let shown = Command::new("shasum")
        .args(["-a", "256"])
        .args(kept_files()?)
        .current_dir(folder)
        .output()?;
    if !shown.status.success() {
        bail!("해시를 구하지 못했다");
    }
    Ok(shown.stdout)
}

/// SwiftPM이 만든 것을 두는 폴더
fn products(library: &Path, configuration: &str) -> Result<PathBuf> {
    let args = [
        "--package-path",
        "mac",
        "--configuration",
        configuration,
        "--show-bin-path",
    ];
    let shown = swift_command(library, "build", &args)?.output()?;
    if !shown.status.success() {
        bail!(
            "swift build --show-bin-path 실패: {}",
            String::from_utf8_lossy(&shown.stderr)
        );
    }
    Ok(String::from_utf8(shown.stdout)?.trim().into())
}

/// 엔진보다 먼저 만든 실행 파일을 지운다. SwiftPM은 엔진의 라이브러리가 바뀐 것을 몰라, Swift 소스가 그대로면 옛 엔진이 든 실행 파일을 그대로 둔다.
fn forget_older(executable: &Path, library: &Path) -> Result<()> {
    let made = |path: &Path| fs::metadata(path).and_then(|own| own.modified());
    match made(executable) {
        Ok(built) if built < made(library)? => Ok(fs::remove_file(executable)?),
        _ => Ok(()),
    }
}

fn swift_command(library: &Path, action: &str, args: &[impl AsRef<OsStr>]) -> Result<Command> {
    let library = fs::canonicalize(library).with_context(|| format!("{}가 없다", library.display()))?;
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
