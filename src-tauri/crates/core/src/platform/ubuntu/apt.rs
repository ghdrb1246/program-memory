//! apt로 직접 설치한 패키지.

use std::collections::{HashMap, HashSet};

use super::baseline::Baseline;
use crate::{
    ApiError, ErrorCode,
    model::Package,
    runner::{Program, RunError, Runner},
};

const DPKG_FORMAT: &str =
    "-f=${Package}\t${Architecture}\t${Version}\t${Section}\t${Priority}\t${db:Status-Status}\n";

/// 저장소 목록을 받았는지 확인할 때 함께 묻는 패키지. 모든 Ubuntu에 있다.
const SENTINEL: &str = "dpkg";

#[derive(Debug, Default)]
pub struct AptScan {
    pub packages: Vec<AptPackage>,
    /// 저장소 없이 .deb 파일로 설치해 apt로 다시 설치할 수 없는 것
    pub local_debs: Vec<String>,
    pub warnings: Vec<ApiError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AptPackage {
    pub package: Package,
    /// 이 패키지를 받을 수 있는 저장소
    pub origins: Vec<Origin>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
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

pub fn scan(runner: &dyn Runner, os_version: &str) -> Result<AptScan, RunError> {
    let manual = runner.run(Program::AptMark, &["showmanual"])?;
    let installed = parse_dpkg(&runner.run(Program::DpkgQuery, &["-W", DPKG_FORMAT])?);
    let mut warnings = Vec::new();

    let full_install = installed.contains_key("ubuntu-desktop");
    let baseline = match Baseline::for_version(os_version, full_install) {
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
        .collect();
    names.sort_unstable();
    names.dedup();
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
    for name in names {
        let origins = origins.remove(name).unwrap_or_default();
        if origins.is_empty() && !lists_missing {
            scan.local_debs.push(name.to_string());
            continue;
        }
        let info = &installed[name];
        scan.packages.push(AptPackage {
            package: Package {
                id: format!("apt:{name}"),
                manager: "apt",
                name: name.to_string(),
                label: name.to_string(),
                category: Some(info.section.clone()).filter(|s| !s.is_empty()),
                version: Some(info.version.clone()),
            },
            origins,
        });
    }
    Ok(scan)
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
    let bundles: Vec<_> =
        ["ubuntu-desktop", "ubuntu-desktop-minimal", "ubuntu-minimal", "ubuntu-standard"]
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
gone\tamd64\t1.0\tdevel\toptional\tconfig-files
";
    const MANUAL: &str = "bsdutils\nubuntu-desktop-minimal\ngit\nhtop\nwine32:i386\nmytool\ngone\n";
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

    fn names(scan: &AptScan) -> Vec<&str> {
        scan.packages.iter().map(|p| p.package.name.as_str()).collect()
    }

    #[test]
    fn keeps_only_what_the_user_installed() {
        let scan = scan(&runner(POLICY), "24.04").unwrap();
        assert_eq!(names(&scan), ["git", "htop", "wine32:i386"]);
        assert_eq!(scan.local_debs, ["mytool"]);
        assert!(scan.warnings.is_empty());
        assert_eq!(scan.packages[1].package.category.as_deref(), Some("utils"));
    }

    #[test]
    fn prefers_the_repository_of_the_installed_version() {
        let scan = scan(&runner(POLICY), "24.04").unwrap();
        assert_eq!(scan.packages[0].origins[0].uri, "http://archive.ubuntu.com/ubuntu");
        assert_eq!(scan.packages[0].origins[0].suite, "noble-updates");
        // 설치된 버전이 저장소에서 내려갔어도 새 버전을 받을 수 있다.
        assert_eq!(scan.packages[1].origins[0].suite, "noble");
    }

    #[test]
    fn does_not_call_everything_a_local_deb_without_lists() {
        let policy = "dpkg:\n  Version table:\n *** 1 100\n        100 /var/lib/dpkg/status\n";
        let scan = scan(&runner(policy), "24.04").unwrap();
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
        let scan = scan(&runner, "26.04").unwrap();
        assert_eq!(names(&scan), ["htop", "wine32:i386"]);
        assert_eq!(scan.warnings[0].code, ErrorCode::BaselineMissing);
    }
}
