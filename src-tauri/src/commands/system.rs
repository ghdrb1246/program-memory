use program_memory_core::{
    ApiError, ErrorCode,
    system::{self, SystemInfo},
};

#[tauri::command]
pub async fn system_info() -> Result<SystemInfo, ApiError> {
    system::system_info().map_err(|e| ApiError::new(ErrorCode::Internal).detail(e.to_string()))
}
