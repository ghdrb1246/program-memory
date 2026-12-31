//! Ubuntu를 설치하면 처음부터 들어 있는 패키지. 사용자가 설치한 것만 남길 때 뺀다.
//! 목록을 만든 방법은 docs/sprint2-plan.md의 "apt 기본 설치분"에, 서버는 docs/sprint12-plan.md에 있다.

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
    /// 서버 설치 이미지와 클라우드 이미지에서 "직접 설치함"으로 표시된 것.
    /// 나머지 기본 패키지는 적지 않아, 사용자가 직접 설치하면 기록에 남는다.
    server: Vec<String>,
}

/// 처음에 무엇을 설치했는지
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    DesktopMinimal,
    Desktop,
    Server,
}

impl Edition {
    /// 서버에 나중에 데스크톱을 더했으면 서버로 보고, 데스크톱은 사용자가 설치한 것으로 남긴다.
    pub fn detect(is_installed: impl Fn(&str) -> bool) -> Self {
        if is_installed("ubuntu-server") || is_installed("ubuntu-server-minimal") {
            Self::Server
        } else if is_installed("ubuntu-desktop") {
            Self::Desktop
        } else {
            Self::DesktopMinimal
        }
    }
}

pub struct Baseline(HashSet<String>);

impl Baseline {
    /// 이 버전의 목록이 없으면 `None`
    pub fn for_version(version: &str, edition: Edition) -> Option<Self> {
        let json = match version {
            "24.04" => UBUNTU_24_04,
            "26.04" => UBUNTU_26_04,
            _ => return None,
        };
        let image: Image = serde_json::from_str(json).expect("저장소에 든 목록은 올바른 JSON이다");
        Some(Self::from_names(match edition {
            Edition::DesktopMinimal => image.minimal,
            Edition::Desktop => [image.minimal, image.standard].concat(),
            Edition::Server => image.server,
        }))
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
            let minimal = Baseline::for_version(version, Edition::DesktopMinimal).unwrap();
            let full = Baseline::for_version(version, Edition::Desktop).unwrap();
            assert!(minimal.contains("ubuntu-desktop-minimal"), "{version}");
            assert!(!minimal.contains("libreoffice-writer"), "{version}");
            assert!(full.contains("libreoffice-writer"), "{version}");
        }
    }

    #[test]
    fn hides_what_the_installer_adds() {
        let baseline = Baseline::for_version("24.04", Edition::DesktopMinimal).unwrap();
        for name in ["linux-generic-hwe-24.04", "shim-signed", "language-pack-ko"] {
            assert!(baseline.contains(name), "{name}");
        }
        for name in ["git", "ibus-hangul", "htop"] {
            assert!(!baseline.contains(name), "{name}");
        }
    }

    #[test]
    fn server_list_hides_only_what_is_marked_as_installed_by_hand() {
        for version in ["24.04", "26.04"] {
            let server = Baseline::for_version(version, Edition::Server).unwrap();
            for name in ["ubuntu-server", "ubuntu-server-minimal", "cloud-init", "bash"] {
                assert!(server.contains(name), "{version} {name}");
            }
            // 처음부터 들어 있지만, 직접 설치했다고 표시되었으면 사용자가 고른 것이다.
            for name in ["git", "curl", "openssh-server", "ubuntu-desktop"] {
                assert!(!server.contains(name), "{version} {name}");
            }
        }
    }

    #[test]
    fn a_server_with_a_desktop_added_later_is_still_a_server() {
        let detect = |names: &[&str]| Edition::detect(|name| names.contains(&name));
        assert_eq!(detect(&["ubuntu-server", "ubuntu-desktop"]), Edition::Server);
        assert_eq!(detect(&["ubuntu-server-minimal"]), Edition::Server);
        assert_eq!(detect(&["ubuntu-desktop", "ubuntu-desktop-minimal"]), Edition::Desktop);
        assert_eq!(detect(&["ubuntu-desktop-minimal"]), Edition::DesktopMinimal);
    }

    #[test]
    fn unknown_version_has_no_list() {
        assert!(Baseline::for_version("25.10", Edition::Desktop).is_none());
    }
}
