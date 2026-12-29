//! Ubuntu를 설치하면 처음부터 들어 있는 패키지. 사용자가 설치한 것만 남길 때 뺀다.
//! 목록을 만든 방법은 docs/sprint2-plan.md의 "apt 기본 설치분"에 있다.

use std::collections::HashSet;

use serde::Deserialize;

const UBUNTU_24_04: &str = include_str!("../../../../../data/baseline/ubuntu-24.04.json");
const UBUNTU_26_04: &str = include_str!("../../../../../data/baseline/ubuntu-26.04.json");

/// 설치 프로그램이 PC에 맞춰 넣는 패키지와 드라이버. 이미지 목록에는 없다.
const INSTALLER_ADDED: &[&str] =
    &["linux-", "grub-", "shim-signed", "language-pack-", "nvidia-", "libnvidia-"];

#[derive(Deserialize)]
struct Image {
    minimal: Vec<String>,
    /// 확장 설치에만 들어 있는 것
    standard: Vec<String>,
}

pub struct Baseline(HashSet<String>);

impl Baseline {
    /// 이 버전의 목록이 없으면 `None`
    pub fn for_version(version: &str, full_install: bool) -> Option<Self> {
        let json = match version {
            "24.04" => UBUNTU_24_04,
            "26.04" => UBUNTU_26_04,
            _ => return None,
        };
        let image: Image = serde_json::from_str(json).expect("저장소에 든 목록은 올바른 JSON이다");
        let mut names: HashSet<_> = image.minimal.into_iter().collect();
        if full_install {
            names.extend(image.standard);
        }
        Some(Self(names))
    }

    pub fn from_names(names: impl IntoIterator<Item = String>) -> Self {
        Self(names.into_iter().collect())
    }

    pub fn contains(&self, package: &str) -> bool {
        self.0.contains(package) || INSTALLER_ADDED.iter().any(|p| package.starts_with(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_install_hides_more_packages() {
        for version in ["24.04", "26.04"] {
            let minimal = Baseline::for_version(version, false).unwrap();
            let full = Baseline::for_version(version, true).unwrap();
            assert!(minimal.contains("ubuntu-desktop-minimal"), "{version}");
            assert!(!minimal.contains("libreoffice-writer"), "{version}");
            assert!(full.contains("libreoffice-writer"), "{version}");
        }
    }

    #[test]
    fn hides_what_the_installer_adds() {
        let baseline = Baseline::for_version("24.04", false).unwrap();
        for name in ["linux-generic-hwe-24.04", "shim-signed", "language-pack-ko"] {
            assert!(baseline.contains(name), "{name}");
        }
        for name in ["git", "ibus-hangul", "htop"] {
            assert!(!baseline.contains(name), "{name}");
        }
    }

    #[test]
    fn unknown_version_has_no_list() {
        assert!(Baseline::for_version("25.10", false).is_none());
    }
}
