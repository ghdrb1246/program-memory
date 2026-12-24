//! 화면이 부르는 명령. 입력을 확인하고 코어를 부르기만 한다.
//! 명령을 더하면 build.rs의 목록과 capabilities/default.json의 권한도 함께 고친다.

use std::sync::{Arc, atomic::AtomicBool};

use program_memory_core::{ApiError, ErrorCode, runner::SystemRunner};
use tauri::async_runtime;

pub mod open;
pub mod record;
pub mod restore;
pub mod save;
pub mod system;

fn runner() -> SystemRunner {
  SystemRunner::new(Arc::new(AtomicBool::new(false)))
}

/// 파일과 외부 명령을 기다리는 동안 화면이 멈추지 않게 따로 돌린다.
async fn blocking<T: Send + 'static>(
  work: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
  async_runtime::spawn_blocking(work).await.map_err(internal)?
}

fn internal(error: impl ToString) -> ApiError {
  ApiError::new(ErrorCode::Internal).detail(error.to_string())
}
