//! snap 앱.

use std::{collections::HashSet, fs};

use super::Paths;
use crate::{
    model::{Package, PackageDetail},
    runner::{Program, RunError, Runner},
};

/// 다른 snap이 끌어오는 공용 부품. `base`로 표시되지 않아 이름으로 거른다.
const SHARED: &[&str] = &["gtk-common-themes", "ubuntu-frameworks", "mesa-", "kf5-", "kf6-"];

/// 설치할 때 들어온 snap의 목록을 읽지 못할 때 쓴다 (24.04.4와 26.04.1 이미지).
const SEEDED: &[&str] = &[
    "desktop-security-center",
    "firefox",
    "firmware-updater",
    "hwctl",
    "prompting-client",
    "snap-store",
    "snapd-desktop-integration",
    "thunderbird",
];

#[derive(Debug, Default)]
pub struct SnapScan {
    pub packages: Vec<Package>,
    /// 스토어가 아니라 파일로 설치한 것
    pub local: Vec<String>,
}

pub fn scan(runner: &dyn Runner, paths: &Paths) -> Result<SnapScan, RunError> {
    let output = runner.run(Program::Snap, &["list", "--color=never", "--unicode=never"])?;
    Ok(parse(&output, &seeded(paths)))
}

/// 설치된 snap의 이름
pub type State = HashSet<String>;

pub fn look_up(runner: &dyn Runner) -> Result<State, RunError> {
    let output = runner.run(Program::Snap, &["list", "--color=never", "--unicode=never"])?;
    Ok(output.lines().skip(1).filter_map(|line| line.split_whitespace().next()).map(String::from).collect())
}

fn seeded(paths: &Paths) -> HashSet<String> {
    match fs::read_to_string(paths.root.join("var/lib/snapd/seed/seed.yaml")) {
        Ok(yaml) => yaml
            .lines()
            .filter_map(|line| line.trim().trim_start_matches("- ").strip_prefix("name:"))
            .map(|name| name.trim().to_string())
            .collect(),
        Err(_) => SEEDED.iter().map(ToString::to_string).collect(),
    }
}

/// "code  1.96  179  latest/stable  vscode**  classic"
fn parse(output: &str, seeded: &HashSet<String>) -> SnapScan {
    let mut scan = SnapScan::default();
    for line in output.lines().skip(1) {
        let fields: Vec<_> = line.split_whitespace().collect();
        let [name, version, _revision, tracking, .., notes] = fields[..] else { continue };
        let has = |note| notes.split(',').any(|n| n == note);
        if ["base", "core", "snapd", "kernel", "gadget", "disabled"].into_iter().any(has)
            || seeded.contains(name)
            || is_shared(name)
        {
            continue;
        }
        if tracking == "-" {
            scan.local.push(name.into());
            continue;
        }
        // 긴 채널은 "latest/stable/..."로 줄여 보여 준다.
        let channel = tracking.trim_end_matches(['.', '…']).trim_end_matches('/');
        scan.packages.push(Package {
            id: format!("snap:{name}"),
            manager: "snap".into(),
            name: name.into(),
            label: name.into(),
            category: None,
            version: Some(version.into()),
            repository: None,
            detail: Some(PackageDetail::Snap { channel: channel.into(), classic: has("classic") }),
        });
    }
    scan
}

fn is_shared(name: &str) -> bool {
    // gnome-42-2204는 부품이고 gnome-calculator는 앱이다.
    let gnome_platform = name.strip_prefix("gnome-").is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    gnome_platform || SHARED.iter().any(|prefix| name.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "\
Name                       Version          Rev    Tracking         Publisher       Notes
bare                       1.0              5      latest/stable    canonical**     base
code                       1e790d77         179    latest/stable    vscode**        classic
core22                     20260128         1722   latest/stable    canonical**     base
firefox                    147.0            7000   latest/stable/...  mozilla**     -
gnome-42-2204              0+git.38ea591    202    latest/stable/...  canonical**   -
gnome-calculator           48.1             999    latest/stable/...  canonical**   -
mytool                     0.1              x1     -                -               devmode
old                        1.0              3      latest/stable    someone         disabled
snapd                      2.73             25935  latest/stable    canonical**     snapd
";

    #[test]
    fn keeps_only_apps_the_user_added() {
        let scan = parse(LIST, &HashSet::from(["firefox".to_string()]));
        let names: Vec<_> = scan.packages.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["code", "gnome-calculator"]);
        assert_eq!(scan.local, ["mytool"]);
        assert_eq!(
            scan.packages[0].detail,
            Some(PackageDetail::Snap { channel: "latest/stable".into(), classic: true })
        );
        assert_eq!(
            scan.packages[1].detail,
            Some(PackageDetail::Snap { channel: "latest/stable".into(), classic: false })
        );
    }

    #[test]
    fn no_snaps_is_not_an_error() {
        assert!(parse("", &HashSet::new()).packages.is_empty());
    }
}
