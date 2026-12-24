use std::{
  collections::HashSet,
  path::PathBuf,
  sync::{Arc, PoisonError, atomic::AtomicBool},
};

use program_memory_core::{
  ApiError, ErrorCode,
  journal::{Level, LogEntry, Step},
  platform::ubuntu::{
    drives::{self, Drive, Place, SaveDir},
    installer,
  },
  profile,
  runner::SystemRunner,
  system,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, WebviewWindow, async_runtime};
use tauri_plugin_dialog::DialogExt;

use crate::state::ScanState;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveRequest {
  scan_id: String,
  /// 고른 항목
  ids: HashSet<String>,
  dir: PathBuf,
  file_name: String,
  overwrite: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
  dir: String,
  file_name: String,
  place: Place,
}

#[tauri::command]
pub async fn list_drives() -> Result<Vec<Drive>, ApiError> {
  blocking(|| drives::list(&runner()).map_err(internal)).await
}

#[tauri::command]
pub async fn check_save_dir(dir: PathBuf) -> Result<SaveDir, ApiError> {
  blocking(move || drives::check_dir(&runner(), &dir).map_err(internal)).await
}

/// 시스템의 폴더 선택 창. 취소하면 `None`.
#[tauri::command]
pub async fn pick_save_dir(app: AppHandle, window: WebviewWindow) -> Result<Option<PathBuf>, ApiError> {
  blocking(move || {
    let picked = app.dialog().file().set_parent(&window).blocking_pick_folder();
    picked.map(|path| path.into_path().map_err(internal)).transpose()
  })
  .await
}

#[tauri::command]
pub async fn save_profile(app: AppHandle, request: SaveRequest) -> Result<Saved, ApiError> {
  blocking(move || {
    let state: State<'_, ScanState> = app.state();
    let raw = state.result.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let raw = raw.filter(|raw| raw.scan_id == request.scan_id).ok_or(ApiError::new(ErrorCode::StaleId))?;

    let source = system::profile_source().map_err(internal)?;
    let version = app.package_info().version.to_string();
    let home = std::env::home_dir();
    let mut profile = profile::build(&raw, &request.ids, &version, source, home.as_deref())?;

    let place = drives::check_dir(&runner(), &request.dir).map_or(Place::Unknown, |dir| dir.place);
    let warning = match place {
      Place::Safe => None,
      Place::SystemDisk => Some("SAVE_DIR_ON_SYSTEM_DISK"),
      Place::Memory => Some("SAVE_DIR_IN_MEMORY"),
      Place::Unknown => Some("SAVE_DIR_UNKNOWN"),
    };
    profile.record_log.extend(warning.map(|code| LogEntry::new(Step::Save, Level::Warning, code)));

    profile::save(&profile, &request.dir, &request.file_name, request.overwrite)?;
    Ok(Saved {
      dir: request.dir.to_string_lossy().into_owned(),
      file_name: profile::file_name(&request.file_name)?,
      place,
    })
  })
  .await
}

/// 받아 둔 설치 파일을 고르게 해서 `dir`에 복사한다. 취소하면 `None`.
#[tauri::command]
pub async fn copy_installer(
  app: AppHandle,
  window: WebviewWindow,
  dir: PathBuf,
) -> Result<Option<PathBuf>, ApiError> {
  blocking(move || {
    let mut dialog = app.dialog().file().set_parent(&window).add_filter("deb", &["deb"]);
    if let Ok(downloads) = app.path().download_dir() {
      dialog = dialog.set_directory(downloads);
    }
    let Some(picked) = dialog.blocking_pick_file() else { return Ok(None) };
    let deb = picked.into_path().map_err(internal)?;
    let arch = system::profile_source().map_err(internal)?.arch;
    installer::copy(&runner(), &deb, &dir, &arch).map(Some)
  })
  .await
}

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
