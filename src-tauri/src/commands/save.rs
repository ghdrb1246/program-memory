use std::{
  collections::HashSet,
  path::{Path, PathBuf},
  sync::PoisonError,
};

use program_memory_core::{
  ApiError, ErrorCode,
  journal::{Level, LogEntry, Step},
  platform::ubuntu::{
    drives::{self, Drive, Place, SaveDir},
    installer,
  },
  profile,
  system,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use super::{blocking, internal, runner};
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

#[derive(Serialize)]
pub struct SavedInstaller {
  path: PathBuf,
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

/// 시스템의 폴더 선택 창. `start`는 처음 보여 줄 폴더. 취소하면 `None`.
#[tauri::command]
pub async fn pick_save_dir(
  app: AppHandle,
  window: WebviewWindow,
  title: String,
  start: Option<PathBuf>,
) -> Result<Option<PathBuf>, ApiError> {
  blocking(move || {
    let mut dialog = app.dialog().file().set_parent(&window).set_title(title);
    if let Some(start) = start {
      dialog = dialog.set_directory(start);
    }
    let picked = dialog.blocking_pick_folder();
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

    let place = place_of(&request.dir);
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

/// 이 앱의 설치 파일을 만들어 `dir`에 저장한다.
#[tauri::command]
pub async fn copy_installer(dir: PathBuf) -> Result<SavedInstaller, ApiError> {
  blocking(move || {
    let arch = system::profile_source().map_err(internal)?.arch;
    let path = installer::save(&runner(), Path::new("/"), &dir, &arch)?;
    Ok(SavedInstaller { path, place: place_of(&dir) })
  })
  .await
}

/// 알아내지 못하면 안전하다고 하지 않는다.
fn place_of(dir: &Path) -> Place {
  drives::check_dir(&runner(), dir).map_or(Place::Unknown, |dir| dir.place)
}
