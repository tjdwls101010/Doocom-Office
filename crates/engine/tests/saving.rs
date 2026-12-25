//! 원칙 5: 저장은 원본을 망가뜨릴 수 없다.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use doocom_engine::{FileFormat, OpenError, Password, SaveError, Session};
use serde_json::json;
use std::io::{Cursor, Write};
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};
use tempfile::TempDir;

fn on_disk() -> (TempDir, PathBuf, Session) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("보고서.hwpx");
    fs::write(&path, sample_bytes()).unwrap();
    let mut session = Session::open(&path, None, fonts()).unwrap();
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
    // exFAT처럼 파일 속성을 담지 못하는 볼륨에서는 macOS가 `파일`마다 `._파일`을 짝으로 만든다. 짝이 없는 것은 남겨 드러낸다.
    let paired = names.clone();
    names.retain(|name| {
        !name
            .strip_prefix("._")
            .is_some_and(|file| paired.iter().any(|other| other == file))
    });
    names.sort();
    names
}

fn second_paragraph(path: &std::path::Path) -> String {
    texts(&Session::open(path, None, fonts()).unwrap())[1].clone()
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

/// 임시 파일이 생긴 뒤, 자리를 바꾸기 전에 다른 프로그램이 저장하는 상황을 만든다. 언제 끼어들었든 그 프로그램의 내용은 어딘가에 남아 있어야 한다.
fn interrupted_saves(folder: &std::path::Path, name: &str) -> usize {
    let mut conflicts = 0;
    for round in 0..60 {
        let folder = folder.join(round.to_string());
        fs::create_dir(&folder).unwrap();
        let path = folder.join(name);
        fs::write(&path, sample_bytes()).unwrap();
        // 번갈아 연 파일에 저장하고, 다른 파일을 열어 이 자리에 덮어쓴다.
        let opened = if round % 2 == 0 {
            path.clone()
        } else {
            folder.join("원본.hwpx")
        };
        fs::write(&opened, sample_bytes()).unwrap();
        let mut session = Session::open(&opened, None, fonts()).unwrap();
        let params = json!({ "at": "s1/p2", "text": "우리 글" });
        session.run("text.insert", params).unwrap();
        let theirs = format!("다른 프로그램의 내용 {round}");
        let intruder = std::thread::spawn({
            let (folder, path, theirs) = (folder.to_owned(), path.clone(), theirs.clone());
            move || {
                let started = std::time::Instant::now();
                let ours = |entry: &fs::DirEntry| entry.file_name().to_string_lossy().starts_with(".doocom-");
                while started.elapsed().as_secs() < 5 && !fs::read_dir(&folder).unwrap().flatten().any(|e| ours(&e)) {}
                fs::write(&path, theirs).unwrap();
            }
        });
        let result = if round % 2 == 0 {
            session.save(false)
        } else {
            session.save_as(&path, true, false)
        };
        intruder.join().unwrap();
        let contents = || {
            fs::read_dir(folder)
                .unwrap()
                .flatten()
                .map(|entry| (entry.path(), fs::read(entry.path()).unwrap_or_default()))
        };
        assert!(
            contents().any(|(_, content)| content == theirs.as_bytes()),
            "{round}번째: 내용이 사라졌다. {result:?}"
        );
        if let Err(SaveError::ChangedDuringSave { kept, .. }) = &result {
            conflicts += 1;
            assert_eq!(fs::read_to_string(kept).unwrap(), theirs);
            assert_eq!(second_paragraph(&path), "라마바우리 글", "우리 문서도 저장됐다");
            session.undo();
            session.save(false).unwrap();
            assert_eq!(second_paragraph(&path), "라마바", "다음 저장도 방금 저장한 파일로 간다");
        }
    }
    conflicts
}

#[test]
fn 저장하는_순간에_다른_프로그램이_저장해도_그_내용이_남는다() {
    // 충돌 파일의 이름에는 원래 이름에 설명이 붙는다. 이미 긴 이름이면 파일 시스템의 한계를 넘는다.
    for name in [
        "보고서.hwpx".to_owned(),
        format!("{}.hwpx", "a".repeat(240)),
        format!("{}.hwpx", "가".repeat(80)),
    ] {
        let folder = tempfile::tempdir().unwrap();
        let conflicts = interrupted_saves(folder.path(), &name);
        assert!(conflicts > 0, "한 번도 끼어들지 못했으면 시험한 것이 없다");
    }
}

/// `DOOCOM_TEST_VOLUME`에 맞바꾸기를 모르는 파일 시스템(exFAT 등)의 폴더를 주면 거기서도 확인한다. 볼륨을 만들어 돌리는 명령은 `cargo xtask exfat-test`다.
#[test]
fn 맞바꾸기를_모르는_파일_시스템에서도_내용이_남는다() {
    let Some(volume) = std::env::var_os("DOOCOM_TEST_VOLUME") else {
        return;
    };
    let folder = tempfile::tempdir_in(volume).unwrap();
    // Finder가 넘기는 한글 이름은 풀어 쓴 꼴(ㅂㅗㄱㅗㅅㅓ)일 수 있다.
    let decomposed = "\u{1107}\u{1169}\u{1100}\u{1169}\u{1109}\u{1165}.hwpx";
    for name in ["보고서.hwpx", decomposed] {
        let folder = tempfile::tempdir_in(folder.path()).unwrap();
        interrupted_saves(folder.path(), name);
        let folder = tempfile::tempdir_in(folder.path()).unwrap();
        let path = folder.path().join(name);
        fs::write(&path, sample_bytes()).unwrap();
        let mut session = Session::open(&path, None, fonts()).unwrap();
        let params = json!({ "at": "s1/p2", "text": "!" });
        session.run("text.insert", params).unwrap();
        session.save(false).unwrap();
        assert_eq!((second_paragraph(&path).as_str(), names(&folder).len()), ("라마바!", 1));
        session.save_as(&folder.path().join("사본.hwpx"), false, false).unwrap();
        assert!(matches!(
            session.save_as(&path, false, false),
            Err(SaveError::AlreadyExists(_))
        ));
        assert_eq!(names(&folder).len(), 2);
    }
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
    let mut session = Session::open(&link, None, fonts()).unwrap();
    session
        .run("text.insert", json!({ "at": "s1/p2", "text": "!" }))
        .unwrap();
    session.save(false).unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(second_paragraph(&path), "라마바!");
}

#[test]
fn 잃는_것이_있으면_알리고_멈춘다() {
    // 모델이 컨트롤의 자리로 쓰는 글자라 글로는 담지 못한다.
    let body = "<hp:t>가\u{fffc}나</hp:t>";
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.hwpx");
    fs::write(&path, hwpx(&[("<hp:t>가</hp:t>", &[]), (body, &[])])).unwrap();
    let mut session = Session::open(&path, None, fonts()).unwrap();
    session
        .run("text.insert", json!({ "at": "s1/p2", "text": "!" }))
        .unwrap();
    let before = fs::read(&path).unwrap();
    let Err(SaveError::WouldLose(lost)) = session.save(false) else {
        panic!("알리지 않고 저장했다")
    };
    assert!(lost[0].contains("담을 수 없는 글자"), "{lost:?}");
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(session.save(true).unwrap().lost, lost);
}

#[test]
fn 잃는_것을_쪽과_화면에서_부르는_이름으로_묶어_말한다() {
    let mut session = workshop();
    // 4번 문단의 표는 둘째 쪽에, 5번 문단의 그림은 셋째 쪽에 놓인다.
    session.run("page.break", json!({ "at": "s1/p4" })).unwrap();
    let mut is_on = |page: usize, object: &str| {
        let objects = session.geometry(page).objects;
        objects.iter().any(|own| own.object.to_string() == object)
    };
    assert!(is_on(1, "s1/p4/t1") && is_on(2, "s1/p5/o1"));
    // 형식 crate가 적는 꼴 그대로다. 4번 문단에는 표가, 5번 문단에는 그림과 글상자가 있다.
    let lost = [
        "구역 1 문단 9: 모르는 것",
        "구역 1 문단 4: 원본이 없는 컨트롤 Table",
        "구역 1 문단 5의 1번째 컨트롤: 원본이 없는 컨트롤 Shape",
        "구역 1 문단 5의 2번째 컨트롤: 원본이 없는 컨트롤 Shape",
        "구역 1 문단 5의 2번째 컨트롤: 원본이 없는 컨트롤 Shape",
        "구역 1 문단 5: 원본이 없는 컨트롤 Note",
        "구역 1 문단 4: 원본이 없는 컨트롤 Note",
        "구역 1 문단 2: 스타일 번호 299",
        "구역 1 문단 1: 스타일 번호 299",
        // 영역 표시는 순번 없이 적는다. 같은 문단의 표나 그림을 잃는다고 하면 안 된다.
        "구역 1 문단 4: 원본이 없는 컨트롤 Mark",
        "구역 9 문단 1: 원본이 없는 컨트롤 Shape",
        "바뀐 그림 목록",
    ];
    assert_eq!(
        session.losses_told(&lost.map(str::to_owned)),
        [
            "1쪽 스타일 번호 299 2곳",
            "2쪽 표 1개",
            "2쪽 각주나 미주 1개",
            "2쪽 형광펜이나 변경 추적 같은 표시 1개",
            "3쪽 그림 1개",
            "3쪽 글상자 2개",
            "3쪽 각주나 미주 1개",
            "구역 1 문단 9: 모르는 것",
            "그림이나 도형 1개",
            "바뀐 그림 목록",
        ]
    );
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

/// "가나다라" 한 문단에서 "나다"에 형광펜이 있는 hwp. 표시 한 쌍까지 여섯 자리다: 가[나다]라
fn highlighted() -> Session {
    let [para_header, para_text, para_shapes, para_ranges, counts] = [66, 67, 68, 70, 16];
    let words = |values: &[u32]| values.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>();
    let record =
        |tag: u32, level: u32, data: &[u8]| [&words(&[tag | level << 10 | (data.len() as u32) << 20]), data].concat();
    let text: Vec<u8> = "가나다라\r".encode_utf16().flat_map(u16::to_le_bytes).collect();
    // 글자 수(마지막 문단 표시), 컨트롤 표시, 문단 모양, 스타일과 나눔, 글자 모양·영역·줄의 수
    let header = [&words(&[5 | 1 << 31, 0, 0])[..], &[1, 0, 1, 0, 0, 0, 0, 0, 0, 0]].concat();
    let section = [
        record(para_header, 0, &header),
        record(para_text, 1, &text),
        record(para_shapes, 1, &words(&[0, 0])),
        record(para_ranges, 1, &words(&[1, 3, 0x0200_FF00])),
    ]
    .concat();
    let mut sections = vec![1, 0];
    sections.resize(26, 0);
    let mut file_header = b"HWP Document File".to_vec();
    file_header.resize(32, 0);
    file_header.extend(words(&[0x0501_0001, 0]));
    file_header.resize(256, 0);
    let mut file = cfb::CompoundFile::create(Cursor::new(vec![])).unwrap();
    file.create_storage("/BodyText").unwrap();
    let info = record(counts, 0, &sections);
    for (name, bytes) in [
        ("/FileHeader", file_header),
        ("/DocInfo", info),
        ("/BodyText/Section0", section),
    ] {
        file.create_stream(name).unwrap().write_all(&bytes).unwrap();
    }
    file.flush().unwrap();
    Session::from_bytes(&file.into_inner().into_inner(), fonts()).unwrap()
}

#[test]
fn 형광펜_가운데서_문단을_나눠도_저장된다() {
    let mut session = highlighted();
    let params = json!({ "at": "s1/p1@3", "text": "\n" });
    session.run("text.insert", params).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("형광펜.hwp");
    session.save_as(&path, false, false).unwrap();
    let saved = Session::open(&path, None, fonts()).unwrap();
    assert_eq!(texts(&saved), ["가나", "다라"]);
    // 파일은 영역을 문단마다 적으므로 한 쌍이 두 쌍이 된다: 가[나] / [다]라
    let marks = saved
        .document()
        .paragraphs()
        .map(|(_, paragraph)| paragraph.inlines().len());
    assert_eq!(marks.collect::<Vec<_>>(), [2, 2]);
}

fn reopened(session: &mut Session) -> Session {
    let (bytes, report) = session.to_bytes().unwrap();
    assert_eq!(report.lost, Vec::<String>::new());
    Session::from_bytes(&bytes, fonts()).unwrap()
}

/// 문단마다의 글과 컨트롤의 수
fn shape(session: &Session) -> Vec<(String, usize)> {
    let paragraphs = session.document().paragraphs();
    paragraphs.map(|(_, p)| (p.plain_text(), p.inlines().len())).collect()
}

#[test]
fn 형광펜의_한쪽_끝만_지우면_남은_글의_형광펜은_그대로다() {
    // 가[나다]라
    for (from, to, text, marks) in [
        ("@3", "", "가나", 2),
        ("@0", "@3", "다라", 2),
        ("@1", "@5", "가라", 0),
        ("@2", "@4", "가라", 2),
    ] {
        let mut session = highlighted();
        let params = json!({ "from": format!("s1/p1{from}"), "to": format!("s1/p1{to}") });
        session.run("text.delete", params).unwrap();
        assert_eq!(
            shape(&reopened(&mut session)),
            [(text.to_owned(), marks)],
            "{from}..{to}"
        );
    }
}

#[test]
fn 보이지_않는_것은_글을_지워도_남고_짝이_모두_든_누름틀은_지워진다() {
    let field = r#"<hp:ctrl><hp:fieldBegin id="7" type="CLICK_HERE"/></hp:ctrl><hp:t>나다</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="7"/></hp:ctrl>"#;
    let hidden = r#"<hp:t>라</hp:t><hp:ctrl><hp:bookmark name="여기"/></hp:ctrl><hp:ctrl><hp:footNote number="1"/></hp:ctrl><hp:t>마</hp:t>"#;
    let bytes = hwpx(&[("<hp:t>가</hp:t>", &[]), (field, &[]), (hidden, &[])]);
    // 누름틀의 끝까지, 누름틀의 가운데까지, 각주를 넘어서까지. 첫 문단에는 구역 설정이 하나 있다.
    for (from, to, expected) in [
        ("s1/p1@2", "s1/p2", vec![("가", 1), ("라마", 2)]),
        ("s1/p1@2", "s1/p2@2", vec![("가다", 3), ("라마", 2)]),
        ("s1/p2@2", "s1/p3@3", vec![("가", 1), ("나마", 4)]),
    ] {
        let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
        session.run("text.delete", json!({ "from": from, "to": to })).unwrap();
        let expected: Vec<_> = expected
            .into_iter()
            .map(|(text, count)| (text.to_owned(), count))
            .collect();
        assert_eq!(shape(&reopened(&mut session)), expected, "{from}..{to}");
    }
}

#[test]
fn 화살표와_지우기는_보이지_않는_표시에서_멈추지_않는다() {
    use doocom_engine::Motion;
    let mut session = highlighted();
    session.move_caret(Motion::DocumentEnd, false);
    let mut stops = vec![];
    for _ in 0..5 {
        stops.push(session.caret().offset);
        session.move_caret(Motion::Left, false);
    }
    // 가[나다]라: 라의 앞, 다의 앞, 나의 앞, 가의 앞에서 한 번씩 서고 더 가지 않는다.
    assert_eq!(stops, [6, 5, 3, 2, 0]);
    let mut stops = vec![];
    for _ in 0..4 {
        session.move_caret(Motion::Right, false);
        stops.push(session.caret().offset);
    }
    assert_eq!(stops, [1, 3, 4, 6]);
    session.move_caret(Motion::DocumentEnd, false);
    for text in ["가나다", "가나", "가", ""] {
        session.delete_backward().unwrap();
        assert_eq!(texts(&session), [text]);
    }
}

#[test]
fn 읽기_전용_파일은_덮어쓰지_않고_다른_이름으로는_저장된다() {
    let (folder, path, mut session) = on_disk();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    assert!(matches!(session.save(false), Err(SaveError::ReadOnly(_))));
    assert!(matches!(
        session.save_as(&path, true, false),
        Err(SaveError::ReadOnly(_))
    ));
    assert_eq!(fs::read(&path).unwrap(), sample_bytes());
    let copy = folder.path().join("사본.hwpx");
    session.save_as(&copy, false, false).unwrap();
    assert_eq!(second_paragraph(&copy), "라마바새 글");
}

const GA: &str = "<hp:t>가</hp:t>";

#[test]
fn 고치지_않은_문서는_어떤_배치든_바이트_그대로_저장된다() {
    // 쪽이 바뀌는 자리의 높이가 앞줄과 같은 문서, 줄 정보가 없는 문단이 앞에 있는 문서
    let same_height = hwpx(&[(GA, &[(0, 0)]), (GA, &[(0, 1600)]), (GA, &[(0, 1600)])]);
    let without_lines = hwpx(&[(GA, &[(0, 0)]), (GA, &[]), (GA, &[(0, 1600)]), (GA, &[(0, 3200)])]);
    for bytes in [same_height, without_lines] {
        let (saved, report) = Session::from_bytes(&bytes, fonts()).unwrap().to_bytes().unwrap();
        assert!(saved == bytes, "{:?}", report.rewritten);
    }
}

#[test]
fn 고쳐서_저장한_문서를_다시_열어도_줄의_자리가_같다() {
    let tops = |session: &mut Session| -> Vec<Vec<(usize, i32)>> {
        let pages = session.pages().iter();
        let line = |line: &doocom_layout::PageLine| (line.path.index(), line.line.top.0);
        pages.map(|page| page.lines().iter().map(line).collect()).collect()
    };
    // 쪽 중간에 겹쳐 있던 두 줄이 다음 쪽의 맨 위로 밀린다.
    let overlapping: (&str, &[(usize, i32)]) = ("<hp:t>가나다라</hp:t>", &[(0, 8000), (2, 8000)]);
    let mut pushed = vec![
        (GA, &[(0, 0)][..]),
        (GA, &[(0, 1600)]),
        (GA, &[(0, 3200)]),
        (GA, &[(0, 4800)]),
        (GA, &[(0, 6400)]),
    ];
    pushed.push(overlapping);
    // 줄 끝에 빈칸이 길게 매달린다.
    let hanging = vec![(GA, &[(0, 0)][..]), (GA, &[(0, 4800)])];
    for (paragraphs, at, text) in [(pushed, "s1/p1", "\n".to_owned()), (hanging, "s1/p2", " ".repeat(60))] {
        let mut session = Session::from_bytes(&hwpx(&paragraphs), fonts()).unwrap();
        session.run("text.insert", json!({ "at": at, "text": text })).unwrap();
        let bytes = session.to_bytes().unwrap().0;
        let mut again = Session::from_bytes(&bytes, fonts()).unwrap();
        assert_eq!(tops(&mut session), tops(&mut again), "{at}");
    }
}

#[test]
fn 암호를_걸면_저장한_파일에_걸리고_되돌릴_수_있다() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("암호.hwpx");
    let mut session = sample();
    for refused in ["", "한글", "a\n"] {
        assert!(
            session.set_password(Some(Password::new(refused))).is_err(),
            "{refused:?}"
        );
    }
    let password = Password::new("abc 123!");
    session.set_password(Some(password.clone())).unwrap();
    assert!(session.is_modified());
    session.save_as(&path, false, false).unwrap();
    assert!(matches!(Session::open(&path, None, fonts()), Err(OpenError::Encrypted)));
    let wrong = Password::new("abc");
    assert!(matches!(
        Session::open(&path, Some(&wrong), fonts()),
        Err(OpenError::WrongPassword)
    ));
    let mut again = Session::open(&path, Some(&password), fonts()).unwrap();
    assert_eq!(texts(&again), texts(&session));

    // 암호를 푸는 것도 명령 하나라서 되돌리면 다시 걸린다.
    again.set_password(None).unwrap();
    assert!(again.undo() && !again.is_modified());
    again.set_password(None).unwrap();
    again.save(false).unwrap();
    assert!(Session::open(&path, None, fonts()).is_ok());
}

/// 이름의 확장자가 형식을 정한다. 속과 이름이 다른 파일을 만들지 않는다.
#[test]
fn 다른_형식의_이름으로_저장하면_형식이_바뀐다() {
    let folder = tempfile::tempdir().unwrap();
    let mut session = workshop();
    let before = texts(&session);
    let path = folder.path().join("바꿈.HWP");
    session.save_as(&path, false, false).unwrap();
    assert!(fs::read(&path).unwrap().starts_with(&[0xD0, 0xCF, 0x11, 0xE0]));
    assert_eq!(session.format(), FileFormat::Hwp);
    let again = Session::open(&path, None, fonts()).unwrap();
    assert_eq!((again.format(), texts(&again)), (FileFormat::Hwp, before.clone()));

    // 바꾼 뒤에도 이어서 고치고 되돌리고 저장할 수 있다. 그림도 남아 있다.
    session
        .run("text.insert", json!({ "at": "s1/p1@0", "text": "뒤" }))
        .unwrap();
    session.save(false).unwrap();
    assert!(session.undo());
    session.save(false).unwrap();
    let again = Session::open(&path, None, fonts()).unwrap();
    assert_eq!(texts(&again), before);
    let pictures = |own: &Session| own.document().resources.as_slice().len();
    assert_eq!(pictures(&again), pictures(&session));

    // 형식을 말하지 않는 이름은 지금의 형식이다.
    for name in ["사본", "사본.bak"] {
        let path = folder.path().join(name);
        session.save_as(&path, false, false).unwrap();
        assert!(fs::read(&path).unwrap().starts_with(&[0xD0, 0xCF, 0x11, 0xE0]));
    }
    let back = folder.path().join("돌아옴.hwpx");
    session.save_as(&back, false, false).unwrap();
    assert!(fs::read(&back).unwrap().starts_with(b"PK"));
    assert_eq!(texts(&Session::open(&back, None, fonts()).unwrap()), before);
}

/// 암호 문서는 어떤 형식으로 저장하든 암호가 유지된다(계획의 원칙 5).
#[test]
fn 형식을_바꿔도_암호가_유지된다() {
    let folder = tempfile::tempdir().unwrap();
    let password = Password::new("secret-1");
    let mut session = workshop();
    session.set_password(Some(password.clone())).unwrap();
    for name in ["가.hwp", "나.hwpx"] {
        let path = folder.path().join(name);
        session.save_as(&path, false, false).unwrap();
        assert!(
            matches!(Session::open(&path, None, fonts()), Err(OpenError::Encrypted)),
            "{name}"
        );
        assert!(Session::open(&path, Some(&password), fonts()).is_ok(), "{name}");
    }
}

/// 형식을 바꾸면서 잃는 것은 먼저 말하고, 허락받은 뒤에는 저장할 때마다 다시 묻지 않는다.
#[test]
fn 허락한_손실은_다시_묻지_않는다() {
    let folder = tempfile::tempdir().unwrap();
    let mut session = workshop();
    let hwp = folder.path().join("가.hwp");
    session.save_as(&hwp, false, false).unwrap();
    // hwpx에는 쪽 번호를 직접 정하는 자리가 없다.
    session
        .run("section.format", json!({ "at": "s1/p1", "set": { "page_start": 5 } }))
        .unwrap();
    session.save(false).unwrap();
    let hwpx = folder.path().join("나.hwpx");
    assert!(matches!(
        session.save_as(&hwpx, false, false),
        Err(SaveError::WouldLose(_))
    ));
    assert!(
        !hwpx.exists() && session.format() == FileFormat::Hwp,
        "묻기만 하고 바꾸지 않았다"
    );
    session.save_as(&hwpx, false, true).unwrap();
    session
        .run("text.insert", json!({ "at": "s1/p1@0", "text": "뒤" }))
        .unwrap();
    session.save(false).unwrap();
}

/// 고치지 않은 문단의 저장된 줄은 형식을 바꿔도 그대로여야 한다. 한글이 적은 줄 자리(600)는 우리가 나누면 나오지 않는 값이다.
#[test]
fn 형식을_바꿔도_저장된_줄이_남는다() {
    let folder = tempfile::tempdir().unwrap();
    let bytes = hwpx(&[("가나다라마바사", &[(0, 600), (3, 2200)]), ("아자차카", &[(0, 3800)])]);
    let tops = |own: &mut Session| -> Vec<Vec<(usize, i32)>> {
        let pages = own.pages();
        let lines = |page: &doocom_layout::Page| {
            page.lines()
                .iter()
                .map(|own| (own.line.start, own.line.top.0))
                .collect()
        };
        pages.iter().map(|page| lines(page)).collect()
    };
    let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
    let before = tops(&mut session);
    for name in ["가.hwp", "나.hwpx"] {
        let path = folder.path().join(name);
        session.save_as(&path, false, false).unwrap();
        assert_eq!(
            tops(&mut Session::open(&path, None, fonts()).unwrap()),
            before,
            "{name}"
        );
    }
}

/// 연 형식은 내용으로 정한다. 이름이 다른 파일이나 링크를 그냥 저장하는 것은 형식을 바꾸라는 말이 아니다.
#[test]
fn 그냥_저장은_이름과_상관없이_연_형식을_지킨다() {
    let folder = tempfile::tempdir().unwrap();
    let mut session = workshop();
    let hwp = folder.path().join("속.hwp");
    session.save_as(&hwp, false, false).unwrap();
    let misnamed = folder.path().join("이름만.hwpx");
    fs::copy(&hwp, &misnamed).unwrap();
    let link = folder.path().join("링크.hwpx");
    std::os::unix::fs::symlink(&hwp, &link).unwrap();
    for path in [&misnamed, &link] {
        let mut session = Session::open(path, None, fonts()).unwrap();
        session
            .run("text.insert", json!({ "at": "s1/p1@0", "text": "뒤" }))
            .unwrap();
        session.save(false).unwrap();
        assert_eq!(session.format(), FileFormat::Hwp);
        assert!(
            fs::read(path).unwrap().starts_with(&[0xD0, 0xCF, 0x11, 0xE0]),
            "{}",
            path.display()
        );
    }
    // 덮어쓰는 링크도, 실제로 쓰이는 파일의 이름이 형식을 정한다.
    let bare = folder.path().join("확장자 없는 링크");
    std::os::unix::fs::symlink(&hwp, &bare).unwrap();
    workshop().save_as(&bare, true, false).unwrap();
    assert!(fs::read(&hwp).unwrap().starts_with(&[0xD0, 0xCF, 0x11, 0xE0]));
}

/// 다른 형식에 들렀다 돌아와도 처음의 원본에 고친 것만 적는다.
#[test]
fn 원래_형식으로_돌아오면_원본이_남아_있다() {
    let folder = tempfile::tempdir().unwrap();
    let original = sample_bytes();
    let mut session = Session::from_bytes(&original, fonts()).unwrap();
    session.save_as(&folder.path().join("가.hwp"), false, true).unwrap();
    let back = folder.path().join("나.hwpx");
    let report = session.save_as(&back, false, false).unwrap();
    assert_eq!(report.lost, Vec::<String>::new());
    assert_eq!(fs::read(&back).unwrap(), original);
}

/// 허락한 것은 그 문단의 손실이다. 다른 문단에서 같은 종류를 새로 잃으면 다시 묻는다.
#[test]
fn 다른_곳의_같은_손실은_다시_묻는다() {
    let folder = tempfile::tempdir().unwrap();
    let mut session = workshop();
    let path = folder.path().join("가.hwpx");
    let pixel = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let run = |own: &mut Session, id: &str, params| own.run(id, params).map(|_| ()).unwrap();
    run(&mut session, "picture.insert", json!({ "at": "s1/p2", "data": pixel }));
    session.save_as(&path, false, false).unwrap();
    // hwpx에는 무늬 효과의 이름이 없다.
    let effect = |object: &str, name: &str| json!({ "object": object, "set": { "effect": name } });
    run(&mut session, "picture.format", effect("s1/p5/o1", "pattern"));
    assert!(matches!(session.save(false), Err(SaveError::WouldLose(_))));
    session.save(true).unwrap();
    // 앞에 문단이 끼어 자리가 밀려도 같은 손실이다.
    run(
        &mut session,
        "text.insert",
        json!({ "at": "s1/p1", "text": "새 문단\n" }),
    );
    session.save(false).unwrap();
    run(&mut session, "picture.format", effect("s1/p6/o1", "original"));
    run(&mut session, "picture.format", effect("s1/p3/o1", "pattern"));
    assert!(matches!(session.save(false), Err(SaveError::WouldLose(lost)) if lost.len() == 1));
}

/// 우리가 저장하기 전에 파일을 열어 둔 프로그램은, 그 이름이 우리 파일로 바뀐 뒤에도 옛 파일에 쓴다. 그 내용도 남아야 한다.
#[test]
fn 먼저_열어_둔_프로그램이_뒤늦게_쓴_내용도_남는다() {
    use std::os::unix::fs::MetadataExt;
    for round in 0..5 {
        let (folder, path, mut session) = on_disk();
        let theirs = format!("뒤늦게 쓴 내용 {round}");
        let mut held = fs::OpenOptions::new().write(true).open(&path).unwrap();
        let intruder = std::thread::spawn({
            let theirs = theirs.clone();
            move || {
                // 자리가 바뀌고, 확인을 마친 옛 파일의 이름이 사라진 바로 뒤에 쓴다.
                let started = std::time::Instant::now();
                while started.elapsed().as_secs() < 5 && held.metadata().unwrap().nlink() > 0 {}
                held.set_len(0).unwrap();
                held.write_all(theirs.as_bytes()).unwrap();
            }
        });
        let result = session.save(false);
        intruder.join().unwrap();
        let Err(SaveError::ChangedDuringSave { kept, .. }) = result else {
            panic!("{round}번째: {result:?}, {:?}", names(&folder));
        };
        assert_eq!(fs::read_to_string(kept).unwrap(), theirs);
        assert_eq!(
            texts(&Session::open(&path, None, fonts()).unwrap())[1],
            texts(&session)[1]
        );
    }
}

/// 다른 프로그램이 만든 문서에는 구역 정의가 없기도 하다(`hancom-affect-spacing-135.hwpx`). 용지나 개요를 바꾸면 적을 곳이 필요해 정의를 새로 놓는다. 그것을 내용이 달라진 것으로 보고 저장을 거절하지 않는다.
#[test]
fn 구역_정의가_없는_문서도_용지를_바꿔_저장한다() {
    let bare = |section: String| {
        let end = section.find("</hp:secPr>").unwrap() + "</hp:secPr>".len();
        section[..section.find("<hp:secPr>").unwrap()].to_owned() + &section[end..]
    };
    let bytes = hwpx_with(&[("<hp:t>가나다</hp:t>", &[]), ("<hp:t>라마바</hp:t>", &[])], bare);
    let folder = tempfile::tempdir().unwrap();
    for name in ["보고서.hwpx", "보고서.hwp"] {
        let mut session = Session::from_bytes(&bytes, fonts()).unwrap();
        let first = &session.document().sections[0].paragraphs[0];
        assert_eq!(first.controls().count(), 0);
        session
            .run("page.setup", json!({ "at": "s1/p1", "set": { "left": "17mm" } }))
            .unwrap();
        let path = folder.path().join(name);
        let report = session.save_as(&path, false, false).unwrap();
        assert_eq!(report.lost, [""; 0]);
        let again = Session::open(&path, None, fonts()).unwrap();
        assert_eq!(
            again.document().sections[0].page.left,
            session.document().sections[0].page.left
        );
        assert_eq!(texts(&again), ["가나다", "라마바"]);
        // 이어서 고쳐 저장해도 된다.
        session
            .run("text.insert", json!({ "at": "s1/p1@0", "text": "새" }))
            .unwrap();
        session.save(false).unwrap();
        assert_eq!(
            texts(&Session::open(&path, None, fonts()).unwrap()),
            ["새가나다", "라마바"]
        );
    }
}

/// hwp의 문단은 스타일을 한 바이트 번호로 가리켜 256번째부터는 담지 못한다. 잃는 것을 허락했으면 저장된다. 말하지 않은 것이 달라졌을 때만 멈춘다.
#[test]
fn 허락한_손실이_있는_문단_때문에_저장이_멈추지_않는다() {
    let opened = doocom_hwpx::read(&sample_bytes()).unwrap().document;
    let mut document = opened.clone();
    let styles = std::sync::Arc::make_mut(&mut document.styles);
    for number in 0..300 {
        styles.named.push(doocom_model::style::NamedStyle {
            name: format!("스타일 {number}"),
            ..Default::default()
        });
    }
    let (bytes, _) = doocom_hwp5::write(&document, &Default::default(), None, None).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("보고서.hwp");
    fs::write(&path, bytes).unwrap();
    let mut session = Session::open(&path, None, fonts()).unwrap();
    session
        .run(
            "style.apply",
            json!({ "from": "s1/p2", "to": "s1/p2", "style": "스타일 299" }),
        )
        .unwrap();
    session
        .run("text.insert", json!({ "at": "s1/p2", "text": "!" }))
        .unwrap();
    let Err(SaveError::WouldLose(lost)) = session.save(false) else {
        panic!("잃는 것을 묻지 않았다")
    };
    assert_eq!(lost, ["구역 1 문단 2: 스타일 번호 299"]);
    assert_eq!(session.save(true).unwrap().lost, lost);
    assert_eq!(second_paragraph(&path), "라마바!");
}

/// 목차의 이름과 파일 이름이 다른, 다른 프로그램이 만든 문서. 새 그림의 파일이 원래 있던 것과 겹치면 저장이 원래 그림을 바꿔 놓는다.
#[test]
fn 그림을_넣어도_원래_그림의_파일은_그대로다() {
    use std::io::Read;
    let folder = tempfile::tempdir().unwrap();
    let mut old = zip::ZipArchive::new(Cursor::new(sample_bytes())).unwrap();
    let mut new = zip::ZipWriter::new(Cursor::new(vec![]));
    for index in 0..old.len() {
        let mut file = old.by_index(index).unwrap();
        let name = file.name().unwrap().replace("image1.png", "image2.png");
        let mut data = vec![];
        file.read_to_end(&mut data).unwrap();
        if name.ends_with(".hpf") {
            let text = String::from_utf8(data).unwrap();
            data = text
                .replace(
                    r#"id="image1" href="BinData/image1.png""#,
                    r#"id="photo" href="BinData/image2.png""#,
                )
                .into_bytes();
        } else if name == "BinData/image2.png" {
            data = b"original".to_vec();
        }
        new.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        new.write_all(&data).unwrap();
    }
    let path = folder.path().join("a.hwpx");
    fs::write(&path, new.finish().unwrap().into_inner()).unwrap();
    fs::write(folder.path().join("new.png"), PNG).unwrap();
    let mut session = Session::open(&path, None, fonts()).unwrap();
    let params = json!({ "at": "s1/p2", "file": folder.path().join("new.png") });
    session.run("picture.insert", params).unwrap();
    session.save(false).unwrap();
    let mut saved = zip::ZipArchive::new(Cursor::new(fs::read(&path).unwrap())).unwrap();
    let mut data = vec![];
    saved
        .by_name("BinData/image2.png")
        .unwrap()
        .read_to_end(&mut data)
        .unwrap();
    assert_eq!(data, b"original");
}

#[test]
fn 암호가_걸려_있는지와_저장하면_어떻게_되는지_안다() {
    use doocom_engine::Lock;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.hwpx");
    let mut session = Session::new(doocom_engine::FileFormat::Hwpx, fonts());
    assert_eq!(session.lock(), Lock::None);
    let [first, second] = ["x", "y"].map(|own| Password::new(own.repeat(6)));
    session.set_password(Some(first.clone())).unwrap();
    assert_eq!(session.lock(), Lock::WillLock);
    session.save_as(&path, true, false).unwrap();
    assert_eq!(session.lock(), Lock::Locked);
    let mut session = Session::open(&path, Some(&first), fonts()).unwrap();
    assert_eq!(session.lock(), Lock::Locked);
    session.set_password(Some(second)).unwrap();
    assert_eq!(session.lock(), Lock::WillChange);
    session.set_password(None).unwrap();
    assert_eq!(session.lock(), Lock::WillUnlock);
    session.save(false).unwrap();
    assert_eq!(session.lock(), Lock::None);
    // 저장한 적 없는 암호 문서를 되살려 풀면, 풀릴 파일이 없다.
    let bytes = {
        session.set_password(Some(first.clone())).unwrap();
        session.to_bytes().unwrap().0
    };
    let mut again = Session::recover(&bytes, Some(&first), None, "", fonts()).unwrap();
    assert_eq!(again.lock(), Lock::WillLock);
    again.set_password(None).unwrap();
    assert_eq!(again.lock(), Lock::None);
}

#[test]
fn 복제한_문서는_내용과_배치가_같고_저장한_적이_없다() {
    use doocom_engine::Lock;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.hwpx");
    fs::write(&path, hwpx(&[(GA, &[(0, 0)]), (GA, &[(0, 1900)]), (GA, &[(0, 3800)])])).unwrap();
    let mut session = Session::open(&path, None, fonts()).unwrap();
    session
        .run("text.insert", json!({ "at": "s1/p3", "text": "고친 " }))
        .unwrap();
    session.set_password(Some(Password::new("x".repeat(6)))).unwrap();
    let mut twin = session.duplicate();
    let tops = |session: &mut Session| -> Vec<f64> {
        let page = session.pages().iter().next().unwrap().clone();
        page.lines().iter().map(|line| page.top_of(line)).collect()
    };
    assert_eq!(tops(&mut twin), tops(&mut session));
    // 한글이 300씩 띄워 적은 줄의 자리를 이어받는다. 우리가 다시 나누면 1600씩이다.
    assert_eq!(tops(&mut twin)[1] - tops(&mut twin)[0], 1900.0);
    assert_eq!(texts(&twin), texts(&session));
    assert!(twin.is_modified() && !twin.can_undo());
    assert_eq!(twin.lock(), Lock::WillLock);
    assert!(
        matches!(twin.save(false), Err(SaveError::NoPath)),
        "저장할 자리를 모른다"
    );
    twin.run("text.insert", json!({ "at": "s1/p1", "text": "사본 " }))
        .unwrap();
    twin.save_as(&folder.path().join("b.hwpx"), true, false).unwrap();
    assert!(!texts(&session)[0].contains("사본") && !twin.is_modified());
    assert!(session.is_modified());
}
