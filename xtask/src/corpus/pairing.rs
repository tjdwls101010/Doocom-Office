//! 문서와 정답 PDF의 짝짓기.
//!
//! PDF 이름은 `문서이름[-hwp|-hwpx]-연도.pdf`이다.

use super::{
    document,
    list::{Entry, List, sha256},
    pdf,
};
use anyhow::{Context, Result};
use regex::Regex;
use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};
use unicode_normalization::UnicodeNormalization;

pub struct Found {
    pub list: List,
    /// 이유 → 뺀 문서 수
    pub excluded: BTreeMap<&'static str, usize>,
}

struct Candidate {
    /// `pdf/` 아래의 폴더
    folder: String,
    /// 이름에 붙은 형식 표시
    form: Option<String>,
    year: u16,
    path: PathBuf,
}

pub fn pair(root: &Path) -> Result<Found> {
    let mut by_name: HashMap<String, Vec<Candidate>> = HashMap::new();
    let name = Regex::new(r"(?i)^(.*?)(?:-(hwpx?))?-(20\d\d)\.pdf$")?;
    let pdf_root = root.join("pdf");
    for path in files(&pdf_root)? {
        let file_name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Some(parts) = name.captures(&file_name) else {
            continue;
        };
        by_name.entry(composed(&parts[1])).or_default().push(Candidate {
            folder: folder_name(&pdf_root, &path)?,
            form: parts.get(2).map(|form| form.as_str().to_lowercase()),
            year: parts[3].parse()?,
            path,
        });
    }

    let sample_root = root.join("samples");
    let mut found = Found {
        list: List {
            root: root.to_owned(),
            document: vec![],
        },
        excluded: BTreeMap::new(),
    };
    let mut seen = HashSet::new();
    for path in files(&sample_root)? {
        let extension = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if extension != "hwp" && extension != "hwpx" {
            continue;
        }
        let stem = composed(&path.file_stem().unwrap_or_default().to_string_lossy());
        let folder = folder_name(&sample_root, &path)?;
        // 다른 형식으로 저장한 문서의 PDF는 조판이 다를 수 있어 쓰지 않는다.
        let usable = by_name
            .get(&stem)
            .into_iter()
            .flatten()
            .filter(|c| c.form.as_ref().is_none_or(|form| *form == extension));
        let rank = |c: &Candidate| Reverse((c.folder == folder, c.form.is_some(), c.year));
        let mut usable: Vec<&Candidate> = usable.collect();
        usable.sort_by_key(|c| rank(c));
        let mut exclude = |reason| *found.excluded.entry(reason).or_default() += 1;

        let bytes = fs::read(&path)?;
        let hash = sha256(&bytes);
        if seen.contains(&hash) {
            exclude("내용이 같은 문서");
            continue;
        }
        let best = match usable[..] {
            [] => {
                exclude("정답 PDF가 없음");
                continue;
            }
            [first, second, ..] if rank(first) == rank(second) => {
                exclude("정답 PDF가 여럿이라 고를 수 없음");
                continue;
            }
            [first, ..] => first,
        };
        let pdf_bytes = fs::read(&best.path)?;
        if !pdf::made_by_hancom(&pdf_bytes) {
            exclude("한글이 만든 PDF가 아님");
            continue;
        }
        if pdf::has_print_header(&pdf_bytes) {
            exclude("인쇄 머리글이 찍힌 PDF");
            continue;
        }
        let (format, protection) = document::identify(&bytes);
        seen.insert(hash.clone());
        found.list.document.push(Entry {
            path: relative(root, &path)?,
            sha256: hash,
            pdf: relative(root, &best.path)?,
            pdf_sha256: sha256(&pdf_bytes),
            format,
            protection,
            saved_by_rhwp: document::saved_by_rhwp(&bytes),
            url: None,
            pdf_url: None,
        });
    }
    Ok(found)
}

/// Mac에서 만든 파일은 이름의 한글이 자모로 풀려 있기도 해서, 비교할 때는 합친 꼴로 맞춘다.
pub fn composed(name: &str) -> String {
    name.nfc().collect()
}

fn folder_name(root: &Path, file: &Path) -> Result<String> {
    Ok(composed(
        &file.parent().unwrap_or(root).strip_prefix(root)?.to_string_lossy(),
    ))
}

fn relative(root: &Path, path: &Path) -> Result<String> {
    Ok(path
        .strip_prefix(root)?
        .to_str()
        .context("경로가 UTF-8이 아니다")?
        .to_owned())
}

/// 아래의 모든 파일. 순서가 늘 같도록 정렬한다.
fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut out = vec![];
    let mut pending = vec![dir.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).with_context(|| format!("{}를 읽지 못했다", dir.display()))? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path)
            } else {
                out.push(path)
            }
        }
    }
    out.sort();
    Ok(out)
}
