//! Claude Code. `claude -p`의 stream-json으로 주고받는다.

use crate::{
    Event, Fault, Image, Kind, Launch, Reply, SERVER, Talk, faults,
    models::{Effort, Listing, Model, Step},
    our_tool,
    process::Plan,
};
use serde_json::{Value, json};
use std::{ffi::OsString, fs, path::Path};

/// 도구는 우리 것뿐이고(`--tools ""`), 사용자의 설정, 규칙, 다른 MCP, 스킬을 읽지 않으며, 대화를 디스크에 남기지 않는다.
const LOCKED: [&str; 18] = [
    "-p",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--include-partial-messages",
    "--restricted",
    "--tools",
    "",
    "--strict-mcp-config",
    "--setting-sources",
    "",
    "--no-session-persistence",
    "--allowedTools",
    "mcp__doocom",
    // 허락을 물을 일이 생기면 기다리지 말고 거절한다.
    "--permission-prompts",
    "none",
];

struct Claude {
    /// 도구가 알려 준 한도가 풀리는 때
    resets: Option<u64>,
    /// 이번 부탁을 멈추라고 했는가. 멈춘 것도 오류로 온다.
    is_stopped: bool,
}

pub fn start(launch: &Launch) -> Result<(Plan, Box<dyn Talk>), Fault> {
    // 열쇠의 값은 이 파일에 적지 않는다. `${이름}`은 그 도구가 제 환경 변수에서 채운다.
    let names = launch
        .environment
        .iter()
        .map(|(name, _)| (name.clone(), Value::from(format!("${{{name}}}"))));
    let environment: Value = names.collect::<serde_json::Map<_, _>>().into();
    let servers = json!({ "mcpServers": { SERVER: { "command": launch.server.first(), "args": launch.server.get(1..), "env": environment } } });
    let file = launch.home.join("servers.json");
    fs::write(&file, servers.to_string()).map_err(|error| Fault::Broken(error.to_string()))?;
    let mut command = locked(&launch.program);
    command.extend(["--mcp-config".into(), file.into_os_string()]);
    command.extend(["--system-prompt".into(), launch.instructions.clone().into()]);
    for (option, own) in [("--model", &launch.model), ("--effort", &launch.effort)] {
        if let Some(own) = own {
            command.extend([option.into(), own.into()]);
        }
    }
    if launch.thoughts {
        // 도움말에는 없는 옵션이다. 주지 않으면 낮은 노력에서 추론을 시작했다는 신호만 오고 글은 오지 않는다.
        command.extend([faults::THOUGHTS.into(), "summarized".into()]);
    }
    let plan = Plan {
        command,
        environment: launch
            .environment
            .iter()
            .map(|(name, own)| (name.clone(), own.into()))
            .collect(),
    };
    Ok((
        plan,
        Box::new(Claude {
            resets: None,
            is_stopped: false,
        }),
    ))
}

fn locked(program: &Path) -> Vec<OsString> {
    [program.into()].into_iter().chain(LOCKED.map(OsString::from)).collect()
}

/// 부탁하지 않고 여는 말만 보내면 모델의 목록이 온다. 같은 답에 계정 정보도 있다. 그것은 읽지도 적지도 않는다.
struct Models;

pub fn listing(program: &Path) -> (Plan, Box<dyn Listing>) {
    let plan = Plan {
        command: locked(program),
        environment: vec![],
    };
    (plan, Box::new(Models))
}

impl Listing for Models {
    fn opening(&self) -> Vec<String> {
        let request =
            json!({ "type": "control_request", "request_id": "init", "request": { "subtype": "initialize" } });
        vec![request.to_string()]
    }

    fn read(&mut self, line: &str) -> Step {
        let own: Value = serde_json::from_str(line).unwrap_or_default();
        if own["type"] != "control_response" {
            return Step::Wait;
        }
        let all = own["response"]["response"]["models"].as_array().into_iter().flatten();
        let models = all.filter_map(|own| {
            let id = own["value"].as_str()?;
            let efforts = own["supportedEffortLevels"].as_array().into_iter().flatten();
            // `default`는 모델이 아니라 이 도구가 제 기본값을 가리키는 말이다. 우리의 기본값과 다르다.
            (id != "default").then_some(Model {
                id: id.to_owned(),
                name: own["displayName"].as_str()?.to_owned(),
                efforts: efforts.filter_map(Value::as_str).map(Effort::plain).collect(),
                is_usual: Kind::Claude.usual().0 == Some(id),
                is_older: own["overflow"] == true,
            })
        });
        Step::Done(models.collect())
    }
}

impl Talk for Claude {
    fn say(&mut self, text: &str, images: &[Image]) -> Vec<String> {
        self.is_stopped = false;
        let images = images.iter().map(|own| {
            json!({ "type": "image", "source": { "type": "base64", "media_type": own.kind, "data": own.base64 } })
        });
        let content: Vec<Value> = images.chain([json!({ "type": "text", "text": text })]).collect();
        vec![json!({ "type": "user", "message": { "role": "user", "content": content } }).to_string()]
    }

    fn interrupt(&mut self) -> Vec<Reply> {
        self.is_stopped = true;
        let request = json!({ "type": "control_request", "request_id": "stop", "request": { "subtype": "interrupt" } });
        vec![Reply::Send(request.to_string())]
    }

    fn read(&mut self, own: &Value) -> Vec<Reply> {
        let tell = |event| vec![Reply::Tell(event)];
        match own["type"].as_str().unwrap_or("") {
            "system" if own["subtype"] == "init" => {
                let tools = own["tools"].as_array().into_iter().flatten().filter_map(Value::as_str);
                let foreign: Vec<&str> = tools.filter(|name| our_tool(name).is_none()).collect();
                if !foreign.is_empty() {
                    return tell(Event::Failed(Fault::Outside(foreign.join(", "))));
                }
                tell(Event::Ready {
                    model: own["model"].as_str().map(str::to_owned),
                })
            }
            "stream_event" => {
                let event = &own["event"];
                match (event["type"].as_str(), event["delta"]["type"].as_str()) {
                    (Some("content_block_delta"), Some("text_delta")) => {
                        tell(Event::Text(event["delta"]["text"].as_str().unwrap_or("").to_owned()))
                    }
                    (Some("content_block_delta"), Some("thinking_delta")) => {
                        // 글을 감춘 추론도 빈 조각을 보낸다.
                        let own = event["delta"]["thinking"].as_str().filter(|own| !own.is_empty());
                        own.map_or(vec![], |own| tell(Event::Thought(own.to_owned())))
                    }
                    (Some("content_block_start"), _) => match event["content_block"]["type"].as_str() {
                        Some("text") => tell(Event::Message),
                        Some("thinking") => tell(Event::Thinking),
                        Some("tool_use") => {
                            let name = event["content_block"]["name"].as_str().unwrap_or("");
                            tell(match our_tool(name) {
                                Some(own) => Event::Tool(own.to_owned()),
                                None => Event::Failed(Fault::Outside(name.to_owned())),
                            })
                        }
                        _ => vec![],
                    },
                    _ => vec![],
                }
            }
            "rate_limit_event" => {
                let info = &own["rate_limit_info"];
                if info["status"] == "rejected" {
                    self.resets = info["resetsAt"].as_u64();
                }
                vec![]
            }
            "result" => {
                let said = own["result"].as_str().unwrap_or("");
                let stopped = own["subtype"] == "error_during_execution" && self.is_stopped;
                if own["is_error"] != true || stopped {
                    return tell(Event::Ended);
                }
                let errors = own["errors"].as_array().into_iter().flatten().filter_map(Value::as_str);
                let all: Vec<&str> = [said].into_iter().chain(errors).filter(|own| !own.is_empty()).collect();
                let fault = match faults::said(&all.join("\n")) {
                    Fault::Limit { said, .. } => Fault::Limit {
                        until: self.resets,
                        said,
                    },
                    other => other,
                };
                tell(Event::Failed(fault))
            }
            "control_request" => {
                let refusal = json!({ "subtype": "error", "request_id": own["request_id"], "error": "not supported" });
                vec![Reply::Send(
                    json!({ "type": "control_response", "response": refusal }).to_string(),
                )]
            }
            // 글은 조각으로 이미 왔고, 도구의 답은 우리가 준 것이다.
            "system" | "assistant" | "user" | "control_response" | "tool_progress" | "tool_use_summary" => vec![],
            other => tell(Event::Unknown(other.to_owned())),
        }
    }
}
