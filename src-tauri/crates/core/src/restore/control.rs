//! 일시 정지와 그만두기. 설치 도중에 끊지 않고 항목 사이에서만 멈춘다.

use std::sync::{Condvar, Mutex, PoisonError};

use serde::Deserialize;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Command {
    #[default]
    Resume,
    Pause,
    Cancel,
}

#[derive(Debug, Default)]
pub struct Control {
    last: Mutex<Command>,
    changed: Condvar,
}

/// 항목 사이에서 확인한 결과
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checkpoint {
    Go { waited: bool },
    Stop,
}

impl Control {
    pub fn send(&self, command: Command) {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        // 그만두기로 한 뒤에는 되돌리지 않는다.
        if *last != Command::Cancel {
            *last = command;
        }
        self.changed.notify_all();
    }

    /// 일시 정지했으면 `on_pause`를 부르고 계속하라고 할 때까지 기다린다.
    pub fn checkpoint(&self, on_pause: impl FnOnce()) -> Checkpoint {
        let last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let waited = *last == Command::Pause;
        if waited {
            on_pause();
        }
        let last = self.changed.wait_while(last, |l| *l == Command::Pause).unwrap_or_else(PoisonError::into_inner);
        if *last == Command::Cancel { Checkpoint::Stop } else { Checkpoint::Go { waited } }
    }
}
