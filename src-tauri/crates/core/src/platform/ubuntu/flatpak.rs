//! flatpak 앱과 그 앱을 받은 원격 저장소. 시스템 범위와 사용자 범위를 구분한다.

use std::{
    collections::{HashMap, HashSet},
    fs,
};

use base64::{Engine, engine::general_purpose::STANDARD};

use super::{Paths, keys};
use crate::{
    model::{Package, PackageDetail, Repository, RepositoryKind, RepositorySource, Scope},
    profile::check,
    runner::{Program, RunError, Runner},
};

#[derive(Debug, Default)]
pub struct FlatpakScan {
    pub packages: Vec<Package>,
    pub repositories: Vec<Repository>,
    /// 원격 저장소 없이 파일로 설치한 것
    pub local: Vec<String>,
}

pub fn scan(runner: &dyn Runner, paths: &Paths) -> Result<FlatpakScan, RunError> {
    let apps = runner.run(
        Program::Flatpak,
        &["list", "--app", "--columns=application,name,branch,origin,installation,version"],
    )?;
    if apps.trim().is_empty() {
        return Ok(FlatpakScan::default());
    }
    let remotes = runner.run(Program::Flatpak, &["remotes", "--columns=name,url,options"])?;
    Ok(parse(&apps, &parse_remotes(&remotes, paths)))
}

#[derive(Debug, Default)]
pub struct State {
    /// 설치된 앱의 ID. 프로필의 것과 같은 모양이다.
    pub apps: HashSet<String>,
    /// 추가되어 있는 원격 저장소의 ID와 주소
    pub remotes: HashMap<String, String>,
}

pub fn look_up(runner: &dyn Runner, paths: &Paths) -> Result<State, RunError> {
    let apps = runner.run(Program::Flatpak, &["list", "--app", "--columns=application,branch,installation"])?;
    let remotes = runner.run(Program::Flatpak, &["remotes", "--columns=name,url,options"])?;
    Ok(State {
        apps: apps.lines().filter_map(installed_id).collect(),
        remotes: parse_remotes(&remotes, paths)
            .into_iter()
            .filter_map(|r| match r.source {
                RepositorySource::Flatpak { url, .. } => Some((r.id, url)),
                RepositorySource::Apt { .. } => None,
            })
            .collect(),
    })
}

fn installed_id(line: &str) -> Option<String> {
    let fields: Vec<_> = line.split('\t').map(str::trim).collect();
    let [app, branch, installation] = fields[..] else { return None };
    let scope = if installation == "user" { Scope::User } else { Scope::System };
    Some(app_id(scope, app, branch))
}

pub fn app_id(scope: Scope, app: &str, branch: &str) -> String {
    format!("flatpak:{}/{app}/{branch}", scope.as_str())
}

fn parse_remotes(output: &str, paths: &Paths) -> Vec<Repository> {
    let mut remotes = Vec::new();
    for line in output.lines() {
        let fields: Vec<_> = line.split('\t').map(str::trim).collect();
        let [name, url, options] = fields[..] else { continue };
        let scope = if options.split(',').any(|o| o == "user") { Scope::User } else { Scope::System };
        // 아이디와 암호가 든 주소, 파일이나 OCI 저장소는 복원할 수 없다.
        if !(url.starts_with("https://") || url.starts_with("http://")) || url.contains('@') {
            continue;
        }
        remotes.push(Repository {
            id: format!("flatpak:{}/{name}", scope.as_str()),
            kind: RepositoryKind::Flatpak,
            label: name.into(),
            source: RepositorySource::Flatpak {
                remote: name.into(),
                url: url.into(),
                signing_key: remote_key(name, scope, paths),
            },
        });
    }
    remotes
}

fn remote_key(remote: &str, scope: Scope, paths: &Paths) -> Option<String> {
    let base = match scope {
        Scope::System => paths.root.join("var/lib/flatpak"),
        Scope::User => paths.home.as_ref()?.join(".local/share/flatpak"),
    };
    let file = fs::read(base.join(format!("repo/{remote}.trustedkeys.gpg"))).ok()?;
    Some(STANDARD.encode(keys::decode(&file)?))
}

fn parse(apps: &str, remotes: &[Repository]) -> FlatpakScan {
    let mut scan = FlatpakScan::default();
    for line in apps.lines() {
        let fields: Vec<_> = line.split('\t').map(str::trim).collect();
        let [app, name, branch, origin, installation, ref rest @ ..] = fields[..] else { continue };
        let name = check::clean(name);
        let label = if name.is_empty() { app } else { &name };
        let scope = if installation == "user" { Scope::User } else { Scope::System };
        let repository = format!("flatpak:{}/{origin}", scope.as_str());
        let Some(remote) = remotes.iter().find(|r| r.id == repository) else {
            scan.local.push(label.into());
            continue;
        };
        if !scan.repositories.contains(remote) {
            scan.repositories.push(remote.clone());
        }
        scan.packages.push(Package {
            id: app_id(scope, app, branch),
            manager: "flatpak".into(),
            name: app.into(),
            label: label.into(),
            category: None,
            version: rest.first().filter(|v| !v.is_empty()).map(ToString::to_string),
            repository: Some(repository),
            detail: Some(PackageDetail::Flatpak { branch: branch.into(), scope }),
        });
    }
    scan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_ids_match_the_profile() {
        let id = |line| installed_id(line).unwrap();
        assert_eq!(id("org.gimp.GIMP\tstable\tsystem"), "flatpak:system/org.gimp.GIMP/stable");
        assert_eq!(id("md.obsidian.Obsidian\tstable\tuser"), "flatpak:user/md.obsidian.Obsidian/stable");
    }

    const REMOTES: &str = "\
flathub\thttps://dl.flathub.org/repo/\tsystem
flathub\thttps://dl.flathub.org/repo/\tuser
beta\thttps://dl.flathub.org/beta-repo/\tsystem
private\thttps://me:pw@repo.example.com/\tuser
";
    const APPS: &str = "\
org.gimp.GIMP\tGNU Image Manipulation Program\tstable\tflathub\tsystem\t3.0.4
md.obsidian.Obsidian\tObsidian\tstable\tflathub\tuser\t1.8
org.example.Local\tLocal\tmaster\tlocal-origin\tuser\t
org.example.Private\tPrivate\tstable\tprivate\tuser\t
";

    #[test]
    fn keeps_scope_and_used_remotes() {
        let paths = Paths { root: "/nonexistent".into(), home: None };
        let scan = parse(APPS, &parse_remotes(REMOTES, &paths));
        let ids: Vec<_> = scan.packages.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            ["flatpak:system/org.gimp.GIMP/stable", "flatpak:user/md.obsidian.Obsidian/stable"]
        );
        let remotes: Vec<_> = scan.repositories.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(remotes, ["flatpak:system/flathub", "flatpak:user/flathub"]);
        assert_eq!(scan.local, ["Local", "Private"]);
    }
}
