//! 도우미가 하는 일. 앱이 이미 검사했어도 받은 값을 모두 다시 검사한다.

use std::{
    cell::Cell,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use super::{
    apps,
    protocol::{Op, Reply},
    reason::{classify, failure, rejected},
};
use crate::{
    ApiError, ErrorCode,
    model::{Repository, RepositorySource, Scope},
    platform::ubuntu::{
        Paths,
        apt::{self, Origin},
        sources,
    },
    profile::check,
    runner::{Program, RunError, Runner},
};

/// 다른 설치(자동 업데이트)가 끝나기를 기다리는 시간
const LOCK_WAIT: Duration = Duration::from_secs(300);
const LOCK_POLL: Duration = Duration::from_secs(3);

/// 이만큼 아무것도 받지 못하면 인터넷이 막힌 것으로 본다. 한 번 막힌 뒤에는 다시 받아질 때까지 짧게 기다린다.
const STALL: Duration = Duration::from_secs(60);
const STALL_AGAIN: Duration = Duration::from_secs(15);

/// apt가 받은 것을 두는 곳. 받는 중인 것은 그 안의 `partial`에 있다.
const LISTS: &str = "var/lib/apt/lists";
const ARCHIVES: &str = "var/cache/apt/archives";

/// 바뀐 설정 파일이 있어도 묻지 않고, 사용자가 고친 것을 남긴다.
const KEEP_CONFIG: [&str; 4] = ["-o", "Dpkg::Options::=--force-confdef", "-o", "Dpkg::Options::=--force-confold"];

pub struct Helper<'a> {
    runner: &'a dyn Runner,
    paths: Paths,
    lock_wait: Duration,
    /// 이번에 만든 저장소 파일
    created: Vec<PathBuf>,
    /// 마지막으로 받으려 했을 때 인터넷이 막혔는지
    stalled: Cell<bool>,
}

impl<'a> Helper<'a> {
    pub fn new(runner: &'a dyn Runner, paths: Paths) -> Self {
        Self { runner, paths, lock_wait: LOCK_WAIT, created: vec![], stalled: Cell::new(false) }
    }

    pub fn handle(&mut self, op: &Op) -> Reply {
        let result = match op {
            Op::AddSource { repository } => self.add_source(repository),
            Op::UpdateIndex => self.update_index().map(|()| Reply::done()),
            Op::InstallApt { name, from } => self.install_apt(name, from),
            Op::InstallSnap { name, channel, classic } => {
                apps::install_snap(self.runner, name, channel, *classic).map(|()| Reply::done())
            }
            Op::AddRemote { repository } => apps::add_remote(self.runner, &self.paths, repository, Scope::System)
                .map(|added| if added { Reply::Done { created: Some(repository.id.clone()), removed: vec![] } } else { Reply::done() }),
            Op::InstallFlatpak { name, branch, remote } => {
                let app = apps::Flatpak { name, branch, remote, scope: Scope::System };
                apps::install_flatpak(self.runner, &self.paths, app).map(|()| Reply::done())
            }
        };
        result.unwrap_or_else(|error| Reply::Failed { error })
    }

    fn add_source(&mut self, repository: &Repository) -> Result<Reply, ApiError> {
        check::repository(repository).map_err(rejected)?;
        let RepositorySource::Apt { .. } = repository.source else { return Err(rejected("apt 저장소가 아님")) };
        if sources::is_registered(&sources::read(&self.paths), repository) {
            return Ok(Reply::done());
        }
        let text = sources::render(repository)
            .ok_or_else(|| ApiError::new(ErrorCode::SourceRejected).detail("서명 키를 읽을 수 없음"))?;
        let dir = self.paths.root.join("etc/apt/sources.list.d");
        let taken = |stem: &str| ["list", "sources"].iter().any(|e| dir.join(format!("{stem}.{e}")).exists());
        let path = dir.join(format!("{}.sources", sources::file_stem(repository, taken)));
        write_new(&path, &text).map_err(|e| ApiError::new(ErrorCode::SourceRejected).detail(e.to_string()))?;

        // 이 저장소만 받아 봐서, 쓸 수 없으면 흔적을 남기지 않는다.
        let only = format!("Dir::Etc::sourcelist={}", path.display());
        let options = ["-o", &only, "-o", "Dir::Etc::sourceparts=-", "-o", "APT::Get::List-Cleanup=0"];
        let result = self.update(&options).and_then(|()| {
            if self.can_read_sources() { Ok(()) } else { Err(RunError::Failed("다른 저장소 등록과 겹침".into())) }
        });
        if let Err(error) = result {
            let _ = fs::remove_file(&path);
            let mut error = failure(error);
            if !matches!(error.code, ErrorCode::Network | ErrorCode::PkgLocked | ErrorCode::NoSpace) {
                error.code = ErrorCode::SourceRejected;
            }
            return Err(error);
        }
        self.created.push(path.clone());
        Ok(Reply::Done { created: Some(path.display().to_string()), removed: vec![] })
    }

    fn update_index(&self) -> Result<(), ApiError> {
        self.update(&[]).map_err(failure)
    }

    fn update(&self, options: &[&str]) -> Result<(), RunError> {
        self.forget_empty_lists();
        // 기본값은 받지 못한 저장소가 있어도 성공으로 끝난다.
        let mut args = vec!["update", "-o", "APT::Update::Error-Mode=any"];
        args.extend(options);
        self.fetch(&args, LISTS)
    }

    /// 내려받기만 한다. 인터넷이 막히면 끊고, 받다가 만 파일을 지운다.
    fn fetch(&self, args: &[&str], dir: &str) -> Result<(), RunError> {
        let dir = self.paths.root.join(dir);
        let partial = dir.join("partial");
        let received = || sizes(&dir) + sizes(&partial);
        self.wait_for_lock(|| {
            let (had, before) = (names(&partial), received());
            let limit = if self.stalled.get() { STALL_AGAIN } else { STALL };
            let result = self.runner.fetch(Program::AptGet, args, &received, limit);
            if matches!(result, Err(RunError::Stalled(_))) {
                self.stalled.set(true);
                for name in names(&partial).iter().filter(|name| !had.contains(name)) {
                    let _ = fs::remove_file(partial.join(name));
                }
            } else if received() != before {
                self.stalled.set(false);
            }
            result
        })
    }

    /// 목록을 받은 직후 전원이 꺼지면 빈 파일로 남고, apt는 이미 받은 것으로 여겨 다시 받지 않는다.
    fn forget_empty_lists(&self) {
        let Ok(files) = fs::read_dir(self.paths.root.join(LISTS)) else { return };
        for file in files.flatten() {
            let is_list = file.file_name().to_string_lossy().contains("_Packages");
            if is_list && file.metadata().is_ok_and(|m| m.is_file() && m.len() == 0) {
                let _ = fs::remove_file(file.path());
            }
        }
    }

    fn install_apt(&mut self, name: &str, from: &[Origin]) -> Result<Reply, ApiError> {
        check::apt_name(name).map_err(rejected)?;
        // 기본으로 있던 것을 추가한 저장소의 새 판으로 바꾸는 항목이면 판을 견줘 본다.
        if from.is_empty() && self.is_installed(name) {
            return Ok(Reply::done());
        }
        let Some(version) = self.version_to_install(name, from)? else { return Ok(Reply::done()) };
        // 버전을 붙이면 apt가 "이름-"을 지우라는 뜻으로 읽거나 비슷한 이름을 찾지 않는다.
        let target = format!("{name}={version}");
        let result = self.apt_install_or_repair(&["--", &target]);
        // 프로그램이 스스로 저장소를 등록해 겹치면 apt가 아무것도 하지 못한다. 실패했어도 확인한다.
        let removed = self.remove_conflicts();
        result.map_err(failure)?;
        if !self.is_installed(name) {
            return Err(ApiError::new(ErrorCode::InstallFailed).detail("설치한 뒤에도 목록에 없음"));
        }
        Ok(Reply::Done { created: None, removed })
    }

    /// 지난 설치가 도중에 끊겼으면(전원, 디스크 공간) 그것을 마칠 때까지 apt가 아무것도 설치하지 않는다.
    fn apt_install_or_repair(&self, what: &[&str]) -> Result<(), RunError> {
        let mentions = |result: &Result<(), RunError>, words: &str| {
            matches!(result, Err(RunError::Failed(message)) if message.contains(words))
        };
        const INTERRUPTED: &str = "dpkg was interrupted";
        let result = self.apt_install(what);
        if ![INTERRUPTED, "current status 'half-installed'", "--fix-broken install"].iter().any(|words| mentions(&result, words)) {
            return result;
        }
        // 마치지 못한 패키지가 있어도 나머지는 마친다. 남은 문제는 다시 설치할 때 드러난다.
        let args = ["--force-confdef", "--force-confold", "--configure", "-a"];
        let finished = self.wait_for_lock(|| self.runner.change(Program::Dpkg, &args));
        // 풀다가 만 패키지는 마칠 수 없어 다시 받는다.
        let half = self.half_installed();
        if !half.is_empty() {
            let mut args = vec!["--reinstall", "--"];
            args.extend(half.iter().map(String::as_str));
            let _ = self.apt_install(&args);
        }
        // 함께 필요한데 빠진 패키지를 채운다.
        let _ = self.apt_install(&["--fix-broken"]);
        let result = self.apt_install(what);
        // 여전히 끊긴 상태면 마치지 못한 이유를 알려 준다.
        if finished.is_err() && mentions(&result, INTERRUPTED) { finished } else { result }
    }

    fn half_installed(&self) -> Vec<String> {
        let args = ["-W", "-f=${db:Status-Eflag}\t${binary:Package}\n"];
        let output = self.runner.run(Program::DpkgQuery, &args).unwrap_or_default();
        output
            .lines()
            .filter_map(|line| line.strip_prefix("reinstreq\t"))
            .filter(|name| check::apt_name(name).is_ok())
            .map(String::from)
            .collect()
    }

    fn apt_install(&self, what: &[&str]) -> Result<(), RunError> {
        // 설치는 끊으면 안 되므로, 끊어도 되는 내려받기를 먼저 따로 한다.
        // 여기서는 잠금을 기다리는 옵션을 주지 않는다. apt가 말없이 기다리면 인터넷이 막힌 것과 구분할 수 없다.
        let mut args = vec!["install", "--yes", "--no-remove", "--download-only"];
        args.extend(what);
        self.fetch(&args, ARCHIVES)?;
        let mut args = vec!["install", "--yes", "--no-remove", "--no-download", "-o", "DPkg::Lock::Timeout=300"];
        // `apt`와 달리 `apt-get`은 받은 파일을 남긴다.
        args.extend(["-o", "APT::Keep-Downloaded-Packages=false"]);
        args.extend(KEEP_CONFIG);
        args.extend(what);
        self.wait_for_lock(|| self.runner.change(Program::AptGet, &args))
    }

    fn is_installed(&self, name: &str) -> bool {
        let args = ["-W", "-f=${db:Status-Status}\n", name];
        self.runner.run(Program::DpkgQuery, &args).is_ok_and(|out| out.lines().any(|line| line == "installed"))
    }

    /// 프로필이 말한 저장소에서 오는 버전만 고른다. 이미 있는 것이 그보다 낮지 않으면 `None`
    fn version_to_install(&self, name: &str, from: &[Origin]) -> Result<Option<String>, ApiError> {
        let entries = sources::read(&self.paths);
        let wanted = |origin: &Origin| {
            if from.is_empty() {
                entries.iter().any(|entry| entry.is_ubuntu() && entry.serves(origin))
            } else {
                from.iter().any(|f| f.suite == origin.suite && f.uri.trim_end_matches('/') == origin.uri)
            }
        };
        let output = self.runner.run(Program::AptCache, &["policy", "--", name]).map_err(failure)?;
        let mut versions = apt::parse_versions(&output);
        // 높은 버전부터 나오므로, 설치된 것보다 뒤에 있으면 낮은 버전이다.
        let installed = versions.iter().position(|v| v.installed);
        let has_any = versions.iter().any(|v| v.origins.iter().any(&wanted));
        versions.truncate(installed.unwrap_or(versions.len()));
        versions.retain(|v| v.origins.iter().any(&wanted));
        if installed.is_some() && has_any && versions.is_empty() {
            return Ok(None);
        }
        // backports는 버전이 높아도 apt가 고르지 않으므로, 고른 버전이 있으면 그것을 쓴다.
        let index = versions.iter().position(|v| v.candidate).unwrap_or(0);
        let picked = versions.into_iter().nth(index);
        picked.map(|v| Some(v.version)).ok_or_else(|| ApiError::new(ErrorCode::NotFound))
    }

    /// 저장소 설정을 읽을 수 없게 되었으면, 이번에 만든 파일 중 원인인 것을 지운다.
    fn remove_conflicts(&mut self) -> Vec<String> {
        if self.can_read_sources() {
            return vec![];
        }
        for index in 0..self.created.len() {
            let path = &self.created[index];
            let Ok(text) = fs::read_to_string(path) else { continue };
            if fs::remove_file(path).is_err() {
                continue;
            }
            if self.can_read_sources() {
                return vec![self.created.remove(index).display().to_string()];
            }
            let _ = write_new(path, &text);
        }
        vec![]
    }

    fn can_read_sources(&self) -> bool {
        self.runner.run(Program::AptGet, &["indextargets"]).is_ok()
    }

    fn wait_for_lock(&self, run: impl Fn() -> Result<String, RunError>) -> Result<(), RunError> {
        let started = Instant::now();
        loop {
            match run() {
                Err(RunError::Failed(message))
                    if classify(&message) == ErrorCode::PkgLocked && started.elapsed() < self.lock_wait =>
                {
                    thread::sleep(LOCK_POLL);
                }
                result => return result.map(drop),
            }
        }
    }
}

fn sizes(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| f.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

fn names(dir: &Path) -> Vec<OsString> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.file_name()).collect()
}

/// 있는 파일은 덮어쓰지 않는다.
fn write_new(path: &Path, text: &str) -> std::io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    // apt는 권한을 내려놓고 목록을 받으므로 누구나 읽을 수 있어야 한다.
    let result = file
        .set_permissions(fs::Permissions::from_mode(0o644))
        .and_then(|()| file.write_all(text.as_bytes()))
        .and_then(|()| file.sync_all());
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
    };

    use serde_json::json;

    use super::*;
    use crate::platform::ubuntu::keys;

    /// 부른 명령을 적어 두는 가짜. 정한 함수가 답한다.
    struct Script<F> {
        answer: F,
        calls: Mutex<Vec<String>>,
    }

    impl<F: Fn(&str) -> Result<String, RunError> + Sync> Runner for Script<F> {
        fn run(&self, program: Program, args: &[&str]) -> Result<String, RunError> {
            let call = format!("{program:?} {}", args.join(" "));
            self.calls.lock().unwrap().push(call.clone());
            (self.answer)(&call)
        }
    }

    fn script<F: Fn(&str) -> Result<String, RunError> + Sync>(answer: F) -> Script<F> {
        Script { answer, calls: Mutex::default() }
    }

    struct Root(PathBuf);

    impl Root {
        fn new() -> Self {
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let number = COUNT.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!("program-memory-helper-{}-{number}", std::process::id()));
            fs::create_dir_all(root.join("etc/apt/sources.list.d")).unwrap();
            fs::write(root.join("etc/apt/sources.list"), "deb http://archive.ubuntu.com/ubuntu noble main universe\n").unwrap();
            Self(root)
        }

        fn paths(&self) -> Paths {
            Paths { root: self.0.clone(), home: None }
        }

        fn files(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(self.0.join("etc/apt/sources.list.d"))
                .unwrap()
                .map(|f| f.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn repository(change: impl FnOnce(&mut serde_json::Value)) -> Repository {
        let mut value = json!({ "id": "apt:vscode", "kind": "apt", "label": "packages.microsoft.com", "types": ["deb"],
            "uris": ["https://packages.microsoft.com/repos/code"], "suites": ["stable"], "components": ["main"],
            "architectures": ["amd64"], "signingKey": keys::armor(&[0x99, 1, 2, 3]) });
        change(&mut value);
        serde_json::from_value(value).unwrap()
    }

    fn code(reply: Reply) -> ErrorCode {
        let Reply::Failed { error } = reply else { panic!("{reply:?}") };
        error.code
    }

    fn failed(message: &str) -> Result<String, RunError> {
        Err(RunError::Failed(message.into()))
    }

    #[test]
    fn adds_a_repository_with_its_key() {
        let root = Root::new();
        let runner = script(|_| Ok(String::new()));
        let mut helper = Helper::new(&runner, root.paths());
        let reply = helper.handle(&Op::AddSource { repository: repository(|_| {}) });
        assert!(matches!(reply, Reply::Done { created: Some(_), .. }), "{reply:?}");
        assert_eq!(root.files(), ["vscode.sources"]);
        let text = fs::read_to_string(root.0.join("etc/apt/sources.list.d/vscode.sources")).unwrap();
        assert!(text.starts_with("Types: deb\nURIs: https://packages.microsoft.com/repos/code\nSuites: stable\n"));
        assert!(text.contains("Signed-By:\n -----BEGIN PGP PUBLIC KEY BLOCK-----\n .\n mQECAw==\n"), "{text}");
        // 이미 있으면 다시 만들지 않는다.
        assert_eq!(helper.handle(&Op::AddSource { repository: repository(|_| {}) }), Reply::done());
        assert_eq!(root.files().len(), 1);
    }

    #[test]
    fn leaves_nothing_behind_when_a_repository_does_not_work() {
        let root = Root::new();
        for (message, expected) in [
            ("E: The repository 'x' is not signed.", ErrorCode::SourceRejected),
            ("E: Failed to fetch x  Temporary failure resolving 'x'", ErrorCode::Network),
        ] {
            let runner = script(|_| failed(message));
            let reply = Helper::new(&runner, root.paths()).handle(&Op::AddSource { repository: repository(|_| {}) });
            assert_eq!(code(reply), expected);
            assert!(root.files().is_empty());
        }
    }

    #[test]
    fn receives_lists_again_when_a_power_cut_left_them_empty() {
        let root = Root::new();
        let lists = root.0.join("var/lib/apt/lists");
        fs::create_dir_all(&lists).unwrap();
        for (name, text) in [("a_binary-amd64_Packages", ""), ("b_binary-amd64_Packages", "Package: b"), ("lock", "")] {
            fs::write(lists.join(name), text).unwrap();
        }
        let runner = script(|_| {
            assert!(!lists.join("a_binary-amd64_Packages").exists());
            Ok(String::new())
        });
        assert_eq!(Helper::new(&runner, root.paths()).handle(&Op::UpdateIndex), Reply::done());
        assert!(lists.join("b_binary-amd64_Packages").exists() && lists.join("lock").exists());
    }

    #[test]
    fn never_overwrites_a_repository_file() {
        let root = Root::new();
        let existing = root.0.join("etc/apt/sources.list.d/vscode.list");
        fs::write(&existing, "deb https://other.example.com/x stable main\n").unwrap();
        let runner = script(|_| Ok(String::new()));
        Helper::new(&runner, root.paths()).handle(&Op::AddSource { repository: repository(|_| {}) });
        assert_eq!(root.files(), ["vscode-program-memory.sources", "vscode.list"]);
    }

    #[test]
    fn refuses_values_the_app_would_never_send() {
        let root = Root::new();
        let runner = script(|_| Ok(String::new()));
        let mut helper = Helper::new(&runner, root.paths());
        let mut refuse = |op: Op| assert_eq!(code(helper.handle(&op)), ErrorCode::Internal, "{op:?}");
        for name in ["--allow-unauthenticated", "-y", "curl-", "a b", "curl;id", "../x", "", "curl=1", "curl/noble", "x\ny"] {
            refuse(Op::InstallApt { name: name.into(), from: vec![] });
        }
        refuse(Op::AddSource { repository: repository(|v| v["suites"] = json!(["stable\nTrusted: yes"])) });
        refuse(Op::AddSource { repository: repository(|v| v["uris"] = json!(["file:///tmp/x"])) });
        refuse(Op::AddSource { repository: repository(|v| v["id"] = json!("apt:../../x\n")) });
        assert!(runner.calls.lock().unwrap().is_empty());
        assert!(root.files().is_empty());
    }

    #[test]
    fn does_not_add_a_repository_without_a_key() {
        let root = Root::new();
        let runner = script(|_| Ok(String::new()));
        let op = Op::AddSource { repository: repository(|v| v["signingKey"] = json!(null)) };
        assert_eq!(code(Helper::new(&runner, root.paths()).handle(&op)), ErrorCode::SourceRejected);
        assert!(root.files().is_empty());
    }

    const POLICY: &str = "\
nodejs:
  Installed: (none)
  Candidate: 24.1.0-1nodesource1
  Version table:
     24.1.0-1nodesource1 500
        500 https://deb.nodesource.com/node_24.x nodistro/main amd64 Packages
     18.19.1+dfsg-6ubuntu5 500
        500 http://archive.ubuntu.com/ubuntu noble/universe amd64 Packages
";

    /// 설치 명령을 부른 뒤부터 설치된 것으로 답한다.
    fn install(policy: &str, from: &[(&str, &str)]) -> (Reply, Option<String>) {
        let root = Root::new();
        let installed = Mutex::new(false);
        let runner = script(|call| {
            if call.contains("--no-download") {
                *installed.lock().unwrap() = true;
            }
            Ok(match call {
                _ if call.starts_with("DpkgQuery") && *installed.lock().unwrap() => "installed\n".into(),
                _ if call.starts_with("AptCache") => policy.into(),
                _ => String::new(),
            })
        });
        let from = from.iter().map(|(uri, suite)| Origin { uri: (*uri).into(), suite: (*suite).into() }).collect();
        let reply = Helper::new(&runner, root.paths()).handle(&Op::InstallApt { name: "nodejs".into(), from });
        let calls = runner.calls.into_inner().unwrap();
        (reply, calls.into_iter().find(|c| c.contains("--no-download")))
    }

    #[test]
    fn replaces_what_is_installed_only_with_a_newer_version() {
        let node = [("https://deb.nodesource.com/node_24.x", "nodistro")];
        let ubuntu = POLICY.replace("     18.19", " *** 18.19");
        let (reply, call) = install(&ubuntu, &node);
        assert_eq!(reply, Reply::done());
        assert!(call.unwrap().ends_with("-- nodejs=24.1.0-1nodesource1"));
        // 이미 그 저장소의 것이거나 더 높은 판이면 두고 넘어간다.
        let same = POLICY.replace("     24.1.0", " *** 24.1.0");
        let higher = POLICY.replace("  Version table:\n", "  Version table:\n *** 26.0 100\n        100 /var/lib/dpkg/status\n");
        for policy in [same, higher] {
            assert_eq!(install(&policy, &node), (Reply::done(), None));
        }
        // 그 저장소에 없으면 다른 판이 있어도 다 했다고 하지 않는다.
        assert_eq!(code(install(&ubuntu, &[("https://other.example.com", "x")]).0), ErrorCode::NotFound);
    }

    #[test]
    fn installs_from_the_repository_in_the_profile() {
        let (reply, call) = install(POLICY, &[("https://deb.nodesource.com/node_24.x/", "nodistro")]);
        assert_eq!(reply, Reply::done());
        let call = call.unwrap();
        assert!(call.ends_with("-- nodejs=24.1.0-1nodesource1"), "{call}");
        assert!(call.contains("--no-remove"));
        // Ubuntu에서 받은 것이면 더 높은 버전이 있어도 Ubuntu의 것을 쓴다.
        let (_, call) = install(POLICY, &[]);
        assert!(call.unwrap().ends_with("-- nodejs=18.19.1+dfsg-6ubuntu5"));
    }

    #[test]
    fn does_not_substitute_another_repository() {
        let (reply, call) = install(POLICY, &[("https://example.com/x", "stable")]);
        assert_eq!(code(reply), ErrorCode::NotFound);
        assert_eq!(call, None);
        let (reply, _) = install("nodejs:\n  Installed: (none)\n  Candidate: (none)\n  Version table:\n", &[]);
        assert_eq!(code(reply), ErrorCode::NotFound);
    }

    #[test]
    fn prefers_the_version_apt_would_choose() {
        let policy = "x:\n  Installed: (none)\n  Candidate: 1.0\n  Version table:\n     2.0~bpo 100\n        \
                      100 http://archive.ubuntu.com/ubuntu noble/main amd64 Packages\n     1.0 500\n        \
                      500 http://archive.ubuntu.com/ubuntu noble/main amd64 Packages\n";
        assert!(install(policy, &[]).1.unwrap().ends_with("nodejs=1.0"));
    }

    /// 앞선 설치가 끊긴 PC. `broken`이면 필요한 패키지도 빠져 있다. 부른 명령과 답을 돌려준다.
    fn install_after_interruption(broken: bool, full: bool) -> (Reply, Vec<String>) {
        let root = Root::new();
        let state = Mutex::new((true, broken, false));
        let runner = script(|call| {
            let mut state = state.lock().unwrap();
            let (interrupted, broken, installed) = &mut *state;
            if call.starts_with("Dpkg ") {
                if full {
                    return failed("dpkg: error: failed to write status: No space left on device");
                }
                *interrupted = false;
            } else if call.starts_with("AptGet install") {
                if *interrupted {
                    return failed("E: dpkg was interrupted, you must manually run 'dpkg --configure -a' to correct the problem.");
                }
                if call.ends_with("--fix-broken") {
                    *broken = false;
                } else if *broken {
                    return failed("E: Unmet dependencies. Try 'apt --fix-broken install' with no packages (or specify a solution).");
                } else {
                    *installed = call.contains("--no-download");
                }
            }
            Ok(match call {
                _ if call.contains("Status-Eflag") => "ok\tgit\nreinstreq\tlibc6:amd64\n".into(),
                _ if call.starts_with("DpkgQuery") && *installed => "installed\n".into(),
                _ if call.starts_with("AptCache") => POLICY.into(),
                _ => String::new(),
            })
        });
        let reply = Helper::new(&runner, root.paths()).handle(&Op::InstallApt { name: "nodejs".into(), from: vec![] });
        let mut calls = runner.calls.into_inner().unwrap();
        calls.retain(|c| c.starts_with("Dpkg ") || c.starts_with("AptGet install"));
        (reply, calls)
    }

    #[test]
    fn finishes_an_interrupted_install_first() {
        let (reply, calls) = install_after_interruption(false, false);
        assert_eq!(reply, Reply::done());
        assert!(calls[0].contains("--download-only"), "{calls:?}");
        assert_eq!(calls[1], "Dpkg --force-confdef --force-confold --configure -a");
        assert!(calls[3].contains("--no-download") && calls[3].ends_with("--reinstall -- libc6:amd64"), "{calls:?}");
        assert!(calls.last().unwrap().ends_with("-- nodejs=18.19.1+dfsg-6ubuntu5"), "{calls:?}");
    }

    #[test]
    fn fetches_what_an_interrupted_install_was_missing() {
        let (reply, calls) = install_after_interruption(true, false);
        assert_eq!(reply, Reply::done());
        assert!(calls[4].ends_with("--fix-broken") && calls[4].contains("--no-remove"), "{calls:?}");
    }

    #[test]
    fn tells_why_an_interrupted_install_cannot_be_finished() {
        let (reply, _) = install_after_interruption(false, true);
        assert_eq!(code(reply), ErrorCode::NoSpace);
    }

    /// VS Code처럼 설치하면서 자기 저장소를 등록하는 프로그램
    #[test]
    fn removes_its_own_file_when_a_program_registers_the_same_repository() {
        let root = Root::new();
        let conflict = root.0.join("etc/apt/sources.list.d/microsoft.sources");
        let ours = root.0.join("etc/apt/sources.list.d/vscode.sources");
        let runner = script(|call| {
            if call.contains("--no-download") {
                fs::write(&conflict, "").unwrap();
            }
            match call {
                "AptGet indextargets" if conflict.exists() && ours.exists() => failed("E: Conflicting values set for option Signed-By"),
                _ if call.starts_with("DpkgQuery") && conflict.exists() => Ok("installed\n".into()),
                _ if call.starts_with("AptCache") => Ok(POLICY.into()),
                _ => Ok(String::new()),
            }
        });
        let mut helper = Helper::new(&runner, root.paths());
        helper.handle(&Op::AddSource { repository: repository(|_| {}) });
        // 원인이 아닌 파일은 남긴다.
        helper.handle(&Op::AddSource {
            repository: repository(|v| {
                v["id"] = json!("apt:other");
                v["uris"] = json!(["https://example.com/other"]);
            }),
        });
        let reply = helper.handle(&Op::InstallApt { name: "nodejs".into(), from: vec![] });
        assert!(matches!(&reply, Reply::Done { removed, .. } if removed.len() == 1), "{reply:?}");
        assert_eq!(root.files(), ["microsoft.sources", "other.sources"]);
    }

    #[test]
    fn gives_up_when_another_install_never_ends() {
        let root = Root::new();
        let runner = script(|_| failed("E: Could not get lock /var/lib/apt/lists/lock"));
        let mut helper = Helper::new(&runner, root.paths());
        helper.lock_wait = Duration::ZERO;
        assert_eq!(code(helper.handle(&Op::UpdateIndex)), ErrorCode::PkgLocked);
    }

    /// 받는 동안 정한 함수가 파일을 만들고 답한다. 받은 한도를 적어 둔다.
    struct Downloads<F> {
        answer: F,
        limits: Mutex<Vec<u64>>,
    }

    impl<F: Fn(usize) -> Result<String, RunError> + Sync> Runner for Downloads<F> {
        fn run(&self, program: Program, args: &[&str]) -> Result<String, RunError> {
            assert!(!args.contains(&"--no-download"), "받지 못했는데 설치함");
            Ok(if program == Program::AptCache { POLICY.into() } else { String::new() })
        }

        fn fetch(&self, _: Program, _: &[&str], _: &dyn Fn() -> u64, limit: Duration) -> Result<String, RunError> {
            let mut limits = self.limits.lock().unwrap();
            limits.push(limit.as_secs());
            (self.answer)(limits.len())
        }
    }

    #[test]
    fn does_not_wait_long_again_while_the_internet_is_blocked() {
        let root = Root::new();
        let partial = root.0.join(ARCHIVES).join("partial");
        fs::create_dir_all(&partial).unwrap();
        fs::write(partial.join("before.deb"), "x").unwrap();
        let stalled = Err(RunError::Stalled(STALL));
        let runner = Downloads {
            answer: |count| match count {
                // 받다가 막힘
                1 => {
                    fs::write(partial.join("half.deb"), "half").unwrap();
                    stalled.clone()
                }
                // 막힌 뒤에 받은 것 없이 끝나면 풀린 것은 아니다.
                2 => failed("E: Unable to fetch some archives"),
                3 => {
                    fs::write(partial.join("../whole.deb"), "whole").unwrap();
                    failed("E: Unable to fetch some archives")
                }
                _ => stalled.clone(),
            },
            limits: Mutex::default(),
        };
        let mut helper = Helper::new(&runner, root.paths());
        for _ in 0..5 {
            let reply = helper.handle(&Op::InstallApt { name: "nodejs".into(), from: vec![] });
            assert_eq!(code(reply), ErrorCode::Network);
        }
        assert_eq!(*runner.limits.lock().unwrap(), [60, 15, 15, 60, 15]);
        // 앱이 받다가 만 것만 지운다.
        assert_eq!(names(&partial), ["before.deb"]);
    }

    #[test]
    fn unknown_operations_cannot_be_expressed() {
        assert!(serde_json::from_str::<Op>(r#"{"op":"run","command":"id"}"#).is_err());
        let op = Op::InstallApt { name: "git".into(), from: vec![] };
        assert_eq!(serde_json::to_string(&op).unwrap(), r#"{"op":"install-apt","name":"git","from":[]}"#);
    }
}
