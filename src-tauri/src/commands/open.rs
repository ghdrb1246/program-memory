use std::{
  path::{Path, PathBuf},
  sync::PoisonError,
};

use program_memory_core::{
  ApiError,
  plan::{self, Plan},
  platform::ubuntu::{Paths, drives},
  profile::{self, Found, Summary, TIME_LIMIT},
  system,
};
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use super::{blocking, internal, runner};
use crate::state::PlanState;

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

/// 미리보기. 읽은 프로필을 갖고 있어 그 뒤에 파일이 바뀌어도 보여 준 대로 복원한다.
#[tauri::command]
pub async fn build_restore_plan(app: AppHandle, path: PathBuf) -> Result<Plan, ApiError> {
  blocking(move || {
    let profile = profile::read(&path)?;
    let here = system::profile_source().map_err(internal)?;
    let state = app.state::<PlanState>();
    let (plan, raw) = plan::build(&runner(), &Paths::system(), &here, &state.next_id(), profile);
    *state.plan.lock().unwrap_or_else(PoisonError::into_inner) = Some(raw);
    Ok(plan)
  })
  .await
}

fn summary(path: &Path) -> Result<Summary, ApiError> {
  let here = system::profile_source().map_err(internal)?;
  Ok(profile::summary(path, &profile::read(path)?, None, &here))
}
