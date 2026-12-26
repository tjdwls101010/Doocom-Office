//! 앱에 열린 문서를 쓰는 `--open`. 앱이 하는 일은 여기서 대신하고, 문과 `doocom`은 진짜다.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used)]

use doocom_assist::{Door, Knock, Put, Wants};
use doocom_engine::{FileFormat, Session};
use doocom_fonts::Fonts;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc::{Receiver, channel},
    time::Duration,
};
use tempfile::TempDir;

struct App {
    home: TempDir,
    door: Option<Door>,
    knocks: Receiver<Knock>,
}

fn document(lines: &str) -> Session {
    let mut own = Session::new(FileFormat::Hwpx, Fonts::installed().unwrap());
    own.run("text.insert", json!({ "at": "s1/p1", "text": lines })).unwrap();
    own
}

impl App {
    fn new() -> App {
        let home = tempfile::tempdir().unwrap();
        let (put, knocks) = channel();
        let folder = App::folder(&home);
        let door = Door::open(&folder, move |knock| _ = put.send(knock)).unwrap();
        App {
            home,
            door: Some(door),
            knocks,
        }
    }

    fn folder(home: &TempDir) -> PathBuf {
        let brand: toml::Table = include_str!("../../../brand.toml").parse().unwrap();
        let id = brand["bundle_id"].as_str().unwrap();
        home.path()
            .join("Library/Application Support")
            .join(id)
            .join("Assistant")
    }

    fn door(&self) -> &Door {
        self.door.as_ref().unwrap()
    }

    fn next(&self) -> Knock {
        // 끝났다는 알림은 부른 것이 아니다.
        loop {
            let own = self.knocks.recv_timeout(Duration::from_secs(20)).unwrap();
            if own.wants != Wants::Over {
                return own;
            }
        }
    }

    /// `doocom`을 부르고, 답할 때까지 앱이 할 일을 `serve`가 한다.
    fn call(&self, args: &[&str], input: &str, serve: impl FnOnce(&App)) -> (i32, Value) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_doocom"))
            .args(args)
            .env("HOME", self.home.path())
            .current_dir(self.home.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        serve(self);
        let out = child.wait_with_output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        (
            out.status.code().unwrap(),
            serde_json::from_str(&text).unwrap_or_else(|_| panic!("{text}")),
        )
    }

    /// 이름을 준 읽기 하나
    fn read(&self, args: &[&str], session: &Session) -> (i32, Value) {
        self.call(args, "", |app| {
            let own = app.next();
            assert_eq!((own.wants, own.name.as_deref()), (Wants::Read, Some("보고서.hwpx")));
            app.door().give(own.id, "창1", "보고서.hwpx", session);
        })
    }
}

const NAME: &str = "보고서.hwpx";

#[test]
fn 열린_문서를_저장하지_않은_모습대로_읽는다() {
    let app = App::new();
    let session = document("첫 줄\n매출은 120억 원이다");
    let (code, own) = app.read(&["inspect", "--open", NAME], &session);
    assert_eq!(code, 0, "{own}");
    assert!(own["rev"].as_str().unwrap().len() == 64);
    let next = own["next"][0].as_str().unwrap();
    assert!(next.starts_with("doocom inspect --open 보고서.hwpx --part"), "{next}");
    let (_, own) = app.read(&["inspect", "--open", NAME, "--query", "매출"], &session);
    assert!(own.to_string().contains("매출은 120억 원이다") && own.to_string().contains("s1/p2"));
    // 이름을 적지 않으면 목록부터 묻는다. 하나면 그것을 읽고, 여럿이면 목록을 준다.
    let one = json!([{ "name": NAME }]);
    let (code, own) = app.call(&["inspect", "--open"], "", |app| {
        let own = app.next();
        assert_eq!(own.wants, Wants::List);
        app.door().list(own.id, &one);
        let own = app.next();
        assert_eq!((own.wants, own.name), (Wants::Read, None));
        app.door().give(own.id, "창1", NAME, &session);
    });
    assert_eq!((code, own["paragraphs"].as_u64()), (0, Some(2)));
    let two = json!([{ "name": NAME }, { "name": "메모.hwp" }]);
    let (code, own) = app.call(&["inspect", "--open"], "", |app| app.door().list(app.next().id, &two));
    assert_eq!((code, &own["open"]), (0, &two));
    let folder = app.home.path().join("그림");
    let args = ["render", "--open", "--out", folder.to_str().unwrap()];
    let (code, own) = app.call(&args, "", |app| app.door().list(app.next().id, &two));
    assert_eq!(code, 2);
    assert!(own["error"]["message"].as_str().unwrap().contains("메모.hwp"));
}

#[test]
fn 고치면_열린_문서에_들어가고_저장하지_않는다() {
    let app = App::new();
    let mut session = document("첫 줄\n매출은 120억 원이다\n끝");
    let (_, own) = app.read(&["inspect", "--open", NAME], &session);
    let rev = own["rev"].as_str().unwrap();
    // 읽은 뒤에 사람이 앞에 줄을 끼웠다. 그래도 그 문단을 고친다.
    session
        .run("text.insert", json!({ "at": "s1/p1", "text": "새 줄\n" }))
        .unwrap();
    let script = json!({ "rev": rev, "ops": [{ "do": "text.rewrite", "with": { "at": "s1/p2", "text": "매출은 130억 원이다" } }] });
    let before = session.recorded();
    let (code, own) = app.call(&["run", "--open", NAME, "--script", "-"], &script.to_string(), |app| {
        let own = app.next();
        assert_eq!(own.wants, Wants::Edit);
        app.door().edit(own.id, "창1");
        let own = app.next();
        assert_eq!(own.wants, Wants::Put);
        assert_eq!(app.door().put(own.id, &mut session), Put::Done);
    });
    assert_eq!(code, 0, "{own}");
    assert!(own["saved"].is_null() && own["pages_after"] == 1);
    assert_eq!(own["changed"], json!(["s1/p3"]), "열린 문서의 주소다");
    assert_eq!(session.recorded(), before + 1, "되돌리기 하나다");
    assert_eq!(session.undo_name(), Some("터미널의 편집"));
    let review = session.review().unwrap();
    assert_eq!(review.spots.len(), 1);
    assert_eq!(review.spots[0].after.as_deref(), Some("매출은 130억 원이다"));
    // 같은 곳을 사람이 고쳤으면 넣지 않고 말한다.
    let own = session.document().clone();
    let script = script.to_string().replace("130억", "140억");
    let (code, told) = app.call(&["run", "--open", NAME, "--script", "-"], &script, |app| {
        app.door().edit(app.next().id, "창1");
        app.door().put(app.next().id, &mut session);
    });
    assert_eq!((code, told["error"]["kind"].as_str()), (3, Some("refused")), "{told}");
    assert!(session.is_at(&own));
}

#[test]
fn 할_수_없으면_까닭과_할_일을_말한다() {
    let mut app = App::new();
    let session = document("하나");
    let (_, own) = app.read(&["inspect", "--open", NAME], &session);
    let script = |rev: &str, op: Value| json!({ "rev": rev, "ops": [op] }).to_string();
    let good = json!({ "do": "text.insert", "with": { "at": "s1/p1", "text": "둘" } });
    let run = ["run", "--open", NAME, "--script", "-"];
    // 다른 창의 rev나 모르는 rev
    let (code, told) = app.call(&run, &script("없는", good.clone()), |app| {
        app.door().edit(app.next().id, "창1")
    });
    assert_eq!(code, 3);
    assert!(told["error"]["message"].as_str().unwrap().contains("inspect --open"));
    let rev = own["rev"].as_str().unwrap();
    let (code, _) = app.call(&run, &script(rev, good.clone()), |app| {
        app.door().edit(app.next().id, "창2")
    });
    assert_eq!(code, 3);
    // 틀린 명령은 문서를 건드리기 전에 말한다.
    let wrong = json!({ "do": "text.없음", "with": {} });
    let (code, _) = app.call(&run, &script(rev, wrong), |app| app.door().edit(app.next().id, "창1"));
    assert_eq!(code, 2);
    for (extra, input) in [(["--in-place", "--full"], ""), (["--out", "새.hwpx"], "")] {
        let args: Vec<&str> = run.iter().copied().chain(extra).collect();
        let (code, told) = app.call(&args, input, |_| {});
        assert_eq!(code, 2);
        assert!(told["error"]["message"].as_str().unwrap().contains("저장"), "{told}");
    }
    let (code, _) = app.call(&["inspect", "--open", NAME, "--part", "check"], "", |_| {});
    assert_eq!(code, 2);
    // 자리를 적은 파일은 이 사용자만 읽고, 닫으면 사라진다.
    let card = App::folder(&app.home).join("terminal.json");
    assert_eq!(fs::metadata(&card).unwrap().permissions().mode() & 0o777, 0o600);
    app.door = None;
    assert!(!card.exists());
    let (code, told) = app.call(&["inspect", "--open"], "", |_| {});
    assert_eq!(code, 1);
    assert!(told["error"]["message"].as_str().unwrap().contains("설정"));
}

/// 그림 파일은 `doocom`이 읽어 보낸다.
#[test]
fn 그림도_열린_문서에_넣는다() {
    let app = App::new();
    let mut session = document("하나");
    let (_, own) = app.read(&["inspect", "--open", NAME], &session);
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD.decode(png).unwrap();
    fs::write(app.home.path().join("점.png"), bytes).unwrap();
    let script = json!({ "rev": own["rev"], "ops": [{ "do": "picture.insert", "with": { "at": "s1/p1", "file": "점.png", "width": "10mm" } }] });
    fs::write(app.home.path().join("s.json"), script.to_string()).unwrap();
    let (code, own) = app.call(&["run", "--open", NAME, "--script", "s.json"], "", |app| {
        app.door().edit(app.next().id, "창1");
        app.door().put(app.next().id, &mut session);
    });
    assert_eq!(code, 0, "{own}");
    assert_eq!(session.summary().objects.get("picture"), Some(&1));
}

/// 앱에게 파일을 열게 하면, 부른 프로그램이 읽지 못하는 것도 앱의 권한으로 읽힌다.
#[test]
fn 소켓에_바로_적은_파일의_경로는_받지_않는다() {
    let app = App::new();
    let session = document("하나");
    let (_, own) = app.read(&["inspect", "--open", NAME], &session);
    let card: Value = serde_json::from_slice(&fs::read(App::folder(&app.home).join("terminal.json")).unwrap()).unwrap();
    let mut stream = std::os::unix::net::UnixStream::connect(card["socket"].as_str().unwrap()).unwrap();
    let ops = json!([{ "do": "picture.insert", "with": { "at": "s1/p1", "file": "/etc/hosts" } }]);
    let call = json!({ "key": card["key"], "wants": "edit", "name": NAME, "rev": own["rev"], "ops": ops });
    writeln!(stream, "{call}").unwrap();
    app.door().edit(app.next().id, "창1");
    let mut line = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(stream), &mut line).unwrap();
    assert!(
        line.contains("\"refused\":\"wrong\"") && line.contains("data"),
        "{line}"
    );
}

/// 앱을 둘 켰다가 먼저 켠 것을 꺼도, 나중 것으로 가는 길은 남는다.
#[test]
fn 남의_자리는_지우지_않는다() {
    let mut app = App::new();
    let later = Door::open(&App::folder(&app.home), |_| {}).unwrap();
    app.door = None;
    assert!(App::folder(&app.home).join("terminal.json").exists());
    drop(later);
    assert!(!App::folder(&app.home).join("terminal.json").exists());
}

#[test]
fn 배포용_문서도_읽는다() {
    let app = App::new();
    let bytes = fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/distributed.hwp"
    ))
    .unwrap();
    let session = Session::from_bytes(&bytes, Fonts::installed().unwrap()).unwrap();
    let (code, own) = app.read(&["inspect", "--open", NAME], &session);
    assert_eq!((code, own["protection"].as_str()), (0, Some("distribution")), "{own}");
    let script =
        json!({ "rev": own["rev"], "ops": [{ "do": "text.insert", "with": { "at": "s1/p1", "text": "둘" } }] });
    let run = ["run", "--open", NAME, "--script", "-"];
    let (code, _) = app.call(&run, &script.to_string(), |app| app.door().edit(app.next().id, "창1"));
    assert_eq!(code, 3);
}
