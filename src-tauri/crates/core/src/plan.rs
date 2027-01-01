//! 프로필과 지금 PC를 견줘 무엇을 설치하고 바꿀지 정한다. PC를 바꾸지 않고 인터넷에도 접속하지 않는다.

use std::{
    collections::{HashMap, HashSet},
    thread,
};

use serde::Serialize;
use serde_json::{Map, Value};

use crate::{
    ApiError, ErrorCode,
    journal::LogEntry,
    model::{Manual, Package, PackageDetail, Repository, RepositoryKind, RepositorySource, Source},
    platform::ubuntu::{Paths, apt, flatpak, installer, settings, settings_write, snap, sources},
    profile::Profile,
    runner::{RunError, Runner},
    system::ProfileSource,
};

/// 항목 하나의 판정
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "verdict", content = "reason", rename_all = "kebab-case")]
pub enum Verdict {
    /// 설치하거나 바꿀 수 있음
    Ready,
    /// 저장소를 추가하거나 인터넷에 접속해야 알 수 있음
    CheckLater,
    /// 이미 설치되어 있거나 값이 같음
    Present,
    Unavailable(Reason),
}

/// 복원할 수 없는 이유
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Reason {
    /// 저장소의 서명 키가 프로필에 없음
    NoSigningKey,
    /// 이 PC의 CPU 종류를 지원하지 않음
    WrongArch,
    /// 이 OS 버전의 저장소에 없음
    NotInRelease,
    /// 앱이 모르는 출처나 설정
    UnknownItem,
    /// 다른 OS에서 만든 프로필
    OtherOs,
    /// 이 PC에 없는 설정
    SettingMissing,
    /// 설정이 가리키는 파일이 없음
    FileMissing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanProgram {
    pub id: String,
    pub name: String,
    /// 앱이 모르는 출처면 없다.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// 실제로 설치할 이름. `name`이 이와 다를 때만 있다.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// 다른 snap과 달리 권한 제한 없이 도는 snap
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub classic: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repository_label: Option<String>,
    /// 먼저 추가해야 하는 저장소
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_repository: Option<String>,
    /// 이미 있는 것을 프로필의 저장소에서 받은 새 판으로 바꾸는 항목
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub replaces: bool,
    #[serde(flatten)]
    pub verdict: Verdict,
}

/// 값의 문구는 화면이 만든다.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanSetting {
    pub id: String,
    pub name: String,
    pub values: Map<String, Value>,
    /// 이 PC에 없는 설정이면 없다.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_values: Option<Map<String, Value>>,
    #[serde(flatten)]
    pub verdict: Verdict,
}

/// 추가할 저장소. 서명 키는 화면에 보내지 않는다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanRepository {
    pub id: String,
    pub name: String,
    pub uris: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub plan_id: String,
    pub programs: Vec<PlanProgram>,
    pub settings: Vec<PlanSetting>,
    pub repositories: Vec<PlanRepository>,
    pub manual: Vec<Manual>,
    /// 프로필을 기록할 때 생긴 일
    pub record_log: Vec<LogEntry>,
    pub warnings: Vec<ApiError>,
}

/// 복원할 때 쓸 원본. 저장소는 지금 OS 버전에 맞게 바꾼 것이다.
#[derive(Debug, Clone)]
pub struct RawPlan {
    pub plan_id: String,
    pub profile: Profile,
    /// 복원할 수 있다고 보여 준 항목의 ID. 이 밖의 것은 복원하지 않는다.
    pub pending: HashSet<String>,
}

/// 지금 PC에 있는 것. 읽지 못한 출처는 `None`이고, 그 출처의 항목은 설치할 때 다시 본다.
struct Here {
    apt: Option<apt::State>,
    snap: Option<snap::State>,
    flatpak: Option<flatpak::State>,
    sources: Vec<sources::Entry>,
    /// Ubuntu 저장소 목록을 모두 받았는지. 아니면 목록에 없어도 받을 수 없다고 하지 않는다.
    has_all_lists: bool,
}

pub fn build(
    runner: &dyn Runner,
    paths: &Paths,
    os: &ProfileSource,
    plan_id: &str,
    mut profile: Profile,
) -> (Plan, RawPlan) {
    let mut plan = Plan { plan_id: plan_id.into(), record_log: profile.record_log.clone(), ..Default::default() };
    if profile.is_changed {
        plan.warnings.push(ApiError::new(ErrorCode::ProfileChanged));
    }
    // 이 앱은 이미 돌고 있다.
    let is_own = |id: &str| id.strip_prefix("deb:").is_some_and(|name| installer::OWN_PACKAGES.contains(&name));
    plan.manual = profile.manual.iter().filter(|m| !is_own(&m.id)).cloned().collect();

    let same_os = profile.source.os == os.os;
    for repository in &mut profile.repositories {
        adapt(repository, profile.source.codename.as_deref(), os.codename.as_deref());
        repository.label = repository_label(repository);
    }

    let apt_names: Vec<_> =
        profile.packages.iter().filter(|p| p.manager == "apt").map(|p| p.name.as_str()).collect();
    let (apt, snap, flatpak, found) = thread::scope(|s| {
        let apt = s.spawn(|| apt::look_up(runner, &apt_names));
        let snap = s.spawn(|| snap::look_up(runner));
        let flatpak = s.spawn(|| flatpak::look_up(runner, paths));
        let settings = settings::compare(runner, paths, &profile.settings);
        (apt.join(), snap.join(), flatpak.join(), settings)
    });
    let warnings = &mut plan.warnings;
    let sources = sources::read(paths);
    let codename = os.codename.as_deref().unwrap_or_default();
    let here = Here {
        apt: settle("apt", apt.unwrap_or_else(crashed), warnings),
        snap: settle("snap", snap.unwrap_or_else(crashed), warnings),
        flatpak: settle("flatpak", flatpak.unwrap_or_else(crashed), warnings),
        has_all_lists: sources::has_all_ubuntu_lists(&sources, paths, codename, &os.arch),
        sources,
    };
    plan.settings = settle("settings", found, warnings).unwrap_or_else(|| {
        let missing = |s| settings::unavailable(s, Reason::SettingMissing);
        profile.settings.iter().map(missing).collect()
    });

    let repositories: HashMap<_, _> = profile.repositories.iter().map(|r| (r.id.as_str(), r)).collect();
    plan.programs = profile
        .packages
        .iter()
        .map(|package| {
            // 규격 검사에서 저장소가 있는 것을 확인했다.
            let repository = package.repository.as_deref().and_then(|id| repositories.get(id).copied());
            let known = repository.is_some_and(|r| here.has_repository(r));
            let verdict = if same_os { here.judge(package, repository, known, &os.arch) } else { Verdict::Unavailable(Reason::OtherOs) };
            let pending = matches!(verdict, Verdict::Ready | Verdict::CheckLater);
            // apt와 snap은 기록할 때 이름을 따로 붙이지 않는다. 프로필이 붙인 이름은 믿지 않는다.
            let name = if matches!(package.manager.as_str(), "apt" | "snap") { &package.name } else { &package.label };
            PlanProgram {
                replaces: pending && here.has(package),
                id: package.id.clone(),
                name: name.clone(),
                source: source(package, repository),
                category: package.category.clone(),
                package: (*name != package.name).then(|| package.name.clone()),
                classic: matches!(package.detail, Some(PackageDetail::Snap { classic: true, .. })),
                repository_label: repository.map(|r| r.label.clone()),
                needs_repository: repository.filter(|_| pending && !known).map(|r| r.id.clone()),
                verdict,
            }
        })
        .collect();
    if !same_os {
        for setting in &mut plan.settings {
            setting.verdict = Verdict::Unavailable(Reason::OtherOs);
        }
    }
    plan.repositories = profile
        .repositories
        .iter()
        .filter(|r| plan.programs.iter().any(|p| p.needs_repository.as_ref() == Some(&r.id)))
        .map(|r| PlanRepository {
            id: r.id.clone(),
            name: r.label.clone(),
            uris: match &r.source {
                RepositorySource::Apt { uris, .. } => uris.clone(),
                RepositorySource::Flatpak { url, .. } => vec![url.clone()],
            },
        })
        .collect();
    let is_pending = |v| matches!(v, Verdict::Ready | Verdict::CheckLater);
    // 더 설치할 것이 없으면, 이 PC에 없는 앱은 다시 복원해도 즐겨찾기에 넣을 수 없다.
    if !plan.programs.iter().any(|p| is_pending(p.verdict)) {
        for setting in plan.settings.iter_mut().filter(|s| s.verdict == Verdict::Ready) {
            if settings_write::differs_only_in_missing_apps(paths, setting) {
                setting.verdict = Verdict::Present;
            }
        }
    }
    let programs = plan.programs.iter().map(|p| (&p.id, p.verdict));
    let settings = plan.settings.iter().map(|s| (&s.id, s.verdict));
    let pending = programs.chain(settings).filter(|(_, v)| is_pending(*v)).map(|(id, _)| id.clone()).collect();
    (plan, RawPlan { plan_id: plan_id.into(), profile, pending })
}

impl Here {
    fn judge(&self, package: &Package, repository: Option<&Repository>, known: bool, arch: &str) -> Verdict {
        use Verdict::{CheckLater, Present, Ready, Unavailable};
        let name = package.name.as_str();
        if !matches!(package.manager.as_str(), "apt" | "snap" | "flatpak") {
            return Unavailable(Reason::UnknownItem);
        }
        if self.has(package) {
            return match repository {
                Some(repository) if package.manager == "apt" => self.judge_replacing(name, repository, known, arch),
                _ => Present,
            };
        }
        if let Some(repository) = repository.filter(|_| !known) {
            // Ubuntu에 같은 이름이 있어도 다른 프로그램일 수 있어 그것으로 바꾸지 않는다.
            return unusable(repository, arch).map_or(CheckLater, Unavailable);
        }
        match (&self.apt, package.manager.as_str()) {
            (Some(apt), "apt") if apt.available.contains(name) => Ready,
            // 추가한 저장소는 있어도 목록을 아직 받지 않았을 수 있다.
            (Some(_), "apt") if self.has_all_lists && repository.is_none() => {
                // "wine32:i386"처럼 다른 CPU용이면 그 종류를 받도록 설정해야 한다.
                Unavailable(if name.contains(':') { Reason::WrongArch } else { Reason::NotInRelease })
            }
            _ => CheckLater,
        }
    }

    fn has(&self, package: &Package) -> bool {
        match package.manager.as_str() {
            "apt" => self.apt.as_ref().is_some_and(|apt| apt.installed.contains(&package.name)),
            "snap" => self.snap.as_ref().is_some_and(|snap| snap.contains(&package.name)),
            "flatpak" => self.flatpak.as_ref().is_some_and(|flatpak| flatpak.apps.contains(&package.id)),
            _ => false,
        }
    }

    /// 이미 있는 패키지를 프로필의 저장소에 있는 새 판으로 바꿀지. 낮은 판으로 내리지는 않는다.
    fn judge_replacing(&self, name: &str, repository: &Repository, known: bool, arch: &str) -> Verdict {
        if !known {
            // 저장소를 추가할 수 없으면 있는 것을 그대로 쓴다.
            return if unusable(repository, arch).is_some() { Verdict::Present } else { Verdict::CheckLater };
        }
        let RepositorySource::Apt { uris, suites, .. } = &repository.source else { return Verdict::Present };
        let is_here = |o: &apt::Origin| {
            suites.contains(&o.suite) && uris.iter().any(|uri| uri.trim_end_matches('/') == o.uri)
        };
        let newer = self.apt.as_ref().and_then(|apt| apt.newer.get(name));
        if newer.is_some_and(|origins| origins.iter().any(is_here)) { Verdict::Ready } else { Verdict::Present }
    }

    /// 같은 저장소를 이미 추가해 두었는지
    fn has_repository(&self, repository: &Repository) -> bool {
        match &repository.source {
            RepositorySource::Apt { .. } => sources::is_registered(&self.sources, repository),
            RepositorySource::Flatpak { url, .. } => {
                self.flatpak.as_ref().is_some_and(|f| f.remotes.get(&repository.id) == Some(url))
            }
        }
    }
}

fn unusable(repository: &Repository, arch: &str) -> Option<Reason> {
    let (key, architectures) = match &repository.source {
        RepositorySource::Apt { signing_key, architectures, .. } => (signing_key, architectures.as_slice()),
        RepositorySource::Flatpak { signing_key, .. } => (signing_key, [].as_slice()),
    };
    if key.is_none() {
        // 서명 검사를 끄고 추가하지 않는다.
        return Some(Reason::NoSigningKey);
    }
    let supported = architectures.is_empty() || architectures.iter().any(|a| a == arch);
    (!supported).then_some(Reason::WrongArch)
}

/// 프로필에 적힌 저장소 이름은 주소와 다를 수 있어 주소에서 다시 만든다.
fn repository_label(repository: &Repository) -> String {
    match &repository.source {
        RepositorySource::Apt { uris, .. } => sources::label(uris),
        RepositorySource::Flatpak { url, .. } if url.starts_with("https://dl.flathub.org/") => "flathub".into(),
        RepositorySource::Flatpak { url, .. } => sources::label(std::slice::from_ref(url)),
    }
}

/// 저장소의 "noble" 같은 버전 이름을 지금 OS의 것으로 바꾼다. "stable"은 그대로 둔다.
fn adapt(repository: &mut Repository, from: Option<&str>, to: Option<&str>) {
    let (Some(from), Some(to)) = (from, to) else { return };
    let RepositorySource::Apt { suites, .. } = &mut repository.source else { return };
    for suite in suites {
        // "noble", "noble-updates", "noble/stable"
        if let Some(rest) = suite.strip_prefix(from).filter(|r| r.is_empty() || r.starts_with(['-', '/'])) {
            *suite = format!("{to}{rest}");
        }
    }
}

fn source(package: &Package, repository: Option<&Repository>) -> Option<Source> {
    Some(match (package.manager.as_str(), repository.map(|r| r.kind)) {
        ("apt", None) => Source::Apt,
        ("apt", Some(RepositoryKind::Ppa)) => Source::AptPpa,
        ("apt", Some(_)) => Source::AptExternal,
        ("snap", _) => Source::Snap,
        ("flatpak", _) => Source::Flatpak,
        _ => return None,
    })
}

/// 읽지 못한 출처는 경고로 남긴다. 설치되지 않은 도구는 가진 것이 없는 것과 같다.
fn settle<T>(name: &str, result: Result<T, RunError>, warnings: &mut Vec<ApiError>) -> Option<T> {
    result
        .inspect_err(|error| {
            if *error != RunError::NotInstalled {
                warnings.push(ApiError::new(ErrorCode::SourceFailed).param("source", name).detail(error.to_string()));
            }
        })
        .ok()
}

fn crashed<T>(_: Box<dyn std::any::Any + Send>) -> Result<T, RunError> {
    Err(RunError::Failed("panicked".into()))
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::atomic::{AtomicU32, Ordering},
    };

    use serde_json::json;

    use super::*;
    use crate::runner::{Program, fake::FakeRunner};

    /// 버전 이름이 든 저장소, 서명 키가 없는 저장소, 다른 CPU용 저장소가 섞인 프로필
    fn profile() -> Profile {
        let key = "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\nmQECAwQF\n-----END PGP PUBLIC KEY BLOCK-----\n";
        let repository = |id: &str, kind: &str, suite: &str, arch: &str, key: Option<&str>| {
            json!({ "id": id, "kind": kind, "label": id, "types": ["deb"], "uris": [format!("https://{suite}.example.com/x")],
                "suites": [suite], "components": ["main"], "architectures": [arch], "signingKey": key })
        };
        let apt = |name: &str, repository: Option<&str>| {
            let mut value = json!({ "id": format!("apt:{name}"), "manager": "apt", "name": name, "label": name });
            if let Some(id) = repository {
                value["repository"] = id.into();
            }
            value
        };
        serde_json::from_value(json!({
            "format": "program-memory-profile", "schemaVersion": 1, "appVersion": "0.1.0",
            "createdAt": "2026-12-24T17:39:23+09:00",
            "source": { "os": "ubuntu", "version": "24.04", "name": "Ubuntu 24.04.4 LTS", "codename": "noble", "arch": "amd64" },
            "repositories": [
                repository("ppa:a/b", "ppa", "noble", "amd64", Some(key)),
                repository("apt:tools", "apt", "stable", "amd64", Some(key)),
                repository("apt:nokey", "apt", "nokey", "amd64", None),
                repository("apt:arm", "apt", "arm", "arm64", Some(key)),
                { "id": "flatpak:system/flathub", "kind": "flatpak", "label": "flathub", "remote": "flathub",
                  "url": "https://dl.flathub.org/repo/", "signingKey": "AAAA" },
            ],
            "packages": [
                apt("git", None), apt("htop", None), apt("gone", None), apt("wine32:i386", None),
                apt("nodejs", Some("ppa:a/b")), apt("tool", Some("apt:tools")),
                apt("nokey", Some("apt:nokey")), apt("arm", Some("apt:arm")),
                { "id": "snap:code", "manager": "snap", "name": "code", "label": "code", "channel": "latest/stable", "classic": true },
                { "id": "snap:firefox", "manager": "snap", "name": "firefox", "label": "firefox", "channel": "latest/stable", "classic": false },
                { "id": "flatpak:system/org.gimp.GIMP/stable", "manager": "flatpak", "name": "org.gimp.GIMP", "label": "GIMP",
                  "repository": "flatpak:system/flathub", "branch": "stable", "scope": "system" },
                { "id": "brew:x", "manager": "brew", "name": "x", "label": "x" },
            ],
            "settings": [], "recordLog": [],
            "manual": [{ "id": "deb:program-memory", "name": "program-memory" }, { "id": "deb:zoom", "name": "zoom" }],
        }))
        .unwrap()
    }

    fn os(version: &str, codename: &str) -> ProfileSource {
        ProfileSource {
            os: "ubuntu".into(),
            version: version.into(),
            name: format!("Ubuntu {version}"),
            codename: Some(codename.into()),
            arch: "amd64".into(),
            desktop: None,
        }
    }

    const UBUNTU: &str = "        500 http://archive.ubuntu.com/ubuntu noble/main amd64 Packages\n";

    /// git과 firefox만 깔린, flatpak이 없는 PC
    fn runner(lists: bool) -> FakeRunner {
        let from = if lists { UBUNTU } else { "" };
        let policy: String = ["dpkg", "htop", "nodejs"].map(|name| format!("{name}:\n     1 500\n{from}")).concat();
        FakeRunner::default()
            .with(Program::DpkgQuery, "-W", "git\tamd64\t1\tvcs\toptional\tinstalled\n")
            .with(Program::AptCache, "policy", &policy)
            .with(Program::Snap, "list", "Name Version Rev Tracking Publisher Notes\nfirefox 1 1 latest/stable mozilla** -\n")
    }

    fn no_files() -> Paths {
        Paths { root: "/nonexistent".into(), home: None }
    }

    /// 저장소 목록을 모두 받은 PC
    fn plan(runner: &FakeRunner, os: &ProfileSource) -> (Plan, RawPlan) {
        plan_with_lists(runner, os, &["main", "universe"])
    }

    fn plan_with_lists(runner: &FakeRunner, os: &ProfileSource, lists: &[&str]) -> (Plan, RawPlan) {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("program-memory-plan-{}-{number}", std::process::id()));
        let (etc, received) = (root.join("etc/apt"), root.join("var/lib/apt/lists"));
        fs::create_dir_all(&etc).unwrap();
        fs::create_dir_all(&received).unwrap();
        let codename = os.codename.as_deref().unwrap();
        fs::write(etc.join("sources.list"), format!("deb http://archive.ubuntu.com/ubuntu {codename} main universe\n")).unwrap();
        for list in lists {
            let name = format!("archive.ubuntu.com_ubuntu_dists_{codename}_{list}_binary-amd64_Packages");
            fs::write(received.join(name), "").unwrap();
        }
        let result = build(runner, &Paths { root: root.clone(), home: None }, os, "plan-1", profile());
        fs::remove_dir_all(root).unwrap();
        result
    }

    fn verdicts(plan: &Plan) -> HashMap<&str, Verdict> {
        plan.programs.iter().map(|p| (p.id.as_str(), p.verdict)).collect()
    }

    #[test]
    fn judges_each_program() {
        let (plan, _) = plan(&runner(true), &os("24.04", "noble"));
        let expected = [
            ("apt:git", Verdict::Present),
            ("apt:htop", Verdict::Ready),
            ("apt:gone", Verdict::Unavailable(Reason::NotInRelease)),
            ("apt:wine32:i386", Verdict::Unavailable(Reason::WrongArch)),
            // Ubuntu에도 nodejs가 있지만 프로필의 저장소에서 받는다.
            ("apt:nodejs", Verdict::CheckLater),
            ("apt:tool", Verdict::CheckLater),
            ("apt:nokey", Verdict::Unavailable(Reason::NoSigningKey)),
            ("apt:arm", Verdict::Unavailable(Reason::WrongArch)),
            ("snap:code", Verdict::CheckLater),
            ("snap:firefox", Verdict::Present),
            ("flatpak:system/org.gimp.GIMP/stable", Verdict::CheckLater),
            ("brew:x", Verdict::Unavailable(Reason::UnknownItem)),
        ];
        let verdicts = verdicts(&plan);
        for (id, verdict) in expected {
            assert_eq!(verdicts[id], verdict, "{id}");
        }
        assert_eq!(verdicts.len(), expected.len());
        assert!(plan.warnings.is_empty());
    }

    /// git은 이 PC에도 있지만 프로필의 것은 PPA에서 왔다.
    #[test]
    fn replaces_a_default_only_with_a_newer_version() {
        let judge = |registered: bool, versions: &str| {
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let number = COUNT.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!("program-memory-replace-{}-{number}", std::process::id()));
            let etc = root.join("etc/apt/sources.list.d");
            fs::create_dir_all(&etc).unwrap();
            if registered {
                fs::write(etc.join("a.list"), "deb https://noble.example.com/x noble main\n").unwrap();
            }
            let mut profile = profile();
            profile.packages.truncate(1);
            profile.packages[0].repository = Some("ppa:a/b".into());
            let runner = FakeRunner::default()
                .with(Program::DpkgQuery, "-W", "git\tamd64\t1\tvcs\toptional\tinstalled\n")
                .with(Program::AptCache, "policy", &format!("dpkg:\n *** 1 500\n{UBUNTU}git:\n  Installed: 1\n{versions}"));
            let (plan, raw) = build(&runner, &Paths { root: root.clone(), home: None }, &os("24.04", "noble"), "p", profile);
            fs::remove_dir_all(root).unwrap();
            assert_eq!(raw.pending.contains("apt:git"), plan.programs[0].replaces);
            assert_eq!(plan.repositories.len(), usize::from(!registered));
            plan.programs[0].verdict
        };
        let ppa = "        500 https://noble.example.com/x noble/main amd64 Packages\n";
        let newer = format!("  Candidate: 2\n     2 500\n{ppa} *** 1 500\n{UBUNTU}");
        let older = format!("  Candidate: 1\n *** 1 500\n{UBUNTU}     0 500\n{ppa}");
        let same = format!("  Candidate: 1\n *** 1 500\n{ppa}");
        let from_ubuntu = format!("  Candidate: 2\n     2 500\n{UBUNTU} *** 1 500\n{UBUNTU}");
        assert_eq!(judge(false, &older), Verdict::CheckLater);
        assert_eq!(judge(true, &newer), Verdict::Ready);
        assert_eq!(judge(true, &older), Verdict::Present);
        assert_eq!(judge(true, &same), Verdict::Present);
        assert_eq!(judge(true, &from_ubuntu), Verdict::Present);
    }

    #[test]
    fn lists_only_repositories_that_will_be_added() {
        let (plan, _) = plan(&runner(true), &os("24.04", "noble"));
        let ids: Vec<_> = plan.repositories.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["ppa:a/b", "apt:tools", "flatpak:system/flathub"]);
        assert!(!serde_json::to_string(&plan).unwrap().contains("PGP PUBLIC KEY"));
    }

    #[test]
    fn admits_what_it_cannot_know_without_package_lists() {
        let (plan, _) = plan_with_lists(&runner(false), &os("24.04", "noble"), &[]);
        let verdicts = verdicts(&plan);
        assert_eq!(verdicts["apt:git"], Verdict::Present);
        assert_eq!(verdicts["apt:htop"], Verdict::CheckLater);
        assert_eq!(verdicts["apt:gone"], Verdict::CheckLater);
    }

    /// 갓 설치한 Ubuntu에는 `main` 목록만 있다. `universe`의 프로그램을 없다고 하면 안 된다.
    #[test]
    fn a_fresh_install_does_not_rule_programs_out() {
        let (plan, _) = plan_with_lists(&runner(true), &os("24.04", "noble"), &["main"]);
        let verdicts = verdicts(&plan);
        assert_eq!(verdicts["apt:htop"], Verdict::Ready);
        assert_eq!(verdicts["apt:gone"], Verdict::CheckLater);
    }

    #[test]
    fn a_failed_source_is_checked_later() {
        let runner = FakeRunner::default().failing(Program::DpkgQuery, RunError::TimedOut);
        let (plan, _) = plan(&runner, &os("24.04", "noble"));
        assert_eq!(verdicts(&plan)["apt:git"], Verdict::CheckLater);
        assert_eq!(plan.warnings.len(), 1);
        assert_eq!(plan.warnings[0].params["source"], "apt");
    }

    #[test]
    fn moves_repositories_to_the_new_release() {
        let (_, raw) = plan(&runner(true), &os("26.04", "resolute"));
        let suites: Vec<_> = raw
            .profile
            .repositories
            .iter()
            .filter_map(|r| match &r.source {
                RepositorySource::Apt { suites, .. } => Some(suites[0].as_str()),
                RepositorySource::Flatpak { .. } => None,
            })
            .collect();
        assert_eq!(suites, ["resolute", "stable", "nokey", "arm"]);
    }

    #[test]
    fn does_not_confuse_similar_release_names() {
        let mut profile = profile();
        let RepositorySource::Apt { suites, .. } = &mut profile.repositories[0].source else { panic!() };
        *suites = ["noble-updates", "noble/x", "nobles"].map(String::from).to_vec();
        adapt(&mut profile.repositories[0], Some("noble"), Some("resolute"));
        let RepositorySource::Apt { suites, .. } = &profile.repositories[0].source else { panic!() };
        assert_eq!(*suites, ["resolute-updates", "resolute/x", "nobles"]);
    }

    /// 24.04의 터미널 앱처럼 새 버전에 없는 앱이 즐겨찾기에 있던 경우
    #[test]
    fn favorites_that_cannot_be_added_are_not_left_to_do() {
        let root = std::env::temp_dir().join(format!("program-memory-plan-favorites-{}", std::process::id()));
        let apps = root.join("usr/share/applications");
        fs::create_dir_all(&apps).unwrap();
        for app in ["a.desktop", "b.desktop"] {
            fs::write(apps.join(app), "").unwrap();
        }
        let judge = |current: &str, packages: usize| {
            let mut profile = profile();
            profile.packages.truncate(packages);
            let values = json!({ "apps": ["a.desktop", "gone.desktop", "b.desktop"] }).as_object().unwrap().clone();
            profile.settings = vec![crate::model::Setting { id: "dock.favorites".into(), label: "x".into(), values }];
            let runner = runner(true).with(Program::Gsettings, "", current).with(Program::GsettingsDefaults, "", "[]");
            let (plan, _) = build(&runner, &Paths { root: root.clone(), home: None }, &os("24.04", "noble"), "p", profile);
            plan.settings[0].verdict
        };
        assert_eq!(judge("['a.desktop', 'b.desktop']", 1), Verdict::Present);
        assert_eq!(judge("['b.desktop']", 1), Verdict::Ready);
        // htop을 설치할 것이므로 gone.desktop도 생길 수 있다.
        assert_eq!(judge("['a.desktop', 'b.desktop']", 2), Verdict::Ready);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nothing_from_another_os_can_be_restored() {
        let mut profile = profile();
        profile.source.os = "macos".into();
        let (plan, _) = build(&runner(true), &no_files(), &os("24.04", "noble"), "p", profile);
        assert!(plan.programs.iter().all(|p| p.verdict == Verdict::Unavailable(Reason::OtherOs)));
        assert!(plan.repositories.is_empty());
    }

    #[test]
    fn leaves_itself_out_of_the_manual_list() {
        let (plan, _) = plan(&runner(true), &os("24.04", "noble"));
        assert_eq!(plan.manual.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["zoom"]);
    }

    #[test]
    fn shows_what_will_really_be_installed() {
        let mut profile = profile();
        for package in &mut profile.packages {
            package.label = "Firefox".into();
        }
        for repository in &mut profile.repositories {
            repository.label = "archive.ubuntu.com".into();
        }
        let (plan, _) = build(&runner(true), &no_files(), &os("24.04", "noble"), "p", profile);
        let find = |id: &str| plan.programs.iter().find(|p| p.id == id).unwrap();
        assert_eq!(find("apt:tool").name, "tool");
        assert_eq!(find("apt:tool").repository_label.as_deref(), Some("stable.example.com"));
        assert_eq!(find("snap:code").name, "code");
        assert!(find("snap:code").classic && !find("snap:firefox").classic);
        let gimp = find("flatpak:system/org.gimp.GIMP/stable");
        assert_eq!((gimp.name.as_str(), gimp.package.as_deref()), ("Firefox", Some("org.gimp.GIMP")));
        assert!(plan.repositories.iter().all(|r| r.name != "archive.ubuntu.com"));
    }

    #[test]
    fn sends_the_shape_the_ui_expects() {
        let (plan, _) = plan(&runner(true), &os("24.04", "noble"));
        let value = serde_json::to_value(&plan).unwrap();
        assert_eq!(
            value["programs"][6],
            json!({ "id": "apt:nokey", "name": "nokey", "source": "apt-external", "repositoryLabel": "nokey.example.com",
                "verdict": "unavailable", "reason": "NO_SIGNING_KEY" })
        );
        assert_eq!(value["programs"][4]["needsRepository"], "ppa:a/b");
        assert_eq!(value["programs"][0]["verdict"], "present");
    }
}
