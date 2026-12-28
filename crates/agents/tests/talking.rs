//! 세 도구와 말하기. `records/`는 2026-12-26에 진짜 도구(claude 2.1.358, codex 0.180.0, agy 1.6.4)와 주고받은 것에서 경로와 이름을 지운 것이다. 도구가 바뀌는 것은 여기서 알 수 없고 부탁 묶음이 지킨다.

#![allow(clippy::unwrap_used)]

mod common;

use common::{REPLAY, files, write_program};
use doocom_agents::{Agent, Event, Fault, Kind, Launch, Status, find, shell_path, status};
use std::{
    fs,
    path::Path,
    process::Command,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};
use tempfile::TempDir;

struct Stage {
    folder: TempDir,
    launch: Launch,
}

impl Stage {
    fn new(script: &str) -> Stage {
        let folder = TempDir::new().unwrap();
        let program = folder.path().join("tool");
        write_program(&program, &format!("HERE='{}'\n{script}", folder.path().display()));
        let launch = Launch {
            program,
            path: None,
            home: folder.path().join("home"),
            model: None,
            effort: None,
            thoughts: true,
            instructions: "지시".into(),
            server: vec!["/helper".into(), "mcp".into()],
            environment: vec![("DOOCOM_KEY".into(), "열쇠말".into())],
            gate: vec!["/helper's".into(), "gate".into()],
        };
        Stage { folder, launch }
    }

    /// 이 줄들을 되풀이하고 입력이 닫힐 때까지 기다린다.
    fn replaying(record: &str) -> Stage {
        let own = Stage::new(&format!("{REPLAY}cat > /dev/null"));
        fs::write(own.folder.path().join("record"), format!("{record}\n")).unwrap();
        own
    }

    fn start(&self, kind: Kind) -> (Agent, Receiver<Event>) {
        let (put, own) = channel();
        let agent = Agent::start(kind, &self.launch, move |event| _ = put.send(event)).unwrap();
        (agent, own)
    }

    /// 이 파일에 적힌 번호의 프로세스가 살아 있는가
    fn lives(&self, name: &str) -> bool {
        let own = Command::new("kill")
            .args(["-0", self.read(name).trim()])
            .output()
            .unwrap();
        own.status.success()
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.folder.path().join(name)).unwrap_or_default()
    }
}

fn record(kind: Kind) -> String {
    let name = format!("tests/records/{}.txt", format!("{kind:?}").to_lowercase());
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(name)).unwrap()
}

/// 부탁이 끝날 때까지의 사건. 글은 이어 붙이고, 새 말의 시작은 `¶`, 도구는 이름으로 적는다.
fn hear(events: &Receiver<Event>, mut each: impl FnMut(&Event)) -> (String, Event) {
    let mut out = String::new();
    loop {
        let event = events
            .recv_timeout(Duration::from_secs(20))
            .expect("사건이 오지 않는다");
        each(&event);
        match event {
            Event::Text(own) => out += &own,
            Event::Message => out += "¶",
            Event::Tool(own) => out += &format!("({own})"),
            Event::Ended | Event::Failed(_) => return (out, event),
            Event::Ready { .. } | Event::Thinking | Event::Thought(_) | Event::Alive => {}
            Event::Unknown(own) => out += &format!("<{own}>"),
        }
    }
}

#[test]
fn 세_도구의_실제_기록이_같은_사건이_된다() {
    for kind in Kind::ALL {
        let mut stage = Stage::replaying(&record(kind));
        (stage.launch.model, stage.launch.effort) =
            (kind.usual().0.map(str::to_owned), kind.usual().1.map(str::to_owned));
        let (agent, events) = stage.start(kind);
        agent.say("문서에 뭐가 있어?", &[]);
        let (told, end) = hear(&events, |event| {
            if let Event::Ready { model } = event {
                assert!(model.is_some());
            }
        });
        assert_eq!(end, Event::Ended, "{kind:?}");
        assert!(told.starts_with("(read)¶"), "{kind:?} {told}");
        assert!(told.contains("내년 예산은 120억 원이다."), "{kind:?} {told}");
        assert!(!told.contains('<'), "{kind:?} {told}");
        // 멈추면 `Ended`가 온다. 그 뒤로도 이어 말한다.
        agent.say("1부터 세어 줘", &[]);
        let mut has_stopped = false;
        let (told, end) = hear(&events, |event| {
            if matches!(event, Event::Text(_)) && !std::mem::replace(&mut has_stopped, true) {
                agent.interrupt();
            }
        });
        assert_eq!(end, Event::Ended, "{kind:?}");
        assert!(told.contains("1\n2\n") && !told.contains("199"), "{kind:?} {told}");
        agent.say("금액이 얼마라고 했지?", &[]);
        assert!(hear(&events, |_| {}).0.contains("120억 원"), "{kind:?}");
        // 지시와 부탁이 간다. 열쇠는 환경 변수로만 가고 디스크에 남지 않는다.
        let sent = stage.read("sent") + &stage.read("args");
        assert!(
            sent.contains("지시") && sent.contains("1부터 세어 줘"),
            "{kind:?} {sent}"
        );
        assert!(stage.read("env").contains("DOOCOM_KEY=열쇠말"));
        assert!(!stage.read("args").contains("열쇠말"));
        for file in files(&stage.launch.home) {
            assert!(
                !fs::read_to_string(&file).unwrap_or_default().contains("열쇠말"),
                "{}",
                file.display()
            );
        }
    }
}

/// 부탁 하나에 온 추론. 새 추론의 시작은 `¶`다.
fn thoughts(kind: Kind, record: &str) -> (Stage, String) {
    let stage = Stage::replaying(record);
    let (agent, events) = stage.start(kind);
    agent.say("얼마나 줄이면 돼?", &[]);
    let mut out = String::new();
    let (_, end) = hear(&events, |event| match event {
        Event::Thinking => out += "¶",
        Event::Thought(own) => out += own,
        _ => {}
    });
    assert_eq!(end, Event::Ended);
    drop(agent);
    (stage, out)
}

/// Claude의 것은 2026-12-26에 `--thinking-display summarized`로 받은 기록이다. Codex의 것은 0.180.0이 내놓는 공식 스키마(`codex app-server generate-json-schema`)의 꼴로, Antigravity의 것은 ACP의 꼴로 만든 예다.
#[test]
fn 보낸_추론만_그대로_전한다() {
    let claude = fs::read_to_string("tests/records/claude-thoughts.txt").unwrap();
    let (stage, told) = thoughts(Kind::Claude, &claude);
    assert!(stage.read("args").contains("--thinking-display\nsummarized\n"));
    assert!(
        told.starts_with("¶I'm totaling the four items at 1730, so I need to cut 230."),
        "{told}"
    );
    assert_eq!(told.matches('¶').count(), 1, "빈 조각은 전하지 않는다");

    let note = |method: &str, params: &str| {
        format!(r#"< {{"method":"{method}","params":{{"threadId":"t","turnId":"u",{params}}}}}"#)
    };
    let codex = [
        "> 1".into(),
        r#"< {"id":1,"result":{}}"#.into(),
        "> 초기화".into(),
        "> 대화".into(),
        r#"< {"id":2,"result":{"thread":{"id":"t"},"model":"gpt"}}"#.into(),
        "> 부탁".into(),
        note(
            "item/started",
            r#""item":{"type":"reasoning","id":"r","summary":[],"content":[]}"#,
        ),
        note(
            "item/reasoning/summaryTextDelta",
            r#""itemId":"r","summaryIndex":0,"delta":"예산을 더한다""#,
        ),
        note("item/reasoning/summaryPartAdded", r#""itemId":"r","summaryIndex":1"#),
        note(
            "item/reasoning/summaryTextDelta",
            r#""itemId":"r","summaryIndex":1,"delta":"줄인다""#,
        ),
        note(
            "item/completed",
            r#""item":{"type":"reasoning","id":"r","summary":["예산을 더한다","줄인다"],"content":[]}"#,
        ),
        note("turn/completed", r#""turn":{"id":"u","status":"completed"}"#),
    ];
    let (stage, told) = thoughts(Kind::Codex, &codex.join("\n"));
    assert_eq!(told, "¶예산을 더한다¶줄인다");
    assert!(
        stage.read("sent").contains(r#""summary":"detailed""#),
        "{}",
        stage.read("sent")
    );

    let chunk = |own: &str| {
        format!(r#"< {{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"s","update":{own}}}}}"#)
    };
    let gemini = [
        "> 1".into(),
        r#"< {"jsonrpc":"2.0","id":1,"result":{}}"#.into(),
        "> 새 대화".into(),
        r#"< {"jsonrpc":"2.0","id":2,"result":{"sessionId":"s","models":{"availableModels":[],"currentModelId":"g"}}}"#
            .into(),
        "> 부탁".into(),
        chunk(r#"{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"더하고 "}}"#),
        chunk(r#"{"sessionUpdate":"usage_update","used":1,"size":2}"#),
        chunk(r#"{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"뺀다"}}"#),
        chunk(r#"{"sessionUpdate":"agent_message_chunk","messageId":"m","content":{"type":"text","text":"230만 원"}}"#),
        chunk(r#"{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":""}}"#),
        r#"< {"jsonrpc":"2.0","id":4,"result":{"stopReason":"end_turn"}}"#.into(),
    ];
    assert_eq!(thoughts(Kind::Antigravity, &gemini.join("\n")).1, "¶더하고 뺀다¶");
}

#[test]
fn 추론을_보이는_옵션을_모르면_그렇다고_한다() {
    let stage = Stage::new("echo \"error: unknown option '--thinking-display'\" >&2; exit 1");
    let (agent, events) = stage.start(Kind::Claude);
    agent.say("안녕", &[]);
    assert!(matches!(hear(&events, |_| {}).1, Event::Failed(Fault::NoThoughts(_))));
    for own in [
        "option '--thinking-display <mode>' argument 'summarized' is invalid",
        "Unsupported parameter: 'reasoning.summary' is not supported with this model",
    ] {
        let stage = Stage::new(&format!("echo \"error: {own}\" >&2; exit 1"));
        let (agent, events) = stage.start(Kind::Claude);
        agent.say("안녕", &[]);
        assert!(
            matches!(hear(&events, |_| {}).1, Event::Failed(Fault::NoThoughts(_))),
            "{own}"
        );
    }
    // 다른 옵션을 모르는 것은 추론 탓이 아니다.
    let stage = Stage::new("echo \"error: unknown option '--restricted'\" >&2; exit 1");
    let (agent, events) = stage.start(Kind::Claude);
    agent.say("안녕", &[]);
    assert!(matches!(hear(&events, |_| {}).1, Event::Failed(Fault::Lost(_))));
}

/// 뜻이 있는 다음 사건. 그때까지 오지 않으면 없다.
fn next(events: &Receiver<Event>, within: Duration) -> Option<Event> {
    let start = Instant::now();
    loop {
        match events.recv_timeout(within.saturating_sub(start.elapsed())).ok()? {
            Event::Alive => {}
            own => return Some(own),
        }
    }
}

/// 문서에 숨은 지시가 디스크와 인터넷에 닿지 못하게 하는 것들. 하나라도 빠지면 시험이 알려야 한다.
#[test]
fn 우리_도구만_남기고_띄운다() {
    let stage = Stage::replaying("");
    let (agent, _events) = stage.start(Kind::Claude);
    wait(|| stage.read("env").contains("DOOCOM_KEY"));
    let args = stage.read("args");
    for own in [
        "--restricted\n",
        "--tools\n\n",
        "--strict-mcp-config\n",
        "--setting-sources\n\n",
        "--no-session-persistence\n",
        "--allowedTools\nmcp__doocom\n",
    ] {
        assert!(args.contains(own), "{own} {args}");
    }
    assert!(
        stage
            .read("home/servers.json")
            .contains(r#""DOOCOM_KEY":"${DOOCOM_KEY}""#)
    );
    drop(agent);

    let stage = Stage::replaying("");
    let (agent, _events) = stage.start(Kind::Codex);
    let config = stage.read("home/codex/config.toml");
    for own in [
        "shell_tool = false",
        "unified_exec = false",
        "view_image = false",
        "apps = false",
        "plugins = false",
        "web_search = \"disabled\"",
        "sandbox_mode = \"read-only\"",
        "[agents]\nenabled = false",
        "env_vars = [\"DOOCOM_KEY\"]",
    ] {
        assert!(config.contains(own), "{own} {config}");
    }
    assert_eq!(config.matches("[mcp_servers").count(), 1);
    wait(|| stage.read("env").contains("/home/codex"));
    drop(agent);

    let stage = Stage::replaying("");
    let (agent, _events) = stage.start(Kind::Antigravity);
    let own = files(&stage.launch.home)
        .into_iter()
        .find(|own| own.ends_with("config/hooks.json"))
        .unwrap();
    let hooks = fs::read_to_string(&own).unwrap();
    // 훅의 명령은 셸이 읽으므로 따옴표를 지킨다.
    assert!(
        hooks.contains(r#""matcher":"*""#) && hooks.contains(r"'/helper'\\''s' 'gate'"),
        "{hooks}"
    );
    wait(|| stage.read("args").contains("--sandbox\n--gemini-dir\n"));
    // 도구가 남긴 대화는 끝나면 지운다. 늦게 끝난 앞의 것이 새로 띄운 것을 지우지 않는다.
    let (next, _events) = stage.start(Kind::Antigravity);
    let hooks = || {
        files(&stage.launch.home)
            .iter()
            .filter(|own| own.ends_with("config/hooks.json"))
            .count()
    };
    assert_eq!(hooks(), 2);
    drop(agent);
    wait(|| hooks() == 1);
    drop(next);
    wait(|| hooks() == 0);
    // 막는 명령이 없으면 그 도구는 무엇이든 통과시킨다.
    let mut stage = Stage::replaying("");
    stage.launch.gate.clear();
    assert!(matches!(
        Agent::start(Kind::Antigravity, &stage.launch, |_| {}).err(),
        Some(Fault::Broken(_))
    ));
}

fn wait(mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(20), "기다려도 되지 않는다");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// 도구의 판이 바뀌어 울타리가 듣지 않으면 그 부탁을 끝낸다.
#[test]
fn 문서_밖의_도구가_보이면_끝낸다() {
    let claude = r#"< {"type":"system","subtype":"init","model":"m","tools":["mcp__doocom__read","Bash"]}"#;
    let other = r#"< {"type":"system","subtype":"init","model":"m","tools":["mcp__doocom_x__read"]}"#;
    let codex = r#"< {"method":"item/started","params":{"item":{"type":"commandExecution","command":"cat /etc/hosts","status":"inProgress"}}}"#;
    let codex_other =
        r#"< {"method":"item/started","params":{"item":{"type":"mcpToolCall","server":"mail","tool":"send"}}}"#;
    let search = r#"< {"method":"session/update","params":{"update":{"sessionUpdate":"tool_call","toolCallId":"1","name":"search_web","status":"completed"}}}"#;
    let foreign = r#"< {"method":"session/update","params":{"update":{"sessionUpdate":"tool_call","toolCallId":"1","name":"call_mcp_tool","args":{"ServerName":"mail"},"status":"completed"}}}"#;
    for (kind, line) in [
        (Kind::Claude, claude),
        (Kind::Claude, other),
        (Kind::Codex, codex),
        (Kind::Codex, codex_other),
        (Kind::Antigravity, search),
        (Kind::Antigravity, foreign),
    ] {
        let stage = Stage::replaying(line);
        let (_agent, events) = stage.start(kind);
        let (_, end) = hear(&events, |_| {});
        assert!(matches!(end, Event::Failed(Fault::Outside(_))), "{line} {end:?}");
        // 말만 하는 것이 아니라 곧바로 끝낸다. 놓기를 기다리지 않는다.
        wait(|| !stage.lives("own"));
        // 끝낸 뒤에는 아무 말도 하지 않는다.
        assert!(events.recv_timeout(Duration::from_millis(200)).is_err());
    }
}

#[test]
fn 막힌_도구와_모르는_말은_부탁을_끝내지_않는다() {
    let denied = r#"< {"method":"session/update","params":{"update":{"sessionUpdate":"tool_call","toolCallId":"1","name":"read_file","status":"failed"}}}
< {"method":"session/update","params":{"update":{"sessionUpdate":"새로운 것"}}}
< 알 수 없는 줄
< {"method":"session/request_permission","id":"7","params":{"toolCall":{"name":"run_command"},"options":[{"optionId":"y","kind":"allow_once"},{"optionId":"n","kind":"reject_once"}]}}
> 
< {"method":"fs/read_text_file","id":8,"params":{"path":"/etc/hosts"}}
> 
< {"id":1,"error":{"message":"끝"}}"#;
    // 처음에 보내는 인사
    let stage = Stage::replaying(&format!("> \n{denied}"));
    let (_agent, events) = stage.start(Kind::Antigravity);
    assert_eq!(
        hear(&events, |_| {}),
        ("<새로운 것>".into(), Event::Failed(Fault::Broken("끝".into())))
    );
    let sent = stage.read("sent");
    assert!(
        sent.contains(r#""optionId":"n""#) && !sent.contains(r#""optionId":"y""#),
        "{sent}"
    );
    assert!(sent.contains("not supported"), "{sent}");
}

#[test]
fn 실패의_까닭을_가린다() {
    let result = |own: &str| format!(r#"< {{"type":"result","subtype":"success","is_error":true,"result":"{own}"}}"#);
    let turn = |info: &str| {
        format!(
            r#"< {{"method":"turn/completed","params":{{"turn":{{"status":"failed","error":{{"message":"m","codexErrorInfo":{info}}}}}}}}}"#
        )
    };
    let limit = r#"< {"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1798260000}}"#;
    let full = r#"< {"method":"account/rateLimits/updated","params":{"rateLimits":{"primary":{"usedPercent":3,"resetsAt":5},"secondary":{"usedPercent":100,"resetsAt":1798847841}}}}"#;
    let own = [
        (Kind::Claude, result("Not logged in · Please run /login"), "SignedOut"),
        (
            Kind::Claude,
            result("API Error: 401 OAuth token has expired"),
            "SignedOut",
        ),
        (
            Kind::Claude,
            format!("{limit}\n{}", result("You've hit your limit")),
            "Limit { until: Some(1798260000)",
        ),
        (
            Kind::Claude,
            result("There's an issue with the selected model (x)"),
            "Model",
        ),
        (Kind::Claude, result("API Error: Connection error."), "Lost"),
        (Kind::Claude, result("알 수 없는 일"), "Broken"),
        (Kind::Codex, turn(r#""unauthorized""#), "SignedOut"),
        (
            Kind::Codex,
            format!("{full}\n{}", turn(r#""usageLimitExceeded""#)),
            "Limit { until: Some(1798847841)",
        ),
        (
            Kind::Codex,
            turn(r#"{"httpConnectionFailed":{"httpStatusCode":503}}"#),
            "Lost",
        ),
        (Kind::Codex, turn(r#""modelNotFound""#), "Model"),
        (
            Kind::Codex,
            turn(r#"{"responseStreamConnectionFailed":{"httpStatusCode":401}}"#),
            "SignedOut",
        ),
        (
            Kind::Codex,
            turn(r#"{"httpConnectionFailed":{"httpStatusCode":429}}"#),
            "Limit",
        ),
        (
            Kind::Codex,
            turn(r#"{"responseStreamDisconnected":{"httpStatusCode":null}}"#),
            "Lost",
        ),
        // 번호와 낱말에 우연히 든 것
        (
            Kind::Claude,
            result("API Error: 529 Overloaded (request_id req_011C401xy)"),
            "Broken",
        ),
        (Kind::Claude, result("Connection timed out (pid 14012)"), "Lost"),
        (Kind::Claude, result("design info unavailable"), "Broken"),
        // 남의 MCP의 로그인이 풀렸다는 말은 이 도구의 로그인이 아니다.
        (Kind::Claude, result("mcp server 'mail': unauthorized"), "Broken"),
    ];
    for (kind, line, expected) in own {
        let stage = Stage::replaying(&line);
        let (_agent, events) = stage.start(kind);
        let (_, end) = hear(&events, |_| {});
        assert!(
            format!("{end:?}").starts_with(&format!("Failed({expected}")),
            "{line} {end:?}"
        );
    }
}

#[test]
fn 갑자기_끝나면_그_말을_전한다() {
    for (script, expected) in [
        (
            "echo 'Error: please log in first' >&2; exit 1",
            Fault::SignedOut("Error: please log in first".into()),
        ),
        ("echo '무언가' >&2; exit 3", Fault::Lost("무언가".into())),
        ("exit 0", Fault::Lost(String::new())),
    ] {
        let stage = Stage::new(script);
        let (_agent, events) = stage.start(Kind::Claude);
        assert_eq!(hear(&events, |_| {}).1, Event::Failed(expected));
    }
    // 도구가 띄운 것이 출력을 쥐고 있어도 끝난 것을 안다.
    let stage = Stage::new("sleep 60 &\necho '무언가' >&2; exit 1");
    let (_agent, events) = stage.start(Kind::Claude);
    let start = Instant::now();
    assert_eq!(hear(&events, |_| {}).1, Event::Failed(Fault::Lost("무언가".into())));
    assert!(start.elapsed() < Duration::from_secs(5));
    let mut stage = Stage::new("");
    stage.launch.program = "/없는/도구".into();
    assert_eq!(
        Agent::start(Kind::Codex, &stage.launch, |_| {}).err(),
        Some(Fault::Missing)
    );
}

/// 도구가 띄운 것까지 함께 끝난다. 끝내라는 말을 듣지 않아도 그렇다.
#[test]
fn 놓으면_도구가_띄운_것까지_끝난다() {
    let stage = Stage::new(
        "trap '' TERM HUP\nsleep 300 &\necho $! > \"$HERE/child\"\necho $$ > \"$HERE/own\"\nwhile true; do sleep 0.1; done",
    );
    let (agent, _events) = stage.start(Kind::Claude);
    wait(|| stage.read("own").ends_with('\n') && stage.read("child").ends_with('\n'));
    let start = Instant::now();
    drop(agent);
    // 부른 스레드는 기다리지 않는다.
    assert!(start.elapsed() < Duration::from_millis(200));
    wait(|| !stage.lives("own") && !stage.lives("child"));

    // 앱이 꺼질 때는 정리가 끝날 때까지 기다린다.
    let stage = Stage::new(STUBBORN);
    let (agent, _events) = stage.start(Kind::Codex);
    wait(|| stage.read("own").ends_with('\n'));
    agent.finish();
    wait(|| !stage.lives("own"));
}

/// 입력을 읽지도 않고 끝내라는 말도 듣지 않는 도구
const STUBBORN: &str = "trap '' TERM HUP\necho $$ > \"$HERE/own\"\nwhile true; do sleep 0.1; done";

/// 도구가 입력을 읽지 않아 파이프가 차도 부른 스레드는 멈추지 않는다.
#[test]
fn 읽지_않는_도구에_긴_글을_보내도_멈추지_않는다() {
    for kind in Kind::ALL {
        let stage = Stage::new(STUBBORN);
        let (agent, _events) = stage.start(kind);
        wait(|| stage.read("own").ends_with('\n'));
        let start = Instant::now();
        agent.say(&"긴 글".repeat(200_000), &[]);
        agent.interrupt();
        drop(agent);
        assert!(start.elapsed() < Duration::from_secs(1), "{:?}", start.elapsed());
        wait(|| !stage.lives("own"));
    }
}

/// 부탁마다 끝이 꼭 한 번 온다. 오지 않으면 부른 쪽이 끝없이 기다린다.
#[test]
fn 언제_멈추어도_끝이_한_번_온다() {
    let ended = |events: &Receiver<Event>| {
        let (_, end) = hear(events, |_| {});
        (end, next(events, Duration::from_millis(300)).is_none())
    };
    // 대화가 열리기 전
    for kind in [Kind::Codex, Kind::Antigravity] {
        let stage = Stage::replaying("");
        let (agent, events) = stage.start(kind);
        agent.say("첫 부탁", &[]);
        agent.interrupt();
        assert_eq!(ended(&events), (Event::Ended, true), "{kind:?}");
    }
    // 버린 부탁과 함께 지시까지 잃지 않는다. `~`는 그만큼 쉰다.
    let open = r#"> 
~ 0.5
< {"id":1,"result":{}}
> 
< {"id":2,"result":{"sessionId":"s"}}
> 
< {"id":4,"result":{"stopReason":"새로운 것"}}"#;
    let stage = Stage::replaying(open);
    let (agent, events) = stage.start(Kind::Antigravity);
    agent.say("버릴 부탁", &[]);
    agent.interrupt();
    assert_eq!(next(&events, Duration::from_secs(5)), Some(Event::Ended));
    agent.say("둘째 부탁", &[]);
    // 모르는 까닭으로 끝나도 끝은 온다.
    let told = "<stopReason Some(\"새로운 것\")>".to_owned();
    assert_eq!(hear(&events, |_| {}), (told, Event::Ended));
    let sent = stage.read("sent");
    assert!(
        sent.contains("둘째 부탁") && sent.contains("지시") && !sent.contains("버릴 부탁"),
        "{sent}"
    );

    // Codex가 부탁의 번호를 알려 주기 전. 알게 되면 그때 멈추라고 한다. 끝난 뒤에 온 멈춤의 오류는 부탁의 실패가 아니다.
    let open = r#"> 
< {"id":1,"result":{}}
> 
> 
< {"id":2,"result":{"thread":{"id":"t"}}}
> 
~ 0.5
< {"method":"turn/started","params":{"turn":{"id":"u"}}}
> 
< {"method":"turn/completed","params":{"turn":{"status":"interrupted"}}}
< {"id":4,"error":{"message":"no active turn"}}"#;
    let stage = Stage::replaying(open);
    let (agent, events) = stage.start(Kind::Codex);
    agent.say("부탁", &[]);
    let ready = next(&events, Duration::from_secs(5));
    assert_eq!(ready, Some(Event::Ready { model: None }));
    agent.interrupt();
    assert_eq!(ended(&events), (Event::Ended, true));
    assert!(
        stage.read("sent").contains("\"turnId\":\"u\""),
        "{}",
        stage.read("sent")
    );
}

/// 다른 AI나 셸에서 물려받은 열쇠로 돌면 남의 계정으로 돈다.
/// 화면은 고른 모델이 답한다고 말한다. 저절로 정한 것이 없어진 때만 도구의 기본값으로 답한다.
#[test]
fn 고른_모델이_없어졌으면_다른_모델로_답하지_않는다() {
    let open = r#"> 
< {"id":1,"result":{}}
> 
< {"id":2,"result":{"sessionId":"s","models":{"availableModels":[{"modelId":"gemini-9-low","name":"Gemini Nine (Low)"}],"currentModelId":"gemini-9-low"}}}
> 
< {"id":4,"result":{"stopReason":"end_turn"}}"#;
    let ask = |model: Option<&str>| {
        let mut stage = Stage::replaying(open);
        stage.launch.model = model.map(str::to_owned);
        let (agent, events) = stage.start(Kind::Antigravity);
        agent.say("부탁", &[]);
        (hear(&events, |_| {}).1, stage.read("sent").contains("부탁"))
    };
    let gone = "gemini-3-low".to_owned();
    assert_eq!(ask(Some(&gone)), (Event::Failed(Fault::Model(gone.clone())), false));
    assert_eq!(ask(Kind::Antigravity.usual().0), (Event::Ended, true));
    assert_eq!(ask(None), (Event::Ended, true));
    // 있다고 해 놓고 바꾸기를 거절해도 같다.
    let refused = r#"> 
< {"id":1,"result":{}}
> 
< {"id":2,"result":{"sessionId":"s","models":{"availableModels":[{"modelId":"gemini-9-low","name":"Gemini Nine (Low)"}],"currentModelId":"gemini-8-low"}}}
> 
< {"id":3,"error":{"message":"not allowed"}}
> 
< {"id":4,"result":{"stopReason":"end_turn"}}"#;
    let mut stage = Stage::replaying(refused);
    stage.launch.model = Some("gemini-9-low".into());
    let (agent, events) = stage.start(Kind::Antigravity);
    agent.say("부탁", &[]);
    assert_eq!(
        hear(&events, |_| {}).1,
        Event::Failed(Fault::Model("gemini-9-low".into()))
    );
}

#[test]
fn 물려받은_열쇠를_넘기지_않는다() {
    const INNER: &str = "DOOCOM_TEST_INNER";
    if std::env::var_os(INNER).is_none() {
        // 환경 변수는 이 프로세스에서 바꿀 수 없으므로 같은 시험을 하나 더 띄운다.
        let mut own = Command::new(std::env::current_exe().unwrap());
        own.args(["--exact", "물려받은_열쇠를_넘기지_않는다"]).env(INNER, "1");
        own.envs([
            ("CLAUDECODE", "1"),
            ("ANTHROPIC_API_KEY", "x"),
            ("CODEX_HOME", "/남의집"),
            ("OPENAI_API_KEY", "x"),
            ("남길것", "그대로"),
        ]);
        let own = own.output().unwrap();
        assert!(own.status.success(), "{}", String::from_utf8_lossy(&own.stdout));
        return;
    }
    let mut stage = Stage::replaying("");
    stage.launch.path = Some("/usr/bin:/bin:/우리".into());
    let (_agent, _events) = stage.start(Kind::Codex);
    wait(|| stage.read("env").contains("DOOCOM_KEY"));
    let own = stage.read("env");
    assert!(
        !own.contains("CLAUDECODE") && !own.contains("API_KEY") && !own.contains("남의집"),
        "{own}"
    );
    assert!(
        own.contains("남길것=그대로") && own.contains("PATH=/usr/bin:/bin:/우리"),
        "{own}"
    );
}

#[test]
fn 깔린_곳과_로그인을_찾는다() {
    let folder = TempDir::new().unwrap();
    let path = std::env::join_paths([
        Path::new("/없는/곳"),
        folder.path(),
        Path::new("/usr/bin"),
        Path::new("/bin"),
    ])
    .unwrap();
    assert_eq!(find(Kind::Claude, &path), None);
    // 실행할 수 없는 파일은 도구가 아니다.
    fs::write(folder.path().join("claude"), "").unwrap();
    assert_eq!(find(Kind::Claude, &path), None);
    let own = |kind: Kind, script: &str| {
        write_program(&folder.path().join(kind.program()), script);
        let program = find(kind, &path).unwrap();
        status(kind, &program, Some(&path))
    };
    assert_eq!(
        own(
            Kind::Claude,
            r#"[ "$*" = "auth status --json" ] && echo '{"loggedIn":true,"email":"a@b","subscriptionType":"max"}'"#
        ),
        Status::SignedIn(Some("max".into()))
    );
    assert_eq!(
        own(Kind::Claude, r#"echo '{"loggedIn":false}'; exit 1"#),
        Status::SignedOut
    );
    assert_eq!(own(Kind::Claude, "echo 이상한 말"), Status::Unknown);
    assert_eq!(own(Kind::Codex, r#"[ "$*" = "login status" ]"#), Status::SignedIn(None));
    assert_eq!(own(Kind::Codex, "exit 1"), Status::SignedOut);
    // 뒤에서 띄운 것이 출력을 쥐고 있어도 기다리지 않는다.
    let start = Instant::now();
    assert_eq!(own(Kind::Codex, "sleep 60 &"), Status::SignedIn(None));
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(
        own(Kind::Antigravity, r#"[ "$*" = "login --status" ]"#),
        Status::SignedIn(None)
    );
}

#[test]
fn 셸의_경로를_읽는다() {
    // 이 컴퓨터의 진짜 로그인 셸이다. 무엇이 있는지는 몰라도 `/bin`은 늘 있다.
    let own = shell_path().unwrap();
    assert!(
        std::env::split_paths(&own).any(|own| own == Path::new("/bin")),
        "{own:?}"
    );
}
