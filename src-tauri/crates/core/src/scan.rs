//! 출처별 스캔을 모아 화면에 보낼 결과와 저장에 쓸 원본을 만든다.

use serde::Serialize;

use crate::{
    ApiError, ErrorCode,
    model::{ManualItem, ProgramItem, RawScan, ScanResult, Source},
    platform::ubuntu::apt,
    runner::{RunError, Runner},
};

/// 스캔 중 화면에 보내는 진행 상황
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ScanEvent {
    #[serde(rename_all = "camelCase")]
    Started { scan_id: String },
    Progress { percent: u8 },
    Category {
        id: &'static str,
        count: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<ApiError>,
    },
}

pub fn scan(
    runner: &dyn Runner,
    scan_id: &str,
    os_version: &str,
    emit: &(dyn Fn(ScanEvent) + Sync),
) -> Result<(ScanResult, RawScan), ApiError> {
    emit(ScanEvent::Started { scan_id: scan_id.into() });
    let mut result = ScanResult { scan_id: scan_id.into(), ..Default::default() };
    let mut raw = RawScan { scan_id: scan_id.into(), ..Default::default() };

    let (apt, error) = settle("apt", apt::scan(runner, os_version))?;
    emit(ScanEvent::Category { id: "apt", count: apt.packages.len(), error: error.clone() });
    result.warnings.extend(error);
    result.warnings.extend(apt.warnings);
    for item in apt.packages {
        let package = item.package;
        result.programs.push(ProgramItem {
            id: package.id.clone(),
            name: package.label.clone(),
            source: Source::Apt,
            category: package.category.clone(),
            selected_by_default: true,
        });
        raw.packages.push(package);
    }
    result.manual.extend(apt.local_debs.into_iter().map(|name| ManualItem {
        id: format!("deb:{name}"),
        name,
        selected_by_default: true,
    }));

    emit(ScanEvent::Progress { percent: 100 });
    Ok((result, raw))
}

/// 출처 하나가 실패해도 나머지는 계속한다. 없는 도구는 0개로 보고, 취소만 전체를 멈춘다.
fn settle<T: Default>(
    source: &str,
    result: Result<T, RunError>,
) -> Result<(T, Option<ApiError>), ApiError> {
    match result {
        Ok(found) => Ok((found, None)),
        Err(RunError::NotInstalled) => Ok((T::default(), None)),
        Err(RunError::Cancelled) => Err(ApiError::new(ErrorCode::Cancelled)),
        Err(e) => {
            let error = ApiError::new(ErrorCode::SourceFailed);
            Ok((T::default(), Some(error.param("source", source).detail(e.to_string()))))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::runner::{Program, fake::FakeRunner};

    #[test]
    fn a_failed_source_becomes_a_warning() {
        let events = Mutex::new(vec![]);
        let runner = FakeRunner::default().failing(Program::AptMark, RunError::TimedOut);
        let (result, _) =
            scan(&runner, "s1", "24.04", &|e| events.lock().unwrap().push(e)).unwrap();
        assert!(result.programs.is_empty());
        assert_eq!(result.warnings[0].code, ErrorCode::SourceFailed);
        let first = serde_json::to_value(&events.lock().unwrap()[0]).unwrap();
        assert_eq!(first, serde_json::json!({ "type": "started", "scanId": "s1" }));
    }

    #[test]
    fn cancelling_stops_the_scan() {
        let runner = FakeRunner::default().failing(Program::AptMark, RunError::Cancelled);
        let error = scan(&runner, "s1", "24.04", &|_| {}).unwrap_err();
        assert_eq!(error.code, ErrorCode::Cancelled);
    }
}
