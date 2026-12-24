//! 코드에서 만드는 파일. 손으로 고치지 않는다. `ci`가 지금 코드와 같은지 확인한다.

use anyhow::{Context, Result, bail};
use std::{fs, path::Path};

const HEADER: &str = "mac/Sources/CDoocom/include/doocom.h";

pub fn write() -> Result<()> {
    fs::write(HEADER, header()?).with_context(|| format!("{HEADER}를 쓰지 못했다"))
}

pub fn check() -> Result<()> {
    if fs::read_to_string(HEADER).unwrap_or_default() != header()? {
        bail!("{HEADER}가 crates/ffi와 다르다. `cargo xtask gen`으로 다시 만든다");
    }
    Ok(())
}

fn header() -> Result<String> {
    let config = cbindgen::Config {
        language: cbindgen::Language::C,
        pragma_once: true,
        documentation: true,
        header: Some("// crates/ffi에서 `cargo xtask gen`이 만든다. 손으로 고치지 않는다.".into()),
        // Rust의 참조는 null이 될 수 없고 나머지 포인터는 될 수 있다. Swift가 옵셔널인지를 여기서 안다.
        pointer: cbindgen::PtrConfig {
            non_null_attribute: Some("_Nonnull".into()),
            nullable_attribute: Some("_Nullable".into()),
        },
        enumeration: cbindgen::EnumConfig {
            prefix_with_name: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let bindings = cbindgen::Builder::new().with_src(Path::new("crates/ffi/src/lib.rs"));
    let mut text = Vec::new();
    bindings
        .with_config(config)
        .generate()
        .context("C 헤더를 만들지 못했다")?
        .write(&mut text);
    Ok(String::from_utf8(text)?)
}
