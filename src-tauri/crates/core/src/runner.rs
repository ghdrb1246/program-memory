//! 외부 명령 실행. 여기 적은 프로그램만 부를 수 있고, 셸을 거치지 않는다.

use std::{
    fmt,
    io::Read,
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Program {
    AptCache,
    AptGet,
    AptMark,
    Dpkg,
    DpkgDeb,
    DpkgQuery,
    Findmnt,
    Flatpak,
    Gsettings,
    /// 사용자가 바꾼 값을 빼고 기본값만 읽는 `gsettings`
    GsettingsDefaults,
    Lsblk,
    Snap,
}

impl Program {
    fn name(self) -> &'static str {
        match self {
            Self::AptCache => "apt-cache",
            Self::AptGet => "apt-get",
            Self::AptMark => "apt-mark",
            Self::Dpkg => "dpkg",
            Self::DpkgDeb => "dpkg-deb",
            Self::DpkgQuery => "dpkg-query",
            Self::Findmnt => "findmnt",
            Self::Flatpak => "flatpak",
            Self::Gsettings | Self::GsettingsDefaults => "gsettings",
            Self::Lsblk => "lsblk",
            Self::Snap => "snap",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// 프로그램이 설치되어 있지 않음
    NotInstalled,
    Cancelled,
    TimedOut,
    Failed(String),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled => f.write_str("not installed"),
            Self::Cancelled => f.write_str("cancelled"),
            Self::TimedOut => write!(f, "timed out after {}s", TIMEOUT.as_secs()),
            Self::Failed(message) => f.write_str(message),
        }
    }
}

pub trait Runner: Sync {
    /// 성공하면 표준 출력을 돌려준다.
    fn run(&self, program: Program, args: &[&str]) -> Result<String, RunError>;

    /// PC를 바꾸는 명령. 도중에 끊으면 패키지 상태가 깨질 수 있어 끝날 때까지 기다린다.
    fn change(&self, program: Program, args: &[&str]) -> Result<String, RunError> {
        self.run(program, args)
    }
}

/// 실제 PC의 명령을 실행한다. `cancel`이 켜지면 돌고 있는 명령을 끝낸다.
pub struct SystemRunner {
    cancel: Arc<AtomicBool>,
    detached: bool,
}

impl SystemRunner {
    pub fn new(cancel: Arc<AtomicBool>) -> Self {
        Self { cancel, detached: false }
    }

    /// 터미널에서 돌 때 쓴다. `Ctrl+C`가 돌고 있는 명령까지 끊지 않게 한다.
    pub fn detached(mut self) -> Self {
        self.detached = true;
        self
    }

    fn wait(&self, child: &mut Child, timeout: Duration) -> Result<bool, RunError> {
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return Ok(status.success()),
                Ok(None) => {}
                Err(e) => return Err(RunError::Failed(e.to_string())),
            }
            if self.cancel.load(Ordering::Relaxed) {
                return Err(RunError::Cancelled);
            }
            if started.elapsed() > timeout {
                return Err(RunError::TimedOut);
            }
            thread::sleep(POLL);
        }
    }

    fn execute(&self, mut command: Command, timeout: Duration) -> Result<String, RunError> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(RunError::Cancelled);
        }
        if self.detached {
            command.process_group(0);
        }
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => RunError::NotInstalled,
                _ => RunError::Failed(e.to_string()),
            })?;
        // 파이프가 차서 명령이 멈추지 않도록 기다리는 동안 계속 읽는다.
        let stdout = read_all(child.stdout.take());
        let stderr = read_all(child.stderr.take());
        let status = self.wait(&mut child, timeout);
        if status.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let success = status?;
        let out = stdout.join().unwrap_or_default();
        let err = stderr.join().unwrap_or_default();
        if success { Ok(out) } else { Err(RunError::Failed(err.trim().to_string())) }
    }
}

fn read_all(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

impl Runner for SystemRunner {
    fn run(&self, program: Program, args: &[&str]) -> Result<String, RunError> {
        self.execute(command(program, args), TIMEOUT)
    }

    fn change(&self, program: Program, args: &[&str]) -> Result<String, RunError> {
        let mut command = command(program, args);
        // 설치 도중 질문하지 않고 기본값을 쓴다.
        command.env("DEBIAN_FRONTEND", "noninteractive");
        let never = Arc::new(AtomicBool::new(false));
        Self { cancel: never, detached: self.detached }.execute(command, Duration::MAX)
    }
}

fn command(program: Program, args: &[&str]) -> Command {
    let mut command = Command::new(program.name());
    command
        .args(args)
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin:/snap/bin")
        .env("LC_ALL", "C.UTF-8");
    if program == Program::GsettingsDefaults {
        command.env("GSETTINGS_BACKEND", "memory");
    }
    command
}

#[cfg(test)]
pub(crate) mod fake {
    use std::collections::HashMap;

    use super::{Program, RunError, Runner};

    /// 정해 둔 출력을 돌려주는 가짜. 인자는 앞부분만 맞으면 된다.
    #[derive(Default)]
    pub struct FakeRunner(HashMap<Program, Vec<(String, Result<String, RunError>)>>);

    impl FakeRunner {
        pub fn with(mut self, program: Program, args: &str, output: &str) -> Self {
            self.0.entry(program).or_default().push((args.into(), Ok(output.into())));
            self
        }

        pub fn failing(mut self, program: Program, error: RunError) -> Self {
            self.0.entry(program).or_default().push((String::new(), Err(error)));
            self
        }
    }

    impl Runner for FakeRunner {
        fn run(&self, program: Program, args: &[&str]) -> Result<String, RunError> {
            let args = args.join(" ");
            self.0
                .get(&program)
                .and_then(|calls| calls.iter().find(|(prefix, _)| args.starts_with(prefix)))
                .map_or(Err(RunError::NotInstalled), |(_, result)| result.clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runner() -> (SystemRunner, Arc<AtomicBool>) {
        let cancel = Arc::new(AtomicBool::new(false));
        (SystemRunner::new(cancel.clone()), cancel)
    }

    fn sleep(seconds: &str) -> Command {
        let mut command = Command::new("sleep");
        command.arg(seconds);
        command
    }

    #[test]
    fn stops_a_command_that_takes_too_long() {
        let started = Instant::now();
        let result = runner().0.execute(sleep("30"), Duration::from_millis(50));
        assert_eq!(result, Err(RunError::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn stops_a_running_command_when_cancelled() {
        let (runner, cancel) = runner();
        let started = Instant::now();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            cancel.store(true, Ordering::Relaxed);
        });
        assert_eq!(runner.execute(sleep("30"), TIMEOUT), Err(RunError::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn reads_output_larger_than_a_pipe() {
        let mut command = Command::new("head");
        command.args(["-c", "1000000", "/dev/zero"]);
        assert_eq!(runner().0.execute(command, TIMEOUT).unwrap().len(), 1_000_000);
    }

    #[test]
    fn tells_missing_programs_from_failures() {
        let run = |name| runner().0.execute(Command::new(name), TIMEOUT);
        assert_eq!(run("no-such-program"), Err(RunError::NotInstalled));
        assert_eq!(run("false"), Err(RunError::Failed(String::new())));
    }
}
