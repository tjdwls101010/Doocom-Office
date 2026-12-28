//! 앱이 하루에 한 번 읽는 새 판의 목록(appcast). dmg와 목록에 우리 열쇠로 서명하고, 만든 것을 앱의 눈으로 다시 확인한다.
//!
//! 형식과 서명하는 도구는 Sparkle의 것이다. 확인은 그 도구에 맡기지 않는다: `sign_update --verify`는 키체인의 열쇠로 보므로, 앱에 다른 공개 열쇠가 들어간 실수를 놓친다.

use crate::bundle::Brand;
use anyhow::{Context, Result, bail};
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// SwiftPM이 Sparkle과 함께 받아 두는 도구
const TOOLS: &str = "mac/.build/artifacts/mac/Sparkle/bin";
/// 업데이트 창에 보일 수 있는 제목. 설치하는 법과 알려진 문제는 GitHub의 릴리스 글에만 적는다.
const HEADINGS: [&str; 2] = ["## 새로 된 것", "## 고친 것"];
/// 목록의 끝에 붙는 서명
const MARK: &str = "<!-- sparkle-signatures:\n";

pub struct Signer {
    news: String,
    /// 비밀 열쇠. 서명하는 도구의 표준 입력으로만 건넨다.
    key: String,
}

impl Signer {
    pub fn new(news: &Path, account: &str, brand: &Brand) -> Result<Self> {
        let news = fs::read_to_string(news).with_context(|| format!("{}를 읽지 못했다", news.display()))?;
        let news = news.trim().to_owned();
        let headings: Vec<&str> = news.lines().filter(|line| line.starts_with('#')).collect();
        if headings.is_empty() || headings.iter().any(|own| !HEADINGS.contains(&own.trim_end())) {
            bail!(
                "바뀐 점에는 `{}`와 `{}`만 적는다. 있는 제목: {headings:?}",
                HEADINGS[0],
                HEADINGS[1]
            );
        }
        if news.contains("]]>") {
            bail!("바뀐 점에 `]]>`를 적을 수 없다. 목록의 꼴이 깨진다");
        }
        Ok(Signer {
            news,
            key: secret(account, &brand.update_key)?,
        })
    }

    pub fn write(&self, brand: &Brand, dmg: &Path, feed: &Path) -> Result<()> {
        let signature = self.sign(dmg, &["-p"])?;
        let text = format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
<channel>
<title>{name_of_app}</title>
<sparkle:bundleIdentifier>{id}</sparkle:bundleIdentifier>
<item>
<title>{full}</title>
<link>{repository}/releases/tag/v{full}</link>
<sparkle:version>{build}</sparkle:version>
<sparkle:shortVersionString>{full}</sparkle:shortVersionString>
<sparkle:minimumSystemVersion>14.0</sparkle:minimumSystemVersion>
<description sparkle:format="markdown"><![CDATA[{news}]]></description>
<enclosure url="{address}" length="{length}" type="application/octet-stream" sparkle:edSignature="{signature}"/>
</item>
</channel>
</rss>
"#,
            name_of_app = brand.name,
            id = brand.bundle_id,
            full = brand.full_version,
            repository = brand.repository,
            build = brand.build,
            address = address(brand),
            news = self.news,
            length = fs::metadata(dmg)?.len(),
        );
        fs::write(feed, text)?;
        self.sign(feed, &[])?;
        Ok(())
    }

    /// `sign_update`에 열쇠를 표준 입력으로 준다. 이 도구가 키체인을 직접 읽게 하면 열쇠를 만든 도구가 아니라서 macOS가 허락을 묻고, 답할 사람이 없으면 멈춘다.
    fn sign(&self, file: &Path, options: &[&str]) -> Result<String> {
        let mut child = Command::new(PathBuf::from(TOOLS).join("sign_update"))
            .args(["--ed-key-file", "-"])
            .args(options)
            .arg(file)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("sign_update를 실행하지 못했다")?;
        let mut input = child.stdin.take().context("sign_update의 입력이 없다")?;
        writeln!(input, "{}", self.key)?;
        drop(input);
        let output = child.wait_with_output()?;
        if !output.status.success() {
            bail!("{}에 서명하지 못했다", file.display());
        }
        Ok(String::from_utf8(output.stdout)?.trim().to_owned())
    }
}

/// 키체인의 비밀 열쇠. 열쇠를 만든 도구에게 꺼내게 하면 허락을 묻지 않는다. 그 도구는 파일로만 꺼내므로, 이 사용자만 여는 임시 폴더에 받아 읽고 바로 지운다.
fn secret(account: &str, expected: &str) -> Result<String> {
    let tool = PathBuf::from(TOOLS).join("generate_keys");
    if !tool.exists() {
        bail!(
            "{}가 없다. `cargo xtask bundle`을 한 번 돌리면 Sparkle과 함께 받는다",
            tool.display()
        );
    }
    let public = Command::new(&tool).args(["--account", account, "-p"]).output()?;
    let public_key = String::from_utf8_lossy(&public.stdout).trim().to_owned();
    if !public.status.success() {
        bail!(
            "이 Mac의 키체인에 서명할 열쇠(`{account}`)가 없다. 새 열쇠를 만들지 말고 사본을 들여온다: docs/releasing.md의 '열쇠'"
        );
    }
    if public_key != expected {
        bail!("키체인의 열쇠가 brand.toml의 update_key와 짝이 아니다. 이미 설치한 앱이 새 판을 거부한다: {public_key}");
    }
    // 그 도구가 만드는 파일은 누구나 읽을 수 있어 폴더가 막는다.
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o700);
    let folder = tempfile::Builder::new().permissions(mode).tempdir()?;
    let file = folder.path().join("key");
    let exported = Command::new(&tool)
        .args(["--account", account, "-x"])
        .arg(&file)
        .stdout(Stdio::null())
        .status()?;
    let key = fs::read_to_string(&file);
    let _ = fs::remove_file(&file);
    if !exported.success() {
        bail!("키체인에서 열쇠를 꺼내지 못했다");
    }
    Ok(key?.trim().to_owned())
}

/// 이 목록과 dmg를 `by`가 받아들일지 그 앱의 열쇠와 앱 ID로 본다. `app`은 dmg 안의 앱이다.
pub fn check(app: &Path, by: &Path, dmg: &Path, feed: &Path, brand: &Brand) -> Result<()> {
    let info = |app: &Path, key: &str| -> Result<String> {
        let output = Command::new("plutil")
            .args(["-extract", key, "raw", "-o", "-"])
            .arg(app.join("Contents/Info.plist"))
            .output()?;
        if !output.status.success() {
            bail!("{}의 Info.plist에 {key}가 없다", app.display());
        }
        Ok(String::from_utf8(output.stdout)?.trim().to_owned())
    };
    let key: [u8; 32] = STANDARD
        .decode(info(by, "SUPublicEDKey")?)?
        .try_into()
        .map_err(|_| anyhow::anyhow!("앱의 공개 열쇠가 32바이트가 아니다"))?;
    let key = VerifyingKey::from_bytes(&key)?;
    let verify = |what: &str, bytes: &[u8], signature: &str| -> Result<()> {
        let signature = Signature::from_slice(&STANDARD.decode(signature)?)?;
        key.verify_strict(bytes, &signature)
            .with_context(|| format!("{what}의 서명을 앱의 열쇠로 확인하지 못했다"))
    };

    // 꼴이 깨진 목록은 서명이 맞아도 앱이 읽지 못한다.
    let is_whole = Command::new("xmllint").arg("--noout").arg(feed).status()?.success();
    if !is_whole {
        bail!("목록이 온전한 XML이 아니다");
    }
    let text = fs::read_to_string(feed)?;
    let (signed, block) = text.rsplit_once(MARK).context("목록에 서명이 없다")?;
    let (block, _) = block.split_once("-->").context("목록의 서명이 잘렸다")?;
    let line = |name: &str| block.lines().find_map(|line| line.strip_prefix(name)).map(str::trim);
    verify(
        "목록",
        signed.as_bytes(),
        line("edSignature:").context("목록에 서명이 없다")?,
    )?;
    if line("length:").and_then(|own| own.parse().ok()) != Some(signed.len()) {
        bail!("목록에 적힌 길이가 서명한 길이와 다르다");
    }
    if signed.matches("<item>").count() != 1 {
        bail!("목록에는 새 판 하나만 적는다");
    }

    let between = |from: &str, to: &str| signed.split_once(from)?.1.split_once(to).map(|(own, _)| own);
    verify(
        "dmg",
        &fs::read(dmg)?,
        between("sparkle:edSignature=\"", "\"").context("목록에 dmg의 서명이 없다")?,
    )?;
    let version = info(app, "CFBundleVersion")?;
    for (what, told, own) in [
        (
            "앱 ID",
            between("<sparkle:bundleIdentifier>", "<"),
            info(by, "CFBundleIdentifier")?,
        ),
        (
            "새 앱의 앱 ID",
            between("<sparkle:bundleIdentifier>", "<"),
            info(app, "CFBundleIdentifier")?,
        ),
        ("버전", between("<sparkle:version>", "<"), version.clone()),
        (
            "brand.toml의 버전",
            between("<sparkle:shortVersionString>", "<"),
            brand.full_version.clone(),
        ),
        (
            "최소 macOS",
            between("<sparkle:minimumSystemVersion>", "<"),
            info(app, "LSMinimumSystemVersion")?,
        ),
        (
            "dmg의 크기",
            between("length=\"", "\""),
            fs::metadata(dmg)?.len().to_string(),
        ),
        ("받는 주소", between("<enclosure url=\"", "\""), address(brand)),
    ] {
        if told != Some(&own[..]) {
            bail!("{what}: 목록에는 {}, 있어야 할 것은 {own}", told.unwrap_or("없음"));
        }
    }
    eprintln!("{}의 열쇠와 앱 ID로 {version}의 목록과 dmg를 확인했다", by.display());
    Ok(())
}

/// 앱이 dmg를 받을 주소
fn address(brand: &Brand) -> String {
    let (name, full) = (brand.name.replace(' ', "-"), &brand.full_version);
    format!("{}/releases/download/v{full}/{name}-{full}-arm64.dmg", brand.repository)
}
