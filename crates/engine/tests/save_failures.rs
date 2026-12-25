//! 저장이 도중에 막히거나 끊겨도 원본이 그대로이고, 사용자가 할 수 있는 일을 말한다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{SaveError, Session};
use serde_json::json;
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

fn original() -> Vec<u8> {
    hwpx(&[("<hp:t>가나다</hp:t>", &[]), ("<hp:t>라마바</hp:t>", &[])])
}

fn edited(path: &Path) -> Session {
    let mut session = Session::open(path, None, fonts()).unwrap();
    insert(&mut session);
    session
}

fn insert(session: &mut Session) {
    let params = json!({ "at": "s1/p2", "text": "!" });
    session.run("text.insert", params).unwrap();
}

/// 이 시험 파일의 `name`을 다른 프로세스에서 돌리는 명령. `limit`은 앞에 붙일 셸 명령이다.
fn child(name: &str, limit: &str, path: &Path) -> Command {
    let mut command = Command::new("/bin/sh");
    let script = format!("{limit} exec \"$0\" --exact {name} --ignored --nocapture");
    command.args(["-c", &script]).arg(std::env::current_exe().unwrap());
    command
        .env("DOOCOM_TEST_FILE", path)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn given() -> PathBuf {
    std::env::var_os("DOOCOM_TEST_FILE").unwrap().into()
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    entries
        .map(|own| own.unwrap().file_name().into_string().unwrap())
        .collect()
}

/// 디스크가 차거나 볼륨이 빠진 것을 시험에서 만들 수 없어, 운영체제가 주는 오류의 번호로 본다. 실제로 채운 볼륨은 `cargo xtask full-disk-test`가 본다.
#[test]
fn 저장이_막히면_까닭과_할_일을_말한다() {
    // 할당량을 넘었다는 번호만 두 운영체제에서 다르다.
    let quota = if cfg!(target_os = "macos") { 69 } else { 122 };
    let (no_space, read_only_volume, no_device, denied) = (28, 30, 6, 13);
    for (code, cause, remedy) in [
        (no_space, "자리가 모자라", "다른 이름으로 저장"),
        (quota, "자리가 모자라", "다른 이름으로 저장"),
        (read_only_volume, "읽기 전용", "다른 이름으로 저장"),
        (denied, "권한이 없", "다른 이름으로 저장"),
        (no_device, "연결", "다른 이름으로 저장"),
    ] {
        let text = SaveError::from(io::Error::from_raw_os_error(code)).to_string();
        assert!(text.contains(cause) && text.contains(remedy), "{code}: {text}");
    }
}

#[test]
fn 쓸_권한이_없는_폴더의_문서는_그대로다() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.hwpx");
    fs::write(&path, original()).unwrap();
    let mut session = edited(&path);
    fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o555)).unwrap();
    let result = session.save(false);
    fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(result.unwrap_err().to_string().contains("권한이 없"));
    assert_eq!(
        (fs::read(&path).unwrap(), names(folder.path())),
        (original(), vec!["a.hwpx".into()])
    );
    assert!(session.is_modified());
}

#[test]
fn 폴더가_사라졌으면_다시_잇거나_다른_곳에_저장하라고_말한다() {
    let folder = tempfile::tempdir().unwrap();
    let volume = folder.path().join("USB");
    fs::create_dir(&volume).unwrap();
    fs::write(volume.join("a.hwpx"), original()).unwrap();
    let mut session = edited(&volume.join("a.hwpx"));
    fs::rename(&volume, folder.path().join("빠짐")).unwrap();
    let text = session.save(false).unwrap_err().to_string();
    assert!(text.contains("연결") && text.contains("다른 이름으로 저장"), "{text}");
    // 다시 이으면 이어서 저장된다.
    fs::rename(folder.path().join("빠짐"), &volume).unwrap();
    session.save(false).unwrap();
}

#[test]
#[ignore = "`쓰다가_막히면_원본이_그대로다`가 다른 프로세스에서 부른다"]
fn 막힌_채로_저장하기() {
    let mut session = edited(&given());
    assert!(session.save(false).is_err() && session.is_modified());
}

/// 파일을 512바이트보다 크게 쓰지 못하게 해서, 임시 파일이 쓰이다 만 때를 만든다.
#[test]
fn 쓰다가_막히면_원본이_그대로다() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.hwpx");
    fs::write(&path, original()).unwrap();
    assert!(original().len() > 1024);
    let limit = "trap '' XFSZ; ulimit -f 1;";
    let status = child("막힌_채로_저장하기", limit, &path).status().unwrap();
    assert!(status.success(), "저장이 막히지 않았다");
    assert_eq!(
        (fs::read(&path).unwrap(), names(folder.path())),
        (original(), vec!["a.hwpx".into()])
    );
}

#[test]
#[ignore = "`저장하는_도중에_강제로_끝나도_온전한_문서가_남는다`가 다른 프로세스에서 부른다"]
fn 끝날_때까지_저장하기() {
    let path = given();
    let mut session = edited(&path);
    fs::write(path.with_extension("ready"), "").unwrap();
    loop {
        session.save(false).unwrap();
        insert(&mut session);
    }
}

#[test]
fn 저장하는_도중에_강제로_끝나도_온전한_문서가_남는다() {
    let folder = tempfile::tempdir().unwrap();
    let mut saved = 0;
    for round in 0..30_u32 {
        let path = folder.path().join(format!("{round}.hwpx"));
        fs::write(&path, original()).unwrap();
        let mut writing = child("끝날_때까지_저장하기", "", &path).spawn().unwrap();
        while !path.with_extension("ready").exists() {
            assert!(writing.try_wait().unwrap().is_none(), "저장하는 쪽이 먼저 끝났다");
            std::thread::sleep(Duration::from_millis(1));
        }
        // 저장 한 번에 몇 ms가 걸린다. 시작부터 몇 번 저장한 뒤까지 고르게 끊는다.
        std::thread::sleep(Duration::from_micros(u64::from(round) * 1_300));
        // SIGKILL이다.
        writing.kill().unwrap();
        writing.wait().unwrap();
        let text = texts(&Session::open(&path, None, fonts()).unwrap())[1].clone();
        assert!(
            text.starts_with("라마바") && text[9..].chars().all(|c| c == '!'),
            "{text}"
        );
        saved += usize::from(text.len() > 9);
    }
    assert!(saved > 0, "한 번도 저장하기 전에만 끊었다");
}

/// `DOOCOM_SMALL_VOLUME`에 몇 MB짜리 볼륨의 폴더를 주면 정말로 채워 본다. 볼륨을 만들어 돌리는 명령은 `cargo xtask full-disk-test`다.
#[test]
fn 가득_찬_디스크에서도_원본이_그대로이고_자리를_비우면_저장된다() {
    let Some(volume) = std::env::var_os("DOOCOM_SMALL_VOLUME") else {
        return;
    };
    let folder = tempfile::tempdir_in(volume).unwrap();
    let (path, filler) = (folder.path().join("a.hwpx"), folder.path().join("filler"));
    fs::write(&path, original()).unwrap();
    let mut session = edited(&path);
    // APFS는 가득 찼다고 한 뒤에도 정리한 자리를 조금씩 돌려준다. 그 틈에 들어가지 않게 저장할 것을 크게 만든다. 줄지 않는 4MB짜리 그림이고, 머리만 PNG다.
    let mut seed = 1_u32;
    let noise = std::iter::repeat_with(|| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    });
    let header = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x10\0\0\0\x10\x08\x02\0\0\0";
    let picture = folder.path().join("그림.png");
    fs::write(
        &picture,
        header.iter().copied().chain(noise.take(4 << 20)).collect::<Vec<u8>>(),
    )
    .unwrap();
    session
        .run(
            "picture.insert",
            json!({ "at": "s1/p1", "file": picture, "width": "10mm", "height": "10mm" }),
        )
        .unwrap();
    fs::remove_file(&picture).unwrap();
    let mut file = fs::File::create(&filler).unwrap();
    for size in [1 << 20, 4096] {
        while file.write_all(&vec![0; size]).and_then(|()| file.sync_all()).is_ok() {}
    }
    drop(file);
    let error = session.save(false).unwrap_err().to_string();
    assert!(error.contains("자리가 모자라"), "{error}");
    let mut left = names(folder.path());
    // exFAT처럼 파일 속성을 담지 못하는 볼륨에서는 macOS가 파일마다 `._파일`을 짝으로 만든다.
    left.retain(|own| !own.starts_with("._"));
    left.sort();
    assert!(fs::read(&path).unwrap() == original(), "원본이 달라졌다");
    assert_eq!(left, ["a.hwpx", "filler"]);
    assert!(session.snapshot().unwrap().write(&folder.path().join("사본")).is_err());
    fs::remove_file(filler).unwrap();
    session.save(false).unwrap();
    assert_eq!(texts(&Session::open(&path, None, fonts()).unwrap())[1], "라마바!");
}
