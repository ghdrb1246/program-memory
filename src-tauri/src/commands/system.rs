use program_memory_core::{
  ApiError, log_file,
  system::{self, SystemInfo},
};
use serde::Serialize;
use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use super::{blocking, internal};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
  #[serde(flatten)]
  system: SystemInfo,
  app_version: String,
}

#[tauri::command]
pub async fn system_info(app: AppHandle) -> Result<Info, ApiError> {
  Ok(Info { system: system::system_info().map_err(internal)?, app_version: app.package_info().version.to_string() })
}

/// 저장 창에서 고른 곳에만 쓴다. `name`은 처음 적어 둘 이름. 취소하면 `None`.
#[tauri::command]
pub async fn export_log(
  app: AppHandle,
  window: WebviewWindow,
  name: String,
  text: String,
) -> Result<Option<String>, ApiError> {
  blocking(move || {
    let dialog = app.dialog().file().set_parent(&window).set_file_name(name);
    let dialog = dialog.add_filter(log_file::EXTENSION, &[log_file::EXTENSION]);
    let Some(picked) = dialog.blocking_save_file() else { return Ok(None) };
    let path = log_file::save(&picked.into_path().map_err(internal)?, &text, std::env::home_dir().as_deref())?;
    Ok(Some(path.to_string_lossy().into_owned()))
  })
  .await
}
