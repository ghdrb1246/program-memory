//! 프로필 파일(.pcprofile). 형식은 docs/profile-schema.md를 따른다.

use std::{collections::HashSet, path::Path};

use serde::{Deserialize, Serialize};

use crate::{
    ApiError, ErrorCode,
    journal::{Level, LogEntry, Step},
    model::{Manual, Package, RawScan, Repository, Setting},
    privacy::HomePaths,
    system::{PROFILE_SCHEMA_VERSION, ProfileSource},
};

pub mod check;
mod checksum;
mod file;
mod find;

pub use file::{EXTENSION, file_name, read, save};
pub use find::{Found, Place, Summary, TIME_LIMIT, Unreadable, find, summary};

const FORMAT: &str = "program-memory-profile";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub format: String,
    pub schema_version: u32,
    pub app_version: String,
    /// RFC 3339
    pub created_at: String,
    pub source: ProfileSource,
    pub repositories: Vec<Repository>,
    pub packages: Vec<Package>,
    pub settings: Vec<Setting>,
    pub manual: Vec<Manual>,
    pub record_log: Vec<LogEntry>,
    /// 내용의 확인 값. 저장할 때 넣는다. 1.0.0 전의 앱이 만든 프로필에는 없다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksum: Option<String>,
    /// 읽었을 때 내용이 확인 값과 달랐는지
    #[serde(skip)]
    pub is_changed: bool,
}

/// 고른 항목만 모아 프로필을 만든다. 스캔에 없던 ID가 있으면 지난 스캔의 선택으로 본다.
pub fn build(
    raw: &RawScan,
    selected: &HashSet<String>,
    app_version: &str,
    source: ProfileSource,
    home: Option<&Path>,
) -> Result<Profile, ApiError> {
    let home = HomePaths::new(home);
    let packages: Vec<_> =
        raw.packages.iter().filter(|p| selected.contains(&p.id)).cloned().collect();
    let settings: Vec<_> = raw
        .settings
        .iter()
        .filter(|s| selected.contains(&s.id))
        .map(|s| Setting { values: home.hide_in_values(&s.values), ..s.clone() })
        .collect();
    let manual: Vec<_> = raw.manual.iter().filter(|m| selected.contains(&m.id)).cloned().collect();
    if packages.len() + settings.len() + manual.len() != selected.len() {
        return Err(ApiError::new(ErrorCode::StaleId));
    }

    let used: HashSet<_> = packages.iter().filter_map(|p| p.repository.as_deref()).collect();
    let repositories =
        raw.repositories.iter().filter(|r| used.contains(r.id.as_str())).cloned().collect();

    let mut record_log: Vec<_> = raw.log.iter().map(|entry| entry.hide_home(&home)).collect();
    record_log.push(
        LogEntry::new(Step::Select, Level::Info, "ITEMS_SELECTED")
            .param("programs", packages.len())
            .param("settings", settings.len())
            .param("manual", manual.len()),
    );
    Ok(Profile {
        format: FORMAT.into(),
        schema_version: PROFILE_SCHEMA_VERSION,
        app_version: app_version.into(),
        created_at: crate::time::now_rfc3339(),
        source,
        repositories,
        packages,
        settings,
        manual,
        record_log,
        checksum: None,
        is_changed: false,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::model::{RepositoryKind, RepositorySource};

    fn repository(id: &str) -> Repository {
        Repository {
            id: id.into(),
            kind: RepositoryKind::Apt,
            label: "example.com".into(),
            source: RepositorySource::Apt {
                types: vec!["deb".into()],
                uris: vec!["https://example.com/deb".into()],
                suites: vec!["stable".into()],
                components: vec!["main".into()],
                architectures: vec![],
                signing_key: None,
            },
        }
    }

    fn package(name: &str, repository: Option<&str>) -> Package {
        Package {
            id: format!("apt:{name}"),
            manager: "apt".into(),
            name: name.into(),
            label: name.into(),
            category: None,
            version: None,
            repository: repository.map(Into::into),
            detail: None,
        }
    }

    fn raw() -> RawScan {
        let values = json!({ "light": "file:///home/tester/사진.png", "fit": "zoom" });
        RawScan {
            scan_id: "scan-1".into(),
            repositories: vec![repository("apt:used"), repository("apt:unused")],
            packages: vec![package("git", None), package("tool", Some("apt:used")), package("other", Some("apt:unused"))],
            settings: vec![Setting {
                id: "appearance.background".into(),
                label: "배경 화면".into(),
                values: values.as_object().unwrap().clone(),
            }],
            manual: vec![Manual { id: "deb:zoom".into(), name: "zoom".into(), url: None }],
            log: vec![
                LogEntry::new(Step::Scan, Level::Warning, "SOURCE_FAILED")
                    .detail("cannot open /home/tester/.config/x"),
            ],
        }
    }

    fn source() -> ProfileSource {
        ProfileSource {
            os: "ubuntu".into(),
            version: "24.04".into(),
            name: "Ubuntu 24.04.4 LTS".into(),
            codename: Some("noble".into()),
            arch: "amd64".into(),
            desktop: None,
        }
    }

    fn build_with(ids: &[&str]) -> Result<Profile, ApiError> {
        let selected = ids.iter().map(ToString::to_string).collect();
        build(&raw(), &selected, "0.1.0", source(), Some(Path::new("/home/tester")))
    }

    #[test]
    fn keeps_only_selected_items_and_their_repositories() {
        let profile = build_with(&["apt:tool", "deb:zoom"]).unwrap();
        assert_eq!(profile.packages.len(), 1);
        assert_eq!(profile.repositories.len(), 1);
        assert_eq!(profile.repositories[0].id, "apt:used");
        assert!(profile.settings.is_empty());
        assert_eq!(profile.manual[0].name, "zoom");
        check::profile(&profile).unwrap();
    }

    #[test]
    fn never_writes_the_user_name() {
        let profile = build_with(&["appearance.background"]).unwrap();
        assert_eq!(profile.settings[0].values["light"], "file://~/사진.png");
        assert!(!serde_json::to_string(&profile).unwrap().contains("tester"));
    }

    #[test]
    fn rejects_ids_from_another_scan() {
        assert_eq!(build_with(&["apt:git", "apt:gone"]).unwrap_err().code, ErrorCode::StaleId);
    }
}
