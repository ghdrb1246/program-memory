//! 기록과 복원의 단계. 명령과 터미널 화면이 함께 쓰고, 여기서는 아무것도 출력하지 않는다.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

use program_memory_core::{
    ApiError, ErrorCode,
    journal::{Level, LogEntry, Step},
    model::{RawScan, ScanResult, Source},
    platform::ubuntu::{
        Paths,
        drives::{self, Place, SaveDir},
    },
    profile,
    runner::SystemRunner,
    scan::{self, ScanEvent},
    system::{self, ProfileSource, SystemInfo},
};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// 지금 돌고 있는 컴퓨터
pub struct Here {
    pub info: SystemInfo,
    pub source: ProfileSource,
}

pub fn here() -> Result<Here, ApiError> {
    Ok(Here { info: system::system_info().map_err(internal)?, source: system::profile_source().map_err(internal)? })
}

pub struct Scanned {
    pub result: ScanResult,
    raw: RawScan,
}

pub fn runner() -> SystemRunner {
    SystemRunner::new(Arc::new(AtomicBool::new(false))).detached()
}

pub fn scan(here: &Here, cancel: Arc<AtomicBool>, emit: &(dyn Fn(ScanEvent) + Sync)) -> Result<Scanned, ApiError> {
    let runner = SystemRunner::new(cancel);
    let (result, raw) = scan::scan(&runner, &Paths::system(), "scan-1", &here.info.version, emit)?;
    Ok(Scanned { result, raw })
}

/// 고를 수 있는 항목 하나
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// 추가한 저장소의 이름
    pub repository: Option<String>,
    pub selected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Program(Option<Source>),
    Setting,
    /// 이름만 남기는 것
    Manual,
}

impl Kind {
    /// `--exclude`에 적는 출처 이름
    fn group(self) -> &'static str {
        match self {
            Self::Program(Some(Source::Apt | Source::AptPpa | Source::AptExternal)) => "apt",
            Self::Program(Some(Source::Snap)) => "snap",
            Self::Program(Some(Source::Flatpak)) => "flatpak",
            Self::Program(None) => "",
            Self::Setting => "settings",
            Self::Manual => "manual",
        }
    }
}

const GROUPS: &[&str] = &["apt", "snap", "flatpak", "settings", "manual"];

impl Scanned {
    pub fn items(&self) -> Vec<Item> {
        let programs = self.result.programs.iter().map(|p| Item {
            id: p.id.clone(),
            name: p.name.clone(),
            kind: Kind::Program(Some(p.source)),
            repository: p.repository_label.clone(),
            selected: p.selected_by_default,
        });
        let settings = self.result.settings.iter().map(|s| Item {
            id: s.id.clone(),
            name: s.name.clone(),
            kind: Kind::Setting,
            repository: None,
            selected: s.selected_by_default,
        });
        let manual = self.result.manual.iter().map(|m| Item {
            id: m.id.clone(),
            name: m.name.clone(),
            kind: Kind::Manual,
            repository: None,
            selected: m.selected_by_default,
        });
        programs.chain(settings).chain(manual).collect()
    }
}

/// `--exclude`에 적은 이름과 출처의 체크를 푼다. 해당하는 것이 없으면 그 이름을 돌려준다.
/// 잘못 적은 이름을 넘기면 뺐다고 믿게 되기 때문이다.
pub fn exclude(items: &mut [Item], names: &[String]) -> Result<(), String> {
    for name in names {
        let mut found = GROUPS.contains(&name.as_str());
        for item in items.iter_mut().filter(|i| i.name == *name || i.id == *name || i.kind.group() == name) {
            item.selected = false;
            found = true;
        }
        if !found {
            return Err(name.clone());
        }
    }
    Ok(())
}

pub fn selected<T: FromIterator<String>>(items: &[Item]) -> T {
    items.iter().filter(|i| i.selected).map(|i| i.id.clone()).collect()
}

/// 저장할 폴더의 절대 경로와 상태
pub fn check_dir(dir: &Path) -> Result<(PathBuf, SaveDir), ApiError> {
    let failed = |detail: String| ApiError::new(ErrorCode::NotWritable).detail(detail);
    let path = dir.canonicalize().map_err(|e| failed(format!("{}: {e}", dir.display())))?;
    // 알아내지 못하면 안전하다고 하지 않는다.
    let state = drives::check_dir(&runner(), &path).unwrap_or(SaveDir { place: Place::Unknown, writable: true });
    if !path.is_dir() || !state.writable {
        return Err(failed(path.display().to_string()));
    }
    Ok((path, state))
}

/// 고른 것을 `dir`에 저장하고 만든 파일의 경로를 돌려준다. 이미 있는 파일은 건드리지 않는다.
pub fn save(here: &Here, scanned: &Scanned, ids: &HashSet<String>, dir: &Path, place: Place) -> Result<PathBuf, ApiError> {
    let home = std::env::home_dir();
    let mut profile = profile::build(&scanned.raw, ids, APP_VERSION, here.source.clone(), home.as_deref())?;
    let warning = match place {
        Place::Safe => None,
        Place::SystemDisk => Some("SAVE_DIR_ON_SYSTEM_DISK"),
        Place::Memory => Some("SAVE_DIR_IN_MEMORY"),
        Place::Unknown => Some("SAVE_DIR_UNKNOWN"),
    };
    profile.record_log.extend(warning.map(|code| LogEntry::new(Step::Save, Level::Warning, code)));

    let kind = if here.source.desktop.is_some() { "my-ubuntu" } else { "my-server" };
    let name = format!("{kind}-{}", chrono::Local::now().format("%Y-%m-%d"));
    let mut result = profile::save(&profile, dir, &name, false);
    for number in 2..100 {
        if !matches!(&result, Err(e) if e.code == ErrorCode::FileExists) {
            break;
        }
        result = profile::save(&profile, dir, &format!("{name}-{number}"), false);
    }
    result
}

fn internal(error: impl ToString) -> ApiError {
    ApiError::new(ErrorCode::Internal).detail(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<Item> {
        let item = |id: &str, name: &str, source| Item {
            id: id.into(),
            name: name.into(),
            kind: Kind::Program(Some(source)),
            repository: None,
            selected: true,
        };
        vec![item("apt:git", "git", Source::Apt), item("apt:gh", "gh", Source::AptExternal), item("snap:git", "git", Source::Snap)]
    }

    fn left(names: &[&str]) -> Result<Vec<String>, String> {
        let mut items = items();
        exclude(&mut items, &names.iter().map(ToString::to_string).collect::<Vec<_>>())?;
        Ok(selected(&items))
    }

    #[test]
    fn excludes_by_name_id_or_source() {
        assert_eq!(left(&["git"]).unwrap(), ["apt:gh"]);
        assert_eq!(left(&["snap:git"]).unwrap(), ["apt:git", "apt:gh"]);
        assert_eq!(left(&["apt"]).unwrap(), ["snap:git"]);
        // 이 서버에 없는 출처는 뺄 것이 없을 뿐이다.
        assert_eq!(left(&["flatpak"]).unwrap().len(), 3);
    }

    #[test]
    fn a_misspelled_name_is_an_error() {
        assert_eq!(left(&["gti"]).unwrap_err(), "gti");
    }

    #[test]
    fn only_saves_to_an_existing_folder() {
        assert_eq!(check_dir(Path::new("/no/such/dir")).unwrap_err().code, ErrorCode::NotWritable);
        assert_eq!(check_dir(Path::new("/etc/hostname")).unwrap_err().code, ErrorCode::NotWritable);
    }
}
