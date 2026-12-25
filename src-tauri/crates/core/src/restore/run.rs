//! 고른 항목을 순서대로 하나씩 복원한다. 하나가 실패해도 다음으로 넘어간다.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use serde::Serialize;

use super::{
    apps,
    control::{Checkpoint, Control},
    link::Link,
    protocol::{Op, Reply},
    record::Record,
};
use crate::{
    ApiError, ErrorCode,
    journal::{Level, LogEntry, Step},
    model::{Package, PackageDetail, Repository, RepositorySource, Scope, Setting},
    plan::RawPlan,
    platform::ubuntu::{
        Paths,
        apt::Origin,
        settings_write::{self, Prepared, Saved},
    },
    runner::{Program, RunError, Runner},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Waiting,
    Running,
    /// 설치하거나 바꾼 뒤 다시 읽어 확인함
    Done,
    Failed,
    /// 그만두어 하지 않음
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Task {
    pub id: String,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ApiError>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// 암호를 기다림
    Auth,
    Sources,
    Install,
    Settings,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub done: usize,
    pub failed: usize,
    pub skipped: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event {
    /// 멈추거나 그만둘 때 쓸 ID. 항목은 하는 순서대로다.
    Started { #[serde(rename = "restoreId")] restore_id: String, tasks: Vec<Task> },
    Phase { phase: Phase },
    /// 바뀐 항목 하나
    Task { task: Task },
    /// 하던 항목을 마치고 멈춤
    Paused,
    Log { entry: LogEntry },
}

type Connect<'a> = &'a dyn Fn() -> Result<Box<dyn Link>, ApiError>;

/// 바깥과 닿는 곳. 시험에서는 가짜로 바꾼다.
pub struct Context<'a> {
    pub control: &'a Control,
    pub emit: &'a dyn Fn(Event),
    pub connect: Connect<'a>,
    pub runner: &'a dyn Runner,
    pub paths: &'a Paths,
    /// `restores` 폴더
    pub records: &'a Path,
}

/// 복원 하나. 결과 화면을 떠날 때까지 남아 있어 실패한 항목을 다시 시도할 수 있다.
pub struct Restore {
    id: String,
    plan: RawPlan,
    /// 하는 순서대로
    tasks: Vec<Task>,
    link: Option<Box<dyn Link>>,
    /// 도우미가 끝나 있으면 암호를 다시 물어도 되는지. 시작할 때와 멈췄다 이어 할 때만 묻는다.
    may_connect: bool,
    record: Option<Record>,
    /// 바꾼 설정의 원래 값
    saved: Vec<Saved>,
    /// 설치되지 않은 앱을 빼고 바꾼 설정. 다시 시도해 그 앱이 설치되면 마저 넣는다.
    partial: Vec<(Setting, Prepared)>,
}

/// 설정을 되돌린 결과. 설정의 ID로 답한다.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Reverted {
    pub reverted: Vec<String>,
    pub failed: Vec<String>,
}

impl Restore {
    /// 고른 것이 미리보기에서 복원할 수 있다고 한 것인지 확인한다.
    pub fn new(id: String, plan: RawPlan, ids: &[String]) -> Result<Self, ApiError> {
        let chosen: HashSet<_> = ids.iter().collect();
        if chosen.is_empty() || !chosen.iter().all(|id| plan.pending.contains(*id)) {
            return Err(ApiError::new(ErrorCode::StaleId));
        }
        let packages = ["apt", "snap", "flatpak"]
            .into_iter()
            .flat_map(|manager| plan.profile.packages.iter().filter(move |p| p.manager == manager));
        let tasks = packages
            .map(|p| &p.id)
            // 즐겨찾기는 앱이 있어야 바꿀 수 있어 설정을 마지막에 한다.
            .chain(plan.profile.settings.iter().map(|s| &s.id))
            .filter(|id| chosen.contains(id))
            .map(|id| Task { id: id.clone(), status: Status::Waiting, error: None })
            .collect();
        Ok(Self { id, plan, tasks, link: None, may_connect: false, record: None, saved: vec![], partial: vec![] })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// 기다리는 항목을 모두 한다. 시작하지 못했을 때만 `Err`이고, 그때는 바뀐 것이 없다.
    pub fn run(&mut self, ctx: &Context) -> Result<Summary, ApiError> {
        let waiting: Vec<_> = self.tasks.iter().filter(|t| t.status == Status::Waiting).map(|t| t.id.clone()).collect();
        let packages: Vec<_> =
            waiting.iter().filter_map(|id| self.plan.profile.packages.iter().find(|p| p.id == *id)).cloned().collect();
        let settings: Vec<_> =
            waiting.iter().filter_map(|id| self.plan.profile.settings.iter().find(|s| s.id == *id)).cloned().collect();
        self.may_connect = true;
        (ctx.emit)(Event::Started { restore_id: self.id.clone(), tasks: self.tasks.clone() });
        // 사용자용 flatpak 앱만 고르면 암호를 묻지 않는다.
        let no_flatpak = packages.iter().any(|p| p.manager == "flatpak") && flatpak_is_missing(ctx);
        if no_flatpak || packages.iter().any(|p| !is_user_flatpak(p)) {
            (ctx.emit)(Event::Phase { phase: Phase::Auth });
            self.connect(ctx)?;
        }
        if self.record.is_none() {
            self.record = Some(Record::create(ctx.records, &self.id)?);
        }
        self.log(ctx, entry(Level::Info, "RESTORE_STARTED").param("count", waiting.len()));

        self.install(ctx, &packages, no_flatpak);
        self.complete_settings(ctx);
        self.change_settings(ctx, &settings);

        for id in waiting {
            if self.task(&id).status == Status::Waiting {
                self.set(ctx, &id, Status::Skipped, None);
            }
        }
        let count = |status| self.tasks.iter().filter(|t| t.status == status).count();
        let summary = Summary { done: count(Status::Done), failed: count(Status::Failed), skipped: count(Status::Skipped) };
        let ended = entry(Level::Info, "RESTORE_ENDED")
            .param("done", summary.done)
            .param("failed", summary.failed)
            .param("skipped", summary.skipped);
        self.log(ctx, ended);
        Ok(summary)
    }

    /// 끝난 뒤 하지 못한 항목을 다시 한다.
    pub fn retry(&mut self, ctx: &Context, ids: &[String]) -> Result<Summary, ApiError> {
        let before = self.tasks.clone();
        for id in ids {
            let task = self.tasks.iter_mut().find(|t| t.id == *id);
            let task = task.filter(|t| matches!(t.status, Status::Failed | Status::Skipped));
            let Some(task) = task else {
                self.tasks = before;
                return Err(ApiError::new(ErrorCode::StaleId));
            };
            task.status = Status::Waiting;
        }
        self.run(ctx).inspect_err(|_| self.tasks = before)
    }

    /// 이번 복원에서 바꾼 설정만 바꾸기 전 값으로 돌린다. 설치한 프로그램은 그대로 둔다.
    pub fn revert_settings(&mut self, runner: &dyn Runner) -> Reverted {
        let mut result = Reverted::default();
        for saved in std::mem::take(&mut self.saved).chunk_by(|a, b| a.setting == b.setting) {
            let id = saved[0].setting.clone();
            let entry = match settings_write::revert(runner, saved) {
                Ok(()) => {
                    result.reverted.push(id.clone());
                    entry(Level::Done, "SETTING_REVERTED")
                }
                Err(error) => {
                    result.failed.push(id.clone());
                    // 다시 누르면 되돌릴 수 있게 남긴다.
                    self.saved.extend_from_slice(saved);
                    failure("REVERT_FAILED", Level::Error, &error)
                }
            };
            if let Some(record) = &mut self.record {
                record.write(&entry.param("id", id));
            }
        }
        result
    }

    fn change_settings(&mut self, ctx: &Context, settings: &[Setting]) {
        if settings.is_empty() || !self.go(ctx) {
            return;
        }
        (ctx.emit)(Event::Phase { phase: Phase::Settings });
        // 바꿀 것을 모두 백업하고 나서 첫 설정을 바꾼다.
        let mut ready = Vec::new();
        for setting in settings {
            let id = &setting.id;
            let result = settings_write::prepare(ctx.runner, ctx.paths, setting)
                .and_then(|prepared| Ok((settings_write::save(ctx.runner, id, &prepared.changes)?, prepared)));
            match result {
                Ok((saved, prepared)) => ready.push((setting, saved, prepared)),
                Err(error) => self.settle(ctx, id, Err(error)),
            }
        }
        // 앞에서 바꾼 설정의 백업도 함께 남긴다(다시 시도할 때).
        let all: Vec<_> = self.saved.iter().chain(ready.iter().flat_map(|(_, saved, _)| saved)).cloned().collect();
        let record = self.record.as_ref().ok_or_else(|| ApiError::new(ErrorCode::BackupFailed));
        let backup = record.and_then(|record| record.back_up(&all));
        for (setting, saved, prepared) in ready {
            let id = &setting.id;
            if let Err(error) = &backup {
                self.settle(ctx, id, Err(error.clone()));
                continue;
            }
            if !self.go(ctx) {
                return;
            }
            self.set(ctx, id, Status::Running, None);
            let result = settings_write::apply(ctx.runner, &prepared.changes, &saved);
            if result.is_ok() {
                self.saved.extend(saved);
                if !prepared.dropped.is_empty() {
                    let count = prepared.dropped.len();
                    let entry = entry(Level::Warning, "FAVORITES_DROPPED").param("count", count);
                    self.log(ctx, entry.detail(prepared.dropped.join(", ")));
                    self.partial.push((setting.clone(), prepared));
                }
            }
            self.settle(ctx, id, result);
        }
    }

    /// 앞에서 앱이 없어 빼고 바꾼 설정에, 그 사이 설치된 앱을 마저 넣는다.
    fn complete_settings(&mut self, ctx: &Context) {
        for (setting, before) in std::mem::take(&mut self.partial) {
            // 되돌렸거나 사용자가 그 뒤에 바꾼 설정은 건드리지 않는다.
            if !self.saved.iter().any(|s| s.setting == setting.id) || !settings_write::is_unchanged(ctx.runner, &before.changes) {
                continue;
            }
            let Ok(now) = settings_write::prepare(ctx.runner, ctx.paths, &setting) else {
                self.partial.push((setting, before));
                continue;
            };
            let added: Vec<_> = before.dropped.iter().filter(|app| !now.dropped.contains(app)).cloned().collect();
            if added.is_empty() {
                self.partial.push((setting, before));
                continue;
            }
            // 되돌릴 값은 처음에 백업한 것을 그대로 둔다. 여기서 읽은 값은 실패했을 때만 쓴다.
            let result = settings_write::save(ctx.runner, &setting.id, &now.changes)
                .and_then(|current| settings_write::apply(ctx.runner, &now.changes, &current));
            match result {
                Ok(()) => {
                    let entry = entry(Level::Done, "FAVORITES_ADDED").param("count", added.len());
                    self.log(ctx, entry.detail(added.join(", ")));
                    if !now.dropped.is_empty() {
                        self.partial.push((setting, now));
                    }
                }
                Err(error) => {
                    self.log(ctx, failure("FAVORITES_FAILED", Level::Warning, &error));
                    self.partial.push((setting, before));
                }
            }
        }
    }

    fn install(&mut self, ctx: &Context, packages: &[Package], no_flatpak: bool) {
        if packages.is_empty() {
            return;
        }
        (ctx.emit)(Event::Phase { phase: Phase::Sources });
        let mut repositories = HashMap::new();
        if !self.add_repositories(ctx, packages, "apt", &mut repositories) || !self.go(ctx) {
            return;
        }
        let mut index_error = None;
        if no_flatpak || packages.iter().any(|p| p.manager == "apt") {
            // 갓 설치한 Ubuntu에는 목록의 일부만 있어, 추가한 저장소가 없어도 받는다.
            index_error = self.request(ctx, &Op::UpdateIndex).err();
            if let Some(error) = &index_error {
                // 다른 저장소 하나가 고장 났을 수 있으므로 계속한다.
                self.log(ctx, failure("INDEX_FAILED", Level::Warning, error));
            }
        }
        // 목록을 받지 못해 찾지 못한 것이면 그 이유로 바꾼다.
        let explain = |error: ApiError| match &index_error {
            Some(e) if error.code == ErrorCode::NotFound && e.code == ErrorCode::Network => e.clone(),
            _ => error,
        };
        let mut flatpak = Ok(());
        if no_flatpak {
            let op = Op::InstallApt { name: "flatpak".into(), from: vec![] };
            flatpak = self.request(ctx, &op).map(drop).map_err(explain);
            match &flatpak {
                Ok(()) => self.log(ctx, entry(Level::Done, "FLATPAK_ADDED")),
                Err(error) => self.log(ctx, failure("FLATPAK_FAILED", Level::Error, error)),
            }
        }
        if flatpak.is_ok() && !self.add_repositories(ctx, packages, "flatpak", &mut repositories) {
            return;
        }

        (ctx.emit)(Event::Phase { phase: Phase::Install });
        for package in packages {
            if !self.go(ctx) {
                return;
            }
            self.set(ctx, &package.id, Status::Running, None);
            let is_flatpak = package.manager == "flatpak";
            let result = match package.repository.as_deref().and_then(|id| repositories.get(id)) {
                _ if is_flatpak && flatpak.is_err() => flatpak.clone(),
                Some(Err(error)) => Err(error.clone()),
                _ if package.manager == "apt" => self.install_one(ctx, package).map_err(explain),
                _ => self.install_one(ctx, package),
            };
            self.settle(ctx, &package.id, result);
        }
    }

    /// 고른 프로그램에 필요한 저장소를 추가한다. 그만두면 `false`.
    fn add_repositories(
        &mut self,
        ctx: &Context,
        packages: &[Package],
        manager: &str,
        results: &mut HashMap<String, Result<(), ApiError>>,
    ) -> bool {
        let packages = packages.iter().filter(|p| p.manager == manager);
        let needed: HashSet<_> = packages.filter_map(|p| p.repository.as_ref()).collect();
        let repositories = self.plan.profile.repositories.iter().filter(|r| needed.contains(&r.id));
        for repository in repositories.cloned().collect::<Vec<_>>() {
            if !self.go(ctx) {
                return false;
            }
            let label = &repository.label;
            let result = self.add_repository(ctx, &repository).map_err(|e| e.param("repository", label));
            match &result {
                Ok(Some(path)) => {
                    self.log(ctx, entry(Level::Done, "REPOSITORY_ADDED").param("repository", label).param("path", path));
                }
                Ok(None) => {}
                Err(error) => {
                    self.log(ctx, failure("REPOSITORY_FAILED", Level::Error, error).param("repository", label));
                }
            }
            results.insert(repository.id, result.map(drop));
        }
        true
    }

    /// 새로 추가했으면 만든 파일이나 ID
    fn add_repository(&mut self, ctx: &Context, repository: &Repository) -> Result<Option<String>, ApiError> {
        let repository = repository.clone();
        let op = match &repository.source {
            RepositorySource::Apt { .. } => Op::AddSource { repository },
            RepositorySource::Flatpak { .. } if repository.id.starts_with("flatpak:user/") => {
                let added = apps::add_remote(ctx.runner, ctx.paths, &repository, Scope::User)?;
                return Ok(added.then_some(repository.id));
            }
            RepositorySource::Flatpak { .. } => Op::AddRemote { repository },
        };
        match self.request(ctx, &op)? {
            Reply::Done { created, .. } => Ok(created),
            _ => Ok(None),
        }
    }

    fn install_one(&mut self, ctx: &Context, package: &Package) -> Result<(), ApiError> {
        let name = package.name.clone();
        let op = match (&package.detail, self.repository_of(package).map(|r| &r.source)) {
            (Some(PackageDetail::Snap { channel, classic }), _) => {
                Op::InstallSnap { name, channel: channel.clone(), classic: *classic }
            }
            (Some(PackageDetail::Flatpak { branch, scope }), Some(RepositorySource::Flatpak { remote, .. })) => {
                if *scope == Scope::User {
                    let app = apps::Flatpak { name: &name, branch, remote, scope: Scope::User };
                    return apps::install_flatpak(ctx.runner, ctx.paths, app);
                }
                Op::InstallFlatpak { name, branch: branch.clone(), remote: remote.clone() }
            }
            (Some(PackageDetail::Flatpak { .. }), _) => return Err(ApiError::new(ErrorCode::Internal)),
            (None, Some(RepositorySource::Apt { uris, suites, .. })) => {
                let origins = |uri: &String| suites.iter().map(|s| Origin { uri: uri.clone(), suite: s.clone() }).collect::<Vec<_>>();
                Op::InstallApt { name, from: uris.iter().flat_map(origins).collect() }
            }
            (None, _) => Op::InstallApt { name, from: vec![] },
        };
        if let Reply::Done { removed, .. } = self.request(ctx, &op)? {
            for path in removed {
                self.log(ctx, entry(Level::Info, "REPOSITORY_REPLACED").param("path", path));
            }
        }
        Ok(())
    }

    fn repository_of(&self, package: &Package) -> Option<&Repository> {
        let id = package.repository.as_ref()?;
        self.plan.profile.repositories.iter().find(|r| r.id == *id)
    }

    /// 항목 사이에서 멈추라고 했는지 본다. 그만두라고 했으면 `false`.
    fn go(&mut self, ctx: &Context) -> bool {
        match ctx.control.checkpoint(|| (ctx.emit)(Event::Paused)) {
            Checkpoint::Go { waited } => {
                // 오래 멈춰 있으면 도우미가 스스로 끝난다.
                self.may_connect |= waited;
                true
            }
            Checkpoint::Stop => false,
        }
    }

    fn connect(&mut self, ctx: &Context) -> Result<(), ApiError> {
        if self.link.as_mut().is_some_and(|link| link.is_alive()) {
            return Ok(());
        }
        self.link = None;
        if !std::mem::take(&mut self.may_connect) {
            return Err(ApiError::new(ErrorCode::NotAuthorized).detail("도우미가 끝남"));
        }
        self.link = Some((ctx.connect)()?);
        Ok(())
    }

    fn request(&mut self, ctx: &Context, op: &Op) -> Result<Reply, ApiError> {
        self.connect(ctx)?;
        let link = self.link.as_mut().ok_or_else(|| ApiError::new(ErrorCode::Internal))?;
        match link.request(op) {
            Ok(Reply::Failed { error }) => Err(error),
            Ok(reply) => Ok(reply),
            Err(error) => {
                self.link = None;
                Err(error)
            }
        }
    }

    fn settle(&mut self, ctx: &Context, id: &str, result: Result<(), ApiError>) {
        match result {
            Ok(()) => {
                self.set(ctx, id, Status::Done, None);
                self.log(ctx, entry(Level::Done, "ITEM_DONE").param("id", id));
            }
            Err(error) => {
                self.log(ctx, failure("ITEM_FAILED", Level::Error, &error).param("id", id));
                self.set(ctx, id, Status::Failed, Some(error));
            }
        }
    }

    fn task(&mut self, id: &str) -> &mut Task {
        self.tasks.iter_mut().find(|t| t.id == id).expect("고른 항목")
    }

    fn set(&mut self, ctx: &Context, id: &str, status: Status, error: Option<ApiError>) {
        let task = self.task(id);
        task.status = status;
        task.error = error;
        let task = task.clone();
        (ctx.emit)(Event::Task { task });
    }

    fn log(&mut self, ctx: &Context, entry: LogEntry) {
        if let Some(record) = &mut self.record {
            record.write(&entry);
        }
        (ctx.emit)(Event::Log { entry });
    }
}

fn is_user_flatpak(package: &Package) -> bool {
    matches!(package.detail, Some(PackageDetail::Flatpak { scope: Scope::User, .. }))
}

fn flatpak_is_missing(ctx: &Context) -> bool {
    ctx.runner.run(Program::Flatpak, &["--version"]) == Err(RunError::NotInstalled)
}

fn entry(level: Level, code: &str) -> LogEntry {
    LogEntry::new(Step::Restore, level, code)
}

/// 이유의 코드는 `reason`에, 명령의 원문은 `detail`에 남긴다.
fn failure(code: &str, level: Level, error: &ApiError) -> LogEntry {
    LogEntry { detail: error.detail.clone(), ..entry(level, code) }.param("reason", error.code)
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::PathBuf,
        sync::{
            Arc, Mutex,
            atomic::{AtomicU32, Ordering},
        },
        thread,
        time::Duration,
    };

    use serde_json::json;

    use super::{super::Command, *};
    use crate::{platform::ubuntu::settings_write::tests::Store, profile::Profile, runner::fake::FakeRunner};

    type Answer = Arc<dyn Fn(&str) -> Result<Reply, ApiError> + Send + Sync>;

    /// 시험용 도우미. 받은 일을 "install-apt git"처럼 적어 둔다.
    struct Fake {
        answer: Answer,
        ops: Arc<Mutex<Vec<String>>>,
        alive: bool,
    }

    impl Link for Fake {
        fn request(&mut self, op: &Op) -> Result<Reply, ApiError> {
            let value = serde_json::to_value(op).unwrap();
            let name = value["name"].as_str().or(value["repository"]["id"].as_str()).unwrap_or_default();
            let call = format!("{} {name}", value["op"].as_str().unwrap());
            self.ops.lock().unwrap().push(call.trim().into());
            let reply = (self.answer)(call.trim());
            self.alive = reply.is_ok();
            reply
        }

        fn is_alive(&mut self) -> bool {
            self.alive
        }
    }

    struct Bench {
        records: PathBuf,
        ops: Arc<Mutex<Vec<String>>>,
        events: Mutex<Vec<Event>>,
        connects: AtomicU32,
        control: Control,
        /// 앱 본체가 부르는 명령
        runner: Box<dyn Runner>,
        root: PathBuf,
    }

    impl Bench {
        fn new() -> Self {
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let number = COUNT.fetch_add(1, Ordering::Relaxed);
            Self {
                records: std::env::temp_dir().join(format!("program-memory-restore-{}-{number}", std::process::id())),
                ops: Arc::default(),
                events: Mutex::default(),
                connects: AtomicU32::new(0),
                control: Control::default(),
                runner: Box::new(FakeRunner::default().with(Program::Flatpak, "", "")),
                root: "/nonexistent".into(),
            }
        }

        /// `hook`은 항목의 상태가 바뀔 때마다 불린다.
        fn with<T>(
            &self,
            answer: impl Fn(&str) -> Result<Reply, ApiError> + Send + Sync + 'static,
            hook: impl Fn(&Event),
            run: impl FnOnce(&Context) -> T,
        ) -> T {
            let answer: Answer = Arc::new(answer);
            let connect = || {
                self.connects.fetch_add(1, Ordering::Relaxed);
                Ok(Box::new(Fake { answer: answer.clone(), ops: self.ops.clone(), alive: true }) as Box<dyn Link>)
            };
            let emit = |event: Event| {
                hook(&event);
                self.events.lock().unwrap().push(event);
            };
            run(&Context {
                control: &self.control,
                emit: &emit,
                connect: &connect,
                runner: &*self.runner,
                paths: &Paths { root: self.root.clone(), home: None },
                records: &self.records,
            })
        }

        fn ops(&self) -> Vec<String> {
            std::mem::take(&mut self.ops.lock().unwrap())
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.records);
        }
    }

    fn plan() -> RawPlan {
        let package = |name: &str, repository: Option<&str>| {
            let mut value = json!({ "id": format!("apt:{name}"), "manager": "apt", "name": name, "label": name });
            if let Some(repository) = repository {
                value["repository"] = json!(repository);
            }
            value
        };
        let repository = |id: &str| {
            json!({ "id": id, "kind": "apt", "label": id, "types": ["deb"], "uris": ["https://example.com/x"],
                "suites": ["stable"], "components": ["main"], "signingKey": "key" })
        };
        let flatpak = |scope: &str| {
            json!({ "id": format!("flatpak:{scope}/org.x.App/stable"), "manager": "flatpak", "name": "org.x.App", "label": "App",
                "repository": format!("flatpak:{scope}/flathub"), "branch": "stable", "scope": scope })
        };
        let remote = |scope: &str| {
            json!({ "id": format!("flatpak:{scope}/flathub"), "kind": "flatpak", "label": "flathub", "remote": "flathub",
                "url": "https://dl.flathub.org/repo/", "signingKey": "a2V5" })
        };
        let snap = json!({ "id": "snap:vlc", "manager": "snap", "name": "vlc", "label": "vlc", "channel": "latest/stable", "classic": false });
        let profile: Profile = serde_json::from_value(json!({
            "format": "program-memory-profile", "schemaVersion": 1, "appVersion": "0.1.0", "createdAt": "2026-12-24T16:35:00+09:00",
            "source": { "os": "ubuntu", "version": "24.04", "name": "Ubuntu 24.04", "arch": "amd64" },
            "repositories": [repository("apt:a"), repository("apt:b"), repository("apt:unused"), remote("system"), remote("user")],
            "packages": [flatpak("system"), flatpak("user"), snap, package("git", None), package("code", Some("apt:a")), package("nodejs", Some("apt:b")), package("other", Some("apt:unused"))],
            "settings": [
                { "id": "appearance.textScale", "label": "a", "values": { "scale": 1.5 } },
                { "id": "appearance.darkMode", "label": "b", "values": { "colorScheme": "purple" } },
                { "id": "dock.favorites", "label": "c", "values": { "apps": ["code.desktop", "files.desktop", "gone.desktop"] } },
            ], "manual": [], "recordLog": [],
        }))
        .unwrap();
        let ids = profile.packages.iter().map(|p| &p.id).chain(profile.settings.iter().map(|s| &s.id));
        let pending = ids.cloned().collect();
        RawPlan { plan_id: "plan-1".into(), profile, pending }
    }

    fn restore(ids: &[&str]) -> Restore {
        Restore::new("r1".into(), plan(), &ids.iter().map(ToString::to_string).collect::<Vec<_>>()).unwrap()
    }

    fn fail(code: ErrorCode) -> Result<Reply, ApiError> {
        Ok(Reply::Failed { error: ApiError::new(code) })
    }

    const ALL: &[&str] = &["apt:git", "apt:code", "apt:nodejs"];

    fn code(restore: &Restore, id: &str) -> Option<ErrorCode> {
        restore.tasks.iter().find(|t| t.id == id).unwrap().error.as_ref().map(|e| e.code)
    }

    #[test]
    fn adds_repositories_then_updates_then_installs() {
        let bench = Bench::new();
        let mut restore = restore(ALL);
        let summary = bench.with(|_| Ok(Reply::done()), |_| {}, |ctx| restore.run(ctx)).unwrap();
        assert_eq!(summary, Summary { done: 3, failed: 0, skipped: 0 });
        assert_eq!(
            bench.ops(),
            ["add-source apt:a", "add-source apt:b", "update-index", "install-apt git", "install-apt code", "install-apt nodejs"]
        );
        assert_eq!(bench.connects.load(Ordering::Relaxed), 1);
        let log = fs::read_to_string(bench.records.join("r1/log.jsonl")).unwrap();
        assert!(log.lines().last().unwrap().contains("RESTORE_ENDED"));
    }

    #[test]
    fn one_broken_repository_does_not_stop_the_rest() {
        let bench = Bench::new();
        let mut restore = restore(ALL);
        let answer = |op: &str| if op == "add-source apt:a" { fail(ErrorCode::SourceRejected) } else { Ok(Reply::done()) };
        let summary = bench.with(answer, |_| {}, |ctx| restore.run(ctx)).unwrap();
        assert_eq!(summary, Summary { done: 2, failed: 1, skipped: 0 });
        assert_eq!(code(&restore, "apt:code"), Some(ErrorCode::SourceRejected));
        assert!(!bench.ops().contains(&"install-apt code".to_string()));

        // 실패한 것만 다시 하고, 암호는 다시 묻지 않는다.
        let summary = bench.with(|_| Ok(Reply::done()), |_| {}, |ctx| {
            assert_eq!(restore.retry(ctx, &["apt:git".into()]).unwrap_err().code, ErrorCode::StaleId);
            // 앞에서 연결한 도우미를 그대로 쓰므로 여전히 거절된다.
            restore.retry(ctx, &["apt:code".into()])
        });
        assert_eq!(summary.unwrap(), Summary { done: 2, failed: 1, skipped: 0 });
        assert_eq!(bench.ops(), ["add-source apt:a", "update-index"]);
        assert_eq!(bench.connects.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn installs_snaps_and_flatpaks_after_apt() {
        let bench = Bench::new();
        let mut restore = restore(&["flatpak:system/org.x.App/stable", "snap:vlc", "apt:git"]);
        let summary = bench.with(|_| Ok(Reply::done()), |_| {}, |ctx| restore.run(ctx)).unwrap();
        assert_eq!(summary.done, 3);
        assert_eq!(
            bench.ops(),
            ["update-index", "add-remote flatpak:system/flathub", "install-apt git", "install-snap vlc", "install-flatpak org.x.App"]
        );
    }

    #[test]
    fn installs_flatpak_itself_first_when_missing() {
        let mut bench = Bench::new();
        bench.runner = Box::new(FakeRunner::default());
        let mut restore = restore(&["flatpak:system/org.x.App/stable"]);
        bench.with(|_| Ok(Reply::done()), |_| {}, |ctx| restore.run(ctx)).unwrap();
        assert_eq!(
            bench.ops(),
            ["update-index", "install-apt flatpak", "add-remote flatpak:system/flathub", "install-flatpak org.x.App"]
        );
        // flatpak을 설치하지 못하면 그 이유로 실패한다.
        let answer = |op: &str| if op == "install-apt flatpak" { fail(ErrorCode::PkgLocked) } else { Ok(Reply::done()) };
        let mut restore = self::restore(&["flatpak:system/org.x.App/stable", "snap:vlc"]);
        restore.id = "r2".into();
        assert_eq!(bench.with(answer, |_| {}, |ctx| restore.run(ctx)).unwrap(), Summary { done: 1, failed: 1, skipped: 0 });
        assert_eq!(code(&restore, "flatpak:system/org.x.App/stable"), Some(ErrorCode::PkgLocked));
    }

    #[test]
    fn does_not_ask_for_a_password_for_the_users_own_apps() {
        let bench = Bench::new();
        let mut restore = restore(&["flatpak:user/org.x.App/stable"]);
        bench.with(|_| Ok(Reply::done()), |_| {}, |ctx| restore.run(ctx)).unwrap();
        assert_eq!(bench.connects.load(Ordering::Relaxed), 0);
        assert!(bench.ops().is_empty());
    }

    #[test]
    fn changes_settings_last_and_can_revert_them() {
        let store = Arc::new(Store::new());
        let mut bench = Bench::new();
        bench.runner = Box::new(store.clone());
        let mut restore = restore(&["appearance.textScale", "appearance.darkMode"]);
        let summary = bench.with(|_| Ok(Reply::done()), |_| {}, |ctx| restore.run(ctx)).unwrap();
        // 맞지 않는 값은 그 항목만 실패한다.
        assert_eq!(summary, Summary { done: 1, failed: 1, skipped: 0 });
        assert_eq!(code(&restore, "appearance.darkMode"), Some(ErrorCode::BadValue));
        assert_eq!(bench.connects.load(Ordering::Relaxed), 0);
        assert_eq!(store.values.lock().unwrap().len(), 1);
        assert!(fs::read_to_string(bench.records.join("r1/settings-backup.json")).unwrap().contains("text-scaling-factor"));

        let expected = Reverted { reverted: vec!["appearance.textScale".into()], failed: vec![] };
        assert_eq!(restore.revert_settings(&*store), expected);
        assert!(store.values.lock().unwrap().is_empty());
        assert_eq!(restore.revert_settings(&*store), Reverted::default());
    }

    /// 첫 시도에서 `code`를 설치하지 못해 즐겨찾기에서 뺀 상태
    fn without_code() -> (Arc<Store>, Bench, Restore) {
        let store = Arc::new(Store::new());
        let mut bench = Bench::new();
        bench.runner = Box::new(store.clone());
        bench.root = bench.records.join("root");
        let apps = bench.root.join("usr/share/applications");
        fs::create_dir_all(&apps).unwrap();
        fs::write(apps.join("files.desktop"), "").unwrap();
        let mut restore = restore(&["apt:code", "dock.favorites"]);
        // 도우미는 다시 시도할 때도 그대로 쓰인다. 두 번째 설치부터 된다.
        let tries = AtomicU32::new(0);
        let answer = move |op: &str| {
            if op == "install-apt code" {
                if tries.fetch_add(1, Ordering::Relaxed) == 0 {
                    return fail(ErrorCode::Network);
                }
                fs::write(apps.join("code.desktop"), "").unwrap();
            }
            Ok(Reply::done())
        };
        let summary = bench.with(answer, |_| {}, |ctx| restore.run(ctx)).unwrap();
        assert_eq!(summary, Summary { done: 1, failed: 1, skipped: 0 });
        assert_eq!(favorites(&store).unwrap(), "@as ['files.desktop']");
        (store, bench, restore)
    }

    fn retry_code(bench: &Bench, restore: &mut Restore) {
        let summary = bench.with(|_| Ok(Reply::done()), |_| {}, |ctx| restore.retry(ctx, &["apt:code".into()])).unwrap();
        assert_eq!(summary, Summary { done: 2, failed: 0, skipped: 0 });
    }

    fn favorites(store: &Store) -> Option<String> {
        store.values.lock().unwrap().get("org.gnome.shell favorite-apps").cloned()
    }

    #[test]
    fn puts_back_a_favorite_installed_by_a_retry() {
        let (store, bench, mut restore) = without_code();
        retry_code(&bench, &mut restore);
        // 프로필의 순서대로 넣고, 여전히 없는 앱은 뺀다.
        assert_eq!(favorites(&store).unwrap(), "@as ['code.desktop', 'files.desktop']");
        let log = fs::read_to_string(bench.records.join("r1/log.jsonl")).unwrap();
        let line = log.lines().find(|line| line.contains("FAVORITES_ADDED")).unwrap();
        assert!(line.contains("code.desktop") && !line.contains("gone.desktop"));
        // 되돌리면 복원하기 전 값으로 돌아간다.
        assert_eq!(restore.revert_settings(&*store).reverted, ["dock.favorites"]);
        assert_eq!(favorites(&store), None);
    }

    #[test]
    fn leaves_favorites_that_were_reverted_or_edited() {
        let (store, bench, mut restore) = without_code();
        restore.revert_settings(&*store);
        retry_code(&bench, &mut restore);
        assert_eq!(favorites(&store), None);

        let (store, bench, mut restore) = without_code();
        store.change(Program::Gsettings, &["set", "org.gnome.shell", "favorite-apps", "['mine.desktop']"]).unwrap();
        retry_code(&bench, &mut restore);
        assert_eq!(favorites(&store).unwrap(), "['mine.desktop']");
    }

    #[test]
    fn does_not_change_settings_without_a_backup() {
        let store = Arc::new(Store::new());
        let mut bench = Bench::new();
        bench.runner = Box::new(store.clone());
        let mut restore = restore(&["appearance.textScale"]);
        // 백업 파일을 쓸 자리를 폴더로 막는다.
        let block = |event: &Event| {
            if matches!(event, Event::Phase { phase: Phase::Settings }) {
                fs::create_dir_all(bench.records.join("r1/settings-backup.json/x")).unwrap();
            }
        };
        bench.with(|_| Ok(Reply::done()), block, |ctx| restore.run(ctx)).unwrap();
        assert_eq!(code(&restore, "appearance.textScale"), Some(ErrorCode::BackupFailed));
        assert!(store.values.lock().unwrap().is_empty());
    }

    #[test]
    fn says_offline_when_the_index_could_not_be_fetched() {
        let bench = Bench::new();
        let mut restore = restore(&["apt:git"]);
        let answer = |op: &str| fail(if op == "update-index" { ErrorCode::Network } else { ErrorCode::NotFound });
        bench.with(answer, |_| {}, |ctx| restore.run(ctx)).unwrap();
        assert_eq!(code(&restore, "apt:git"), Some(ErrorCode::Network));
    }

    #[test]
    fn stops_after_the_current_item() {
        let bench = Bench::new();
        let mut restore = restore(ALL);
        let stop = |event: &Event| {
            if matches!(event, Event::Task { task } if task.status == Status::Running) {
                bench.control.send(Command::Cancel);
                bench.control.send(Command::Resume);
            }
        };
        let summary = bench.with(|_| Ok(Reply::done()), stop, |ctx| restore.run(ctx)).unwrap();
        assert_eq!(summary, Summary { done: 1, failed: 0, skipped: 2 });
        assert_eq!(bench.ops().last().unwrap(), "install-apt git");
    }

    #[test]
    fn waits_while_paused() {
        let bench = Bench::new();
        let mut restore = restore(ALL);
        bench.control.send(Command::Pause);
        thread::scope(|s| {
            s.spawn(|| {
                while !bench.events.lock().unwrap().contains(&Event::Paused) {
                    thread::sleep(Duration::from_millis(1));
                }
                assert!(bench.ops().is_empty());
                bench.control.send(Command::Resume);
            });
            let summary = bench.with(|_| Ok(Reply::done()), |_| {}, |ctx| restore.run(ctx)).unwrap();
            assert_eq!(summary.done, 3);
        });
    }

    #[test]
    fn changes_nothing_when_the_password_window_is_closed() {
        let bench = Bench::new();
        let mut restore = restore(ALL);
        let ctx = Context {
            control: &bench.control,
            emit: &|event| assert!(matches!(event, Event::Started { .. } | Event::Phase { phase: Phase::Auth })),
            connect: &|| Err(ApiError::new(ErrorCode::AuthCancelled)),
            runner: &*bench.runner,
            paths: &Paths { root: "/nonexistent".into(), home: None },
            records: &bench.records,
        };
        assert_eq!(restore.run(&ctx).unwrap_err().code, ErrorCode::AuthCancelled);
        assert!(!bench.records.exists());
    }

    /// 도우미가 죽을 때마다 암호 창이 뜨면 안 된다.
    #[test]
    fn asks_for_the_password_once_even_if_the_helper_dies() {
        let bench = Bench::new();
        let mut restore = restore(ALL);
        let answer = |op: &str| match op {
            "install-apt git" => Err(ApiError::new(ErrorCode::Internal)),
            _ => Ok(Reply::done()),
        };
        let summary = bench.with(answer, |_| {}, |ctx| restore.run(ctx)).unwrap();
        assert_eq!(summary.failed, 3);
        assert_eq!(bench.connects.load(Ordering::Relaxed), 1);
        let summary = bench.with(|_| Ok(Reply::done()), |_| {}, |ctx| restore.retry(ctx, &ALL.iter().map(ToString::to_string).collect::<Vec<_>>())).unwrap();
        assert_eq!(summary.done, 3);
        assert_eq!(bench.connects.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn only_restores_what_the_preview_offered() {
        let mut plan = plan();
        plan.pending.remove("apt:git");
        for ids in [vec!["apt:git".to_string()], vec!["apt:unknown".into()], vec![]] {
            assert_eq!(Restore::new("r".into(), plan.clone(), &ids).err().unwrap().code, ErrorCode::StaleId);
        }
    }
}
