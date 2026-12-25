use std::sync::PoisonError;

use program_memory_core::{
  ApiError, ErrorCode,
  platform::ubuntu::Paths,
  restore::{Command, Context, Event, Restore, Reverted, Summary, link::Pkexec},
};
use tauri::{AppHandle, Manager, State, ipc::Channel};

use super::{blocking, internal, runner};
use crate::state::{PlanState, RestoreState};

/// 끝날 때까지 기다린다. 멈출 때 쓸 ID는 채널로 먼저 보낸다.
/// 시작하지 못하면(암호 창을 닫음) 오류이고, 바뀐 것이 없다.
#[tauri::command]
pub async fn start_restore(
  app: AppHandle,
  plan_id: String,
  ids: Vec<String>,
  on_event: Channel<Event>,
) -> Result<Summary, ApiError> {
  let plan = app.state::<PlanState>().plan.lock().unwrap_or_else(PoisonError::into_inner).clone();
  let plan = plan.filter(|p| p.plan_id == plan_id).ok_or_else(|| ApiError::new(ErrorCode::StaleId))?;
  let id = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
  run(app, Restore::new(id, plan, &ids)?, on_event, |restore, ctx| restore.run(ctx)).await.map_err(|(_, e)| e)
}

/// 실패한 항목만 다시 한다.
#[tauri::command]
pub async fn retry_tasks(
  app: AppHandle,
  restore_id: String,
  ids: Vec<String>,
  on_event: Channel<Event>,
) -> Result<Summary, ApiError> {
  let restore = app.state::<RestoreState>().take(&restore_id)?;
  let result = run(app.clone(), restore, on_event, move |restore, ctx| restore.retry(ctx, &ids)).await;
  result.map_err(|(restore, error)| {
    // 암호 창을 닫아도 결과 화면에서 다시 시도할 수 있다.
    if let Some(restore) = restore {
      app.state::<RestoreState>().keep(*restore);
    }
    error
  })
}

type Failure = (Option<Box<Restore>>, ApiError);

async fn run(
  app: AppHandle,
  mut restore: Restore,
  on_event: Channel<Event>,
  work: impl FnOnce(&mut Restore, &Context) -> Result<Summary, ApiError> + Send + 'static,
) -> Result<Summary, Failure> {
  let state = app.state::<RestoreState>();
  let control = match state.begin(restore.id()) {
    Ok(control) => control,
    Err(error) => return Err((Some(Box::new(restore)), error)),
  };
  let handle = app.clone();
  let result = tauri::async_runtime::spawn_blocking(move || {
    let records = match handle.path().app_data_dir() {
      Ok(dir) => dir.join("restores"),
      Err(e) => return (restore, Err(internal(e))),
    };
    let context = Context {
      control: &control,
      // 창을 닫아도 숨기기만 하므로 화면은 계속 받는다.
      emit: &|event| {
        let _ = on_event.send(event);
      },
      connect: &Pkexec::connect,
      runner: &runner(),
      paths: &Paths::system(),
      records: &records,
    };
    let result = work(&mut restore, &context);
    (restore, result)
  })
  .await;
  state.finish();
  // 창을 닫아 숨겨 두었으면 결과를 보여 준다.
  if app.get_webview_window("main").is_some_and(|w| !w.is_visible().unwrap_or(true)) {
    crate::show_window(&app);
  }
  match result {
    Ok((restore, Ok(summary))) => {
      state.keep(restore);
      Ok(summary)
    }
    Ok((restore, Err(error))) => Err((Some(Box::new(restore)), error)),
    Err(e) => Err((None, internal(e))),
  }
}

#[tauri::command]
pub fn control_restore(state: State<'_, RestoreState>, restore_id: String, command: Command) {
  state.control(&restore_id, command);
}

#[tauri::command]
pub async fn revert_settings(app: AppHandle, restore_id: String) -> Result<Reverted, ApiError> {
  blocking(move || {
    let state = app.state::<RestoreState>();
    let mut restore = state.take(&restore_id)?;
    let reverted = restore.revert_settings(&runner());
    state.keep(restore);
    Ok(reverted)
  })
  .await
}

/// 결과 화면을 떠난다. 도우미도 함께 끝난다.
#[tauri::command]
pub fn end_restore(state: State<'_, RestoreState>, restore_id: String) {
  let _ = state.take(&restore_id);
}
