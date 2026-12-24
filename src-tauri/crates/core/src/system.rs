//! 지금 돌고 있는 OS의 이름과 버전.

use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

/// 이 앱이 쓰는 프로필 형식 버전 (docs/profile-schema.md).
pub const PROFILE_SCHEMA_VERSION: u32 = 1;

const OS_RELEASE: &str = "/etc/os-release";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    /// 화면에 보이는 이름. 예: "Ubuntu 24.04.4 LTS"
    pub os_name: String,
    pub os_id: String,
    /// 예: "24.04"
    pub version: String,
    pub schema_version: u32,
}

/// 프로필에 적는 원본 OS
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSource {
    pub os: String,
    pub version: String,
    pub name: String,
    /// 예: "noble". 저장소를 다른 버전에 맞출 때 쓴다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codename: Option<String>,
    pub arch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop: Option<String>,
}

pub fn system_info() -> io::Result<SystemInfo> {
    read_os_release(Path::new(OS_RELEASE))
}

pub fn profile_source() -> io::Result<ProfileSource> {
    let text = fs::read_to_string(OS_RELEASE)?;
    let info = parse_os_release(&text);
    Ok(ProfileSource {
        os: "ubuntu".into(),
        version: info.version,
        name: info.os_name,
        codename: field(&text, "VERSION_CODENAME"),
        // 패키지 관리자가 쓰는 이름으로 적는다.
        arch: match std::env::consts::ARCH {
            "x86_64" => "amd64",
            "aarch64" => "arm64",
            other => other,
        }
        .into(),
        // 예: "ubuntu:GNOME"
        desktop: std::env::var("XDG_CURRENT_DESKTOP")
            .ok()
            .and_then(|names| names.rsplit(':').next().map(String::from))
            .filter(|name| !name.is_empty()),
    })
}

fn read_os_release(path: &Path) -> io::Result<SystemInfo> {
    Ok(parse_os_release(&fs::read_to_string(path)?))
}

fn field(text: &str, key: &str) -> Option<String> {
    text.lines()
        .filter_map(|line| line.trim().split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.trim_matches(['"', '\'']).to_string())
        .filter(|v| !v.is_empty())
}

fn parse_os_release(text: &str) -> SystemInfo {
    let get = |key: &str| field(text, key);
    SystemInfo {
        os_name: get("PRETTY_NAME").or_else(|| get("NAME")).unwrap_or_else(|| "Linux".into()),
        os_id: get("ID").unwrap_or_else(|| "linux".into()),
        version: get("VERSION_ID").unwrap_or_default(),
        schema_version: PROFILE_SCHEMA_VERSION,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ubuntu_os_release() {
        let info = parse_os_release(
            "PRETTY_NAME=\"Ubuntu 24.04.4 LTS\"\nNAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\nID=ubuntu\nID_LIKE=debian\n",
        );
        assert_eq!(info.os_name, "Ubuntu 24.04.4 LTS");
        assert_eq!(info.os_id, "ubuntu");
        assert_eq!(info.version, "24.04");
    }

    #[test]
    fn falls_back_when_fields_are_missing() {
        let info = parse_os_release("ID=arch\nVERSION_ID=\n");
        assert_eq!(info.os_name, "Linux");
        assert_eq!(info.version, "");
    }

    #[test]
    fn sends_camel_case_to_the_ui() {
        let json = serde_json::to_value(parse_os_release("ID=ubuntu\n")).unwrap();
        assert_eq!(json["schemaVersion"], 1);
        assert_eq!(json["osId"], "ubuntu");
    }
}
