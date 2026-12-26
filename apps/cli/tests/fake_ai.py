#!/usr/bin/env python3
"""claude -p의 stream-json을 흉내 내는 가짜 AI. 대본(DOOCOM_SCRIPT 자리의 파일)대로 도구를 부르고 말한다.

대본은 한 줄에 하나다: `call 도구 {인자}`, `say 글`, `think 글`, `sleep 초`, `type 초`(그동안 인자의 조각을 보낸다), `wait 파일`(그 파일이 생길 때까지), `touch 파일`, `hold`(여기부터의 말과 알림을 붙들어 둔다. 도구는 그대로 불러, 도구를 부른 것이 말보다 먼저 닿는다), `flush`(붙들어 둔 것을 내보낸다), `die 글`(표준 오류에 적고 끝난다), `hang`. `---`는 다음 부탁이다. 멈추라는 말을 들으면 그 자리에서 답을 마치되, `late call …`은 그 뒤에도 부른다.
"""
import json, os, subprocess, sys, threading, time, queue

HERE = os.path.dirname(os.path.abspath(sys.argv[0]))
def at(name): return os.path.join(HERE, name)
def note(name, text):
    with open(at(name), "a") as own: own.write(text + "\n")
held = None
def out(own):
    if held is not None: held.append(own)
    else: print(json.dumps(own, ensure_ascii=False), flush=True)

# 옵션을 빼도 같은 말로 끝나는 판
if os.path.exists(at("stubborn")):
    note("refused", "")
    print("Unsupported parameter: 'reasoning.summary' is not supported with this model", file=sys.stderr)
    sys.exit(1)

# 추론을 보이는 옵션을 모르는 옛 판
if os.path.exists(at("old")) and "--thinking-display" in sys.argv:
    note("refused", "")
    print("error: unknown option '--thinking-display'", file=sys.stderr)
    sys.exit(1)

config = json.load(open(sys.argv[sys.argv.index("--mcp-config") + 1]))["mcpServers"]["doocom"]
note("key", os.environ["DOOCOM_KEY"])
note("launched", " ".join(sys.argv[1:]).replace("\n", " "))
env = {**os.environ, **{k: os.path.expandvars(v) for k, v in config["env"].items()}}
server = subprocess.Popen([config["command"], *config["args"]], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env=env)
count = 0
def rpc(method, params):
    global count
    count += 1
    server.stdin.write(json.dumps({"jsonrpc": "2.0", "id": count, "method": method, "params": params}) + "\n"); server.stdin.flush()
    return json.loads(server.stdout.readline())["result"]
rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "fake", "version": "0"}})
server.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n'); server.stdin.flush()
tools = rpc("tools/list", {})["tools"]
note("tools", json.dumps(tools, ensure_ascii=False))

asks, stopped = queue.Queue(), threading.Event()
def listen():
    for line in sys.stdin:
        own = json.loads(line)
        if own["type"] == "control_request": stopped.set()
        else: asks.put(own["message"]["content"])
    asks.put(None)
threading.Thread(target=listen, daemon=True).start()

def call(name, with_):
    answer = rpc("tools/call", {"name": name, "arguments": with_})
    note("answers", json.dumps({"tool": name, **answer}, ensure_ascii=False))

turns = open(at("script")).read().split("\n---\n")
while (content := asks.get()) is not None:
    note("asks", json.dumps(content, ensure_ascii=False))
    stopped.clear()
    out({"type": "system", "subtype": "init", "model": "fake", "tools": ["mcp__doocom__" + own["name"] for own in tools]})
    for line in (turns.pop(0) if turns else "").splitlines():
        word, _, rest = line.partition(" ")
        if word == "late":
            word, _, rest = rest.partition(" ")
        elif stopped.is_set(): continue
        if word == "call":
            name, _, rest = rest.partition(" ")
            out({"type": "stream_event", "event": {"type": "content_block_start", "content_block": {"type": "tool_use", "name": "mcp__doocom__" + name}}})
            call(name, json.loads(rest or "{}"))
        elif word == "say":
            out({"type": "stream_event", "event": {"type": "content_block_start", "content_block": {"type": "text"}}})
            out({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": rest}}})
        elif word == "think":
            out({"type": "stream_event", "event": {"type": "content_block_start", "content_block": {"type": "thinking"}}})
            out({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "thinking_delta", "thinking": rest}}})
        elif word == "sleep": time.sleep(float(rest))
        elif word == "type":
            # 긴 고침을 적는 동안에는 인자의 조각만 온다.
            for _ in range(int(float(rest) / 0.05)):
                out({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "input_json_delta", "partial_json": " "}}})
                time.sleep(0.05)
        elif word == "touch": note(rest, "")
        elif word == "hold": held = []
        elif word == "flush":
            late, held = held, None
            for own in late: out(own)
        elif word == "wait":
            while not os.path.exists(at(rest)): time.sleep(0.01)
        elif word == "die": print(rest, file=sys.stderr); sys.exit(1)
        elif word == "hang": threading.Event().wait()
    if stopped.is_set(): out({"type": "result", "subtype": "error_during_execution", "is_error": True})
    else: out({"type": "result", "subtype": "success", "is_error": False, "result": ""})
server.stdin.close(); server.wait()
