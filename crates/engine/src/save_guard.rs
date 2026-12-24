//! 저장이 원본을 망가뜨리지 못하게 한다.
//!
//! 같은 폴더의 임시 파일에 다 쓰고 확인한 뒤에만 자리를 맞바꾼다. 우리 잠금을 모르는 다른 편집기가 확인과 교체 사이에 저장할 수 있으므로, 밀려난 파일까지 확인하고 예상과 다르면 지우지 않고 남긴다.

use crate::files::revision;
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::{
    fs::{self, File, TryLockError},
    io::{self, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SaveError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}이 이미 있다")]
    AlreadyExists(PathBuf),
    #[error("{0}을 연 뒤에 다른 프로그램이 그 파일을 바꿨다. 덮어쓰지 않았다")]
    ChangedOutside(PathBuf),
    /// 우리 문서는 저장됐고, 그사이 다른 프로그램이 저장한 내용은 `kept`에 있다.
    #[error(
        "저장하는 순간에 다른 프로그램도 {path}을 바꿨다. 이 문서는 저장됐고, 그 프로그램이 저장한 내용은 {kept}에 남겼다"
    )]
    ChangedDuringSave { path: PathBuf, kept: PathBuf },
    #[error("다른 창이나 명령이 {0}을 저장하고 있다")]
    Busy(PathBuf),
    #[error("저장하면 잃는 것이 있어 멈췄다: {}", .0.join(", "))]
    WouldLose(Vec<String>),
    /// 엔진의 결함이다. 원본은 그대로다.
    #[error("저장할 내용을 다시 읽어 보니 문서와 달라 멈췄다. 원본은 그대로다: {0}")]
    Verification(String),
    #[error("저장할 곳이 정해지지 않았다")]
    NoPath,
}

/// 저장할 자리에 지금 무엇이 있어야 하는가
pub enum Expect<'a> {
    /// 아무것도 없어야 한다.
    Nothing,
    /// 열었을 때와 같은 파일이어야 한다.
    Revision(&'a str),
    /// 사용자가 덮어쓰기로 했다.
    Anything,
}

/// `bytes`를 `path`에 저장한다. `verify`는 디스크에서 다시 읽은 내용을 받는다.
pub fn save(
    path: &Path,
    bytes: &[u8],
    expect: Expect<'_>,
    verify: impl FnOnce(&[u8]) -> Result<(), String>,
) -> Result<(), SaveError> {
    // 링크를 저장하면 링크가 아니라 링크가 가리키는 파일이 바뀌어야 한다.
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let _lock = lock(path)?;

    let existing = match fs::read(path) {
        Ok(existing) => Some(existing),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    match (&expect, &existing) {
        (Expect::Nothing, Some(_)) => return Err(SaveError::AlreadyExists(path.clone())),
        (Expect::Revision(expected), Some(now)) if revision(now) != *expected => {
            return Err(SaveError::ChangedOutside(path.clone()));
        }
        // 열었던 파일이 사라졌으면 다시 만든다. 잃을 내용이 없다.
        _ => {}
    }

    // 새 파일의 권한은 다른 프로그램이 만든 파일과 같아야 한다. 0o666에서 사용자의 umask만큼 빠진다.
    let mut temporary = tempfile::Builder::new()
        .prefix(".doocom-")
        .suffix(".tmp")
        .permissions(fs::Permissions::from_mode(0o666))
        .tempfile_in(folder)?;
    temporary.write_all(bytes)?;
    if existing.is_some() {
        temporary.as_file().set_permissions(fs::metadata(path)?.permissions())?;
    }
    temporary.as_file().sync_all()?;
    verify(&fs::read(temporary.path())?).map_err(SaveError::Verification)?;

    match existing {
        None => temporary
            .persist_noclobber(path)
            .map(drop)
            .map_err(|failure| match failure.error.kind() {
                io::ErrorKind::AlreadyExists => SaveError::AlreadyExists(path.clone()),
                _ => SaveError::Io(failure.error),
            })?,
        Some(replaced) => swap(temporary, path, &replaced)?,
    }
    // 폴더의 기록까지 내려가야 전원이 꺼져도 새 파일이 남는다. 이것을 못 하는 파일 시스템이 있어 실패해도 저장은 된 것이다.
    let _ = File::open(folder).and_then(|folder| folder.sync_all());
    Ok(())
}

/// 임시 파일과 자리를 맞바꾸고, 밀려난 파일이 우리가 확인한 그 파일일 때만 지운다.
fn swap(temporary: NamedTempFile, path: &Path, expected: &[u8]) -> Result<(), SaveError> {
    match renameat_with(CWD, temporary.path(), CWD, path, RenameFlags::EXCHANGE) {
        Ok(()) => {}
        // 맞바꾸기를 모르는 파일 시스템(exFAT, 일부 네트워크 폴더)에서는 확인하고 덮는 것이 최선이다.
        Err(rustix::io::Errno::NOTSUP | rustix::io::Errno::INVAL | rustix::io::Errno::NOSYS) => {
            if fs::read(path)? != expected {
                return Err(SaveError::ChangedOutside(path.to_owned()));
            }
            temporary.persist(path).map_err(|failure| failure.error)?;
            return Ok(());
        }
        Err(error) => return Err(io::Error::from(error).into()),
    }
    if fs::read(temporary.path())? == expected {
        return Ok(()); // `temporary`가 버려지며 밀려난 파일을 지운다.
    }
    let kept = conflict_name(path);
    temporary.persist_noclobber(&kept).map_err(|failure| failure.error)?;
    Err(SaveError::ChangedDuringSave {
        path: path.to_owned(),
        kept,
    })
}

/// `보고서.hwpx` → `보고서 (다른 프로그램이 저장한 내용).hwpx`
fn conflict_name(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let name = |suffix: String| path.with_file_name(format!("{stem} (다른 프로그램이 저장한 내용{suffix}){extension}"));
    let numbered = (2..).map(|n| name(format!(" {n}")));
    std::iter::once(name(String::new()))
        .chain(numbered)
        .find(|path| !path.exists())
        .unwrap_or_else(|| path.to_owned())
}

/// 앱과 CLI가 같은 파일을 동시에 저장하지 못하게 한다. 문서 옆에 잠금 파일을 남기지 않으려고 임시 폴더에 둔다.
fn lock(path: &Path) -> Result<File, SaveError> {
    let folder = std::env::temp_dir().join("doocom-locks");
    fs::create_dir_all(&folder)?;
    let file = File::create(folder.join(revision(path.as_os_str().as_encoded_bytes())))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(SaveError::Busy(path.to_owned())),
        Err(TryLockError::Error(error)) => Err(error.into()),
    }
}
