use std::path::{Path, PathBuf};

use program_memory_core::{
  ApiError,
  platform::ubuntu::drives,
  profile::{self, Found, Summary, TIME_LIMIT},
  system,
};
use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use super::{blocking, internal, runner};

#[tauri::command]
pub async fn find_profiles() -> Result<Found, ApiError> {
  blocking(|| {
    let places = drives::searchable(&runner()).map_err(internal)?;
    let here = system::profile_source().map_err(internal)?;
    Ok(profile::find(&places, &here, TIME_LIMIT))
  })
  .await
}

/// 시스템의 파일 선택 창. 취소하면 `None`.
#[tauri::command]
pub async fn pick_profile(app: AppHandle, window: WebviewWindow) -> Result<Option<Summary>, ApiError> {
  blocking(move || {
    let extension = profile::EXTENSION.trim_start_matches('.');
    let dialog = app.dialog().file().set_parent(&window).add_filter(extension, &[extension]);
    let Some(picked) = dialog.blocking_pick_file() else { return Ok(None) };
    summary(&picked.into_path().map_err(internal)?).map(Some)
  })
  .await
}

/// 창에 끌어 놓은 파일
#[tauri::command]
pub async fn open_profile(path: PathBuf) -> Result<Summary, ApiError> {
  blocking(move || summary(&path)).await
}

fn summary(path: &Path) -> Result<Summary, ApiError> {
  let here = system::profile_source().map_err(internal)?;
  Ok(profile::summary(path, &profile::read(path)?, None, &here))
}
