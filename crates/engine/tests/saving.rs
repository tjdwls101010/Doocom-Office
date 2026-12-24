//! 원칙 5: 저장은 원본을 망가뜨릴 수 없다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{OpenError, SaveError, Session};
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};
use tempfile::TempDir;

fn on_disk() -> (TempDir, PathBuf, Session) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("보고서.hwpx");
    fs::write(&path, sample_bytes()).unwrap();
    let mut session = Session::open(&path, fonts()).unwrap();
    session
        .run("text.insert", json!({ "at": "s1/p2", "text": "새 글" }))
        .unwrap();
    (folder, path, session)
}

fn names(folder: &TempDir) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn second_paragraph(path: &std::path::Path) -> String {
    texts(&Session::open(path, fonts()).unwrap())[1].clone()
}

#[test]
fn 저장하고_다시_열면_고친_그대로다() {
    let (folder, path, mut session) = on_disk();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    assert!(session.is_modified());
    let report = session.save(false).unwrap();
    assert_eq!((report.rewritten.len(), report.lost.len()), (1, 0));
    assert!(!session.is_modified());
    assert_eq!(second_paragraph(&path), "라마바새 글");
    assert_eq!(names(&folder), ["보고서.hwpx"], "임시 파일이 남지 않는다");
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o640);

    session
        .run("text.delete", json!({ "from": "s1/p2@3", "to": "s1/p2" }))
        .unwrap();
    session.save(false).unwrap();
    assert_eq!(second_paragraph(&path), "라마바");
}

#[test]
fn 고치지_않고_저장하면_파일이_같다() {
    let (_folder, path, mut session) = on_disk();
    session.undo();
    session.save(false).unwrap();
    assert_eq!(fs::read(&path).unwrap(), sample_bytes());
}

#[test]
fn 밖에서_바뀐_파일은_덮지_않는다() {
    let (folder, path, mut session) = on_disk();
    fs::write(&path, "다른 편집기의 내용").unwrap();
    assert!(matches!(session.save(false), Err(SaveError::ChangedOutside(_))));
    assert_eq!(fs::read_to_string(&path).unwrap(), "다른 편집기의 내용");
    assert_eq!(names(&folder), ["보고서.hwpx"]);
    assert!(session.is_modified());
}

#[test]
fn 다른_이름으로_저장은_있는_파일을_묻지_않고_덮지_않는다() {
    let (folder, path, mut session) = on_disk();
    let other = folder.path().join("사본.hwpx");
    fs::write(&other, "소중한 것").unwrap();
    assert!(matches!(
        session.save_as(&other, false, false),
        Err(SaveError::AlreadyExists(_))
    ));
    assert_eq!(fs::read_to_string(&other).unwrap(), "소중한 것");
    session.save_as(&other, true, false).unwrap();
    assert_eq!(second_paragraph(&other), "라마바새 글");
    // 새 파일은 다른 프로그램이 만든 파일과 권한이 같다.
    let fresh = folder.path().join("새 파일.hwpx");
    session.save_as(&fresh, false, false).unwrap();
    fs::write(folder.path().join("보통.txt"), "").unwrap();
    let mode = |path: &std::path::Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&fresh), mode(&folder.path().join("보통.txt")));
    session.save_as(&other, true, false).unwrap();
    assert_eq!(fs::read(&path).unwrap(), sample_bytes(), "원본은 그대로다");
    // 이후의 저장은 새 파일로 간다.
    session.undo();
    session.save(false).unwrap();
    assert_eq!(second_paragraph(&other), "라마바");
}

#[test]
fn 쓸_수_없는_폴더에서는_원본이_그대로다() {
    let (folder, path, mut session) = on_disk();
    fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o555)).unwrap();
    let result = session.save(false);
    fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(result, Err(SaveError::Io(_))), "{result:?}");
    assert_eq!(fs::read(&path).unwrap(), sample_bytes());
    assert_eq!(names(&folder), ["보고서.hwpx"]);
}

#[test]
fn 링크를_저장하면_링크가_가리키는_파일이_바뀐다() {
    let (folder, path, _) = on_disk();
    let link = folder.path().join("바로가기.hwpx");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    let mut session = Session::open(&link, fonts()).unwrap();
    session
        .run("text.insert", json!({ "at": "s1/p2", "text": "!" }))
        .unwrap();
    session.save(false).unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(second_paragraph(&path), "라마바!");
}

#[test]
fn 잃는_것이_있으면_알리고_멈춘다() {
    let body = r#"<hp:t charStyleIDRef="3">가나</hp:t>"#;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.hwpx");
    fs::write(&path, hwpx(&[("<hp:t>가</hp:t>", &[]), (body, &[])])).unwrap();
    let mut session = Session::open(&path, fonts()).unwrap();
    session
        .run("text.insert", json!({ "at": "s1/p2", "text": "!" }))
        .unwrap();
    let before = fs::read(&path).unwrap();
    let Err(SaveError::WouldLose(lost)) = session.save(false) else {
        panic!("알리지 않고 저장했다")
    };
    assert!(lost[0].contains("charStyleIDRef"), "{lost:?}");
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(session.save(true).unwrap().lost, lost);
}

#[test]
fn 열_수_없는_파일은_이유를_말한다() {
    let open = |bytes: &[u8]| Session::from_bytes(bytes, fonts()).err().unwrap();
    assert!(matches!(open(b"hello"), OpenError::NotHancom));
    assert!(matches!(
        open(b"HWP Document File V3.00 \x1a"),
        OpenError::Unsupported(_)
    ));
    assert!(matches!(open(b"PK\x03\x04broken"), OpenError::Damaged(_)));
    assert!(matches!(
        open(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1]),
        OpenError::NotHancom | OpenError::Damaged(_)
    ));
}
