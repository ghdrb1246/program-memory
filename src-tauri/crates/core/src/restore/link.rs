//! 도우미를 띄우고 일을 보낸다.

use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    thread,
};

use super::protocol::{Op, Reply};
use crate::{ApiError, ErrorCode};

const PKEXEC: &str = "/usr/bin/pkexec";
const HELPER: &str = "/usr/libexec/program-memory-helper";

/// 관리자 권한이 필요한 일을 맡는 쪽. 시험에서는 가짜로 바꾼다.
pub trait Link: Send {
    fn request(&mut self, op: &Op) -> Result<Reply, ApiError>;
    /// 도우미는 오래 할 일이 없으면 스스로 끝난다.
    fn is_alive(&mut self) -> bool;
}

pub struct Pkexec {
    child: Option<Child>,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}

impl Pkexec {
    /// 암호 창을 띄우고 답을 기다린다.
    pub fn connect() -> Result<Box<dyn Link>, ApiError> {
        let denied = |detail: String| ApiError::new(ErrorCode::NotAuthorized).detail(detail);
        if !Path::new(HELPER).is_file() {
            return Err(denied(format!("{HELPER}: 없음")));
        }
        let mut child = Command::new(PKEXEC)
            .arg(HELPER)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| denied(format!("{PKEXEC}: {e}")))?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(denied("표준 입출력이 없음".into()));
        };
        let mut link = Self { child: Some(child), input: Some(input), output: BufReader::new(output) };
        match link.read() {
            Ok(Reply::Ready) => Ok(Box::new(link)),
            _ => {
                let code = link.child.take().and_then(|mut c| c.wait().ok()).and_then(|s| s.code());
                Err(refused(code))
            }
        }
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

impl Link for Pkexec {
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

impl Drop for Pkexec {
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
}
