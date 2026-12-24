//! 저장 보호를 exFAT 볼륨에서도 확인한다. USB 메모리가 흔히 쓰는 파일 시스템인데, 파일의 자리를 한 번에 맞바꾸는 기능이 없어 저장하는 길이 다르다.

use anyhow::{Context, Result, bail};
use std::process::Command;

pub fn test() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let image = folder.path().join("exfat.dmg");
    let mount = folder.path().join("volume");
    run(Command::new("hdiutil")
        .args(["create", "-quiet", "-size", "40m", "-fs", "ExFAT", "-volname", "doocom"])
        .arg(&image))?;
    let attach = ["attach", "-quiet", "-nobrowse", "-mountpoint"];
    run(Command::new("hdiutil").args(attach).arg(&mount).arg(&image))?;
    let tested = run(Command::new(env!("CARGO"))
        .args([
            "test",
            "--quiet",
            "--package",
            "doocom-engine",
            "--test",
            "saving",
            "맞바꾸기를",
        ])
        .env("DOOCOM_TEST_VOLUME", &mount));
    run(Command::new("hdiutil").args(["detach", "-quiet", "-force"]).arg(&mount))?;
    tested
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
