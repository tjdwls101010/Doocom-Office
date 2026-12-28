//! Antigravity. `agy acp`의 ACP(JSON-RPC)로 주고받는다.
//!
//! 앱의 자료 폴더를 그 도구의 설정 폴더로 준다. 로그인은 키체인에 있어 그대로 이어지고, 사용자의 규칙과 다른 MCP와 기록은 섞이지 않는다.

use crate::{
    Event, Fault, Image, Kind, Launch, Reply, SERVER, Talk, faults,
    models::{BARRED, Effort, LEVELS, Listing, Model, Step},
    process::Plan,
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

const NEW_SESSION: u64 = 2;
const SET_MODEL: u64 = 3;

struct Antigravity {
    launch: Launch,
    /// 이번에 띄운 것만 쓰는 설정 폴더. 끝나면 지운다. 같은 폴더를 이어 쓰면 늦게 끝난 앞의 것이 뒤의 것을 지운다.
    home: PathBuf,
    session: Option<String>,
    /// 대화가 열리기 전에 온 부탁
    waiting: Option<Vec<Value>>,
    /// 마지막으로 보낸 물음의 번호
    last: u64,
    /// 답을 기다리는 부탁의 번호
    prompt: Option<u64>,
    /// 첫 부탁에 함께 줄 지시. 도구가 따로 받는다고 하면 없다.
    preface: Option<String>,
    /// 지금 하는 말의 이름
    message: Option<String>,
    /// 추론의 조각이 이어서 오는 중이다.
    is_thinking: bool,
    /// 도구를 부른 뒤로 아직 말하지 않았다.
    is_silent: bool,
    /// 도구를 부른 번호마다 우리 것인가
    calls: HashMap<String, bool>,
}

/// 띄울 때마다 다른 폴더를 만드는 수
static NEXT: AtomicU32 = AtomicU32::new(0);

pub fn start(launch: &Launch) -> Result<(Plan, Box<dyn Talk>), Fault> {
    let broken = |error: std::io::Error| Fault::Broken(error.to_string());
    // 이 도구는 막는 명령이 비었거나 실패하면 통과시킨다.
    if launch.gate.is_empty() {
        return Err(Fault::Broken("도구를 막는 명령이 없다".into()));
    }
    let name = format!("gemini-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let home = launch.home.join(name);
    let (config, own) = (home.join("config"), home.join("antigravity-cli"));
    fs::create_dir_all(&config).map_err(broken)?;
    fs::create_dir_all(&own).map_err(broken)?;
    let gate = launch
        .gate
        .iter()
        .map(|own| format!("'{}'", own.replace('\'', "'\\''")))
        .collect::<Vec<_>>()
        .join(" ");
    let hooks = json!({ "only-doocom": { "PreToolUse": [{ "matcher": "*", "hooks": [{ "type": "command", "command": gate, "timeout": 5 }] }] } });
    let settings = json!({ "toolPermission": "strict", "enableTerminalSandbox": true, "allowNonWorkspaceAccess": false, "historySize": 0 });
    for (file, own) in [
        (config.join("hooks.json"), hooks),
        (config.join("mcp_config.json"), json!({ "mcpServers": {} })),
        (own.join("settings.json"), settings),
    ] {
        fs::write(file, own.to_string()).map_err(broken)?;
    }
    let plan = Plan {
        command: vec![
            launch.program.clone().into_os_string(),
            "acp".into(),
            "--sandbox".into(),
            "--gemini-dir".into(),
            home.clone().into_os_string(),
        ],
        environment: launch
            .environment
            .iter()
            .map(|(name, own)| (name.clone(), own.into()))
            .collect(),
    };
    let talk = Antigravity {
        launch: launch.clone(),
        session: None,
        home,
        waiting: None,
        last: SET_MODEL,
        prompt: None,
        preface: Some(launch.instructions.clone()),
        message: None,
        is_thinking: false,
        is_silent: true,
        calls: HashMap::new(),
    };
    Ok((plan, Box::new(talk)))
}

/// 이 도구는 다른 회사의 모델도 준다. 두컴 AI에서 그 회사의 모델은 그 회사의 연결로 쓴다. `orchestrator`는 스스로 일을 나누는 것이라 문서 고치기에 맞지 않는다.
fn is_shown(id: &str) -> bool {
    id.starts_with("gemini") && !id.contains("orchestrator")
}

/// 줄마다 `이름표<탭>이름`을 찍고 끝난다. 노력 수준마다 한 줄이다: `gemini-4-neon-low<탭>Gemini Neon (Low)`
#[derive(Default)]
struct Models(Vec<Model>);

pub fn listing(program: &Path) -> (Plan, Box<dyn Listing>) {
    let plan = Plan {
        command: vec![program.into(), "models".into()],
        environment: vec![],
    };
    (plan, Box::new(Models::default()))
}

/// 이름표와 이름이 같은 노력 수준으로 끝나면 그것을 뗀 이름표, 이름, 수준
fn split<'a>(id: &'a str, name: &'a str) -> Option<(&'a str, &'a str, &'a str)> {
    let (model, level) = id.rsplit_once('-')?;
    let (shown, told) = name.strip_suffix(')')?.rsplit_once(" (")?;
    let is_level = LEVELS.contains(&level) || BARRED.contains(&level);
    (is_level && told.eq_ignore_ascii_case(level)).then_some((model, shown, level))
}

impl Listing for Models {
    fn read(&mut self, line: &str) -> Step {
        let Some((id, name)) = line.split_once('\t').filter(|(id, _)| is_shown(id)) else {
            return Step::Wait;
        };
        let name = name.trim();
        let is_usual = Kind::Antigravity.usual().0 == Some(id);
        // 규칙대로 나뉘지 않으면 온 이름 그대로 한 줄이다.
        let (model, shown, level) = split(id, name).map_or((id, name, None), |(a, b, level)| (a, b, Some(level)));
        let at = self.0.iter().position(|own| own.id == model && own.name == shown);
        let at = at.unwrap_or_else(|| {
            self.0.push(Model {
                id: model.to_owned(),
                name: shown.to_owned(),
                efforts: vec![],
                is_usual: false,
                is_older: false,
            });
            self.0.len() - 1
        });
        let own = &mut self.0[at];
        own.is_usual |= is_usual;
        own.efforts.extend(level.map(|level| Effort {
            level: level.to_owned(),
            model: Some(id.to_owned()),
        }));
        // 이 도구는 차례를 섞어 준다.
        own.efforts
            .sort_by_key(|own| LEVELS.iter().position(|level| *level == own.level));
        Step::Wait
    }

    fn ended(self: Box<Self>) -> Vec<Model> {
        // 고를 수 없는 수준만 있는 모델은 고를 것이 없다.
        let is_barred = |own: &Effort| BARRED.contains(&&own.level[..]);
        let has_any = |own: &Model| own.efforts.is_empty() || !own.efforts.iter().all(is_barred);
        self.0.into_iter().filter(has_any).collect()
    }
}

impl Drop for Antigravity {
    fn drop(&mut self) {
        // 나눈 말과 문서의 글이 들어 있다.
        let _ = fs::remove_dir_all(&self.home);
    }
}

fn ask(id: u64, method: &str, params: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string()
}

fn is_ours(call: &Value) -> bool {
    call["name"] == "call_mcp_tool" && call["args"]["ServerName"] == SERVER
}

impl Antigravity {
    fn prompt(&mut self, mut content: Vec<Value>) -> Option<String> {
        let session = self.session.as_ref()?;
        if let Some(own) = self.preface.take() {
            content.insert(0, json!({ "type": "text", "text": own + "\n\n---\n" }));
        }
        self.last += 1;
        self.prompt = Some(self.last);
        self.is_thinking = false;
        Some(ask(
            self.last,
            "session/prompt",
            json!({ "sessionId": session, "prompt": content }),
        ))
    }

    fn opened(&mut self, own: &Value) -> Vec<Reply> {
        let Some(session) = own["sessionId"].as_str() else {
            return vec![Reply::Tell(Event::Failed(Fault::Broken(own.to_string())))];
        };
        self.session = Some(session.to_owned());
        let models = own["models"]["availableModels"].as_array().into_iter().flatten();
        let models: Vec<&str> = models
            .filter_map(|own| own["modelId"].as_str())
            .filter(|own| is_shown(own))
            .collect();
        let given = self.launch.model.clone();
        let is_there = given.as_deref().is_some_and(|own| models.contains(&own));
        // 사람이 고른 모델이 없어졌으면 말없이 다른 모델로 답하지 않는다. 저절로 정한 것이 없어졌으면 도구의 기본값으로 답한다.
        if let Some(own) = given
            .as_deref()
            .filter(|own| !is_there && !models.is_empty() && Kind::Antigravity.usual().0 != Some(own))
        {
            return vec![Reply::Tell(Event::Failed(Fault::Model(own.to_owned())))];
        }
        let chosen = given.filter(|_| is_there);
        let model = chosen
            .clone()
            .or_else(|| own["models"]["currentModelId"].as_str().map(str::to_owned));
        let mut out = vec![Reply::Tell(Event::Ready { model })];
        if let Some(model) = chosen {
            let set = json!({ "sessionId": session, "modelId": model });
            out.push(Reply::Send(ask(SET_MODEL, "session/set_model", set)));
        }
        let waiting = self.waiting.take();
        out.extend(waiting.and_then(|own| self.prompt(own)).map(Reply::Send));
        out
    }

    fn update(&mut self, own: &Value) -> Vec<Reply> {
        let tell = |event| vec![Reply::Tell(event)];
        let kind = own["sessionUpdate"].as_str().unwrap_or("");
        let was_thinking = self.is_thinking;
        // 쓴 양 같은 알림은 추론의 사이에도 온다.
        match kind {
            "agent_thought_chunk" => self.is_thinking = true,
            "agent_message_chunk" | "tool_call" | "tool_call_update" => self.is_thinking = false,
            _ => {}
        }
        match kind {
            "agent_message_chunk" => {
                let message = own["messageId"].as_str().map(str::to_owned);
                let is_new = self.is_silent || self.message != message;
                (self.message, self.is_silent) = (message, false);
                let start = is_new.then_some(Reply::Tell(Event::Message));
                let text = own["content"]["text"].as_str().unwrap_or("").to_owned();
                start.into_iter().chain([Reply::Tell(Event::Text(text))]).collect()
            }
            "agent_thought_chunk" => {
                let text = own["content"]["text"]
                    .as_str()
                    .filter(|own| !own.is_empty() && self.launch.thoughts);
                let start = (!was_thinking).then_some(Event::Thinking);
                let thought = text.map(|own| Event::Thought(own.to_owned()));
                start.into_iter().chain(thought).map(Reply::Tell).collect()
            }
            "tool_call" | "tool_call_update" => {
                self.is_silent = true;
                let id = own["toolCallId"].as_str().unwrap_or("").to_owned();
                let ours = is_ours(own);
                // 막은 도구는 실패로 끝난다. 허락하지 않은 것이 끝까지 갔다면 울타리가 뚫린 것이다.
                if !ours && own["status"] == "completed" {
                    let name = own["name"].as_str().or(own["title"].as_str()).unwrap_or("?");
                    return tell(Event::Failed(Fault::Outside(name.to_owned())));
                }
                if self.calls.insert(id, ours).is_none() && ours {
                    return tell(Event::Tool(own["args"]["ToolName"].as_str().unwrap_or("").to_owned()));
                }
                vec![]
            }
            "available_commands_update"
            | "usage_update"
            | "session_info_update"
            | "current_mode_update"
            | "plan"
            | "user_message_chunk"
            | "current_model_update"
            | "config_option_update" => vec![],
            other => tell(Event::Unknown(other.to_owned())),
        }
    }
}

impl Talk for Antigravity {
    fn opening(&mut self) -> Vec<String> {
        vec![ask(
            1,
            "initialize",
            json!({ "protocolVersion": 1, "clientCapabilities": {} }),
        )]
    }

    fn say(&mut self, text: &str, images: &[Image]) -> Vec<String> {
        let mut content = vec![json!({ "type": "text", "text": text })];
        content.extend(
            images
                .iter()
                .map(|own| json!({ "type": "image", "mimeType": own.kind, "data": own.base64 })),
        );
        if self.session.is_none() {
            self.waiting = Some(content);
            return vec![];
        }
        self.prompt(content).into_iter().collect()
    }

    fn interrupt(&mut self) -> Vec<Reply> {
        if self.waiting.take().is_some() {
            return vec![Reply::Tell(Event::Ended)];
        }
        let own = self.session.as_ref().filter(|_| self.prompt.is_some());
        let own =
            own.map(|own| json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": own } }));
        own.map(|own| Reply::Send(own.to_string())).into_iter().collect()
    }

    fn read(&mut self, own: &Value) -> Vec<Reply> {
        if let Some(method) = own["method"].as_str() {
            let id = &own["id"];
            return match method {
                "session/update" => self.update(&own["params"]["update"]),
                "session/request_permission" => {
                    let ours = is_ours(&own["params"]["toolCall"]);
                    let kind = if ours { "allow" } else { "reject" };
                    let options = own["params"]["options"].as_array().into_iter().flatten();
                    let option = options
                        .into_iter()
                        .find(|own| own["kind"].as_str().is_some_and(|own| own.starts_with(kind)));
                    // 고를 것이 없으면 그 부탁을 그만두게 한다. 답하지 않으면 끝없이 기다린다.
                    let outcome = option.map_or(
                        json!({ "outcome": "cancelled" }),
                        |own| json!({ "outcome": "selected", "optionId": own["optionId"] }),
                    );
                    vec![Reply::Send(
                        json!({ "jsonrpc": "2.0", "id": id, "result": { "outcome": outcome } }).to_string(),
                    )]
                }
                _ if id.is_null() => vec![],
                // 파일을 읽거나 터미널을 열어 달라는 말이다. 우리는 할 줄 모른다.
                _ => vec![Reply::Send(
                    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "not supported" } })
                        .to_string(),
                )],
            };
        }
        let id = own["id"].as_u64().unwrap_or(0);
        if let Some(error) = own.get("error") {
            if id == SET_MODEL {
                let own = self.launch.model.clone().unwrap_or_default();
                // 저절로 정한 모델이면 바꾸지 못해도 부탁은 할 수 있다. 사람이 고른 것이면 다른 모델로 답하지 않는다.
                return match Kind::Antigravity.usual().0 == Some(&own) {
                    true => vec![],
                    false => vec![Reply::Tell(Event::Failed(Fault::Model(own)))],
                };
            }
            let said = [&error["message"], &error["data"]];
            let said = said.into_iter().filter(|own| !own.is_null());
            let said: Vec<String> = said
                .map(|own| own.as_str().map_or(own.to_string(), str::to_owned))
                .collect();
            return vec![Reply::Tell(Event::Failed(faults::said(&said.join("\n"))))];
        }
        let result = &own["result"];
        match id {
            1 => {
                let mut params = json!({
                    "cwd": self.launch.home.join("empty"),
                    "mcpServers": [{
                        "name": SERVER,
                        "command": self.launch.server.first(),
                        "args": self.launch.server.get(1..),
                        "env": self.launch.environment.iter().map(|(name, own)| json!({ "name": name, "value": own })).collect::<Vec<_>>(),
                    }],
                });
                if result["agentCapabilities"]["_meta"]["antigravity"]["systemPrompt"]["append"] == true
                    && let Some(own) = self.preface.take()
                {
                    params["_meta"] = json!({ "antigravity": { "systemPrompt": { "append": own } } });
                }
                vec![Reply::Send(ask(NEW_SESSION, "session/new", params))]
            }
            NEW_SESSION => self.opened(result),
            _ if Some(id) == self.prompt => {
                self.prompt = None;
                (self.message, self.is_silent) = (None, true);
                self.calls.clear();
                match result["stopReason"].as_str() {
                    Some("end_turn" | "cancelled" | "max_tokens" | "max_turn_requests") => {
                        vec![Reply::Tell(Event::Ended)]
                    }
                    Some("refusal") => vec![Reply::Tell(Event::Failed(Fault::Broken("refusal".into())))],
                    // 모르는 까닭이어도 답은 끝났다.
                    other => [Event::Unknown(format!("stopReason {other:?}")), Event::Ended]
                        .map(Reply::Tell)
                        .into(),
                }
            }
            _ => vec![],
        }
    }
}
