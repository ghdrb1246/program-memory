//! snap과 flatpak 앱 설치. 모든 사용자가 쓰는 것은 도우미가, 사용자 것은 앱 본체가 부른다.

use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

use base64::{Engine, engine::general_purpose::STANDARD};

use super::reason::{failure, rejected};
use crate::{
    ApiError, ErrorCode,
    model::{Repository, RepositorySource, Scope},
    platform::ubuntu::{Paths, flatpak, snap},
    profile::check,
    runner::{Program, Runner},
};

pub fn install_snap(runner: &dyn Runner, name: &str, channel: &str, classic: bool) -> Result<(), ApiError> {
    check::snap(name, channel).map_err(rejected)?;
    let installed = || snap::look_up(runner).map(|state| state.contains(name)).map_err(failure);
    if installed()? {
        return Ok(());
    }
    let channel = format!("--channel={channel}");
    let mut args = vec!["install", &channel];
    if classic {
        args.push("--classic");
    }
    args.push(name);
    runner.change(Program::Snap, &args).map_err(failure)?;
    confirm(installed()?)
}

/// 이미 있으면 `false`. 같은 이름으로 다른 주소가 있으면 바꾸지 않고 실패한다.
pub fn add_remote(runner: &dyn Runner, paths: &Paths, repository: &Repository, scope: Scope) -> Result<bool, ApiError> {
    check::repository(repository).map_err(rejected)?;
    let RepositorySource::Flatpak { remote, url, signing_key } = &repository.source else {
        return Err(rejected("flatpak 저장소가 아님"));
    };
    let source_rejected = |why: String| ApiError::new(ErrorCode::SourceRejected).detail(why);
    let id = format!("flatpak:{}/{remote}", scope.as_str());
    if let Some(current) = flatpak::look_up(runner, paths).map_err(failure)?.remotes.get(&id) {
        return if current == url { Ok(false) } else { Err(source_rejected(format!("{remote}: 다른 주소({current})로 있음"))) };
    }
    let key = signing_key.as_ref().and_then(|key| STANDARD.decode(key).ok());
    let key = key.ok_or_else(|| source_rejected("서명 키를 읽을 수 없음".into()))?;
    let file = KeyFile::create(&key).map_err(|e| source_rejected(e.to_string()))?;
    let import = format!("--gpg-import={}", file.0.display());
    let args = ["remote-add", flag(scope), &import, "--", remote, url];
    runner.change(Program::Flatpak, &args).map_err(|e| source_rejected(e.to_string()))?;
    Ok(true)
}

#[derive(Clone, Copy)]
pub struct Flatpak<'a> {
    pub name: &'a str,
    pub branch: &'a str,
    pub remote: &'a str,
    pub scope: Scope,
}

pub fn install_flatpak(runner: &dyn Runner, paths: &Paths, app: Flatpak) -> Result<(), ApiError> {
    let Flatpak { name, branch, remote, scope } = app;
    check::flatpak(name, branch).and_then(|()| check::remote(remote)).map_err(rejected)?;
    let id = flatpak::app_id(scope, name, branch);
    let installed = || flatpak::look_up(runner, paths).map(|state| state.apps.contains(&id)).map_err(failure);
    if installed()? {
        return Ok(());
    }
    // 가운데 빈 칸은 이 PC의 CPU 종류라는 뜻이다.
    let target = format!("app/{name}//{branch}");
    let args = ["install", flag(scope), "--noninteractive", "--", remote, &target];
    runner.change(Program::Flatpak, &args).map_err(failure)?;
    confirm(installed()?)
}

fn flag(scope: Scope) -> &'static str {
    match scope {
        Scope::System => "--system",
        Scope::User => "--user",
    }
}

fn confirm(installed: bool) -> Result<(), ApiError> {
    let error = || ApiError::new(ErrorCode::InstallFailed).detail("설치한 뒤에도 목록에 없음");
    installed.then_some(()).ok_or_else(error)
}

/// flatpak에 넘길 서명 키. 버려지면 지워진다.
struct KeyFile(PathBuf);

impl KeyFile {
    fn create(key: &[u8]) -> io::Result<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!("program-memory-{}-{number}.gpg", std::process::id()));
        // 다른 사용자가 미리 만들어 둔 파일이나 링크에는 쓰지 않는다.
        let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
        let created = Self(path);
        file.write_all(key)?;
        Ok(created)
    }
}

impl Drop for KeyFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;
    use crate::runner::RunError;

    /// 바꾸는 명령은 적어 두고, 읽는 명령에는 `lists`로 답한다. 바꾼 뒤에는 `after`로 답한다.
    struct Fake {
        lists: [&'static str; 2],
        after: [&'static str; 2],
        changes: Mutex<Vec<String>>,
    }

    impl Fake {
        fn new(lists: [&'static str; 2], after: [&'static str; 2]) -> Self {
            Self { lists, after, changes: Mutex::default() }
        }

        fn changes(self) -> Vec<String> {
            self.changes.into_inner().unwrap()
        }
    }

    impl Runner for Fake {
        fn run(&self, _: Program, args: &[&str]) -> Result<String, RunError> {
            let lists = if self.changes.lock().unwrap().is_empty() { self.lists } else { self.after };
            Ok(lists[usize::from(args[0] == "remotes")].into())
        }

        fn change(&self, _: Program, args: &[&str]) -> Result<String, RunError> {
            if let Some(path) = args.iter().find_map(|a| a.strip_prefix("--gpg-import=")) {
                assert_eq!(fs::read(path).unwrap(), b"key");
            }
            self.changes.lock().unwrap().push(args.iter().filter(|a| !a.contains("gpg")).copied().collect::<Vec<_>>().join(" "));
            Ok(String::new())
        }
    }

    const SNAPS: &str = "Name Version Rev Tracking Publisher Notes\ncode 1 1 latest/stable x classic\n";

    #[test]
    fn installs_a_snap_from_its_channel() {
        let runner = Fake::new(["", ""], [SNAPS, ""]);
        install_snap(&runner, "code", "latest/stable", true).unwrap();
        assert_eq!(runner.changes(), ["install --channel=latest/stable --classic code"]);
        // 이미 있으면 건드리지 않는다.
        let runner = Fake::new([SNAPS, ""], [SNAPS, ""]);
        install_snap(&runner, "code", "latest/edge", false).unwrap();
        assert!(runner.changes().is_empty());
    }

    #[test]
    fn done_means_it_is_really_there() {
        let runner = Fake::new(["", ""], ["", ""]);
        assert_eq!(install_snap(&runner, "code", "latest/stable", false).unwrap_err().code, ErrorCode::InstallFailed);
    }

    fn paths() -> Paths {
        Paths { root: "/nonexistent".into(), home: None }
    }

    fn flathub(scope: &str) -> Repository {
        serde_json::from_value(json!({ "id": format!("flatpak:{scope}/flathub"), "kind": "flatpak", "label": "flathub",
            "remote": "flathub", "url": "https://dl.flathub.org/repo/", "signingKey": STANDARD.encode("key") }))
        .unwrap()
    }

    #[test]
    fn adds_a_remote_only_when_it_is_missing() {
        let runner = Fake::new(["", ""], ["", ""]);
        assert!(add_remote(&runner, &paths(), &flathub("user"), Scope::User).unwrap());
        assert_eq!(runner.changes(), ["remote-add --user -- flathub https://dl.flathub.org/repo/"]);
        let runner = Fake::new(["", "flathub\thttps://dl.flathub.org/repo/\tsystem\n"], ["", ""]);
        assert!(!add_remote(&runner, &paths(), &flathub("system"), Scope::System).unwrap());
        assert!(runner.changes().is_empty());
        let runner = Fake::new(["", "flathub\thttps://example.com/\tsystem\n"], ["", ""]);
        let error = add_remote(&runner, &paths(), &flathub("system"), Scope::System).unwrap_err();
        assert_eq!(error.code, ErrorCode::SourceRejected);
        assert!(runner.changes().is_empty());
    }

    #[test]
    fn installs_a_flatpak_from_its_remote() {
        let runner = Fake::new(["", ""], ["org.gimp.GIMP\tstable\tuser\n", ""]);
        let app = Flatpak { name: "org.gimp.GIMP", branch: "stable", remote: "flathub", scope: Scope::User };
        install_flatpak(&runner, &paths(), app).unwrap();
        assert_eq!(runner.changes(), ["install --user --noninteractive -- flathub app/org.gimp.GIMP//stable"]);
    }

    #[test]
    fn refuses_names_that_look_like_options() {
        let runner = Fake::new(["", ""], ["", ""]);
        for (name, channel) in [("--dangerous", "stable"), ("code", "--devmode"), ("a b", "stable"), ("x", "a b")] {
            assert_eq!(install_snap(&runner, name, channel, false).unwrap_err().code, ErrorCode::Internal);
        }
        for (name, branch, remote) in [("-x.y.z", "stable", "a"), ("org.x.App", "-x", "a"), ("org.x.App", "stable", "--system")] {
            let app = Flatpak { name, branch, remote, scope: Scope::System };
            assert_eq!(install_flatpak(&runner, &paths(), app).unwrap_err().code, ErrorCode::Internal);
        }
        assert!(runner.changes().is_empty());
    }
}
