//! 저장이 원본을 망가뜨리지 못하게 한다.
//!
//! 같은 폴더의 임시 파일에 다 쓰고 확인한 뒤에만 자리를 맞바꾼다. 우리 잠금을 모르는 다른 편집기가 확인과 교체 사이에 저장할 수 있으므로, 밀려난 파일까지 확인하고 예상과 다르면 지우지 않고 남긴다.

use crate::files::revision;
use crate::quote::quoted;
use rustix::{
    fs::{
        Access, CWD, RenameFlags, XattrFlags, access, fgetxattr, fgetxattr_query, flistxattr, flistxattr_query,
        fsetxattr, renameat_with,
    },
    io::Errno,
};
use std::{
    fs::{self, File, TryLockError},
    io::{self, Write},
    os::unix::fs::{FileExt, PermissionsExt},
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::NamedTempFile;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SaveError {
    #[error("{}", explain(.0))]
    Io(#[from] io::Error),
    #[error("{}이 이미 있다", quoted(.0.display()))]
    AlreadyExists(PathBuf),
    #[error("{}을 연 후 다른 응용 프로그램이 이 파일을 변경했다. 덮어쓰지 않았다", quoted(.0.display()))]
    ChangedOutside(PathBuf),
    /// 우리 문서는 저장됐고, 그사이 다른 프로그램이 저장한 내용은 `kept`에 있다.
    #[error(
        "저장하는 동안 다른 응용 프로그램도 {}을 변경했다. 이 문서는 저장되었고, 다른 응용 프로그램이 저장한 내용은 {}에 보관했다",
        quoted(path.display()),
        quoted(kept.display())
    )]
    ChangedDuringSave { path: PathBuf, kept: PathBuf },
    /// 우리 문서는 저장됐지만, 그사이 다른 프로그램이 저장한 내용은 어디에도 남기지 못했다.
    #[error(
        "저장하는 동안 다른 응용 프로그램도 {}을 변경했다. 이 문서는 저장되었지만, 다른 응용 프로그램이 저장한 내용은 보관할 수 없었다: {reason}",
        quoted(path.display())
    )]
    LostOutside { path: PathBuf, reason: io::Error },
    #[error("{}은 읽기 전용이다. 다른 이름으로 저장하거나 Finder의 정보 윈도우에서 권한을 변경한다", quoted(.0.display()))]
    ReadOnly(PathBuf),
    #[error("다른 윈도우나 명령이 {}을 저장하고 있다", quoted(.0.display()))]
    Busy(PathBuf),
    #[error("저장하면 일부 내용이 유실되어 중단했다: {}", .0.join(", "))]
    WouldLose(Vec<String>),
    /// 엔진의 결함이다. 원본은 그대로다.
    #[error("저장할 내용이 문서와 일치하지 않아 중단했다. 원본은 변경되지 않았다: {0}")]
    Verification(String),
    #[error("저장할 위치가 지정되지 않았다")]
    NoPath,
    /// 만든 이가 고치지 못하게 배포한 문서다.
    #[error("배포용 문서라 다른 형식으로 바꿀 수 없다")]
    Distribution,
}

/// 운영체제가 저장을 막은 까닭과 사용자가 할 수 있는 일. 자리를 맞바꾸기 전에 막히므로 원본은 그대로다.
fn explain(error: &io::Error) -> String {
    const ELSEWHERE: &str = "다른 이름으로 다른 위치에 저장한다";
    let gone = [Errno::NXIO, Errno::NODEV, Errno::IO].map(|own| Some(own.raw_os_error()));
    let cause = match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
            format!("디스크 공간이 부족하여 저장할 수 없다. 공간을 확보하고 다시 저장하거나, {ELSEWHERE}")
        }
        io::ErrorKind::PermissionDenied => {
            format!("이 폴더에 쓸 권한이 없어 저장할 수 없다. Finder의 정보 윈도우에서 권한을 변경하거나, {ELSEWHERE}")
        }
        io::ErrorKind::ReadOnlyFilesystem => format!("읽기 전용 디스크여서 저장할 수 없다. {ELSEWHERE}"),
        kind if kind == io::ErrorKind::NotFound || gone.contains(&error.raw_os_error()) => {
            format!(
                "저장할 폴더나 디스크를 찾을 수 없다. 디스크가 연결되어 있는지 확인하고 다시 저장하거나, {ELSEWHERE}"
            )
        }
        _ => return format!("저장할 수 없다: {error}"),
    };
    format!("{cause}. 원본은 변경되지 않았다")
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

/// 다시 열어 견줄 문서가 아닌 파일을 쓴다. 디스크에 쓰인 것이 준 것과 바이트까지 같은지만 본다.
pub fn write(path: &Path, bytes: &[u8], overwrite: bool) -> Result<(), SaveError> {
    let expect = if overwrite { Expect::Anything } else { Expect::Nothing };
    let same = |written: &[u8]| (written == bytes).then_some(()).ok_or("쓴 내용이 다르다".to_owned());
    save(path, bytes, expect, same)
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

    // 자리를 맞바꾸는 데는 폴더의 권한만 있으면 되어서, 파일의 뜻은 우리가 지켜야 한다. Finder의 잠금은 권한에 보이지 않아 쓸 수 있는지도 묻는다.
    let locked = || matches!(access(path, Access::WRITE_OK), Err(Errno::ACCESS | Errno::PERM));
    if existing.is_some() && (fs::metadata(path)?.permissions().readonly() || locked()) {
        return Err(SaveError::ReadOnly(path.clone()));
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
        keep_marks(path, temporary.as_file());
    }
    temporary.as_file().sync_all()?;
    verify(&fs::read(temporary.path())?).map_err(SaveError::Verification)?;

    match existing {
        None => move_new(temporary, path)?,
        Some(replaced) => replace(temporary, path, &replaced)?,
    }
    // 폴더의 기록까지 내려가야 전원이 꺼져도 새 파일이 남는다. 이것을 못 하는 파일 시스템이 있어 실패해도 저장은 된 것이다.
    let _ = File::open(folder).and_then(|folder| folder.sync_all());
    Ok(())
}

/// 파일에 붙은 것(Finder의 태그와 댓글, 받은 곳)과 만든 때를 옮긴다. 이것을 모르는 파일 시스템이 있고 글을 저장하는 것보다 중요하지 않아, 못 옮겨도 저장은 한다.
///
/// 성진: 접근 제어 목록(ACL)은 옮기지 못한다. 안전한 입구가 없다. 파일마다 ACL을 거는 공유 폴더를 쓰는 사람이 나오면 `fcopyfile`을 쓴다.
fn keep_marks(from: &Path, to: &File) {
    let Ok(own) = File::open(from) else { return };
    let mut names = vec![0_u8; flistxattr_query(&own).unwrap_or(0)];
    let length = flistxattr(&own, &mut names[..]).unwrap_or(0);
    for name in names[..length].split(|own| *own == 0).filter(|own| !own.is_empty()) {
        let mut value = vec![0_u8; fgetxattr_query(&own, name).unwrap_or(0)];
        if let Ok(length) = fgetxattr(&own, name, &mut value[..]) {
            let _ = fsetxattr(to, name, &value[..length], XattrFlags::empty());
        }
    }
    #[cfg(target_os = "macos")]
    if let Ok(made) = own.metadata().and_then(|own| own.created()) {
        use std::os::macos::fs::FileTimesExt;
        let _ = to.set_times(fs::FileTimes::new().set_created(made));
    }
}

/// 아무것도 없는 자리로 옮긴다. 그사이 누가 그 이름으로 파일을 만들었으면 덮지 않는다.
fn move_new(temporary: NamedTempFile, path: &Path) -> Result<(), SaveError> {
    let exists = |error: io::Error| match error.kind() {
        io::ErrorKind::AlreadyExists => SaveError::AlreadyExists(path.to_owned()),
        _ => SaveError::Io(error),
    };
    match rename_into_free_name(temporary.path(), path) {
        Ok(()) => {
            // 이제 임시 이름에는 아무것도 없다.
            let _ = temporary.into_temp_path().keep();
            Ok(())
        }
        Err(error) => Err(exists(error)),
    }
}

/// 있는 파일과 자리를 바꾸고, 밀려난 파일이 우리가 확인한 그 파일일 때만 지운다.
fn replace(mut temporary: NamedTempFile, path: &Path, expected: &[u8]) -> Result<(), SaveError> {
    match renameat_with(CWD, temporary.path(), CWD, path, RenameFlags::EXCHANGE) {
        Ok(()) => {
            // 이 순간부터 임시 이름에 있는 것은 우리 파일이 아니라 밀려난 파일이다. 어떤 오류로 빠져나가도 지워지면 안 된다.
            temporary.disable_cleanup(true);
            settle_displaced(path, temporary.path(), expected)
        }
        Err(error) if is_unsupported(error) => replace_by_steps(temporary, path, expected),
        Err(error) => Err(io::Error::from(error).into()),
    }
}

/// 맞바꾸기를 모르는 파일 시스템(exFAT, 일부 네트워크 폴더)에서 자리를 바꾼다.
///
/// 확인하고 덮으면 그 사이에 저장된 것을 잃는다. 있던 파일을 먼저 옆으로 치우고, 치운 그 파일을 확인한다. 도중에 전원이 꺼져도 두 내용이 모두 디스크에 있다.
fn replace_by_steps(temporary: NamedTempFile, path: &Path, expected: &[u8]) -> Result<(), SaveError> {
    let aside = temporary.path().with_extension("old");
    rename_into_free_name(path, &aside)?;
    if fs::read(&aside).ok().as_deref() != Some(expected) {
        // 되돌려 놓는다. 그 자리에 또 다른 파일이 생겼으면 치운 것을 따로 남긴다.
        return Err(match rename_into_free_name(&aside, path) {
            Ok(()) => SaveError::ChangedOutside(path.to_owned()),
            Err(_) => SaveError::ChangedOutside(keep_displaced(path, &aside)),
        });
    }
    match move_new(temporary, path) {
        Ok(()) => settle_displaced(path, &aside, expected),
        Err(error) => {
            // 우리 것을 놓지 못했으면 있던 파일을 제자리에 돌려놓는다. 그 자리에 다른 파일이 생겼으면 알아볼 수 있는 이름으로 남긴다.
            if rename_into_free_name(&aside, path).is_err() {
                keep_displaced(path, &aside);
            }
            Err(error)
        }
    }
}

/// 밀려난 파일이 예상한 것이면 지우고, 아니면 알아볼 수 있는 이름으로 남긴다.
fn settle_displaced(path: &Path, displaced: &Path, expected: &[u8]) -> Result<(), SaveError> {
    let held = File::open(displaced);
    // 읽지 못했으면 무엇인지 모르는 것이므로 지우지 않는다.
    if fs::read(displaced).ok().as_deref() == Some(expected) {
        // 지우지 못해도 저장은 끝났다. 남는 것은 옛 내용의 사본이다.
        let _ = fs::remove_file(displaced);
        let Some(late) = held.ok().and_then(|held| written_late(&held, expected)) else {
            return Ok(());
        };
        let kept = put(displaced, &late).map(|()| None).or_else(|_| {
            // 문서 옆에 못 쓰면 임시 폴더에라도 남긴다.
            let name = path.file_name().unwrap_or_default();
            let folder = tempfile::Builder::new().prefix("doocom-").tempdir()?.keep();
            put(&folder.join(name), &late).map(|()| Some(folder.join(name)))
        });
        match kept {
            Ok(None) => {}
            Ok(Some(kept)) => {
                return Err(SaveError::ChangedDuringSave {
                    path: path.to_owned(),
                    kept,
                });
            }
            Err(reason) => {
                return Err(SaveError::LostOutside {
                    path: path.to_owned(),
                    reason,
                });
            }
        }
    }
    Err(SaveError::ChangedDuringSave {
        path: path.to_owned(),
        kept: keep_displaced(path, displaced),
    })
}

fn put(path: &Path, content: &[u8]) -> io::Result<()> {
    let mut file = File::create_new(path)?;
    file.write_all(content)?;
    file.sync_all()
}

/// 지운 파일에 뒤늦게 쓰인 내용. 우리가 자리를 바꾸기 전에 그 파일을 연 프로그램은 이름이 사라진 뒤에도 거기에 쓴다.
///
/// 성진: 열어 둔 채 이만큼도 쓰지 않다가 나중에 쓰는 프로그램의 내용은 구하지 못한다. 다른 편집기가 그렇게 저장하는 것이 드러나면 옛 파일을 더 오래 쥐고 있게 바꾼다.
fn written_late(held: &File, expected: &[u8]) -> Option<Vec<u8>> {
    const PAUSE: Duration = Duration::from_millis(50);
    let read = || {
        let mut out = vec![0; usize::try_from(held.metadata().ok()?.len()).ok()?];
        held.read_exact_at(&mut out, 0).ok().map(|()| out)
    };
    std::thread::sleep(PAUSE);
    let mut own = read().filter(|own| own != expected)?;
    // 쓰는 도중일 수 있어 더 바뀌지 않을 때까지 본다.
    for _ in 0..100 {
        std::thread::sleep(PAUSE);
        match read() {
            Some(now) if now != own => own = now,
            Some(_) => break,
            None => {}
        }
    }
    Some(own)
}

/// `보고서.hwpx` → `보고서 (다른 응용 프로그램이 저장한 내용).hwpx`. 이름을 바꾸지 못하면 있던 자리에 두고 그 자리를 알린다.
fn keep_displaced(path: &Path, displaced: &Path) -> PathBuf {
    /// APFS와 exFAT가 받는 파일 이름의 길이. 한글은 한 글자가 3바이트다.
    const NAME_LIMIT: usize = 255;
    let mut stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let extension = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for number in 1..100 {
        let number = if number == 1 {
            String::new()
        } else {
            format!(" {number}")
        };
        let suffix = format!(" (다른 응용 프로그램이 저장한 내용{number}){extension}");
        while stem.len() + suffix.len() > NAME_LIMIT && stem.pop().is_some() {}
        let name = path.with_file_name(format!("{stem}{suffix}"));
        match rename_into_free_name(displaced, &name) {
            Ok(()) => return name,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(_) => break,
        }
    }
    displaced.to_owned()
}

/// `to`에 이미 파일이 있으면 `AlreadyExists`로 실패하는 이름 바꾸기
fn rename_into_free_name(from: &Path, to: &Path) -> io::Result<()> {
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Err(error) if is_unsupported(error) => copy_into_free_name(from, to),
        result => result.map_err(io::Error::from),
    }
}

/// 이름을 한 번에 차지하며 옮기지 못하는 exFAT에서, 새로 만든 파일에 내용을 옮겨 적는다.
///
/// 빈 파일로 이름을 차지하고 그 위로 옮기면, 그 사이에 다른 프로그램이 저장한 것을 덮는다. 직접 쓰면 남의 파일을 덮을 일이 없고, 쓰는 동안 그 이름이 남의 것이 됐는지는 다 쓴 뒤의 내용으로 안다. `from`은 끝까지 확인한 뒤에만 지운다.
fn copy_into_free_name(from: &Path, to: &Path) -> io::Result<()> {
    let content = fs::read(from)?;
    let mut file = File::create_new(to)?;
    if let Ok(own) = fs::metadata(from) {
        let _ = file.set_permissions(own.permissions());
        keep_marks(from, &file);
    }
    // 성진: 이 확인과 쓰기 사이에 다른 프로그램이 같은 파일에 쓰면 그 내용을 덮는다. exFAT에 내용까지 갖춘 파일을 한 번에 놓는 방법이 생기면 바꾼다.
    if file.metadata()?.len() > 0 {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let written = file.write_all(&content).and_then(|()| file.sync_all());
    let now = fs::read(to)?;
    if let Err(error) = written {
        // 쓰다 만 우리 파일이면 치운다. 원본을 돌려놓을 자리다.
        if content.starts_with(&now) {
            fs::remove_file(to)?;
        }
        return Err(error);
    }
    if now != content {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    // 지우지 못해도 옮긴 것은 맞다. 남는 것은 같은 내용의 사본이다.
    let _ = fs::remove_file(from);
    Ok(())
}

fn is_unsupported(error: Errno) -> bool {
    matches!(error, Errno::NOTSUP | Errno::INVAL | Errno::NOSYS)
}

/// 앱과 CLI가 같은 파일을 동시에 저장하지 못하게 한다. 문서 옆에 잠금 파일을 남기지 않으려고 임시 폴더에 둔다.
///
/// 아직 없는 파일은 적힌 이름 그대로 오므로, 있는 폴더를 실제 경로로 바꿔 잠근다. 그러지 않으면 다른 폴더의 같은 이름과 부딪치고, 같은 파일을 다르게 부른 저장은 서로 못 본다.
fn lock(path: &Path) -> Result<File, SaveError> {
    let folder = path
        .parent()
        .filter(|own| !own.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let own = folder.canonicalize()?.join(path.file_name().unwrap_or_default());
    let folder = std::env::temp_dir().join("doocom-locks");
    fs::create_dir_all(&folder)?;
    let file = File::create(folder.join(revision(own.as_os_str().as_encoded_bytes())))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(SaveError::Busy(path.to_owned())),
        Err(TryLockError::Error(error)) => Err(error.into()),
    }
}
