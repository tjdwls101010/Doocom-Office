use anyhow::{Context, Result, bail};
use std::{path::Path, process::Command};

/// Linux CI에서 뺀다. CoreGraphics가 있어야 빌드된다.
const MACOS_ONLY: [&str; 2] = ["doocom-paint", "doocom-ffi"];

pub fn run() -> Result<()> {
    let excludes: Vec<&str> = if cfg!(target_os = "macos") {
        vec![]
    } else {
        MACOS_ONLY.iter().flat_map(|name| ["--exclude", name]).collect()
    };
    let on_workspace = |head: &[&'static str], tail: &[&'static str]| -> Vec<&'static str> {
        [head, &["--workspace", "--locked"], &excludes, tail].concat()
    };
    cargo(&["fmt", "--all", "--check"])?;
    crate::layers::run(Path::new("."))?;
    crate::r#gen::check()?;
    cargo(&on_workspace(&["clippy"], &["--all-targets", "--", "-D", "warnings"]))?;
    cargo(&on_workspace(&["test", "--quiet"], &[]))?;
    Ok(())
}

fn cargo(args: &[&str]) -> Result<()> {
    eprintln!("$ cargo {}", args.join(" "));
    let status = Command::new(env!("CARGO"))
        .args(args)
        .status()
        .context("cargo를 실행하지 못했다")?;
    if !status.success() {
        bail!("cargo {} 실패 ({status})", args.join(" "));
    }
    Ok(())
}
