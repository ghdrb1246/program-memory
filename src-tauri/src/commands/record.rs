use std::sync::PoisonError;

use program_memory_core::{
  ApiError, ErrorCode,
  model::ScanResult,
  platform::ubuntu::Paths,
  runner::SystemRunner,
  scan::{self, ScanEvent},
  system,
};
use tauri::{AppHandle, Manager, State, async_runtime, ipc::Channel};

use crate::state::ScanState;

#[tauri::command]
pub async fn start_scan(app: AppHandle, on_event: Channel<ScanEvent>) -> Result<ScanResult, ApiError> {
  let (id, cancel) = app.state::<ScanState>().begin()?;
  let scan_id = id.clone();
  let result = async_runtime::spawn_blocking(move || {
    let version = system::system_info().map(|info| info.version).unwrap_or_default();
    scan::scan(&SystemRunner::new(cancel), &Paths::system(), &scan_id, &version, &|event| {
      // 화면이 이미 사라졌으면 보낼 곳이 없을 뿐이다.
      let _ = on_event.send(event);
    })
  })
  .await;
  let state = app.state::<ScanState>();
  state.finish(&id);
  let (result, raw) = result.map_err(|e| ApiError::new(ErrorCode::Internal).detail(e.to_string()))??;
  *state.result.lock().unwrap_or_else(PoisonError::into_inner) = Some(raw);
  Ok(result)
}

#[tauri::command]
pub fn cancel_scan(state: State<'_, ScanState>, scan_id: String) {
  state.cancel(Some(&scan_id));
}
