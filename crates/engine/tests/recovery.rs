//! 비정상 종료에 대비한 사본: 원본과 편집을 건드리지 않고, 되살리면 고친 상태로 이어진다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{FileFormat, OpenError, Password, SaveError, Session, Snapshot};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::TempDir;

fn on_disk() -> (TempDir, PathBuf, Session) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("보고서.hwpx");
    fs::write(
        &path,
        hwpx(&[("<hp:t>가나다</hp:t>", &[]), ("<hp:t>라마바</hp:t>", &[])]),
    )
    .unwrap();
    let mut session = Session::open(&path, None, fonts()).unwrap();
    insert(&mut session, "!");
    (folder, path, session)
}

fn insert(session: &mut Session, text: &str) {
    session
        .run("text.insert", json!({ "at": "s1/p2", "text": text }))
        .unwrap();
}

/// 사본을 쓰고 그 바이트를 준다.
fn copied(session: &mut Session, folder: &TempDir) -> Vec<u8> {
    let copy = folder.path().join("사본");
    session.snapshot().write(&copy).unwrap();
    let bytes = fs::read(&copy).unwrap();
    fs::remove_file(copy).unwrap();
    bytes
}

fn recovered(bytes: &[u8], path: Option<&Path>, revision: &str) -> Session {
    Session::recover(bytes, None, path, revision, fonts()).unwrap()
}

#[test]
fn 떼어_낸_뒤에_고친_것은_사본에_들어가지_않고_원본은_그대로다() {
    let (folder, path, mut session) = on_disk();
    let original = fs::read(&path).unwrap();
    let copy = folder.path().join("사본");
    let snapshot = session.snapshot();
    assert_eq!(snapshot.revision(), session.revision());
    // 뒤에서 쓰는 동안 앞에서는 계속 고친다.
    let writing = std::thread::spawn({
        let copy = copy.clone();
        move || snapshot.write(&copy).map(|lost| lost.len())
    });
    insert(&mut session, "?");
    assert_eq!(writing.join().unwrap().unwrap(), 0);
    assert_eq!(texts(&Session::open(&copy, None, fonts()).unwrap())[1], "라마바!");
    assert_eq!(texts(&session)[1], "라마바!?");
    assert!(session.is_modified() && session.can_undo());
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn 되살린_문서는_고친_상태이고_원본의_자리에_저장된다() {
    let (folder, path, mut session) = on_disk();
    let (bytes, revision) = (copied(&mut session, &folder), session.revision().to_owned());
    let mut again = recovered(&bytes, Some(&path), &revision);
    assert!(again.is_modified());
    again.save(false).unwrap();
    assert!(!again.is_modified());
    assert_eq!(texts(&Session::open(&path, None, fonts()).unwrap())[1], "라마바!");
}

#[test]
fn 그사이_원본이_바뀌었으면_되살린_문서도_덮지_않는다() {
    let (folder, path, mut session) = on_disk();
    let (bytes, revision) = (copied(&mut session, &folder), session.revision().to_owned());
    fs::write(&path, "다른 편집기의 내용").unwrap();
    let mut again = recovered(&bytes, Some(&path), &revision);
    assert!(matches!(again.save(false), Err(SaveError::ChangedOutside(_))));
    assert_eq!(fs::read_to_string(&path).unwrap(), "다른 편집기의 내용");
}

#[test]
fn 이름_없는_문서도_되살리고_저장할_곳을_물어야_한다() {
    let folder = tempfile::tempdir().unwrap();
    for format in [FileFormat::Hwpx, FileFormat::Hwp] {
        let mut session = Session::new(format, fonts());
        let params = json!({ "at": "s1/p1", "text": "처음" });
        session.run("text.insert", params).unwrap();
        let bytes = copied(&mut session, &folder);
        let mut again = recovered(&bytes, None, session.revision());
        assert_eq!((again.format(), &texts(&again)[0][..]), (format, "처음"));
        assert!(again.is_modified());
        assert!(matches!(again.save(false), Err(SaveError::NoPath)));
    }
}

#[test]
fn 다른_형식으로_저장한_문서의_사본은_새_형식이다() {
    let (folder, _, mut session) = on_disk();
    session.save_as(&folder.path().join("보고서.hwp"), false, true).unwrap();
    insert(&mut session, "?");
    let again = recovered(&copied(&mut session, &folder), None, "");
    assert_eq!((again.format(), &texts(&again)[1][..]), (FileFormat::Hwp, "라마바!?"));
    // 사본을 떼어 낸 채로 원래 형식으로 돌아와도 서로 건드리지 않는다.
    let held = session.snapshot();
    session.save_as(&folder.path().join("다시.hwpx"), false, true).unwrap();
    let copy = folder.path().join("늦은 사본");
    held.write(&copy).unwrap();
    assert_eq!(Session::open(&copy, None, fonts()).unwrap().format(), FileFormat::Hwp);
}

#[test]
fn 암호_문서의_사본에도_암호가_걸린다() {
    let (folder, path, mut session) = on_disk();
    let password = Password::new("abc123");
    let open = |bytes: &[u8], password: Option<&Password>| Session::from_locked_bytes(bytes, password, fonts());
    session.set_password(Some(password.clone())).unwrap();
    let bytes = copied(&mut session, &folder);
    assert!(matches!(open(&bytes, None), Err(OpenError::Encrypted)));
    assert_eq!(texts(&open(&bytes, Some(&password)).unwrap())[1], "라마바!");

    // 암호를 풀었어도 저장하기 전이면 디스크의 문서는 아직 잠겨 있다. 사본이 그 내용을 드러내면 안 된다.
    session.save(false).unwrap();
    session.set_password(None).unwrap();
    let copy = folder.path().join("사본");
    let lost = session.snapshot().write(&copy).unwrap();
    assert!(lost[0].contains("암호"), "{lost:?}");
    assert!(matches!(
        open(&fs::read(&copy).unwrap(), None),
        Err(OpenError::Encrypted)
    ));
    assert!(matches!(Session::open(&path, None, fonts()), Err(OpenError::Encrypted)));
}

/// 되살린 문서는 저장한 적이 없지만 디스크의 원본과 사본은 잠겨 있다.
#[test]
fn 되살린_암호_문서에서_암호를_풀어도_저장하기_전의_사본은_잠겨_있다() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("잠긴 문서.hwpx");
    fs::copy("../../tests/fixtures/locked.hwpx", &path).unwrap();
    let password = Password::new("abc123");
    let is_locked = |bytes: &[u8]| {
        let opened = Session::from_locked_bytes(bytes, None, fonts());
        matches!(opened, Err(OpenError::Encrypted))
    };
    let mut session = Session::open(&path, Some(&password), fonts()).unwrap();
    session.type_text("비밀", Duration::ZERO).unwrap();
    let revision = session.revision().to_owned();
    let mut bytes = copied(&mut session, &folder);
    // 되살린 것이 또 갑자기 끝나도 같다.
    for round in 0..2 {
        let mut again = Session::recover(&bytes, Some(&password), Some(&path), &revision, fonts()).unwrap();
        assert!(again.is_modified());
        again.set_password(None).unwrap();
        bytes = copied(&mut again, &folder);
        assert!(is_locked(&bytes), "{round}");
    }
    // 저장하면 암호를 푼 것이 확정된다.
    let mut again = Session::recover(&bytes, Some(&password), Some(&path), &revision, fonts()).unwrap();
    again.set_password(None).unwrap();
    again.save(true).unwrap();
    assert!(!is_locked(&fs::read(&path).unwrap()));
    again.type_text("!", Duration::ZERO).unwrap();
    assert!(!is_locked(&copied(&mut again, &folder)));
}

#[test]
fn 조합하는_동안에도_앞서_친_글은_떼어_내고_조합은_이어진다() {
    let mut session = workshop();
    let when = std::time::Duration::from_secs(1);
    session.type_text("앞의 글", when).unwrap();
    session.set_composing("한", when).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let copy = folder.path().join("사본.hwpx");
    assert_eq!(session.snapshot().write(&copy).unwrap(), [""; 0]);
    assert_eq!(session.composing(), Some("한"));
    let first = |session: &Session| session.document().sections[0].paragraphs[0].plain_text();
    let again = Session::open(&copy, None, fonts()).unwrap();
    assert!(first(&again).contains("앞의 글") && !first(&again).contains('한'));
    session.commit_composing();
    assert!(first(&session).contains("앞의 글한"));
}

/// 사본을 쓰다 자리가 모자라면 앞에서 쓴 사본의 폴더에는 아무것도 남지 않는다.
#[test]
fn 쓸_수_없는_곳이면_이유를_말하고_아무것도_남기지_않는다() {
    let (folder, _, mut session) = on_disk();
    let missing = folder.path().join("없는 폴더/사본");
    assert!(session.snapshot().write(&missing).is_err());
    assert!(!missing.exists());
}

/// 저장이 막히는 문서일수록 사본이 있어야 한다. 구역을 나눈 이 문서는 2026-12-25에 저장 확인에서 막혔다.
#[test]
fn 저장이_막히는_문서도_사본은_남는다() {
    let folder = tempfile::tempdir().unwrap();
    let mut session = Session::open("../../tests/fixtures/typing.hwpx".as_ref(), None, fonts()).unwrap();
    session.run("section.split", json!({ "at": "s1/p5" })).unwrap();
    let again = recovered(&copied(&mut session, &folder), None, "");
    assert_eq!(again.document().sections.len(), 2);
    assert_eq!(texts(&again), texts(&session));
}

#[test]
fn 지난_때를_저장한_뒤의_사본도_그_파일의_암호를_따른다() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.hwpx");
    let password = Password::new("abc123");
    let mut session = sample();
    session.save_as(&file, false, true).unwrap();
    session.set_password(Some(password.clone())).unwrap();
    session.save(true).unwrap();
    session.set_password(None).unwrap();
    session.save(true).unwrap();
    let ids: Vec<_> = session.history().iter().map(|own| own.id).collect();
    let open = |name: &str, own: &Snapshot, password: Option<&Password>| {
        let copy = folder.path().join(name);
        own.write(&copy).unwrap();
        Session::open(&copy, password, fonts()).map(drop)
    };
    // 암호를 푼 채 저장했으니 그냥 열린다. 암호가 걸려 있던 때를 저장하면 그 사본도 잠근다.
    let ahead = session.snapshot();
    open("1", &ahead, None).unwrap();
    assert!(!session.is_before(&ahead));
    assert!(session.travel(ids[1]) && session.is_before(&ahead));
    session.save(true).unwrap();
    let ahead = ahead.following(&session);
    assert_eq!(ahead.revision(), session.revision());
    open("2", &ahead, None).unwrap_err();
    open("3", &ahead, Some(&password)).unwrap();
    // 다시 풀린 채로 저장하면 걸어 두었던 것을 푼다.
    assert!(session.travel(ids[2]));
    session.save(true).unwrap();
    open("4", &ahead.following(&session), None).unwrap();
}
