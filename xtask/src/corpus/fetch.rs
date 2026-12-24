use super::list::{self, List};
use anyhow::{Context, Result, bail};
use std::{fs, path::Path, process::Command, thread, time::Duration};

/// 목록의 문서와 PDF 중 없는 것을 내려받고 해시를 확인한다.
pub fn fetch(list_file: &Path) -> Result<()> {
    let list = List::read(list_file)?;
    let mut failed = vec![];
    for entry in &list.document {
        for (path, hash, url) in [
            (&entry.path, &entry.sha256, &entry.url),
            (&entry.pdf, &entry.pdf_sha256, &entry.pdf_url),
        ] {
            let target = list.root.join(path);
            if list::read_checked(&target, hash).is_ok() {
                continue;
            }
            let Some(url) = url else {
                bail!("{path}: 목록에 내려받을 주소가 없다")
            };
            if let Err(error) = download(url, &target).and_then(|()| list::read_checked(&target, hash).map(drop)) {
                failed.push(format!("{url}: {error:#}"));
            }
            // 공공 서버에 부담을 주지 않는다.
            thread::sleep(Duration::from_millis(300));
        }
    }
    if !failed.is_empty() {
        bail!(
            "받지 못했거나 목록과 다른 파일 {}개\n{}",
            failed.len(),
            failed.join("\n")
        );
    }
    eprintln!("문서 {}개가 모두 목록과 같다", list.document.len());
    Ok(())
}

/// macOS의 신뢰 저장소로 인증서를 확인하려고 curl을 쓴다. Rust의 기본 인증서 목록에는 국내 기관의 발급자가 없는 경우가 있다.
fn download(url: &str, target: &Path) -> Result<()> {
    fs::create_dir_all(target.parent().context("저장할 폴더가 없다")?)?;
    let status = Command::new("curl")
        .args(["-sSfL", "--retry", "3", "--max-time", "120", "-o"])
        .arg(target)
        .arg(url)
        .status()
        .context("curl을 실행하지 못했다")?;
    if !status.success() {
        bail!("내려받기 실패 ({status})");
    }
    Ok(())
}
