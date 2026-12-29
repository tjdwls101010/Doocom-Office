//! 릴리스에 올릴 파일을 만든다: 앱의 dmg, CLI의 압축 파일, 해시.

use crate::{
    bundle::{Brand, bundle, run},
    feed,
};
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// 실행 파일에 실려 나가는 것의 뿌리. 여기서 시험용과 빌드용을 빼고 따라간다.
const SHIPPED: [&str; 2] = ["doocom-ffi", "doocom-cli"];
const TARGET: &str = "aarch64-apple-darwin";

pub fn package(news: Option<&Path>, account: &str, out: &Path) -> Result<()> {
    let brand = Brand::read()?;
    // 열쇠가 없거나 바뀐 점이 틀렸으면 몇 분을 빌드하기 전에 안다.
    let signer = news.map(|news| feed::Signer::new(news, account, &brand)).transpose()?;
    // 시험용은 태그를 단 커밋에서 버전만 올려 만들기도 한다.
    if out == Path::new("dist") {
        check_tag(&brand.full_version)?;
    }
    bundle()?;
    fs::create_dir_all(out)?;

    let folder = tempfile::tempdir()?;
    let name = format!("{}-{}-arm64", brand.name.replace(' ', "-"), brand.full_version);
    let licenses = licenses()?;
    let dmg = out.join(format!("{name}.dmg"));
    app_image(&brand, folder.path(), &licenses, &dmg)?;
    let archive = out.join(format!("{}-{}-arm64.tar.gz", brand.cli_name, brand.full_version));
    cli_archive(&brand, folder.path(), &licenses, &archive)?;
    check_image(&brand, folder.path(), &dmg)?;

    let feed = out.join("appcast.xml");
    if feed.exists() {
        fs::remove_file(&feed)?;
    }
    if let Some(signer) = signer {
        signer.write(&brand, &dmg, &feed)?;
        check_feed(&dmg, &feed, None)?;
    }

    let names = [&dmg, &archive].map(|path| path.file_name().unwrap_or_default().to_owned());
    let sums = Command::new("shasum")
        .args(["-a", "256"])
        .args(names)
        .current_dir(out)
        .output()?;
    if !sums.status.success() {
        bail!("해시를 구하지 못했다");
    }
    fs::write(out.join("SHA256SUMS.txt"), &sums.stdout)?;
    eprint!("{}", String::from_utf8_lossy(&sums.stdout));
    Ok(())
}

/// 이미 만든 dmg의 목록만 다시 만든다. dmg는 건드리지 않는다.
pub fn relist(dmg: &Path, news: &Path, account: &str) -> Result<()> {
    let brand = Brand::read()?;
    let feed = dmg.with_file_name("appcast.xml");
    feed::Signer::new(news, account, &brand)?.write(&brand, dmg, &feed)?;
    check_feed(dmg, &feed, None)
}

/// 지금 커밋에 버전 태그가 있으면 brand.toml의 버전과 같아야 한다. 태그 없이 만드는 것은 시험용이라 막지 않는다.
fn check_tag(version: &str) -> Result<()> {
    let tags = Command::new("git")
        .args(["tag", "--points-at", "HEAD", "--list", "v*"])
        .output()?;
    let tags = String::from_utf8(tags.stdout)?;
    let mut tags = tags.lines().peekable();
    let expected = format!("v{version}");
    if tags.peek().is_none() {
        eprintln!("이 커밋에 버전 태그가 없다. 올릴 파일이면 {expected} 태그를 단 뒤 다시 만든다");
    } else if !tags.any(|tag| tag == expected) {
        bail!("태그가 brand.toml의 버전과 다르다. 있어야 할 태그: {expected}");
    }
    Ok(())
}

fn app_image(brand: &Brand, folder: &Path, licenses: &str, dmg: &Path) -> Result<()> {
    let stage = folder.join("image");
    fs::create_dir(&stage)?;
    // 서명과 확장 속성까지 옮긴다.
    let app = format!("{}.app", brand.name);
    run(Command::new("ditto")
        .arg(Path::new("dist").join(&app))
        .arg(stage.join(&app)))?;
    #[cfg(unix)]
    std::os::unix::fs::symlink("/Applications", stage.join("Applications"))?;
    fs::write(stage.join("처음 여는 방법.txt"), opening(&brand.name))?;
    fs::write(stage.join("라이선스.txt"), licenses)?;
    run(Command::new("hdiutil")
        .args(["create", "-quiet", "-ov", "-format", "UDZO", "-fs", "HFS+", "-volname"])
        .arg(&brand.name)
        .arg("-srcfolder")
        .arg(&stage)
        .arg(dmg))
}

/// 공증하지 않은 앱을 macOS가 막을 때 여는 길
fn opening(name: &str) -> String {
    format!(
        "{name}를 처음 여는 방법\n\n이 앱은 Apple의 공증을 받지 않아 macOS가 처음 한 번 막습니다.\n\n1. {name}를 Applications 폴더로 끌어다 놓습니다.\n2. 두 번 눌러 엽니다. 열 수 없다는 창이 나오면 닫습니다.\n3. 시스템 설정 › 개인정보 보호 및 보안을 열고 아래로 내려, {name} 옆의 \"그래도 열기\"를 누릅니다.\n4. 다시 묻는 창에서 \"그래도 열기\"를 누르고 암호나 Touch ID로 확인합니다.\n\n다음부터는 그냥 열립니다. macOS 14에서는 앱을 오른쪽 단추로 눌러 \"열기\"를 골라도 됩니다.\n\n한글 문서를 두 번 눌렀을 때 다른 앱이 열리면\n\n{name}의 설정 › 일반에서 \"두컴으로 열기\"를 누릅니다. 그래도 다른 앱이 열리는 파일이 있으면 Finder에서 그 파일을 고르고 파일 › 정보 가져오기 › 다음으로 열기에서 {name}를 고른 뒤 \"모두 변경\"을 누릅니다.\n"
    )
}

fn cli_archive(brand: &Brand, folder: &Path, licenses: &str, archive: &Path) -> Result<()> {
    let inside = format!("{}-{}", brand.cli_name, brand.full_version);
    let stage = folder.join(&inside);
    fs::create_dir(&stage)?;
    let tool = stage.join(&brand.cli_name);
    fs::copy(Path::new("target/release").join(&brand.cli_name), &tool)?;
    run(Command::new("strip").args(["-S", "-x"]).arg(&tool))?;
    // 줄인 파일은 서명이 깨져 Apple Silicon에서 실행되지 않는다.
    run(Command::new("codesign").args(["--sign", "-", "--force"]).arg(&tool))?;
    fs::write(stage.join("라이선스.txt"), licenses)?;
    run(Command::new("tar")
        .args(["-czf"])
        .arg(archive)
        .arg("-C")
        .arg(folder)
        .arg(&inside)
        // 다른 시스템에서 풀 때 `._` 파일이 생기지 않게 한다.
        .env("COPYFILE_DISABLE", "1"))
}

/// 만든 것을 사용자처럼 열어 본다.
fn check_image(brand: &Brand, folder: &Path, dmg: &Path) -> Result<()> {
    on_image(folder, dmg, |mounted| {
        run(Command::new("codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(mounted.join(format!("{}.app", brand.name))))
    })
}

/// dmg 안의 앱이 이 목록과 dmg를 받아들일지 그 앱의 열쇠로 본다.
pub fn check_feed(dmg: &Path, feed: &Path, by: Option<&Path>) -> Result<()> {
    let brand = Brand::read()?;
    let folder = tempfile::tempdir()?;
    on_image(folder.path(), dmg, |mounted| {
        let is_app = |path: &PathBuf| path.extension().is_some_and(|own| own == "app");
        let mut inside = fs::read_dir(mounted)?.filter_map(|own| Some(own.ok()?.path()));
        let app = inside.find(is_app).context("dmg에 앱이 없다")?;
        for by in [Some(&*app), by].into_iter().flatten() {
            feed::check(&app, by, dmg, feed, &brand)?;
        }
        Ok(())
    })
}

/// dmg를 열어 두고 일을 하고, 끝나면 닫는다.
fn on_image(folder: &Path, dmg: &Path, work: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let mount = folder.join("mounted");
    run(Command::new("hdiutil")
        .args(["attach", "-quiet", "-nobrowse", "-readonly", "-mountpoint"])
        .arg(&mount)
        .arg(dmg))?;
    let done = work(&mount);
    run(Command::new("hdiutil").args(["detach", "-quiet"]).arg(&mount))?;
    done
}

/// 우리 것과, 실행 파일에 함께 실리는 라이브러리들의 라이선스 전문
fn licenses() -> Result<String> {
    let mut out = String::new();
    for file in ["NOTICE", "LICENSE-MIT", "LICENSE-APACHE"] {
        writeln!(out, "{}\n\n{}\n", fs::read_to_string(file)?.trim(), "=".repeat(80))?;
    }
    writeln!(out, "아래는 함께 실린 라이브러리들입니다.\n")?;
    // 같은 글이 수십 번 되풀이되므로 글마다 한 번만 적고 이름을 모은다.
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for own in shipped()? {
        let files = license_files(&own.folder)?;
        if files.is_empty() {
            let note = format!("라이선스 전문이 꾸러미에 없습니다. 저장소: {}", own.repository);
            texts.entry(note).or_default().push(own.title);
            continue;
        }
        for file in files {
            let text = fs::read(&file)?;
            let text = String::from_utf8_lossy(&text).trim().to_owned();
            texts.entry(text).or_default().push(own.title.clone());
        }
    }
    for (text, names) in texts {
        writeln!(out, "{}\n\n{}\n\n{text}\n", "=".repeat(80), names.join("\n"))?;
    }
    Ok(out)
}

struct Library {
    title: String,
    folder: PathBuf,
    repository: String,
}

/// 실행 파일에 실리는 남의 라이브러리
fn shipped() -> Result<Vec<Library>> {
    let output = Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--filter-platform",
            TARGET,
        ])
        .output()?;
    if !output.status.success() {
        bail!("cargo metadata 실패: {}", String::from_utf8_lossy(&output.stderr));
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let nodes: BTreeMap<String, Value> = list(&metadata["resolve"]["nodes"])
        .into_iter()
        .map(|node| (text(&node["id"]), node))
        .collect();
    let packages = list(&metadata["packages"]);
    let mut left: Vec<String> = packages
        .iter()
        .filter(|own| own["name"].as_str().is_some_and(|name| SHIPPED.contains(&name)))
        .map(|own| text(&own["id"]))
        .collect();
    if left.len() != SHIPPED.len() {
        bail!("{SHIPPED:?}를 찾지 못했다");
    }
    let mut seen = HashSet::new();
    while let Some(id) = left.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        for own in list(&nodes[&id]["deps"]) {
            // 종류가 비어 있으면 보통 의존성이다. 나머지는 시험용과 빌드용이다.
            if list(&own["dep_kinds"]).iter().any(|kind| kind["kind"].is_null()) {
                left.push(text(&own["pkg"]));
            }
        }
    }
    let theirs = packages
        .iter()
        .filter(|own| !own["source"].is_null() && seen.contains(own["id"].as_str().unwrap_or_default()));
    let mut out = vec![sparkle()?];
    for own in theirs {
        let manifest = PathBuf::from(text(&own["manifest_path"]));
        let license = own["license"]
            .as_str()
            .with_context(|| format!("{}에 라이선스가 적혀 있지 않다", own["name"]))?;
        out.push(Library {
            title: format!("{} {} ({license})", text(&own["name"]), text(&own["version"])),
            folder: manifest.parent().context("꾸러미의 폴더가 없다")?.to_owned(),
            repository: text(&own["repository"]),
        });
    }
    out.sort_by(|a, b| a.title.cmp(&b.title));
    Ok(out)
}

/// 앱에만 실리고 cargo는 모르는 것. 전문은 SwiftPM이 틀과 함께 받아 둔다.
fn sparkle() -> Result<Library> {
    let folder = PathBuf::from("mac/.build/artifacts/mac/Sparkle");
    if !folder.join("LICENSE").exists() {
        bail!("Sparkle의 라이선스가 {}에 없다", folder.display());
    }
    Ok(Library {
        title: "Sparkle (MIT)".into(),
        folder,
        repository: "https://github.com/sparkle-project/Sparkle".into(),
    })
}

fn license_files(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut out = vec![];
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_uppercase();
        let named = ["LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"];
        if path.is_file() && named.iter().any(|own| name.starts_with(own)) {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}
