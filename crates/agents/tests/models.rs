//! 모델의 목록 묻기. `records/models-*.txt`는 2026-12-28에 진짜 도구(claude 2.1.358, codex 0.180.0, agy 1.6.4)가 답한 것에서 계정 정보를 뺀 것이다.

#![allow(clippy::unwrap_used)]

mod common;

use common::{REPLAY, files, write_program};
use doocom_agents::{Kind, Model, models};
use std::{fs, path::Path, process::Command, time::Instant};
use tempfile::TempDir;

struct Stage(TempDir);

impl Stage {
    fn new(script: &str) -> Stage {
        let folder = TempDir::new().unwrap();
        let script = format!("HERE='{}'\n{script}", folder.path().display());
        write_program(&folder.path().join("tool"), &script);
        Stage(folder)
    }

    /// 두 도구는 물어야 답하고, Antigravity는 명령 하나로 찍고 끝난다.
    fn recorded(kind: Kind) -> Stage {
        let name = format!("{kind:?}").to_lowercase();
        let record = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/records/models-{name}.txt"));
        let record = fs::read_to_string(record).unwrap();
        let stage = match kind {
            Kind::Antigravity => Stage::new("printf '%s\\n' \"$@\" > \"$HERE/args\"; cat \"$HERE/record\""),
            _ => Stage::new(&format!("{REPLAY}cat > /dev/null")),
        };
        fs::write(stage.0.path().join("record"), record).unwrap();
        stage
    }

    fn ask(&self, kind: Kind) -> Vec<Model> {
        models(kind, &self.0.path().join("tool"), None, &self.0.path().join("home"))
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.path().join(name)).unwrap_or_default()
    }

    /// 끝난 프로세스는 부모가 거둘 때까지 잠깐 남는다. 부모까지 끝났으면 그것을 거두는 것은 시스템이라, 바쁜 기계에서는 조금 걸린다.
    fn lives(&self, name: &str) -> bool {
        let id = self.read(name);
        let is_there = || {
            let own = Command::new("kill").args(["-0", id.trim()]).output().unwrap();
            own.status.success()
        };
        let start = Instant::now();
        while is_there() {
            if start.elapsed().as_secs() >= 5 {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        false
    }
}

fn find<'a>(all: &'a [Model], id: &str) -> &'a Model {
    all.iter()
        .find(|own| own.id == id)
        .unwrap_or_else(|| panic!("{id}가 없다"))
}

fn levels(own: &Model) -> Vec<&str> {
    own.efforts.iter().map(|own| &own.level[..]).collect()
}

fn names(all: &[Model], is_older: bool) -> Vec<&str> {
    all.iter()
        .filter(|own| own.is_older == is_older)
        .map(|own| &own.name[..])
        .collect()
}

#[test]
fn 세_도구의_실제_답이_같은_꼴의_목록이_된다() {
    let stage = Stage::recorded(Kind::Claude);
    let all = stage.ask(Kind::Claude);
    // 고르는 값은 별칭이고 보이는 것은 정식 이름이다. 이 도구가 제 기본값이라고 부르는 `default`는 없다.
    assert_eq!(names(&all, false), ["Opus 5.6", "Fable 5.2", "Sonnet 5.6", "Haiku 5.5"]);
    assert_eq!(find(&all, "opus").name, "Opus 5.6");
    assert_eq!(names(&all, true)[..3], ["Opus 5.5", "Sonnet 5.5", "Fable 5.1"]);
    assert_eq!(levels(find(&all, "opus")), ["low", "medium", "high", "xhigh", "max"]);
    assert_eq!(levels(find(&all, "claude-opus-4-6")), ["low", "medium", "high", "max"]);
    assert!(find(&all, "claude-haiku-4-5-20251001").efforts.is_empty());
    let usual: Vec<_> = all.iter().filter(|own| own.is_usual).collect();
    assert_eq!(usual, [find(&all, "sonnet")]);
    // 부탁할 때와 같이 잠그고, 부탁은 하지 않는다.
    assert!(stage.read("args").contains("--strict-mcp-config") && stage.read("args").contains("--restricted"));
    assert!(stage.read("sent").contains("initialize") && !stage.read("sent").contains("\"user\""));

    let stage = Stage::recorded(Kind::Codex);
    let all = stage.ask(Kind::Codex);
    let expected = [
        "GPT-6.3-Astra",
        "GPT-6.2-Astra",
        "GPT-6.2-Sol",
        "GPT-6.1 Terra",
        "GPT-6.1-Sol",
        "GPT-6-Astra",
        "GPT-6-Sol",
        "GPT-6-Luna",
        "GPT-5.6-Luna",
    ];
    assert_eq!(names(&all, false), expected);
    assert!(all[0].is_usual && !all[1..].iter().any(|own| own.is_usual));
    // 스스로 일을 나누거나(`ultra`) 오래 도는 것(`persistent`)은 고를 수 없다.
    let usual = ["low", "medium", "high", "xhigh", "max"];
    assert!(all.iter().all(|own| levels(own) == usual), "{all:?}");

    let stage = Stage::recorded(Kind::Antigravity);
    let all = stage.ask(Kind::Antigravity);
    assert_eq!(stage.read("args"), "models\n");
    let expected = ["Gemini Neon", "Gemini Carbon", "Gemini Helium", "Gemini Hydrogen"];
    assert_eq!(names(&all, false), expected);
    let neon = find(&all, "gemini-4-neon");
    assert_eq!(levels(neon), ["low", "medium", "high", "xhigh"]);
    // 부를 때는 도구가 준 이름표를 그대로 쓴다.
    let labels: Vec<_> = neon.efforts.iter().filter_map(|own| own.model.as_deref()).collect();
    let expected = [
        "gemini-4-neon-low",
        "gemini-4-neon-medium",
        "gemini-4-neon-high",
        "gemini-4-neon-xhigh",
    ];
    assert_eq!(labels, expected);
    assert_eq!(levels(find(&all, "gemini-4-carbon")), ["low", "medium", "high"]);
    let usual: Vec<_> = all.iter().filter(|own| own.is_usual).collect();
    assert_eq!(usual, [find(&all, "gemini-4-hydrogen")]);
}

#[test]
fn 길면_나누어_온_것을_모두_모은다() {
    let page = |id: u64, name: &str, next: &str| {
        format!(
            r#"> 
< {{"id":{id},"result":{{"data":[{{"model":"{name}","displayName":"{name}","isDefault":false}},{{"model":"숨김","displayName":"숨김","hidden":true}}],"nextCursor":{next}}}}}"#
        )
    };
    let record = format!(
        "> \n< {{\"id\":1,\"result\":{{}}}}\n> \n{}\n{}\n",
        page(2, "가", "\"둘째\""),
        page(3, "나", "null")
    );
    let stage = Stage::new(&format!("{REPLAY}cat > /dev/null"));
    fs::write(stage.0.path().join("record"), record).unwrap();
    assert_eq!(names(&stage.ask(Kind::Codex), false), ["가", "나"]);
    assert!(stage.read("sent").contains(r#""cursor":"둘째""#));
}

#[test]
fn 규칙대로_나뉘지_않는_이름은_온_그대로_한_줄이다() {
    let lines = [
        "gemini-5-low\tGemini Five (Low)",
        "gemini-5-preview\tGemini Five (Preview)",
        "gemini-6-high\tGemini Six",
        "gemini-7-low\tGemini Seven (High)",
        "gemini-8-ultra\tGemini Eight (Ultra)",
        "gemini-5-max\tGemini Five (Max)",
    ];
    let stage = Stage::new(&format!(
        "printf '%s\\n' {}",
        lines.map(|own| format!("'{own}'")).join(" ")
    ));
    let all = stage.ask(Kind::Antigravity);
    let told: Vec<_> = all
        .iter()
        .map(|own| (&own.id[..], &own.name[..], levels(own)))
        .collect();
    let expected = [
        ("gemini-5", "Gemini Five", vec!["low", "max"]),
        ("gemini-5-preview", "Gemini Five (Preview)", vec![]),
        ("gemini-6-high", "Gemini Six", vec![]),
        ("gemini-7-low", "Gemini Seven (High)", vec![]),
    ];
    assert_eq!(told, expected);
}

#[test]
fn 계정_정보는_적지_않는다() {
    let answer = r#"{"type":"control_response","response":{"response":{"account":{"email":"me@example.com"},"models":[{"value":"opus","displayName":"Opus"}]}}}"#;
    let stage = Stage::new(&format!("read line; echo '{answer}'; cat > /dev/null"));
    let all = stage.ask(Kind::Claude);
    assert_eq!(names(&all, false), ["Opus"]);
    assert!(!format!("{all:?}").contains("example"));
    for file in files(&stage.0.path().join("home")) {
        assert!(!fs::read_to_string(&file).unwrap_or_default().contains("example"));
    }
}

#[test]
fn 모르는_꼴이거나_말없이_끝나면_비어_있다() {
    let asked = [
        "exit 1",
        "echo '모르는 말'; echo '{}'; exit 0",
        r#"read line; echo '{"type":"control_response","response":{"response":{"models":"없음"}}}'; echo '{"id":1,"result":{}}'; read line; read line; echo '{"id":2,"result":{"data":{}}}'"#,
        r#"read line; echo '{"id":1,"error":{"message":"모른다"}}'; echo '{"type":"control_response","response":{"error":"모른다"}}'"#,
    ];
    std::thread::scope(|scope| {
        for kind in Kind::ALL {
            // Antigravity는 묻지 않아도 찍는다. 읽는 것이 있으면 답 없이 기다리는 것이 된다.
            let scripts = if kind == Kind::Antigravity {
                &asked[..2]
            } else {
                &asked[..]
            };
            for script in scripts {
                scope.spawn(move || assert_eq!(Stage::new(script).ask(kind), [], "{kind:?} {script}"));
            }
            let home = TempDir::new().unwrap();
            assert_eq!(models(kind, Path::new("/nowhere/tool"), None, home.path()), []);
        }
    });
}

/// 답이 없는 도구를 10초까지만 기다리고, 그것이 띄운 것까지 끝낸다. 셋을 함께 기다린다.
#[test]
fn 답이_없으면_열_초에_그만두고_남기지_않는다() {
    std::thread::scope(|scope| {
        for kind in Kind::ALL {
            scope.spawn(move || {
                let stage = Stage::new(
                    "echo $$ > \"$HERE/own\"; trap '' TERM; sleep 100 & echo $! > \"$HERE/child\"; while true; do sleep 1; done",
                );
                let start = Instant::now();
                assert_eq!(stage.ask(kind), []);
                let took = start.elapsed().as_secs_f64();
                assert!((9.5..14.0).contains(&took), "{kind:?} {took}");
                assert!(!stage.lives("own") && !stage.lives("child"), "{kind:?}");
            });
        }
    });
}

/// 부탁이 쓰는 집의 설정은 우리 도구를 말한다. 목록의 집은 따로라 그것을 덮지 않는다.
#[test]
fn 목록의_집은_부탁의_집과_다르다() {
    let stage = Stage::recorded(Kind::Codex);
    let theirs = stage.0.path().join("home/codex/config.toml");
    fs::create_dir_all(theirs.parent().unwrap()).unwrap();
    fs::write(&theirs, "부탁의 설정").unwrap();
    assert!(!stage.ask(Kind::Codex).is_empty());
    assert_eq!(fs::read_to_string(theirs).unwrap(), "부탁의 설정");
    let own = fs::read_to_string(stage.0.path().join("home/models/codex/config.toml")).unwrap();
    assert!(own.contains("read-only") && !own.contains("mcp_servers"), "{own}");
    // 끄지 않으면 목록만 물어도 플러그인을 맞추느라 인터넷에 연결한다.
    for off in [
        "plugins",
        "remote_plugin",
        "hooks",
        "apps",
        "daemon_auto_start",
        "daemon_updates",
    ] {
        assert!(own.contains(&format!("\n{off} = false\n")), "{off}");
    }
}
