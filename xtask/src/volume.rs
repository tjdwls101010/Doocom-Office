//! 저장 보호를 임시로 만든 볼륨에서 확인한다.

use anyhow::{Context, Result, bail};
use std::process::Command;

/// USB 메모리가 흔히 쓰는 exFAT에는 파일의 자리를 한 번에 맞바꾸는 기능이 없어 저장하는 길이 다르다.
pub fn exfat() -> Result<()> {
    on_volume("ExFAT", "40m", "DOOCOM_TEST_VOLUME", ["saving", "맞바꾸기를"])
}

/// 볼륨을 정말로 채운다. 맞바꾸기를 아는 볼륨과 모르는 볼륨에서 모두 본다.
pub fn full_disk() -> Result<()> {
    for system in ["APFS", "ExFAT"] {
        on_volume(system, "20m", "DOOCOM_SMALL_VOLUME", ["save_failures", "가득_찬"])?;
    }
    Ok(())
}

/// 볼륨을 만들어 그 자리를 `variable`로 알리고 `doocom-engine`의 시험 `[파일, 이름]`을 돌린다.
fn on_volume(system: &str, size: &str, variable: &str, [file, name]: [&str; 2]) -> Result<()> {
    let folder = tempfile::tempdir()?;
    let image = folder.path().join("volume.dmg");
    let mount = folder.path().join("volume");
    run(Command::new("hdiutil")
        .args(["create", "-quiet", "-size", size, "-fs", system, "-volname", "doocom"])
        .arg(&image))?;
    let attach = ["attach", "-quiet", "-nobrowse", "-mountpoint"];
    run(Command::new("hdiutil").args(attach).arg(&mount).arg(&image))?;
    let tested = run(Command::new(env!("CARGO"))
        .args(["test", "--quiet", "--package", "doocom-engine", "--test", file, name])
        .env(variable, &mount));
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
