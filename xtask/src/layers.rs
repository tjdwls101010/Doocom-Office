//! crate의 의존 방향과 입구 규칙을 검사한다. 규칙의 뜻은 docs/architecture.md에 있다.

use crate::api;
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path, process::Command};

/// `doocom-`을 뗀 이름과 층. 아래층만 쓸 수 있고, 같은 층끼리도 쓰지 못한다.
const LAYERS: [(&str, u8); 16] = [
    ("geom", 0),
    ("model", 1),
    ("fonts", 1),
    ("equation", 1),
    ("metafile", 1),
    ("chart", 1),
    ("ole", 1),
    ("agents", 1),
    ("hwp5", 2),
    ("hwpx", 2),
    ("layout", 2),
    ("paint", 3),
    ("engine", 4),
    ("assist", 5),
    ("ffi", 6),
    ("cli", 7),
];

/// 제품이 아닌 개발 도구. 무엇이든 쓸 수 있지만 아무도 이것을 쓰지 못한다.
const TOOLS: [&str; 2] = ["xtask", "xtask-engine"];

/// ffi crate의 헤더를 Swift에 드러내는 모듈
const C_MODULE: &str = "CDoocom";

pub fn run(root: &Path) -> Result<()> {
    let mut violations = dependency_violations(&metadata(root)?);
    for dir in api::crate_dirs(root)? {
        let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let api = api::read(&dir)?;
        violations.extend(api.violations.iter().map(|v| format!("{name}: {v}")));
        violations.extend(api_drift(&name, &api.names, &api::api_file(&dir)));
    }
    swift_violations(&root.join("mac"), &mut violations)?;
    if violations.is_empty() {
        return Ok(());
    }
    bail!(
        "층 규칙을 어긴 곳 {}개 (docs/architecture.md)\n{}",
        violations.len(),
        violations.join("\n")
    );
}

fn metadata(root: &Path) -> Result<Value> {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version=1", "--no-deps", "--manifest-path"])
        .arg(root.join("Cargo.toml"))
        .output()
        .context("cargo metadata를 실행하지 못했다")?;
    if !out.status.success() {
        bail!("cargo metadata 실패: {}", String::from_utf8_lossy(&out.stderr));
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}

fn layer(package: &str) -> Option<u8> {
    let name = package.strip_prefix("doocom-")?;
    LAYERS.iter().find(|(n, _)| *n == name).map(|(_, layer)| *layer)
}

fn dependency_violations(metadata: &Value) -> Vec<String> {
    let mut violations = Vec::new();
    for package in metadata["packages"].as_array().into_iter().flatten() {
        let name = package["name"].as_str().unwrap_or_default();
        if TOOLS.contains(&name) {
            continue;
        }
        let Some(from) = layer(name) else {
            violations.push(format!(
                "{name}: 층이 정해지지 않은 crate다. xtask/src/layers.rs의 LAYERS에 적는다"
            ));
            continue;
        };
        // 작업 공간 안의 의존은 경로로 적혀 있다. dev·build 의존도 같은 규칙을 따른다.
        let internal = package["dependencies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| d["path"].is_string());
        for dependency in internal {
            let target = dependency["name"].as_str().unwrap_or_default();
            // 층을 모르는 상대는 그 crate 자신의 항목에서 잡히고, 도구는 어느 층에서도 쓸 수 없다.
            if TOOLS.contains(&target) || layer(target).is_some_and(|to| to >= from) {
                violations.push(format!("{name} → {target}: 아래층만 쓸 수 있다"));
            }
        }
    }
    violations
}

fn api_drift(name: &str, actual: &BTreeSet<String>, file: &Path) -> Option<String> {
    let recorded = fs::read_to_string(file).unwrap_or_default();
    let recorded: BTreeSet<String> = recorded.lines().map(str::to_owned).collect();
    if recorded == *actual {
        return None;
    }
    let added = actual.difference(&recorded).map(|line| format!("\n    + {line}"));
    let removed = recorded.difference(actual).map(|line| format!("\n    - {line}"));
    let diff: String = added.chain(removed).collect();
    Some(format!(
        "{name}: 공개된 이름이 api.txt와 다르다. 의도한 변경이면 `cargo xtask api`로 갱신하고 PR의 「왜」에 이유를 적는다{diff}"
    ))
}

fn swift_violations(dir: &Path, violations: &mut Vec<String>) -> Result<()> {
    if !dir.is_dir() || dir.ends_with("Sources/DoocomKit") || dir.ends_with(".build") {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            swift_violations(&path, violations)?;
        } else if path.extension().is_some_and(|e| e == "swift") {
            let text = fs::read_to_string(&path)?;
            let calls_c = text.lines().any(|line| {
                (line.contains("import ") && line.split_whitespace().any(|word| word == C_MODULE))
                    || line.contains("@_silgen_name")
            });
            if calls_c {
                violations.push(format!("{}: C 함수는 DoocomKit만 부른다", path.display()));
            }
        }
    }
    Ok(())
}
