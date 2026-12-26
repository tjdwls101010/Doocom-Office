//! 도구 하나의 프로세스. 줄로 주고받고, 끝낼 때는 그것이 띄운 것까지 함께 끝낸다.

use crate::Fault;
use rustix::process::{Pid, Signal, kill_process_group};
use std::{
    ffi::OsString,
    io::{BufRead, BufReader, Read, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

/// 입력을 닫고 스스로 끝나기를 기다리는 시간과, 끝내라고 한 뒤의 시간
const PATIENCE: [Duration; 2] = [Duration::from_millis(300), Duration::from_secs(2)];
/// 표준 오류의 끝부분만 둔다. 까닭은 대개 마지막에 있다.
const KEPT: usize = 4_000;
/// 앱을 띄운 셸이나 다른 AI에서 물려받으면 안 되는 것들. 남의 계정으로 돌거나, 도구가 자기 안에서 불린 줄 안다.
///
/// 성진: 셸에서 `CLAUDE_CONFIG_DIR`로 로그인을 둔 자리를 옮긴 사람은 로그인하지 않은 것으로 보인다. 그런 사람이 나오면 `PATH`를 물을 때 함께 묻는다.
const INHERITED: [&str; 7] = [
    "CLAUDE",
    "ANTHROPIC",
    "CODEX",
    "OPENAI",
    "GEMINI",
    "GOOGLE",
    "ANTIGRAVITY",
];

pub enum Said {
    Line(String),
    /// 출력이 끝났다. 표준 오류의 끝부분을 준다.
    Ended(String),
}

/// 프로세스에 줄을 쓴다. 끝난 프로세스에 쓰면 아무 일도 없다. 끝났다는 말은 따로 온다.
#[derive(Clone)]
pub struct Writer(Arc<Mutex<Option<ChildStdin>>>);

impl Writer {
    pub fn write(&self, line: &str) {
        let mut own = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(own) = own.as_mut() {
            let _ = writeln!(own, "{line}").and_then(|()| own.flush());
        }
    }

    fn close(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
    }
}

pub struct Process {
    child: Option<Child>,
    writer: Writer,
}

/// 띄울 명령과, 따로 줄 환경 변수
pub struct Plan {
    pub command: Vec<OsString>,
    pub environment: Vec<(String, OsString)>,
}

impl Process {
    pub fn start(
        plan: Plan,
        folder: &Path,
        path: Option<&OsString>,
        mut hear: impl FnMut(Said, &Writer) + Send + 'static,
    ) -> Result<Process, Fault> {
        let mut words = plan.command.into_iter();
        let program = words.next().unwrap_or_default();
        let mut command = Command::new(&program);
        command.args(words).current_dir(folder).process_group(0);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (name, _) in std::env::vars_os() {
            let own = name.to_string_lossy().to_uppercase();
            if INHERITED.iter().any(|prefix| own.starts_with(prefix)) {
                command.env_remove(&name);
            }
        }
        path.map(|path| command.env("PATH", path));
        command.envs(plan.environment);
        let mut child = command.spawn().map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => Fault::Missing,
            _ => Fault::Broken(error.to_string()),
        })?;
        let writer = Writer(Arc::new(Mutex::new(child.stdin.take())));
        let (output, errors) = (child.stdout.take(), child.stderr.take());
        let last = Arc::new(Mutex::new(String::new()));
        let kept = last.clone();
        let errors = std::thread::spawn(move || {
            let Some(mut errors) = errors else { return };
            let mut chunk = [0; 1024];
            while let Ok(count @ 1..) = errors.read(&mut chunk) {
                let mut own = kept.lock().unwrap_or_else(PoisonError::into_inner);
                own.push_str(&String::from_utf8_lossy(&chunk[..count]));
                let extra = own.len().saturating_sub(KEPT);
                let extra = (extra..=own.len()).find(|at| own.is_char_boundary(*at)).unwrap_or(0);
                own.drain(..extra);
            }
        });
        let hearing = writer.clone();
        std::thread::spawn(move || {
            if let Some(output) = output {
                // 글자가 깨진 줄 하나 때문에 듣기를 멈추지 않는다.
                for line in BufReader::new(output).split(b'\n').map_while(Result::ok) {
                    hear(Said::Line(String::from_utf8_lossy(&line).into_owned()), &hearing);
                }
            }
            let _ = errors.join();
            let last = last.lock().unwrap_or_else(PoisonError::into_inner).clone();
            hear(Said::Ended(last), &hearing);
        });
        Ok(Process {
            child: Some(child),
            writer,
        })
    }

    pub fn write(&self, line: &str) {
        self.writer.write(line);
    }
}

impl Drop for Process {
    /// 부른 스레드를 붙들지 않게 다른 스레드에서 끝낸다.
    fn drop(&mut self) {
        self.writer.close();
        let Some(mut child) = self.child.take() else { return };
        let finish = move || {
            let group = i32::try_from(child.id()).ok().and_then(Pid::from_raw);
            for (signal, wait) in [(None, PATIENCE[0]), (Some(Signal::TERM), PATIENCE[1])] {
                if let (Some(group), Some(signal)) = (group, signal) {
                    let _ = kill_process_group(group, signal);
                }
                let start = Instant::now();
                while start.elapsed() < wait {
                    if matches!(child.try_wait(), Ok(Some(_))) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            // 도구가 띄운 것이 남았을 수 있으므로, 스스로 끝났어도 묶음에는 보낸다.
            if let Some(group) = group {
                let _ = kill_process_group(group, Signal::KILL);
            }
            let _ = child.wait();
        };
        std::thread::spawn(finish);
    }
}
