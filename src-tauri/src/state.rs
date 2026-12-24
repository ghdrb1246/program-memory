//! 진행 중인 스캔과 마지막 결과, 마지막 미리보기.

use std::sync::{
  Arc, Mutex, PoisonError,
  atomic::{AtomicBool, AtomicU64, Ordering},
};

use program_memory_core::{ApiError, ErrorCode, model::RawScan, plan::RawPlan};

#[derive(Default)]
pub struct ScanState {
  running: Mutex<Option<Running>>,
  last_id: AtomicU64,
  /// 프로필을 저장할 때 쓰는 원본. 화면에는 보내지 않는다.
  pub result: Mutex<Option<RawScan>>,
}

#[derive(Default)]
pub struct PlanState {
  last_id: AtomicU64,
  /// 복원할 때 쓰는 원본. 화면에는 보내지 않는다.
  pub plan: Mutex<Option<RawPlan>>,
}

impl PlanState {
  pub fn next_id(&self) -> String {
    format!("plan-{}", self.last_id.fetch_add(1, Ordering::Relaxed) + 1)
  }
}

struct Running {
  id: String,
  cancel: Arc<AtomicBool>,
}

impl ScanState {
  /// 스캔은 한 번에 하나만 돈다. 멈추라고 한 스캔은 이미 끝난 것으로 본다.
  pub fn begin(&self) -> Result<(String, Arc<AtomicBool>), ApiError> {
    let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
    if running.as_ref().is_some_and(|r| !r.cancel.load(Ordering::Relaxed)) {
      return Err(ApiError::new(ErrorCode::Busy));
    }
    let id = format!("scan-{}", self.last_id.fetch_add(1, Ordering::Relaxed) + 1);
    let cancel = Arc::new(AtomicBool::new(false));
    *running = Some(Running { id: id.clone(), cancel: cancel.clone() });
    Ok((id, cancel))
  }

  pub fn finish(&self, id: &str) {
    let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
    if running.as_ref().is_some_and(|r| r.id == id) {
      *running = None;
    }
  }

  /// `id`가 없으면 무엇이 돌고 있든 멈춘다(앱을 끌 때).
  pub fn cancel(&self, id: Option<&str>) {
    let running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(r) = running.as_ref().filter(|r| id.is_none_or(|id| id == r.id)) {
      r.cancel.store(true, Ordering::Relaxed);
    }
  }

  pub fn is_running(&self) -> bool {
    self.running.lock().unwrap_or_else(PoisonError::into_inner).is_some()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn only_one_scan_runs_at_a_time() {
    let state = ScanState::default();
    let (first, _) = state.begin().unwrap();
    assert_eq!(state.begin().unwrap_err().code, ErrorCode::Busy);
    state.cancel(Some("scan-99"));
    assert_eq!(state.begin().unwrap_err().code, ErrorCode::Busy);
    state.cancel(Some(&first));
    let (second, _) = state.begin().unwrap();
    // 늦게 끝난 첫 스캔이 두 번째 스캔을 지우지 않는다.
    state.finish(&first);
    assert!(state.is_running());
    state.finish(&second);
    assert!(!state.is_running());
  }
}
