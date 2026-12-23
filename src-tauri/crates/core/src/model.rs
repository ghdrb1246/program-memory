//! 스캔 결과의 모양. 화면에 보내는 쪽(`*Item`)은 src/services/types.ts와 함께 고친다.

use serde::Serialize;
use serde_json::{Map, Value};

use crate::ApiError;

/// 화면에 보이는 설치 출처
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    Apt,
    AptPpa,
    AptExternal,
    Snap,
    Flatpak,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgramItem {
    pub id: String,
    pub name: String,
    pub source: Source,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// 추가한 저장소의 이름
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repository_label: Option<String>,
    pub selected_by_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualItem {
    pub id: String,
    pub name: String,
    pub selected_by_default: bool,
}

/// 값의 문구는 화면이 만든다.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingItem {
    pub id: String,
    pub name: String,
    pub values: Map<String, Value>,
    pub selected_by_default: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub scan_id: String,
    pub programs: Vec<ProgramItem>,
    pub settings: Vec<SettingItem>,
    pub manual: Vec<ManualItem>,
    pub warnings: Vec<ApiError>,
}

/// 프로필에 담을 패키지 원본 (docs/profile-schema.md). 화면에는 보내지 않는다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Package {
    pub id: String,
    pub manager: &'static str,
    pub name: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// 추가한 저장소의 `id`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    #[serde(flatten)]
    pub detail: Option<PackageDetail>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum PackageDetail {
    Snap { channel: String, classic: bool },
    Flatpak { branch: String, scope: Scope },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    System,
    User,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
        }
    }
}

/// 추가한 저장소. 서명 키가 `None`이면 복원할 때 추가하지 않는다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Repository {
    pub id: String,
    pub kind: RepositoryKind,
    pub label: String,
    #[serde(flatten)]
    pub source: RepositorySource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RepositoryKind {
    Ppa,
    Apt,
    Flatpak,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum RepositorySource {
    #[serde(rename_all = "camelCase")]
    Apt {
        types: Vec<String>,
        uris: Vec<String>,
        suites: Vec<String>,
        components: Vec<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        architectures: Vec<String>,
        signing_key: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Flatpak { remote: String, url: String, signing_key: Option<String> },
}

/// 프로필에 담을 설정 원본
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Setting {
    pub id: String,
    pub label: String,
    pub values: Map<String, Value>,
}

/// 저장할 때 쓰는 원본. `scan_id`로 화면의 선택과 짝을 맞춘다.
#[derive(Debug, Clone, Default)]
pub struct RawScan {
    pub scan_id: String,
    pub repositories: Vec<Repository>,
    pub packages: Vec<Package>,
    pub settings: Vec<Setting>,
}
