use std::{
  thread,
  time::{Duration, Instant},
};

use tauri::{Manager, RunEvent};

mod commands;
mod state;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
  tauri::Builder::default()
    // 선택 창은 Rust에서만 연다. 화면에는 이 플러그인의 권한을 주지 않는다.
    .plugin(tauri_plugin_dialog::init())
    .manage(state::ScanState::default())
    .manage(state::PlanState::default())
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
    ])
    .build(tauri::generate_context!())
    .expect("error while building tauri application")
    .run(|app, event| {
      if let RunEvent::Exit = event {
        stop_scan(&app.state::<state::ScanState>());
      }
    });
}

/// 앱을 끌 때 읽고 있던 명령이 남지 않도록 멈추고 잠깐 기다린다.
fn stop_scan(state: &state::ScanState) {
  state.cancel(None);
  let deadline = Instant::now() + Duration::from_secs(1);
  while state.is_running() && Instant::now() < deadline {
    thread::sleep(Duration::from_millis(10));
  }
}
