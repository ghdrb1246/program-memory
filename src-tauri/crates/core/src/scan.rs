//! 출처별 스캔을 모아 화면에 보낼 결과와 저장에 쓸 원본을 만든다.

use std::{
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

use serde::Serialize;

use crate::{
    ApiError, ErrorCode,
    journal::{Level, LogEntry, Step},
    model::{Manual, ManualItem, Package, ProgramItem, RawScan, Repository, ScanResult, Setting, SettingItem, Source},
    platform::ubuntu::{Paths, apt, flatpak, settings, snap},
    profile::check,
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

const SOURCES: usize = 4;

/// 출처 하나의 결과. 화면용과 저장용을 함께 만든다.
#[derive(Default)]
struct Part {
    programs: Vec<ProgramItem>,
    settings: Vec<SettingItem>,
    manual: Vec<ManualItem>,
    packages: Vec<Package>,
    repositories: Vec<Repository>,
    raw_settings: Vec<Setting>,
    warnings: Vec<ApiError>,
}

impl Part {
    fn add(&mut self, package: Package, source: Source, repository_label: Option<String>) {
        // 프로필 규격에 없는 모양이면 이름만 남긴다. 담으면 프로필 전체를 읽을 수 없게 된다.
        if check::package(&package).is_err() {
            self.add_manual("other", vec![package.label]);
            return;
        }
        self.programs.push(ProgramItem {
            id: package.id.clone(),
            name: package.label.clone(),
            source,
            category: package.category.clone(),
            repository_label,
            selected_by_default: true,
        });
        self.packages.push(package);
    }

    fn add_manual(&mut self, kind: &str, names: Vec<String>) {
        self.manual.extend(names.into_iter().map(|name| ManualItem {
            id: format!("{kind}:{name}"),
            name,
            selected_by_default: true,
        }));
    }

    fn count(&self, sources: &[Source]) -> usize {
        self.programs.iter().filter(|p| sources.contains(&p.source)).count()
    }
}

/// 출처마다 동시에 읽는다. 결과의 순서는 끝난 순서와 관계없이 같다.
pub fn scan(
    runner: &dyn Runner,
    paths: &Paths,
    scan_id: &str,
    os_version: &str,
    emit: &(dyn Fn(ScanEvent) + Sync),
) -> Result<(ScanResult, RawScan), ApiError> {
    emit(ScanEvent::Started { scan_id: scan_id.into() });
    let finished = AtomicUsize::new(0);
    let advance = || {
        let done = finished.fetch_add(1, Ordering::Relaxed) + 1;
        emit(ScanEvent::Progress { percent: (done * 100 / SOURCES) as u8 });
    };
    // 분류의 개수를 알리고 진행률을 올린다.
    let report = |categories: &[(&'static str, &[Source])], part: &Part, error: Option<ApiError>| {
        for (id, sources) in categories {
            emit(ScanEvent::Category { id, count: part.count(sources), error: error.clone() });
        }
        advance();
    };

    let apt = || {
        let (found, error) = settle("apt", apt::scan(runner, paths, os_version))?;
        let mut part = Part { warnings: found.warnings, ..Default::default() };
        for item in found.packages {
            part.add(item.package, item.source, item.repository_label);
        }
        part.repositories = found.repositories;
        part.add_manual("deb", found.local_debs);
        report(&[("apt", &[Source::Apt, Source::AptExternal]), ("ppa", &[Source::AptPpa])], &part, error.clone());
        part.warnings.extend(error);
        Ok(part)
    };
    let snap = || {
        let (found, error) = settle("snap", snap::scan(runner, paths))?;
        let mut part = Part::default();
        for package in found.packages {
            part.add(package, Source::Snap, None);
        }
        part.add_manual("snap-file", found.local);
        report(&[("snap", &[Source::Snap])], &part, error.clone());
        part.warnings.extend(error);
        Ok(part)
    };
    let flatpak = || {
        let (found, error) = settle("flatpak", flatpak::scan(runner, paths))?;
        let mut part = Part::default();
        for package in found.packages {
            part.add(package, Source::Flatpak, None);
        }
        part.repositories = found.repositories;
        part.add_manual("flatpak-file", found.local);
        report(&[("flatpak", &[Source::Flatpak])], &part, error.clone());
        part.warnings.extend(error);
        Ok(part)
    };

    let settings = || {
        let (found, error) = settle("settings", settings::scan(runner))?;
        emit(ScanEvent::Category { id: "settings", count: found.items.len(), error: error.clone() });
        advance();
        let mut warnings = found.warnings;
        warnings.extend(error);
        Ok(Part { settings: found.items, raw_settings: found.settings, warnings, ..Default::default() })
    };

    let parts: [Result<Part, ApiError>; SOURCES] = thread::scope(|s| {
        [s.spawn(apt), s.spawn(snap), s.spawn(flatpak), s.spawn(settings)].map(|handle| {
            handle.join().unwrap_or_else(|_| Err(ApiError::new(ErrorCode::Internal)))
        })
    });

    let mut result = ScanResult { scan_id: scan_id.into(), ..Default::default() };
    let mut raw = RawScan { scan_id: scan_id.into(), ..Default::default() };
    for part in parts {
        let part = part?;
        result.programs.extend(part.programs);
        result.settings.extend(part.settings);
        result.manual.extend(part.manual);
        result.warnings.extend(part.warnings);
        raw.packages.extend(part.packages);
        raw.settings.extend(part.raw_settings);
        raw.repositories.extend(part.repositories);
    }
    raw.manual = result
        .manual
        .iter()
        .map(|item| Manual { id: item.id.clone(), name: item.name.clone(), url: None })
        .collect();
    raw.log = result.warnings.iter().map(|w| LogEntry::warning(Step::Scan, w)).collect();
    raw.log.push(
        LogEntry::new(Step::Scan, Level::Done, "SCAN_DONE")
            .param("programs", result.programs.len())
            .param("settings", result.settings.len()),
    );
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

    fn no_files() -> Paths {
        Paths { root: "/nonexistent".into(), home: None }
    }

    const SNAPS: &str = "Name Version Rev Tracking Publisher Notes\ncode 1 1 latest/stable vscode** classic\n";

    #[test]
    fn a_failed_source_does_not_stop_the_others() {
        let events = Mutex::new(vec![]);
        // flatpak은 설치되어 있지 않은 PC
        let runner = FakeRunner::default()
            .failing(Program::AptMark, RunError::TimedOut)
            .with(Program::Snap, "list", SNAPS);
        let (result, raw) =
            scan(&runner, &no_files(), "s1", "24.04", &|e| events.lock().unwrap().push(e)).unwrap();

        assert_eq!(result.programs[0].id, "snap:code");
        assert_eq!(raw.packages[0].id, "snap:code");
        assert_eq!(result.warnings.len(), 1);
        assert_eq!(result.warnings[0].params["source"], "apt");

        let events = serde_json::to_value(&*events.lock().unwrap()).unwrap();
        let events = events.as_array().unwrap();
        assert_eq!(events[0], serde_json::json!({ "type": "started", "scanId": "s1" }));
        assert_eq!(events.last().unwrap()["percent"], 100);
        let categories: Vec<_> = events.iter().filter(|e| e["type"] == "category").collect();
        assert_eq!(categories.len(), 5);
        assert!(categories.iter().any(|c| c["id"] == "flatpak" && c.get("error").is_none()));
    }

    #[test]
    fn cancelling_stops_the_scan() {
        let runner = FakeRunner::default().failing(Program::AptMark, RunError::Cancelled);
        let error = scan(&runner, &no_files(), "s1", "24.04", &|_| {}).unwrap_err();
        assert_eq!(error.code, ErrorCode::Cancelled);
    }

    #[test]
    fn raw_packages_follow_the_profile_format() {
        let runner = FakeRunner::default().with(Program::Snap, "list", SNAPS);
        let (_, raw) = scan(&runner, &no_files(), "s1", "24.04", &|_| {}).unwrap();
        assert_eq!(
            serde_json::to_value(&raw.packages[0]).unwrap(),
            serde_json::json!({
                "id": "snap:code", "manager": "snap", "name": "code", "label": "code",
                "version": "1", "channel": "latest/stable", "classic": true
            })
        );
    }
}
