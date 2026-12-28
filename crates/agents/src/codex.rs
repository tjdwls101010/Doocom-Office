//! Codex. 공식 통로인 `codex app-server`의 JSON-RPC로 주고받는다.
//!
//! 집(`CODEX_HOME`)을 따로 두고 로그인만 링크로 잇는다. 같은 집을 쓰면 우리 대화가 사용자의 기록에 섞이고, 복사하면 한쪽이 토큰을 새로 받을 때 다른 쪽이 못 쓰게 된다. Codex는 링크를 따라가 원래 파일에 쓴다.

use crate::{
    Event, Fault, Image, Launch, Reply, SERVER, Talk, faults,
    models::{Effort, Listing, Model, Step},
    process::Plan,
};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

const START: u64 = 2;

/// 기록을 남기지 않고, 쓰기와 웹 찾기를 막고, 새 판을 찾지 않는다.
const QUIET: &str = "approval_policy = \"never\"\nsandbox_mode = \"read-only\"\nweb_search = \"disabled\"\nproject_doc_max_bytes = 0\nhistory.persistence = \"none\"\ncheck_for_update_on_startup = false\n[analytics]\nenabled = false\n";

/// 끌 것들. `shell_tool`이 남으면 디스크 전체를 읽을 수 있다: `read-only` 샌드박스는 쓰기만 막는다. `code_mode_host`는 끄지 않는다. 새 모델은 우리 도구도 그것으로 부른다.
const OFF: [&str; 20] = [
    "shell_tool",
    "unified_exec",
    "view_image",
    "apps",
    "plugins",
    "remote_plugin",
    "hooks",
    "goals",
    "browser_use",
    "browser_use_external",
    "in_app_browser",
    "computer_use",
    "image_generation",
    "sleep_tool",
    "tool_suggest",
    "skill_mcp_dependency_install",
    "workspace_dependencies",
    "shell_snapshot",
    "daemon_auto_start",
    "daemon_updates",
];

struct Codex {
    launch: Launch,
    thread: Option<String>,
    turn: Option<String>,
    /// 답하는 중인 부탁을 보낸 물음의 번호
    asked: Option<u64>,
    /// 부탁의 번호를 알기 전에 멈추라는 말을 들었다.
    is_stopped: bool,
    /// 대화가 열리기 전에 온 부탁
    waiting: Option<Value>,
    last: u64,
    /// 다 쓴 한도가 풀리는 때
    resets: Option<u64>,
}

pub fn start(launch: &Launch) -> Result<(Plan, Box<dyn Talk>), Fault> {
    let login = users_home().map(|own| own.join("auth.json"));
    let home =
        furnish(&launch.home, &config(launch), login.as_deref()).map_err(|error| Fault::Broken(error.to_string()))?;
    let mut environment: Vec<(String, _)> = vec![("CODEX_HOME".into(), home.into_os_string())];
    environment.extend(launch.environment.iter().map(|(name, own)| (name.clone(), own.into())));
    let plan = Plan {
        command: vec![launch.program.clone().into_os_string(), "app-server".into()],
        environment,
    };
    let talk = Codex {
        launch: launch.clone(),
        thread: None,
        turn: None,
        asked: None,
        is_stopped: false,
        waiting: None,
        last: START,
        resets: None,
    };
    Ok((plan, Box::new(talk)))
}

/// 설정을 적고 로그인을 이은 집
fn furnish(folder: &Path, config: &str, login: Option<&Path>) -> std::io::Result<PathBuf> {
    let home = folder.join("codex");
    fs::create_dir_all(&home)?;
    fs::write(home.join("config.toml"), config)?;
    if let Some(own) = login {
        link(own, &home.join("auth.json"))?;
    }
    Ok(home)
}

/// 사용자가 쓰는 Codex의 집
fn users_home() -> Option<PathBuf> {
    let own = std::env::var_os("CODEX_HOME").map(PathBuf::from);
    own.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".codex")))
}

/// 로그인 파일을 잇는다. 사용자의 것이 없으면(키체인에 두었거나 로그인하지 않았다) 그대로 두어, 우리 집에서 따로 한 로그인을 지우지 않는다.
fn link(own: &Path, there: &Path) -> std::io::Result<()> {
    if !own.exists() || fs::read_link(there).is_ok_and(|to| to == own) {
        return Ok(());
    }
    if there.symlink_metadata().is_ok() {
        fs::remove_file(there)?;
    }
    std::os::unix::fs::symlink(own, there)
}

/// 부탁할 때와 목록을 물을 때 모두 지키는 설정. 끌 것을 적지 않으면 플러그인을 맞추느라 스스로 인터넷에 연결한다.
fn quiet() -> String {
    let off: String = OFF.iter().map(|name| format!("{name} = false\n")).collect();
    format!("{QUIET}[agents]\nenabled = false\n[features]\n{off}")
}

fn config(launch: &Launch) -> String {
    // TOML의 따옴표 글은 JSON의 것과 같은 꼴로 적는다.
    let text = |own: &str| Value::from(own).to_string();
    let texts = |own: &[String]| Value::from(own.to_vec()).to_string();
    let names: Vec<String> = launch.environment.iter().map(|(name, _)| name.clone()).collect();
    // 열쇠의 값은 적지 않는다. 이름만 적으면 프로세스의 환경 변수에서 넘어간다.
    format!(
        "{}[mcp_servers.{SERVER}]\ncommand = {}\nargs = {}\nenv_vars = {}\ndefault_tools_approval_mode = \"approve\"\n",
        quiet(),
        text(launch.server.first().map_or("", |own| own)),
        texts(launch.server.get(1..).unwrap_or(&[])),
        texts(&names),
    )
}

fn ask(id: u64, method: &str, params: Value) -> String {
    json!({ "id": id, "method": method, "params": params }).to_string()
}

impl Codex {
    fn turn(&mut self, input: &Value) -> Option<String> {
        let thread = self.thread.as_ref()?;
        self.last += 1;
        (self.asked, self.is_stopped) = (Some(self.last), false);
        let mut params = json!({ "threadId": thread, "input": input });
        if let Some(own) = &self.launch.effort {
            params["effort"] = json!(own);
        }
        // 적지 않으면 Codex의 기본값이 요약을 달라고 하기도 한다.
        params["summary"] = json!(if self.launch.thoughts { "detailed" } else { "none" });
        Some(ask(self.last, "turn/start", params))
    }

    fn failed(&self, error: &Value) -> Event {
        let said = [&error["message"], &error["additionalDetails"]]
            .into_iter()
            .filter_map(Value::as_str);
        let said = said.collect::<Vec<_>>().join("\n");
        // 까닭을 이름으로 주는 것도 있고, `{"httpConnectionFailed":{…}}`처럼 묶음으로 주는 것도 있다.
        let info = &error["codexErrorInfo"];
        let group = info.as_object().and_then(|own| own.iter().next());
        let name = info.as_str().or(group.map(|(name, _)| &name[..]));
        let status = group.and_then(|(_, own)| own["httpStatusCode"].as_u64());
        Event::Failed(match name.unwrap_or("") {
            _ if status == Some(401) => Fault::SignedOut(said),
            _ if status == Some(429) => Fault::Limit {
                until: self.resets,
                said,
            },
            "unauthorized" => Fault::SignedOut(said),
            "modelNotFound" => Fault::Model(said),
            own if own.ends_with("LimitExceeded") || own == "sessionBudgetExceeded" => Fault::Limit {
                until: self.resets,
                said,
            },
            "httpConnectionFailed"
            | "responseStreamConnectionFailed"
            | "responseStreamDisconnected"
            | "responseTooManyFailedAttempts"
            | "serverOverloaded" => Fault::Lost(said),
            _ => faults::said(&said),
        })
    }

    fn stop(&mut self) -> Vec<Reply> {
        let (Some(thread), Some(turn)) = (&self.thread, &self.turn) else {
            return vec![];
        };
        self.last += 1;
        vec![Reply::Send(ask(
            self.last,
            "turn/interrupt",
            json!({ "threadId": thread, "turnId": turn }),
        ))]
    }

    fn item(&self, own: &Value, is_done: bool) -> Vec<Reply> {
        let tell = |event| vec![Reply::Tell(event)];
        let kind = own["type"].as_str().unwrap_or("");
        match kind {
            "agentMessage" if !is_done => tell(Event::Message),
            "reasoning" if !is_done => tell(Event::Thinking),
            "mcpToolCall" => match own["server"].as_str().unwrap_or("") {
                SERVER if !is_done => tell(Event::Tool(own["tool"].as_str().unwrap_or("").to_owned())),
                // `codex`는 MCP의 자료 목록을 보는 안쪽 도구다. MCP는 우리 것뿐이다.
                SERVER | "codex" => vec![],
                other => tell(Event::Failed(Fault::Outside(other.to_owned()))),
            },
            "agentMessage" | "userMessage" | "reasoning" | "plan" | "hookPrompt" | "contextCompaction" | "sleep" => {
                vec![]
            }
            // 샌드박스가 막은 것은 실패로 끝난다.
            "fileChange" if own["status"] != "completed" => vec![],
            "fileChange"
            | "commandExecution"
            | "webSearch"
            | "imageView"
            | "imageGeneration"
            | "dynamicToolCall"
            | "collabAgentToolCall"
            | "subAgentActivity" => tell(Event::Failed(Fault::Outside(kind.to_owned()))),
            other => tell(Event::Unknown(other.to_owned())),
        }
    }

    fn told(&mut self, method: &str, own: &Value) -> Vec<Reply> {
        let tell = |event| vec![Reply::Tell(event)];
        match method {
            "item/agentMessage/delta" => tell(Event::Text(own["delta"].as_str().unwrap_or("").to_owned())),
            "item/reasoning/summaryPartAdded" => tell(Event::Thinking),
            "item/reasoning/summaryTextDelta" | "item/reasoning/textDelta" => {
                tell(Event::Thought(own["delta"].as_str().unwrap_or("").to_owned()))
            }
            "item/started" => self.item(&own["item"], false),
            "item/completed" => self.item(&own["item"], true),
            "turn/started" => {
                self.turn = own["turn"]["id"].as_str().map(str::to_owned);
                if std::mem::take(&mut self.is_stopped) {
                    self.stop()
                } else {
                    vec![]
                }
            }
            "turn/completed" => {
                (self.turn, self.asked) = (None, None);
                match own["turn"]["status"].as_str() {
                    Some("failed") => vec![Reply::Tell(self.failed(&own["turn"]["error"]))],
                    _ => tell(Event::Ended),
                }
            }
            "account/rateLimits/updated" => {
                let limits = [&own["rateLimits"]["primary"], &own["rateLimits"]["secondary"]];
                let used = limits
                    .into_iter()
                    .filter(|own| own["usedPercent"].as_f64().is_some_and(|own| own >= 100.0));
                self.resets = used.filter_map(|own| own["resetsAt"].as_u64()).max();
                vec![]
            }
            // 나머지는 화면을 꾸미는 앱에 주는 말이라 우리에게 뜻이 없다. 부탁의 끝은 늘 `turn/completed`로 온다.
            _ => vec![],
        }
    }
}

/// 지금까지 받은 목록. 길면 여러 번에 나누어 온다.
#[derive(Default)]
struct Models {
    found: Vec<Model>,
    last: u64,
}

/// `asking`은 부탁이 쓰는 곳이다. 로그인을 키체인에 둔 사람은 거기서 따로 로그인한다. 로그인 없이 물으면 쓸 수 없는 모델까지 온다.
pub fn listing(program: &Path, folder: &Path, asking: &Path) -> std::io::Result<(Plan, Box<dyn Listing>)> {
    let theirs = users_home().map(|own| own.join("auth.json")).filter(|own| own.exists());
    let login = theirs.unwrap_or_else(|| asking.join("codex/auth.json"));
    let home = furnish(folder, &quiet(), Some(&login))?;
    let plan = Plan {
        command: vec![program.into(), "app-server".into()],
        environment: vec![("CODEX_HOME".into(), home.into_os_string())],
    };
    Ok((plan, Box::new(Models::default())))
}

/// 처음에 하는 인사. `id`는 1이다.
fn hello() -> String {
    let info = json!({ "clientInfo": { "name": SERVER, "version": env!("CARGO_PKG_VERSION") } });
    ask(1, "initialize", info)
}

fn greeted() -> String {
    json!({ "method": "initialized" }).to_string()
}

impl Listing for Models {
    fn opening(&self) -> Vec<String> {
        vec![hello()]
    }

    fn read(&mut self, line: &str) -> Step {
        let own: Value = serde_json::from_str(line).unwrap_or_default();
        let Some(id) = own["id"].as_u64().filter(|_| own["method"].is_null()) else {
            return Step::Wait;
        };
        if own["result"].is_null() {
            return Step::Done(vec![]);
        }
        if id == 1 {
            self.last = 2;
            return Step::Send(vec![greeted(), ask(self.last, "model/list", json!({}))]);
        }
        let result = &own["result"];
        let shown = result["data"].as_array().into_iter().flatten();
        let shown = shown.filter(|own| own["hidden"] != true);
        self.found.extend(shown.filter_map(|own| {
            let efforts = own["supportedReasoningEfforts"].as_array().into_iter().flatten();
            let efforts = efforts.filter_map(|own| own["reasoningEffort"].as_str());
            Some(Model {
                id: own["model"].as_str()?.to_owned(),
                name: own["displayName"].as_str()?.to_owned(),
                efforts: efforts.map(Effort::plain).collect(),
                // 모델을 정하지 않고 보내므로 이 도구의 기본값이 답한다.
                is_usual: own["isDefault"] == true,
                is_older: false,
            })
        }));
        match result["nextCursor"].as_str() {
            Some(next) => {
                self.last += 1;
                Step::Send(vec![ask(self.last, "model/list", json!({ "cursor": next }))])
            }
            None => Step::Done(std::mem::take(&mut self.found)),
        }
    }
}

impl Talk for Codex {
    fn opening(&mut self) -> Vec<String> {
        vec![hello()]
    }

    fn say(&mut self, text: &str, images: &[Image]) -> Vec<String> {
        let mut input = vec![json!({ "type": "text", "text": text })];
        input.extend(
            images
                .iter()
                .map(|own| json!({ "type": "image", "url": format!("data:{};base64,{}", own.kind, own.base64) })),
        );
        let input = Value::from(input);
        if self.thread.is_none() {
            self.waiting = Some(input);
            return vec![];
        }
        self.turn(&input).into_iter().collect()
    }

    fn interrupt(&mut self) -> Vec<Reply> {
        if self.waiting.take().is_some() {
            return vec![Reply::Tell(Event::Ended)];
        }
        self.is_stopped = self.asked.is_some() && self.turn.is_none();
        self.stop()
    }

    fn read(&mut self, own: &Value) -> Vec<Reply> {
        let id = &own["id"];
        if let Some(method) = own["method"].as_str() {
            if id.is_null() {
                return self.told(method, &own["params"]);
            }
            let ours = method == "mcpServer/elicitation/request" && own["params"]["serverName"] == SERVER;
            let answer = match method {
                "mcpServer/elicitation/request" => {
                    json!({ "action": if ours { "accept" } else { "decline" }, "content": {} })
                }
                "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                    json!({ "decision": "decline" })
                }
                _ => {
                    let error = json!({ "code": -32601, "message": "not supported" });
                    return vec![Reply::Send(json!({ "id": id, "error": error }).to_string())];
                }
            };
            return vec![Reply::Send(json!({ "id": id, "result": answer }).to_string())];
        }
        if let Some(error) = own.get("error") {
            let id = id.as_u64();
            // 멈추라는 말은 이미 끝난 부탁에 닿기도 한다. 그 오류는 부탁의 것이 아니다.
            let is_vital = [Some(1), Some(START)].contains(&id) || id == self.asked;
            return if is_vital {
                vec![Reply::Tell(self.failed(error))]
            } else {
                vec![]
            };
        }
        let result = &own["result"];
        match id.as_u64() {
            Some(1) => {
                let mut start = json!({
                    "cwd": self.launch.home.join("empty"),
                    "ephemeral": true,
                    "approvalPolicy": "never",
                    "sandbox": "read-only",
                    "baseInstructions": self.launch.instructions,
                });
                if let Some(own) = &self.launch.model {
                    start["model"] = json!(own);
                }
                [greeted(), ask(START, "thread/start", start)].map(Reply::Send).into()
            }
            Some(START) => {
                self.thread = result["thread"]["id"].as_str().map(str::to_owned);
                let model = result["model"].as_str().map(str::to_owned);
                let mut out = vec![Reply::Tell(Event::Ready { model })];
                let waiting = self.waiting.take();
                out.extend(waiting.and_then(|own| self.turn(&own)).map(Reply::Send));
                out
            }
            _ => vec![],
        }
    }
}
