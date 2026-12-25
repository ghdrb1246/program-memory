use std::{
  thread,
  time::{Duration, Instant},
};

use tauri::{AppHandle, Manager, RunEvent, WindowEvent};

mod commands;
mod state;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
  tauri::Builder::default()
    // 두 번 실행하면 새로 띄우지 않고 있던 창을 보여 준다. 가장 먼저 등록해야 한다.
    .plugin(tauri_plugin_single_instance::init(|app, _, _| show_window(app)))
    // 선택 창은 Rust에서만 연다. 화면에는 이 플러그인의 권한을 주지 않는다.
    .plugin(tauri_plugin_dialog::init())
    .manage(state::ScanState::default())
    .manage(state::PlanState::default())
    .manage(state::RestoreState::default())
    .on_window_event(|window, event| {
      // 복원하는 동안에는 창만 숨기고 계속한다.
      if let WindowEvent::CloseRequested { api, .. } = event
        && window.state::<state::RestoreState>().is_running()
      {
        api.prevent_close();
        let _ = window.hide();
      }
    })
    .setup(|app| {
      if cfg!(debug_assertions) {
        app.handle().plugin(
          tauri_plugin_log::Builder::default()
            .level(log::LevelFilter::Info)
            .build(),
        )?;
      }
      Ok(())
    })
    .invoke_handler(tauri::generate_handler![
      commands::system::system_info,
      commands::system::export_log,
      commands::record::start_scan,
      commands::record::cancel_scan,
      commands::save::list_drives,
      commands::save::check_save_dir,
      commands::save::pick_save_dir,
      commands::save::save_profile,
      commands::save::copy_installer,
      commands::open::find_profiles,
      commands::open::pick_profile,
      commands::open::open_profile,
      commands::open::build_restore_plan,
      commands::restore::start_restore,
      commands::restore::control_restore,
      commands::restore::retry_tasks,
      commands::restore::revert_settings,
      commands::restore::end_restore,
    ])
    .build(tauri::generate_context!())
    .expect("error while building tauri application")
    .run(|app, event| {
      if let RunEvent::Exit = event {
        stop_scan(&app.state::<state::ScanState>());
      }
    });
}

/// 숨기거나 내려 둔 창을 앞으로 가져온다.
fn show_window(app: &AppHandle) {
  if let Some(window) = app.get_webview_window("main") {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
  }
}

/// 앱을 끌 때 읽고 있던 명령이 남지 않도록 멈추고 잠깐 기다린다.
fn stop_scan(state: &state::ScanState) {
  state.cancel(None);
  let deadline = Instant::now() + Duration::from_secs(1);
  while state.is_running() && Instant::now() < deadline {
    thread::sleep(Duration::from_millis(10));
  }
}
