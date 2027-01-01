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
    plan::{self, Plan, PlanRepository, RawPlan, Reason, Verdict},
    platform::ubuntu::{
        Paths,
        drives::{self, Drive, Place, SaveDir},
    },
    profile::{self, Summary},
    restore::{self, Context, Control, Event, Restore, Task, link::Link},
    runner::SystemRunner,
    scan::{self, ScanEvent},
    system::{self, ProfileSource, SystemInfo},
};

use crate::messages::Lang;

/// 시험용 설치 파일은 `scripts/deb.sh`가 번호를 붙인다.
pub const APP_VERSION: &str = match option_env!("PROGRAM_MEMORY_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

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

/// 포맷할 디스크가 아닌 곳에 연결된 드라이브. 알아내지 못하면 보여 주지 않을 뿐이다.
pub fn drives() -> Vec<Drive> {
    drives::list(&runner()).unwrap_or_default()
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

/// 연결된 드라이브와 홈 폴더, 지금 폴더에서 프로필을 찾는다.
pub fn find_profiles(home_label: &str, here_label: &str) -> Result<profile::Found, ApiError> {
    let mut places = drives::searchable(&runner()).unwrap_or_default();
    let folders = [(std::env::home_dir(), home_label), (std::env::current_dir().ok(), here_label)];
    for (path, label) in folders {
        // 겹치는 폴더에서 두 번 찾은 파일은 코어가 하나만 남긴다.
        places.extend(path.map(|path| profile::Place { path, label: label.into() }));
    }
    Ok(profile::find(&places, &here()?.source, profile::TIME_LIMIT))
}

/// 연 프로필과 미리보기
pub struct Opened {
    pub summary: Summary,
    pub plan: Plan,
    raw: RawPlan,
}

pub fn open(here: &Here, path: &Path) -> Result<Opened, ApiError> {
    let profile = profile::read(path)?;
    let summary = profile::summary(path, &profile, None, &here.source);
    let (plan, raw) = plan::build(&runner(), &Paths::system(), &here.source, "plan-1", profile);
    Ok(Opened { summary, plan, raw })
}

impl Opened {
    /// 복원할 수 있는 것을 골라 둔 프로그램 목록. 설정은 되돌리기가 있는 데스크톱 앱에서만 복원한다.
    pub fn items(&self) -> Vec<Item> {
        let programs = self.plan.programs.iter().map(|p| Item {
            id: p.id.clone(),
            name: p.name.clone(),
            kind: Kind::Program(p.source),
            repository: p.repository_label.clone(),
            selected: self.is_pending(&p.id),
        });
        programs.collect()
    }

    pub fn is_pending(&self, id: &str) -> bool {
        self.raw.pending.contains(id)
    }

    /// 항목 옆에 덧붙일 말. 없으면 빈 글자
    pub fn remark(&self, lang: Lang, id: &str) -> &'static str {
        match self.plan.programs.iter().find(|p| p.id == id) {
            Some(p) if p.classic => lang.pick("제한 없이 실행", "runs without restrictions"),
            Some(p) if p.replaces => lang.pick("새 판으로 바꿈", "replaces the installed version"),
            _ => "",
        }
    }
}

/// 복원할 수 없는 프로그램의 이름과 이유
pub fn unavailable(plan: &Plan) -> impl Iterator<Item = (&str, Reason)> {
    plan.programs.iter().filter_map(|p| match p.verdict {
        Verdict::Unavailable(reason) => Some((p.name.as_str(), reason)),
        _ => None,
    })
}

/// 고른 프로그램 때문에 새로 추가할 저장소
pub fn repositories<'a>(plan: &'a Plan, items: &[Item]) -> Vec<&'a PlanRepository> {
    let is_selected = |id: &str| items.iter().any(|i| i.selected && i.id == id);
    let needed: HashSet<_> =
        plan.programs.iter().filter(|p| is_selected(&p.id)).filter_map(|p| p.needs_repository.as_deref()).collect();
    plan.repositories.iter().filter(|r| needed.contains(r.id.as_str())).collect()
}

pub fn start(opened: &Opened, ids: &[String]) -> Result<Restore, ApiError> {
    let id = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    Restore::new(id, opened.raw.clone(), ids)
}

type Connect<'a> = &'a dyn Fn() -> Result<Box<dyn Link>, ApiError>;

/// `retry`가 없으면 기다리는 항목을, 있으면 하지 못한 그 항목만 한다. 시작하지 못했을 때만 `Err`이고, 그때는 바뀐 것이 없다.
pub fn run(
    restore: &mut Restore,
    retry: Option<&[String]>,
    control: &Control,
    connect: Connect,
    emit: &dyn Fn(Event),
) -> Result<restore::Summary, ApiError> {
    let records = data_dir().ok_or_else(|| internal("HOME이 없음"))?.join("restores");
    let (runner, paths) = (runner(), Paths::system());
    let context = Context { control, emit, connect, runner: &runner, paths: &paths, records: &records };
    match retry {
        None => restore.run(&context),
        Some(ids) => restore.retry(&context, ids),
    }
}

/// GUI와 같은 폴더를 써서, 어느 쪽으로 복원했든 기록이 한곳에 남는다.
fn data_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    let base = base.or_else(|| std::env::home_dir().map(|home| home.join(".local/share")))?;
    Some(base.join("com.ghdrb1246.programmemory"))
}

/// 복원하면서 받은 것을 모은다.
#[derive(Default)]
pub struct Progress {
    pub tasks: Vec<Task>,
    pub entries: Vec<LogEntry>,
}

impl Progress {
    pub fn apply(&mut self, event: Event) {
        match event {
            Event::Started { tasks, .. } => self.tasks = tasks,
            Event::Task { task } => {
                if let Some(old) = self.tasks.iter_mut().find(|t| t.id == task.id) {
                    *old = task;
                }
            }
            Event::Log { entry } => self.entries.push(entry),
            Event::Phase { .. } | Event::Paused => {}
        }
    }
}

fn internal(error: impl ToString) -> ApiError {
    ApiError::new(ErrorCode::Internal).detail(error.to_string())
}

/// 화면을 시험할 때 쓰는 가짜 스캔 결과
#[cfg(test)]
impl Scanned {
    pub fn fake(result: ScanResult) -> Self {
        Self { result, raw: RawScan::default() }
    }
}

#[cfg(test)]
impl Opened {
    /// 프로필을 이 컴퓨터가 아닌 가짜 환경과 견준 것
    pub fn fake(plan: Plan, pending: &[&str], profile: program_memory_core::profile::Profile) -> Self {
        let summary = profile::summary(Path::new("/mnt/usb/my-server.pcprofile"), &profile, None, &fake_here().source);
        let pending = pending.iter().map(ToString::to_string).collect();
        Self { summary, raw: RawPlan { plan_id: plan.plan_id.clone(), profile, pending }, plan }
    }
}

#[cfg(test)]
pub fn fake_here() -> Here {
    let source = ProfileSource {
        os: "ubuntu".into(),
        version: "24.04".into(),
        name: "Ubuntu 24.04.4 LTS".into(),
        codename: Some("noble".into()),
        arch: "amd64".into(),
        desktop: None,
    };
    let info = SystemInfo { os_name: source.name.clone(), os_id: "ubuntu".into(), version: "24.04".into(), schema_version: 1 };
    Here { info, source }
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
