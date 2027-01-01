//! apt로 직접 설치한 패키지.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::{Paths, baseline::{Baseline, Edition}, installer, sources};
use crate::{
    ApiError, ErrorCode,
    model::{Package, Repository, RepositoryKind, RepositorySource, Source},
    profile::check,
    runner::{Program, RunError, Runner},
};

const DPKG_FORMAT: &str =
    "-f=${Package}\t${Architecture}\t${Version}\t${Section}\t${Priority}\t${db:Status-Status}\n";

const NEEDS_FORMAT: &str = "-f=${Package}\t${Pre-Depends}, ${Depends}, ${Recommends}\n";

/// 저장소 목록을 받았는지 확인할 때 함께 묻는 패키지. 모든 Ubuntu에 있다.
const SENTINEL: &str = "dpkg";

#[derive(Debug, Default)]
pub struct AptScan {
    pub packages: Vec<AptPackage>,
    /// 고른 패키지가 쓰는, 추가한 저장소
    pub repositories: Vec<Repository>,
    /// apt로 다시 설치할 수 없는 것 (.deb 파일로 설치, 암호가 든 저장소)
    pub local_debs: Vec<String>,
    pub warnings: Vec<ApiError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AptPackage {
    pub package: Package,
    pub source: Source,
    pub repository_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub uri: String,
    /// 예: "noble", "stable"
    pub suite: String,
}

#[derive(Debug)]
struct Installed {
    version: String,
    section: String,
    priority: String,
}

pub fn scan(runner: &dyn Runner, paths: &Paths, os_version: &str) -> Result<AptScan, RunError> {
    let manual = runner.run(Program::AptMark, &["showmanual"])?;
    let installed = parse_dpkg(&runner.run(Program::DpkgQuery, &["-W", DPKG_FORMAT])?);
    let mut warnings = Vec::new();

    let edition = Edition::detect(|name| installed.contains_key(name));
    let baseline = match Baseline::for_version(os_version, edition) {
        Some(baseline) => baseline,
        None => {
            warnings.push(ApiError::new(ErrorCode::BaselineMissing).param("version", os_version));
            guess_baseline(runner, &installed)?
        }
    };

    let mut names: Vec<&str> = manual
        .lines()
        .map(str::trim)
        .filter(|name| installed.contains_key(*name) && !baseline.contains(bare_name(name)))
        // 복원하는 PC에는 이 앱이 이미 있다.
        .filter(|name| !installer::OWN_PACKAGES.contains(name))
        .collect();
    names.sort_unstable();
    names.dedup();
    let entries = sources::read(paths);
    let replaced = replaced_defaults(runner, &installed, &names, &entries)?;
    names.extend(replaced.iter().map(String::as_str));
    names.sort_unstable();
    if names.is_empty() {
        return Ok(AptScan { warnings, ..Default::default() });
    }

    let mut args = vec!["policy", SENTINEL];
    args.extend(&names);
    let mut origins = parse_policy(&runner.run(Program::AptCache, &args)?);
    let lists_missing = origins.get(SENTINEL).is_none_or(Vec::is_empty);
    if lists_missing {
        warnings.push(ApiError::new(ErrorCode::AptListsMissing));
    }

    let mut scan = AptScan { warnings, ..Default::default() };
    let mut repositories = Repositories::new(entries);
    for name in names {
        let origins = origins.remove(name).unwrap_or_default();
        if origins.is_empty() && !lists_missing {
            scan.local_debs.push(name.to_string());
            continue;
        }
        let Ok(repository) = repositories.find(&origins, paths) else {
            scan.local_debs.push(name.to_string());
            continue;
        };
        let info = &installed[name];
        scan.packages.push(AptPackage {
            package: Package {
                id: format!("apt:{name}"),
                manager: "apt".into(),
                name: name.to_string(),
                label: name.to_string(),
                category: Some(info.section.clone()).filter(|s| !s.is_empty()),
                version: Some(info.version.clone()),
                repository: repository.as_ref().map(|r| r.id.clone()),
                detail: None,
            },
            source: match repository.as_ref().map(|r| r.kind) {
                None => Source::Apt,
                Some(RepositoryKind::Ppa) => Source::AptPpa,
                Some(_) => Source::AptExternal,
            },
            repository_label: repository.map(|r| r.label),
        });
    }
    scan.warnings.extend(repositories.warnings);
    scan.repositories = repositories.used.into_iter().map(|(_, repository)| repository).collect();
    Ok(scan)
}

/// 처음부터 있던 패키지를 추가한 저장소의 판으로 바꾼 것. apt는 이런 것을 "자동 설치됨"으로 남겨 둔다.
/// `chosen`은 이미 고른 이름이다.
fn replaced_defaults(
    runner: &dyn Runner,
    installed: &HashMap<String, Installed>,
    chosen: &[&str],
    entries: &[sources::Entry],
) -> Result<Vec<String>, RunError> {
    if entries.iter().all(sources::Entry::is_ubuntu) {
        return Ok(vec![]);
    }
    let mut args = vec!["policy"];
    args.extend(installed.keys().filter(|name| !name.contains(':') && !installer::OWN_PACKAGES.contains(&name.as_str())).map(String::as_str));
    let is_added = |origin: &Origin| entries.iter().find(|e| e.serves(origin)).is_some_and(|e| !e.is_ubuntu());
    let mut added: Vec<String> = parse_policy(&runner.run(Program::AptCache, &args)?)
        .into_iter()
        .filter(|(_, origins)| !origins.is_empty() && origins.iter().all(is_added))
        .map(|(name, _)| name)
        .collect();
    added.sort_unstable();
    if added.iter().all(|name| chosen.contains(&name.as_str())) {
        return Ok(vec![]);
    }

    let mut args = vec!["--show", NEEDS_FORMAT];
    args.extend(added.iter().map(String::as_str));
    let output = runner.run(Program::DpkgQuery, &args)?;
    let needs = parse_needs(&output);
    let followers: HashMap<&str, HashSet<&str>> = added.iter().map(|name| (name.as_str(), reach(&needs, name))).collect();
    // 추가한 저장소의 다른 패키지가 필요로 해서 따라온 것은 뺀다. 서로 필요로 하면 이름이 앞선 하나를 남긴다.
    let came_along = |name: &str| {
        followers.iter().any(|(&other, reached)| {
            other != name
                && reached.contains(name)
                && (chosen.contains(&other) || !followers[name].contains(other) || other < name)
        })
    };
    Ok(added.iter().filter(|name| !chosen.contains(&name.as_str()) && !came_along(name)).cloned().collect())
}

/// 패키지마다 필요로 하는 이름
fn parse_needs(output: &str) -> HashMap<&str, HashSet<&str>> {
    let mut needs: HashMap<&str, HashSet<&str>> = HashMap::new();
    for (name, list) in output.lines().filter_map(|line| line.split_once('\t')) {
        // "libc6 (>= 2.38), perl:any | perl5"
        let names = list.split([',', '|']).filter_map(|item| item.trim().split([' ', '(', ':']).next());
        needs.entry(name).or_default().extend(names.filter(|name| !name.is_empty()));
    }
    needs
}

/// 이 패키지를 따라 들어오는 모든 패키지
fn reach<'a>(needs: &HashMap<&'a str, HashSet<&'a str>>, name: &str) -> HashSet<&'a str> {
    let mut seen = HashSet::new();
    let mut next: Vec<&str> = vec![name];
    while let Some(name) = next.pop() {
        for need in needs.get(name).into_iter().flatten() {
            if needs.contains_key(need) && seen.insert(*need) {
                next.push(need);
            }
        }
    }
    seen
}

/// 복원할 패키지 가운데 이 PC에 있는 것과 받을 수 있는 것
#[derive(Debug, Default)]
pub struct State {
    pub installed: HashSet<String>,
    pub available: HashSet<String>,
    /// 이 PC에 있는 것보다 높은 판과, 그 판을 받을 수 있는 저장소
    pub newer: HashMap<String, Vec<Origin>>,
}

pub fn look_up(runner: &dyn Runner, names: &[&str]) -> Result<State, RunError> {
    let installed = parse_dpkg(&runner.run(Program::DpkgQuery, &["-W", DPKG_FORMAT])?);
    // 이름을 하나도 주지 않으면 저장소 전체를 출력한다.
    let mut args = vec!["policy", SENTINEL];
    args.extend(names);
    let output = runner.run(Program::AptCache, &args)?;
    let available: HashSet<_> =
        parse_policy(&output).into_iter().filter(|(_, origins)| !origins.is_empty()).map(|(name, _)| name).collect();
    let newer = split_policy(&output)
        .filter(|(name, _)| installed.contains_key(*name))
        .filter_map(|(name, text)| {
            let mut versions = parse_versions(text);
            let candidate = versions.iter().position(|v| v.candidate)?;
            let is_newer = versions.iter().position(|v| v.installed).is_none_or(|installed| candidate < installed);
            is_newer.then(|| (name.to_string(), versions.swap_remove(candidate).origins))
        })
        .collect();
    Ok(State { installed: installed.into_keys().collect(), available, newer })
}

/// 패키지가 온 저장소를 찾고, 쓰인 저장소만 모은다.
struct Repositories {
    entries: Vec<sources::Entry>,
    /// (`entries`의 순번, 저장소)
    used: Vec<(usize, Repository)>,
    warnings: Vec<ApiError>,
}

/// 저장소를 프로필에 담을 수 없음
struct Unrecordable;

impl Repositories {
    fn new(entries: Vec<sources::Entry>) -> Self {
        Self { entries, used: Vec::new(), warnings: Vec::new() }
    }

    /// Ubuntu 기본 저장소에서도 받을 수 있으면 `None`
    fn find(&mut self, origins: &[Origin], paths: &Paths) -> Result<Option<Repository>, Unrecordable> {
        let mut added = None;
        for origin in origins {
            match self.entries.iter().position(|entry| entry.serves(origin)) {
                Some(index) if !self.entries[index].is_ubuntu() => added = added.or(Some(index)),
                _ => return Ok(None),
            }
        }
        let Some(index) = added else { return Ok(None) };
        let entry = &self.entries[index];
        if entry.has_credentials() {
            self.warn(ErrorCode::RepositoryHasCredentials, &entry.host());
            return Err(Unrecordable);
        }
        if let Some((_, repository)) = self.used.iter().find(|(i, _)| *i == index) {
            return Ok(Some(repository.clone()));
        }
        let mut repository = entry.to_repository(paths);
        if check::repository(&repository).is_err() {
            self.warn(ErrorCode::RepositoryNotSupported, &repository.label);
            return Err(Unrecordable);
        }
        // 파일 하나에 저장소가 여러 개면 ID가 겹친다.
        let base = repository.id.clone();
        let mut number = 2;
        while self.used.iter().any(|(_, r)| r.id == repository.id) {
            repository.id = format!("{base}-{number}");
            number += 1;
        }
        if matches!(repository.source, RepositorySource::Apt { signing_key: None, .. }) {
            self.warn(ErrorCode::RepositoryKeyMissing, &repository.label);
        }
        self.used.push((index, repository.clone()));
        Ok(Some(repository))
    }

    fn warn(&mut self, code: ErrorCode, repository: &str) {
        let warning = ApiError::new(code).param("repository", repository);
        if !self.warnings.contains(&warning) {
            self.warnings.push(warning);
        }
    }
}

/// `apt-mark`는 다른 아키텍처의 패키지를 "wine32:i386"처럼 적는다.
fn bare_name(name: &str) -> &str {
    name.split(':').next().unwrap_or(name)
}

fn parse_dpkg(output: &str) -> HashMap<String, Installed> {
    let mut packages = HashMap::new();
    for line in output.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let [name, arch, version, section, priority, "installed"] = fields[..] else { continue };
        let info = || Installed {
            version: version.into(),
            // "universe/web" → "web"
            section: section.rsplit('/').next().unwrap_or_default().into(),
            priority: priority.into(),
        };
        packages.insert(format!("{name}:{arch}"), info());
        packages.entry(name.to_string()).or_insert_with(info);
    }
    packages
}

/// 목록이 없는 버전에서는 Ubuntu 기본 묶음이 끌어오는 패키지를 기본 설치분으로 본다.
fn guess_baseline(
    runner: &dyn Runner,
    installed: &HashMap<String, Installed>,
) -> Result<Baseline, RunError> {
    let mut names: HashSet<String> = installed
        .iter()
        .filter(|(_, info)| matches!(info.priority.as_str(), "required" | "important" | "standard"))
        .map(|(name, _)| name.clone())
        .collect();
    let bundles: Vec<_> = [
        "ubuntu-desktop",
        "ubuntu-desktop-minimal",
        "ubuntu-minimal",
        "ubuntu-server",
        "ubuntu-server-minimal",
        "ubuntu-standard",
    ]
    .into_iter()
    .filter(|name| installed.contains_key(*name))
    .collect();
    if !bundles.is_empty() {
        let mut args = vec!["depends", "--recurse", "--installed", "--no-suggests"];
        args.extend(bundles);
        let output = runner.run(Program::AptCache, &args)?;
        // 들여쓰지 않은 줄이 패키지 이름이다.
        let packages = output.lines().filter(|l| !l.starts_with([' ', '<', '|']));
        names.extend(packages.map(|l| l.trim().to_string()));
    }
    Ok(Baseline::from_names(names))
}

/// 여러 패키지를 물은 `apt-cache policy` 출력을 패키지마다 나눈다.
fn split_policy(output: &str) -> impl Iterator<Item = (&str, &str)> {
    let starts: Vec<_> = output
        .split_inclusive('\n')
        .scan(0, |end, line| {
            let start = *end;
            *end += line.len();
            Some((start, line))
        })
        .filter(|(_, line)| !line.starts_with(' '))
        .map(|(start, _)| start)
        .chain([output.len()])
        .collect();
    (1..starts.len()).filter_map(move |i| {
        let (head, body) = output[starts[i - 1]..starts[i]].split_once('\n')?;
        Some((head.strip_suffix(':')?, body))
    })
}

/// `apt-cache policy` 출력에서 패키지마다 받을 수 있는 저장소를 뽑는다.
/// 설치된 버전의 저장소를 쓰고, 없으면 다른 버전의 저장소를 쓴다.
fn parse_policy(output: &str) -> HashMap<String, Vec<Origin>> {
    let mut result = HashMap::new();
    let mut current: Option<(String, Vec<Origin>, Vec<Origin>)> = None;
    let mut in_installed_version = false;

    let mut finish = |entry: Option<(String, Vec<Origin>, Vec<Origin>)>| {
        if let Some((name, installed, others)) = entry {
            result.insert(name, if installed.is_empty() { others } else { installed });
        }
    };

    for line in output.lines() {
        if !line.starts_with(' ') {
            finish(current.take());
            current = line.strip_suffix(':').map(|name| (name.to_string(), vec![], vec![]));
            continue;
        }
        let Some((_, installed, others)) = current.as_mut() else { continue };
        if line.starts_with(" *** ") {
            in_installed_version = true;
        } else if line.starts_with("     ") && !line.starts_with("      ") {
            in_installed_version = false;
        } else if let Some(origin) = parse_origin(line) {
            let list = if in_installed_version { installed } else { others };
            if !list.contains(&origin) {
                list.push(origin);
            }
        }
    }
    finish(current.take());
    result
}

/// 저장소에서 받을 수 있는 버전 하나
#[derive(Debug, PartialEq, Eq)]
pub struct Available {
    pub version: String,
    /// apt가 고른 버전인지
    pub candidate: bool,
    pub installed: bool,
    pub origins: Vec<Origin>,
}

/// `apt-cache policy <이름>` 출력의 버전 목록. 높은 버전부터 나온다.
pub fn parse_versions(output: &str) -> Vec<Available> {
    let mut candidate = "";
    let mut versions: Vec<Available> = Vec::new();
    for line in output.lines() {
        if let Some(version) = line.strip_prefix("  Candidate: ") {
            candidate = version.trim();
        } else if let Some(origin) = parse_origin(line).filter(|_| line.starts_with("      ")) {
            if let Some(last) = versions.last_mut() {
                last.origins.push(origin);
            }
        } else if let Some(rest) = line.strip_prefix(" *** ").or_else(|| line.strip_prefix("     ")) {
            let Some(version) = rest.split_whitespace().next().filter(|_| !rest.starts_with(' ')) else { continue };
            versions.push(Available { version: version.into(), candidate: version == candidate, installed: line.starts_with(" ***"), origins: vec![] });
        }
    }
    versions
}

/// "        500 https://dl.google.com/linux/chrome/deb stable/main amd64 Packages"
fn parse_origin(line: &str) -> Option<Origin> {
    let mut words = line.split_whitespace();
    words.next()?.parse::<i32>().ok()?;
    let uri = words.next().filter(|uri| uri.contains("://"))?;
    let suite = words.next()?;
    Some(Origin {
        uri: uri.trim_end_matches('/').to_string(),
        suite: suite.rsplit_once('/').map_or(suite, |(suite, _)| suite).to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::fake::FakeRunner;

    const DPKG: &str = "\
bsdutils\tamd64\t1:2.39\tutils\trequired\tinstalled
ubuntu-desktop-minimal\tamd64\t1.539\tmetapackages\toptional\tinstalled
git\tamd64\t1:2.43.0-1ubuntu7.3\tvcs\toptional\tinstalled
htop\tamd64\t3.3.0-4build1\tuniverse/utils\toptional\tinstalled
wine32\ti386\t9.0\tuniverse/otherosfs\toptional\tinstalled
mytool\tamd64\t1.0\tdevel\toptional\tinstalled
program-memory\tamd64\t0.1.0\t\toptional\tinstalled
gone\tamd64\t1.0\tdevel\toptional\tconfig-files
";
    const MANUAL: &str = "bsdutils\nubuntu-desktop-minimal\ngit\nhtop\nwine32:i386\nmytool\nprogram-memory\ngone\n";
    const POLICY: &str = "\
dpkg:
  Installed: 1.22.6ubuntu6.5
  Candidate: 1.22.6ubuntu6.5
  Version table:
 *** 1.22.6ubuntu6.5 500
        500 http://archive.ubuntu.com/ubuntu noble-updates/main amd64 Packages
        100 /var/lib/dpkg/status
git:
  Installed: 1:2.43.0-1ubuntu7.3
  Candidate: 1:2.50.0-0ppa1
  Version table:
     1:2.50.0-0ppa1 500
        500 https://ppa.launchpadcontent.net/git-core/ppa/ubuntu noble/main amd64 Packages
 *** 1:2.43.0-1ubuntu7.3 500
        500 http://archive.ubuntu.com/ubuntu noble-updates/main amd64 Packages
        100 /var/lib/dpkg/status
htop:
  Installed: 3.3.0-4build1
  Candidate: 3.3.0-5
  Version table:
     3.3.0-5 500
        500 http://archive.ubuntu.com/ubuntu noble/universe amd64 Packages
 *** 3.3.0-4build1 100
        100 /var/lib/dpkg/status
mytool:
  Installed: 1.0
  Candidate: 1.0
  Version table:
 *** 1.0 100
        100 /var/lib/dpkg/status
wine32:i386:
  Installed: 9.0
  Candidate: 9.0
  Version table:
 *** 9.0 500
        500 http://archive.ubuntu.com/ubuntu noble/universe i386 Packages
        100 /var/lib/dpkg/status
";

    fn runner(policy: &str) -> FakeRunner {
        FakeRunner::default()
            .with(Program::AptMark, "showmanual", MANUAL)
            .with(Program::DpkgQuery, "-W", DPKG)
            .with(Program::AptCache, "policy", policy)
    }

    fn no_files() -> Paths {
        Paths { root: "/nonexistent".into(), home: None }
    }

    fn names(scan: &AptScan) -> Vec<&str> {
        scan.packages.iter().map(|p| p.package.name.as_str()).collect()
    }

    #[test]
    fn keeps_only_what_the_user_installed() {
        let scan = scan(&runner(POLICY), &no_files(), "24.04").unwrap();
        assert_eq!(names(&scan), ["git", "htop", "wine32:i386"]);
        assert_eq!(scan.local_debs, ["mytool"]);
        assert!(scan.warnings.is_empty());
        assert_eq!(scan.packages[1].package.category.as_deref(), Some("utils"));
    }

    #[test]
    fn prefers_the_repository_of_the_installed_version() {
        let origins = parse_policy(POLICY);
        assert_eq!(origins["git"][0].uri, "http://archive.ubuntu.com/ubuntu");
        assert_eq!(origins["git"][0].suite, "noble-updates");
        // 설치된 버전이 저장소에서 내려갔어도 새 버전을 받을 수 있다.
        assert_eq!(origins["htop"][0].suite, "noble");
    }

    #[test]
    fn links_packages_to_added_repositories() {
        let root = std::env::temp_dir().join(format!("program-memory-apt-{}", std::process::id()));
        let dir = root.join("etc/apt/sources.list.d");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("tools.list"),
            "deb https://tools.example.com/deb stable main\n\
             deb https://me:s3cret@private.example.com/deb stable main\n\
             deb https://unused.example.com/deb stable main\n",
        )
        .unwrap();
        let policy = "\
dpkg:
 *** 1 500
        500 http://archive.ubuntu.com/ubuntu noble/main amd64 Packages
git:
 *** 1 500
        500 https://tools.example.com/deb stable/main amd64 Packages
htop:
 *** 1 500
        500 https://private.example.com/deb stable/main amd64 Packages
mytool:
 *** 1 500
        500 http://archive.ubuntu.com/ubuntu noble/main amd64 Packages
        500 https://tools.example.com/deb stable/main amd64 Packages
";
        let scan = scan(&runner(policy), &Paths { root: root.clone(), home: None }, "24.04");
        std::fs::remove_dir_all(root).unwrap();
        let scan = scan.unwrap();

        assert_eq!(scan.packages[0].source, Source::AptExternal);
        assert_eq!(scan.packages[0].package.repository.as_deref(), Some("apt:tools"));
        assert_eq!(scan.packages[1].package.name, "mytool");
        assert_eq!(scan.packages[1].source, Source::Apt);
        assert_eq!(scan.repositories.len(), 1);
        // 암호가 든 저장소는 담지 않고, 경고에도 암호를 남기지 않는다.
        assert!(scan.local_debs.contains(&"htop".to_string()));
        let codes: Vec<_> = scan.warnings.iter().map(|w| w.code).collect();
        assert_eq!(codes, [ErrorCode::RepositoryKeyMissing, ErrorCode::RepositoryHasCredentials]);
        assert!(!format!("{scan:?}").contains("s3cret"));
    }

    /// 24.04 서버의 git을 PPA의 판으로 바꾸면 apt에는 "자동 설치됨"으로 남는다.
    #[test]
    fn records_defaults_replaced_from_an_added_repository() {
        let root = std::env::temp_dir().join(format!("program-memory-replaced-{}", std::process::id()));
        let dir = root.join("etc/apt/sources.list.d");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("git.list"), "deb https://ppa.launchpadcontent.net/git-core/ppa/ubuntu noble main\n").unwrap();
        let ppa = "        500 https://ppa.launchpadcontent.net/git-core/ppa/ubuntu noble/main amd64 Packages\n";
        let ubuntu = "        500 http://archive.ubuntu.com/ubuntu noble/main amd64 Packages\n";
        let names_and_origins =
            [("dpkg", ubuntu), ("curl", ubuntu), ("git", ppa), ("git-man", ppa), ("ring-a", ppa), ("ring-b", ppa), ("tool", ppa), ("tool-lib", ppa)];
        let policy: String = names_and_origins.map(|(name, origin)| format!("{name}:\n *** 1 500\n{origin}")).concat();
        let dpkg: String = names_and_origins.map(|(name, _)| format!("{name}\tamd64\t1\tvcs\toptional\tinstalled\n")).concat();
        let runner = FakeRunner::default()
            .with(Program::AptMark, "showmanual", "tool\n")
            .with(Program::DpkgQuery, "-W", &dpkg)
            .with(
                Program::DpkgQuery,
                "--show",
                "git\t, libc6 (>= 2.38), git-man (>> 1:2.5), git-man (<< 1:2.6), less | pager\ngit-man\t, , \n\
                 ring-a\t, ring-b:any, \nring-b\t, , ring-a\ntool\t, tool-lib, \ntool-lib\t, , \n",
            )
            .with(Program::AptCache, "policy", &policy);
        let scan = scan(&runner, &Paths { root: root.clone(), home: None }, "24.04");
        std::fs::remove_dir_all(root).unwrap();
        let scan = scan.unwrap();
        assert_eq!(names(&scan), ["git", "ring-a", "tool"]);
        assert_eq!(scan.packages[0].package.repository.as_deref(), Some("ppa:git-core/ppa"));
        assert_eq!(scan.repositories.len(), 1);
    }

    #[test]
    fn finds_newer_versions_of_installed_packages() {
        let state = look_up(&runner(POLICY), &["git", "htop", "wine32:i386"]).unwrap();
        assert_eq!(state.newer["git"][0].uri, "https://ppa.launchpadcontent.net/git-core/ppa/ubuntu");
        assert_eq!(state.newer["htop"][0].suite, "noble");
        assert!(!state.newer.contains_key("wine32:i386"));
        assert!(!state.newer.contains_key("dpkg"));
    }

    #[test]
    fn does_not_call_everything_a_local_deb_without_lists() {
        let policy = "dpkg:\n  Version table:\n *** 1 100\n        100 /var/lib/dpkg/status\n";
        let scan = scan(&runner(policy), &no_files(), "24.04").unwrap();
        assert_eq!(names(&scan), ["git", "htop", "mytool", "wine32:i386"]);
        assert!(scan.local_debs.is_empty());
        assert_eq!(scan.warnings[0].code, ErrorCode::AptListsMissing);
    }

    #[test]
    fn guesses_the_baseline_for_other_versions() {
        let runner = runner(POLICY).with(
            Program::AptCache,
            "depends",
            "ubuntu-desktop-minimal\n  Depends: git\ngit\n  Depends: <perl>\n<perl>\n",
        );
        let scan = scan(&runner, &no_files(), "25.10").unwrap();
        assert_eq!(names(&scan), ["htop", "wine32:i386"]);
        assert_eq!(scan.warnings[0].code, ErrorCode::BaselineMissing);
    }
}
