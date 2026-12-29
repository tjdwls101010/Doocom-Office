//! `doocom mcp`: AI의 도구가 띄우는 stdio MCP 서버. 도구의 목록만 제가 답하고, 부르는 것은 앱에 넘긴다.
//!
//! 판단은 앱이 한다. 이 프로세스는 문서를 열지 않으며, 어느 문서인지도 모른다.

use crate::{
    room::now,
    tools::{Answer, list},
};
use doocom_agents::SERVER;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    sync::{Arc, Mutex, PoisonError, mpsc::channel},
};

/// 말할 수 있는 규격의 판. 새것이 앞이다. 아는 판을 물으면 그 판으로 답한다.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// 입력이 닫힐 때까지 답한다. `socket`과 `key`는 앱이 환경 변수로 준 것이다.
///
/// 도구는 하나씩 처리하지만 듣는 것은 따로 한다. AI가 여럿을 함께 부르면 뒤의 것은 줄을 서므로, 부른 때를 들은 순간에 적어 앱이 앞 부탁의 것을 가려내게 한다.
pub fn serve(
    input: impl Read + Send + 'static,
    mut output: impl Write,
    socket: &str,
    key: &str,
) -> std::io::Result<()> {
    let (put, lines) = channel();
    let dropped: Arc<Mutex<Vec<Value>>> = Arc::default();
    let hearing = dropped.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(input)
            .lines()
            .map_while(Result::ok)
            .filter(|line| !line.trim().is_empty())
        {
            let own = serde_json::from_str::<Value>(&line).ok();
            if let Some(own) = own.as_ref().filter(|own| own["method"] == "notifications/cancelled") {
                let mut held = hearing.lock().unwrap_or_else(PoisonError::into_inner);
                held.push(own["params"]["requestId"].clone());
                continue;
            }
            if put.send((now(), own)).is_err() {
                return;
            }
        }
    });
    for (at, own) in lines {
        let answer = match own {
            Some(own) => {
                let held = dropped.lock().unwrap_or_else(PoisonError::into_inner);
                // 그만두라고 한 것에는 답하지 않는다.
                if own.get("id").is_some_and(|id| held.contains(id)) {
                    continue;
                }
                drop(held);
                match answer(&own, at, socket, key) {
                    Some(result) => json!({ "jsonrpc": "2.0", "id": own["id"], "result": result }),
                    // 알림에는 답하지 않는다.
                    None if own.get("id").is_none() => continue,
                    None => {
                        let error = json!({ "code": -32601, "message": "method not found" });
                        json!({ "jsonrpc": "2.0", "id": own["id"], "error": error })
                    }
                }
            }
            None => json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "parse error" } }),
        };
        writeln!(output, "{answer}")?;
        output.flush()?;
    }
    Ok(())
}

fn answer(own: &Value, at: u64, socket: &str, key: &str) -> Option<Value> {
    own.get("id")?;
    Some(match own["method"].as_str()? {
        "initialize" => {
            let asked = own["params"]["protocolVersion"].as_str();
            let version = asked.filter(|own| VERSIONS.contains(own)).unwrap_or(VERSIONS[0]);
            json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": SERVER, "version": env!("CARGO_PKG_VERSION") },
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": list() }),
        "tools/call" => {
            let call =
                json!({ "key": key, "at": at, "tool": own["params"]["name"], "with": own["params"]["arguments"] });
            let answer = pass(socket, &call).unwrap_or_else(|_| Answer::error("두컴오피스와 끊겼다. 더 할 수 없다"));
            let text = (!answer.text.is_empty()).then(|| json!({ "type": "text", "text": answer.text }));
            let pictures = answer.pictures.iter();
            let pictures = pictures.map(|own| json!({ "type": "image", "data": own.data, "mimeType": own.kind }));
            let content: Vec<Value> = text.into_iter().chain(pictures).collect();
            json!({ "content": content, "isError": answer.is_error })
        }
        _ => return None,
    })
}

fn pass(socket: &str, call: &Value) -> std::io::Result<Answer> {
    let mut stream = UnixStream::connect(socket)?;
    writeln!(stream, "{call}")?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    Ok(serde_json::from_str(&line)?)
}

/// Antigravity가 도구를 부르기 전에 묻는 말에 답한다. 우리 도구만 허락한다.
///
/// 읽지 못한 말도 거절한다. 그 도구는 이 명령이 실패하면 통과시키므로 언제나 답해야 한다.
pub fn gate(mut input: impl Read, mut output: impl Write) -> std::io::Result<()> {
    let mut text = String::new();
    let _ = input.read_to_string(&mut text);
    let own: Value = serde_json::from_str(&text).unwrap_or_default();
    let call = &own["toolCall"];
    let is_ours = call["name"] == "call_mcp_tool" && call["args"]["ServerName"] == SERVER;
    let answer = match is_ours {
        true => json!({ "decision": "allow" }),
        false => {
            json!({ "decision": "deny", "reason": "여기서는 열린 문서만 볼 수 있다. doocom의 read, commands, edit만 쓴다" })
        }
    };
    writeln!(output, "{answer}")
}
