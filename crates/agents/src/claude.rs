//! Claude Code. `claude -p`의 stream-json으로 주고받는다.

use crate::{Event, Fault, Image, Launch, Reply, SERVER, Talk, faults, our_tool, process::Plan};
use serde_json::{Value, json};
use std::fs;

struct Claude {
    /// 도구가 알려 준 한도가 풀리는 때
    resets: Option<u64>,
    asked: u32,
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
    let mut command = vec![launch.program.clone().into_os_string()];
    // 도구는 우리 것뿐이고(`--tools ""`), 사용자의 설정, 규칙, 다른 MCP, 스킬을 읽지 않으며, 대화를 디스크에 남기지 않는다.
    let fixed = [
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
    ];
    command.extend(fixed.map(Into::into));
    command.extend(["--mcp-config".into(), file.into_os_string()]);
    command.extend(["--system-prompt".into(), launch.instructions.clone().into()]);
    for (option, own) in [("--model", &launch.model), ("--effort", &launch.effort)] {
        if let Some(own) = own {
            command.extend([option.into(), own.into()]);
        }
    }
    let plan = Plan {
        command,
        environment: launch
            .environment
            .iter()
            .map(|(name, own)| (name.clone(), own.into()))
            .collect(),
    };
    Ok((plan, Box::new(Claude { resets: None, asked: 0 })))
}

impl Talk for Claude {
    fn say(&mut self, text: &str, images: &[Image]) -> Vec<String> {
        let images = images.iter().map(|own| {
            json!({ "type": "image", "source": { "type": "base64", "media_type": own.kind, "data": own.base64 } })
        });
        let content: Vec<Value> = images.chain([json!({ "type": "text", "text": text })]).collect();
        vec![json!({ "type": "user", "message": { "role": "user", "content": content } }).to_string()]
    }

    fn interrupt(&mut self) -> Vec<String> {
        self.asked += 1;
        let request = json!({ "type": "control_request", "request_id": format!("stop-{}", self.asked), "request": { "subtype": "interrupt" } });
        vec![request.to_string()]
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
                    // 이 도구는 목록을 주지 않는다. 별칭은 늘 그 계열의 가장 새 모델이다.
                    models: [("sonnet", "Sonnet"), ("opus", "Opus"), ("haiku", "Haiku")]
                        .map(|(id, name)| (id.to_owned(), name.to_owned()))
                        .into(),
                })
            }
            "stream_event" => {
                let event = &own["event"];
                match (event["type"].as_str(), event["delta"]["type"].as_str()) {
                    (Some("content_block_delta"), Some("text_delta")) => {
                        tell(Event::Text(event["delta"]["text"].as_str().unwrap_or("").to_owned()))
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
                let stopped = own["subtype"] == "error_during_execution" && self.asked > 0;
                if own["is_error"] != true || stopped {
                    self.asked = 0;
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
            // 글은 조각으로 이미 왔고, 도구의 답은 우리가 준 것이다.
            "system" | "assistant" | "user" | "control_response" | "tool_progress" | "tool_use_summary" => vec![],
            other => tell(Event::Unknown(other.to_owned())),
        }
    }
}
