//! 도구가 한 말에서 까닭을 가린다. 도구마다 말이 달라 여기 한 곳에 둔다.

use thiserror::Error;

/// 부탁이 끝까지 가지 못한 까닭
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum Fault {
    #[error("실행 파일을 찾지 못했다")]
    Missing,
    #[error("로그인이 풀렸거나 로그인하지 않았다")]
    SignedOut(String),
    /// 풀리는 때를 알면 유닉스 시간으로
    #[error("쓸 수 있는 한도를 다 썼다")]
    Limit { until: Option<u64>, said: String },
    #[error("고른 모델을 쓸 수 없다")]
    Model(String),
    #[error("연결이 끊겼다")]
    Lost(String),
    /// 우리가 허락하지 않은 도구를 쓸 수 있거나 썼다.
    #[error("문서 밖의 도구를 쓰려 해서 끝냈다: {0}")]
    Outside(String),
    /// 추론의 글을 보내 달라는 말을 모르는 판이나 모델이다. 그 말 없이 다시 띄우면 된다.
    #[error("추론을 보이는 옵션을 모른다")]
    NoThoughts(String),
    #[error("{0}")]
    Broken(String),
}

/// Claude Code에 추론의 글을 보내 달라고 하는 옵션
pub const THOUGHTS: &str = "--thinking-display";

impl Fault {
    /// 도구가 한 말 그대로. 사람이 펼쳐 볼 때 쓴다.
    pub fn said(&self) -> &str {
        match self {
            Fault::Missing => "",
            Fault::Limit { said: own, .. }
            | Fault::SignedOut(own)
            | Fault::Model(own)
            | Fault::Lost(own)
            | Fault::Outside(own)
            | Fault::NoThoughts(own)
            | Fault::Broken(own) => own,
        }
    }
}

/// 프로세스가 갑자기 끝났다. `last`는 표준 오류의 끝부분이다.
pub fn ended(last: &str) -> Fault {
    match said(last) {
        Fault::Broken(own) => Fault::Lost(own),
        other => other,
    }
}

/// 도구가 스스로 한 말에서. 다른 MCP의 토큰이 만료됐다는 말도 섞여 오므로, 도구 자신의 말로 보이는 줄만 본다.
pub fn said(text: &str) -> Fault {
    let is_foreign = |line: &str| line.contains("mcp") && !line.contains("api");
    let lines: Vec<String> = text
        .lines()
        .map(str::to_lowercase)
        .filter(|line| !is_foreign(line))
        .collect();
    let has = |words: &[&str]| lines.iter().any(|line| words.iter().any(|word| has_word(line, word)));
    // 요청의 번호나 시각에도 401은 나온다. 상태를 말하는 자리의 것만 본다.
    let status = |code: &str| {
        let places = [
            "error: ",
            "error ",
            "status ",
            "status: ",
            "status code ",
            "status code: ",
            "http ",
            "http/1.1 ",
            "(",
        ];
        lines
            .iter()
            .any(|line| places.iter().any(|place| has_word(line, &format!("{place}{code}"))))
    };
    let own = text.trim().to_owned();
    // 옵션은 알아도 값을 모를 수 있다. 뒤의 것은 Codex가 모델에게 넘기는 이름이다.
    let refuses = |line: &String| {
        line.contains(THOUGHTS) && (line.contains("unknown option") || line.contains("invalid"))
            || line.contains("reasoning.summary")
    };
    if lines.iter().any(refuses) {
        return Fault::NoThoughts(own);
    }
    if has(&[
        "not logged in",
        "please log in",
        "please run /login",
        "invalid api key",
        "failed to authenticate",
        "authentication_error",
        "oauth token has expired",
        "unauthorized",
        "unauthenticated",
        "sign in",
    ]) || status("401")
    {
        Fault::SignedOut(own)
    } else if has(&[
        "usage limit",
        "rate limit",
        "rate_limit",
        "hit your limit",
        "limit reached",
        "quota",
        "resource_exhausted",
        "resource exhausted",
    ]) || status("429")
    {
        Fault::Limit { until: None, said: own }
    } else if has(&[
        "model not found",
        "modelnotfound",
        "invalid model",
        "issue with the selected model",
        "unknown model",
    ]) {
        Fault::Model(own)
    } else if has(&[
        "econnre",
        "enotfound",
        "network",
        "connection error",
        "timed out",
        "timeout",
        "socket hang up",
        "offline",
    ]) {
        Fault::Lost(own)
    } else {
        Fault::Broken(own)
    }
}

/// 낱말로 들었는가. `design info`에 `sign in`이 든 것은 아니다.
fn has_word(line: &str, word: &str) -> bool {
    let is_edge = |own: Option<char>| own.is_none_or(|own| !own.is_ascii_alphanumeric());
    let starts = |own: char| own.is_ascii_alphanumeric();
    line.match_indices(word).any(|(at, _)| {
        let before = is_edge(line[..at].chars().next_back()) || !word.starts_with(starts);
        before && is_edge(line[at + word.len()..].chars().next())
    })
}
