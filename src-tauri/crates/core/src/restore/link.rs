//! 도우미를 띄우고 일을 보낸다. 화면에서는 `pkexec`로, 터미널에서는 `sudo`로 띄운다.

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::process::{CommandExt, ExitStatusExt},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio},
    thread,
};

use super::protocol::{Op, Reply};
use crate::{ApiError, ErrorCode};

const PKEXEC: &str = "/usr/bin/pkexec";
const SUDO: &str = "/usr/bin/sudo";
const HELPER: &str = "/usr/libexec/program-memory-helper";

/// 관리자 권한이 필요한 일을 맡는 쪽. 시험에서는 가짜로 바꾼다.
pub trait Link: Send {
    fn request(&mut self, op: &Op) -> Result<Reply, ApiError>;
    /// 도우미는 오래 할 일이 없으면 스스로 끝난다.
    fn is_alive(&mut self) -> bool;
}

struct Process {
    child: Option<Child>,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}

/// 암호 창을 띄우고 답을 기다린다.
pub fn pkexec() -> Result<Box<dyn Link>, ApiError> {
    find_helper()?;
    match Process::start(Command::new(PKEXEC).arg(HELPER))? {
        Ok(link) => Ok(link),
        Err(status) => Err(refused(status.and_then(|s| s.code()))),
    }
}

/// 터미널에서 암호를 묻는다. root로 로그인했으면 묻지 않는다.
///
/// 도우미는 따로 떼어 띄운다. 그러지 않으면 `Ctrl+C`나 끊긴 접속이 설치하고 있는 `apt`까지 죽인다.
/// 떼어 놓은 `sudo`는 터미널에서 암호를 받을 수 없으므로, 암호는 `sudo -v`가 먼저 받는다.
pub fn sudo() -> Result<Box<dyn Link>, ApiError> {
    find_helper()?;
    if rustix::process::geteuid().is_root() {
        let started = Process::start(Command::new(HELPER).process_group(0))?;
        return started.map_err(|status| denied(format!("{HELPER}: {status:?}")));
    }
    let start = || Process::start(Command::new(SUDO).args(["-n", "--", HELPER]).stderr(Stdio::null()).process_group(0));
    // 조금 전에 암호를 넣었거나, 암호 없이 쓰게 해 둔 서버(클라우드)에서는 묻지 않는다.
    if let Ok(link) = start()? {
        return Ok(link);
    }
    let asked = Command::new(SUDO).arg("-v").status().map_err(|e| denied(format!("{SUDO}: {e}")))?;
    if !asked.success() {
        return Err(not_given(asked));
    }
    // 암호를 기억하지 않게 설정한 서버에서는 여기서 안 된다.
    start()?.map_err(|status| denied(format!("sudo -n: {status:?}")))
}

fn find_helper() -> Result<(), ApiError> {
    if Path::new(HELPER).is_file() { Ok(()) } else { Err(denied(format!("{HELPER}: 없음"))) }
}

fn denied(detail: String) -> ApiError {
    ApiError::new(ErrorCode::NotAuthorized).detail(detail)
}

type Started = Result<Box<dyn Link>, Option<ExitStatus>>;

impl Process {
    /// 도우미가 준비되었다고 할 때까지 기다린다. 권한을 얻지 못해 끝났으면 안쪽의 `Err`이다.
    fn start(command: &mut Command) -> Result<Started, ApiError> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| denied(format!("{}: {e}", command.get_program().display())))?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(denied("표준 입출력이 없음".into()));
        };
        let mut link = Self { child: Some(child), input: Some(input), output: BufReader::new(output) };
        Ok(match link.read() {
            Ok(Reply::Ready) => Ok(Box::new(link)),
            _ => {
                link.input = None;
                Err(link.child.take().and_then(|mut c| c.wait().ok()))
            }
        })
    }

    fn read(&mut self) -> Result<Reply, ApiError> {
        let mut line = String::new();
        match self.output.read_line(&mut line) {
            Ok(0) => Err(lost("도우미가 끝남")),
            Ok(_) => serde_json::from_str(&line).map_err(|e| lost(e.to_string())),
            Err(e) => Err(lost(e.to_string())),
        }
    }
}

impl Link for Process {
    fn request(&mut self, op: &Op) -> Result<Reply, ApiError> {
        let mut line = serde_json::to_vec(op).map_err(|e| lost(e.to_string()))?;
        line.push(b'\n');
        let input = self.input.as_mut().ok_or_else(|| lost("입력이 닫힘"))?;
        input.write_all(&line).and_then(|()| input.flush()).map_err(|e| lost(e.to_string()))?;
        self.read()
    }

    fn is_alive(&mut self) -> bool {
        self.child.as_mut().is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }
}

impl Drop for Process {
    /// 입력을 닫으면 도우미가 하던 일을 마치고 끝난다.
    fn drop(&mut self) {
        self.input = None;
        if let Some(mut child) = self.child.take() {
            thread::spawn(move || child.wait());
        }
    }
}

/// pkexec는 암호 창을 닫으면 126, 권한을 얻지 못하면 127로 끝난다.
fn refused(code: Option<i32>) -> ApiError {
    match code {
        Some(126) => ApiError::new(ErrorCode::AuthCancelled),
        code => ApiError::new(ErrorCode::NotAuthorized).detail(format!("pkexec: {code:?}")),
    }
}

/// 암호를 묻는 동안 `Ctrl+C`를 누르면 `sudo`가 그 신호로 끝난다.
fn not_given(status: ExitStatus) -> ApiError {
    if status.signal().is_some() || status.code() == Some(130) {
        ApiError::new(ErrorCode::AuthCancelled)
    } else {
        // 까닭은 sudo가 터미널에 이미 알렸다.
        ApiError::new(ErrorCode::NotAuthorized)
    }
}

fn lost(why: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::Internal).detail(why)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_a_closed_window_from_a_refusal() {
        assert_eq!(refused(Some(126)).code, ErrorCode::AuthCancelled);
        assert_eq!(refused(Some(127)).code, ErrorCode::NotAuthorized);
        assert_eq!(refused(None).code, ErrorCode::NotAuthorized);
    }

    #[test]
    fn tells_ctrl_c_from_a_wrong_password() {
        assert_eq!(not_given(ExitStatus::from_raw(2)).code, ErrorCode::AuthCancelled);
        assert_eq!(not_given(ExitStatus::from_raw(1 << 8)).code, ErrorCode::NotAuthorized);
    }

    #[test]
    fn talks_to_a_process_that_says_it_is_ready() {
        let mut echo = Command::new("/bin/sh");
        echo.args(["-c", r#"echo '{"reply":"ready"}'; read -r line; echo '{"reply":"ready"}'"#]);
        let mut link = Process::start(&mut echo).unwrap().ok().unwrap();
        assert!(link.is_alive());
        assert_eq!(link.request(&Op::UpdateIndex).unwrap(), Reply::Ready);
        let refused = Process::start(Command::new("/bin/sh").args(["-c", "exit 1"])).unwrap().err().unwrap();
        assert_eq!(refused.unwrap().code(), Some(1));
    }
}
