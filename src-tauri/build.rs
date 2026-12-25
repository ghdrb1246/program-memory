fn main() {
  // 여기 적은 명령만 권한을 줄 수 있다. 적지 않으면 등록한 명령이 모든 창에 열린다.
  let commands = tauri_build::AppManifest::new().commands(&[
    "system_info",
    "export_log",
    "start_scan",
    "cancel_scan",
    "list_drives",
    "check_save_dir",
    "pick_save_dir",
    "save_profile",
    "copy_installer",
    "find_profiles",
    "pick_profile",
    "open_profile",
    "build_restore_plan",
    "start_restore",
    "control_restore",
    "retry_tasks",
    "revert_settings",
    "end_restore",
  ]);
  tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))
    .expect("Tauri 빌드 설정을 읽지 못했습니다");
}
