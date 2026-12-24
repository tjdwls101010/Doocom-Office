use super::score::Page;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    io::{Read, Seek},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use wait_timeout::ChildExt;

/// 엔진이 낸 답. 실패도 결과이므로 채점에서 빼지 않는다.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub enum Answer<T> {
    Failed { error: String },
    Done(T),
}

impl<T> Answer<T> {
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Answer<U> {
        match self {
            Answer::Failed { error } => Answer::Failed { error },
            Answer::Done(value) => Answer::Done(f(value)),
        }
    }

    pub fn done(&self) -> Option<&T> {
        match self {
            Answer::Failed { .. } => None,
            Answer::Done(value) => Some(value),
        }
    }
}

#[derive(Deserialize)]
pub struct Layout {
    pub open_ms: f64,
    pub pages: Vec<Page>,
}

/// 한 글자를 넣었다 지우는 헛편집과 저장 왕복의 결과
#[derive(Serialize, Deserialize)]
pub struct Edit {
    pub tested: usize,
    /// 줄바꿈이 처음과 같은 횟수
    pub lines_same: usize,
    /// 전체 쪽수가 처음과 달라진 횟수
    pub pages_changed: usize,
    /// 글자 하나를 넣는 데 걸린 시간들
    pub insert_ms: Vec<f64>,
    pub save: Answer<Save>,
}

#[derive(Serialize, Deserialize)]
pub struct Save {
    pub pages_before: usize,
    pub pages_after: usize,
    /// 문단·글자·컨트롤 수가 같은가
    pub content_same: bool,
}

pub struct Engine {
    /// 프로그램과, 문서보다 먼저 줄 인자
    command: Vec<PathBuf>,
    timeout: Duration,
}

impl Engine {
    pub fn new(command: Vec<PathBuf>, timeout: Duration) -> Self {
        Engine { command, timeout }
    }

    pub fn layout(&self, document: &Path) -> Result<Answer<Layout>> {
        self.ask("layout", document)
    }

    pub fn edit(&self, document: &Path) -> Result<Answer<Edit>> {
        self.ask("edit", document)
    }

    fn ask<T: DeserializeOwned>(&self, mode: &str, document: &Path) -> Result<Answer<T>> {
        // 답이 커서 파이프로 받으면 다 읽기 전에 기다리다 서로 멈출 수 있다.
        let mut answer = tempfile::tempfile()?;
        let mut child = Command::new(&self.command[0])
            .args(&self.command[1..])
            .arg(mode)
            .arg(document)
            .stdin(Stdio::null())
            .stdout(answer.try_clone()?)
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("엔진 {}을 실행하지 못했다", self.command[0].display()))?;
        let Some(status) = child.wait_timeout(self.timeout)? else {
            child.kill()?;
            child.wait()?;
            return Ok(Answer::Failed {
                error: format!("시간 초과: {}초", self.timeout.as_secs()),
            });
        };
        if !status.success() {
            return Ok(Answer::Failed {
                error: format!("비정상 종료: {status}"),
            });
        }
        let mut text = String::new();
        answer.rewind()?;
        answer.read_to_string(&mut text)?;
        serde_json::from_str(&text).with_context(|| format!("엔진의 {mode} 답이 규약과 다르다"))
    }
}
