//! `Ctrl+C`, 끊긴 접속, 종료 요청.

use std::{
    process,
    sync::{Arc, Mutex, PoisonError},
    thread,
};

use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    iterator::Signals,
};

use crate::exit;

/// 받은 신호의 번호를 넘긴다.
type OnStop = Box<dyn Fn(i32) + Send>;

/// 복원하는 동안에는 바로 끝내지 않고, 하던 것을 마친 뒤 멈추게 한다.
#[derive(Clone, Default)]
pub struct Stop(Arc<Mutex<Option<OnStop>>>);

impl Stop {
    pub fn listen() -> std::io::Result<Self> {
        let stop = Self::default();
        let handler = stop.clone();
        let mut signals = Signals::new([SIGINT, SIGHUP, SIGTERM])?;
        thread::spawn(move || {
            for signal in signals.forever() {
                match &*handler.0.lock().unwrap_or_else(PoisonError::into_inner) {
                    Some(on_stop) => on_stop(signal),
                    None => process::exit(exit::STOPPED),
                }
            }
        });
        Ok(stop)
    }

    /// 이 안에서 돌고 있는 동안에는 신호를 받으면 `on_stop`만 부른다.
    pub fn during<T>(&self, on_stop: impl Fn(i32) + Send + 'static, work: impl FnOnce() -> T) -> T {
        self.set(Some(Box::new(on_stop)));
        let result = work();
        self.set(None);
        result
    }

    fn set(&self, on_stop: Option<OnStop>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = on_stop;
    }
}
