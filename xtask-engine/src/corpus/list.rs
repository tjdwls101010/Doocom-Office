use super::document::{Format, Protection};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// 채점할 문서의 목록. 문서 자체는 커밋하지 않으므로 해시로 같은 파일인지 확인한다.
#[derive(Serialize, Deserialize)]
pub struct List {
    /// 저장소 뿌리에서 본 폴더. 아래 경로는 모두 여기서 시작한다.
    pub root: PathBuf,
    #[serde(default)]
    pub document: Vec<Entry>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub path: String,
    pub sha256: String,
    pub pdf: String,
    pub pdf_sha256: String,
    pub format: Format,
    pub protection: Protection,
    /// 한글이 아니라 rhwp가 마지막으로 저장했다. 조판의 정답은 되지만 한글이 저장한 줄 정보나 파일 구조의 근거는 되지 못한다.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub saved_by_rhwp: bool,
    /// 내려받을 곳. 처음 보는 문서 목록에만 있다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf_url: Option<String>,
}

impl Entry {
    /// 분모를 나누는 단위
    pub fn group(&self) -> String {
        let protection = match self.protection {
            Protection::None => "일반",
            Protection::Password => "암호",
            Protection::Distribution => "배포용",
        };
        match self.format {
            Format::Hwp => format!("hwp {protection}"),
            Format::Hwpx => format!("hwpx {protection}"),
            Format::OutOfScope => "범위 밖".into(),
        }
    }
}

impl List {
    pub fn read(path: &Path) -> Result<List> {
        let text = fs::read_to_string(path).with_context(|| format!("목록 {}를 읽지 못했다", path.display()))?;
        toml::from_str(&text).with_context(|| format!("목록 {}의 형식이 틀렸다", path.display()))
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        Ok(fs::write(path, toml::to_string(self)?)?)
    }
}

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn read_checked(path: &Path, expected: &str) -> Result<Vec<u8>> {
    let bytes = fs::read(path).with_context(|| format!("{}를 읽지 못했다", path.display()))?;
    if sha256(&bytes) != expected {
        bail!("{}의 내용이 목록을 만들 때와 다르다", path.display());
    }
    Ok(bytes)
}
