//! 도구 하나의 프로세스. 줄로 주고받고, 끝낼 때는 그것이 띄운 것까지 함께 끝낸다.

use crate::Fault;
use rustix::process::{Pid, Signal, kill_process_group};
use std::{
    ffi::OsString,
    io::{BufRead, BufReader, Read, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        mpsc::{Sender, channel},
    },
    time::Duration,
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
    /// 프로세스가 끝났다. 표준 오류의 끝부분을 준다.
    Ended(String),
}

/// 띄울 명령과, 따로 줄 환경 변수
pub struct Plan {
    pub command: Vec<OsString>,
    pub environment: Vec<(String, OsString)>,
}

/// 띄운 프로세스를 가리키는 손잡이. 어느 부름도 부른 스레드를 붙들지 않는다.
#[derive(Clone)]
pub struct Handle {
    /// 쓰기는 스레드 하나가 맡는다. 도구가 읽지 않아 파이프가 차도 부른 쪽은 멈추지 않는다. `None`은 입력을 닫으라는 말이다.
    lines: Sender<Option<String>>,
    group: Option<Pid>,
    /// 끝났는가
    ended: Arc<(Mutex<bool>, Condvar)>,
}

impl Handle {
    /// 끝난 프로세스에 쓰면 아무 일도 없다. 끝났다는 말은 따로 온다.
    pub fn write(&self, line: String) {
        let _ = self.lines.send(Some(line));
    }

    fn signal(&self, signal: Signal) {
        if let Some(group) = self.group {
            let _ = kill_process_group(group, signal);
        }
    }

    /// 지금 곧 끝낸다.
    pub fn kill(&self) {
        self.signal(Signal::KILL);
    }

    fn waits(&self, time: Duration) -> bool {
        let (ended, woken) = &*self.ended;
        let held = ended.lock().unwrap_or_else(PoisonError::into_inner);
        let out = woken.wait_timeout_while(held, time, |own| !*own);
        *out.unwrap_or_else(PoisonError::into_inner).0
    }

    /// 입력을 닫고, 듣지 않으면 차례로 세게 끝낸다. 끝날 때까지 기다린다.
    pub fn finish(&self) {
        let _ = self.lines.send(None);
        if !self.waits(PATIENCE[0]) {
            self.signal(Signal::TERM);
            self.waits(PATIENCE[1]);
        }
        self.kill();
    }
}

/// 놓으면 끝난다.
pub struct Process(pub Handle);

impl Drop for Process {
    fn drop(&mut self) {
        let own = self.0.clone();
        std::thread::spawn(move || own.finish());
    }
}

impl Process {
    pub fn start(
        plan: Plan,
        folder: &Path,
        path: Option<&OsString>,
        mut hear: impl FnMut(Said, &Handle) + Send + 'static,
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
        let (input, output, errors) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (lines, given) = channel::<Option<String>>();
        let handle = Handle {
            lines,
            group: i32::try_from(child.id()).ok().and_then(Pid::from_raw),
            ended: Arc::default(),
        };
        std::thread::spawn(move || {
            let Some(mut input) = input else { return };
            while let Ok(Some(line)) = given.recv() {
                if writeln!(input, "{line}").and_then(|()| input.flush()).is_err() {
                    return;
                }
            }
        });
        let own = handle.clone();
        std::thread::spawn(move || {
            let _ = child.wait();
            // 도구가 띄운 것이 출력을 쥐고 있으면 끝났다는 것을 듣지 못한다.
            own.kill();
            *own.ended.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
            own.ended.1.notify_all();
        });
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
        let own = handle.clone();
        std::thread::spawn(move || {
            if let Some(output) = output {
                // 글자가 깨진 줄 하나 때문에 듣기를 멈추지 않는다.
                for line in BufReader::new(output).split(b'\n').map_while(Result::ok) {
                    hear(Said::Line(String::from_utf8_lossy(&line).into_owned()), &own);
                }
            }
            let _ = errors.join();
            let last = last.lock().unwrap_or_else(PoisonError::into_inner).clone();
            hear(Said::Ended(last), &own);
        });
        Ok(Process(handle))
    }
}
