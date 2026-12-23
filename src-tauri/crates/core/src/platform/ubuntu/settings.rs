//! GNOME 설정. 목록 파일에 적은 키만 읽는다 (docs/gnome-settings.md).

use serde::Deserialize;
use serde_json::{Map, Value};

use super::gvariant;
use crate::{
    error::{ApiError, ErrorCode},
    model::{Setting, SettingItem},
    runner::{Program, RunError, Runner},
};

const LIST: &str = include_str!("../../../../../data/settings/ubuntu-gnome.json");

/// 포맷해도 Ubuntu가 다시 깔아 주는 배경 화면
const SYSTEM_BACKGROUNDS: &str = "file:///usr/share/backgrounds/";

#[derive(Debug, Deserialize)]
struct SettingList {
    settings: Vec<Definition>,
}

#[derive(Debug, Deserialize)]
struct Definition {
    id: String,
    label: String,
    keys: Vec<Key>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Key {
    /// 프로필의 `values` 안에서 쓰는 이름
    field: String,
    schema: String,
    key: String,
    /// OS 버전에 따라 없어도 되는 키
    #[serde(default)]
    optional: bool,
    /// 값이 파일 주소
    #[serde(default)]
    local_file: bool,
}

#[derive(Debug, Default)]
pub struct SettingsScan {
    pub items: Vec<SettingItem>,
    pub settings: Vec<Setting>,
    pub warnings: Vec<ApiError>,
}

pub fn scan(runner: &dyn Runner) -> Result<SettingsScan, RunError> {
    let list: SettingList =
        serde_json::from_str(LIST).map_err(|e| RunError::Failed(e.to_string()))?;
    let mut scan = SettingsScan::default();
    let mut missing = Vec::new();
    for definition in list.settings {
        let Some(Reading { values, selected_by_default }) = read(runner, &definition.keys)? else {
            missing.push(definition.id);
            continue;
        };
        scan.items.push(SettingItem {
            id: definition.id.clone(),
            name: definition.label.clone(),
            values: values.clone(),
            selected_by_default,
        });
        scan.settings.push(Setting { id: definition.id, label: definition.label, values });
    }
    if !missing.is_empty() {
        let count = missing.len().to_string();
        scan.warnings.push(
            ApiError::new(ErrorCode::SettingsMissing).param("count", &count).detail(missing.join(", ")),
        );
    }
    Ok(scan)
}

struct Reading {
    values: Map<String, Value>,
    selected_by_default: bool,
}

/// 이 PC에 없는 설정이면 `None`.
fn read(runner: &dyn Runner, keys: &[Key]) -> Result<Option<Reading>, RunError> {
    let mut values = Map::new();
    let mut changed = false;
    let mut personal_file = false;
    for key in keys {
        let current = get(runner, Program::Gsettings, key)?;
        let Some((text, value)) = current.and_then(|t| gvariant::parse(&t).map(|v| (t, v))) else {
            if key.optional {
                continue;
            }
            return Ok(None);
        };
        changed |= get(runner, Program::GsettingsDefaults, key)?.is_none_or(|d| d != text);
        personal_file |= key.local_file
            && value.as_str().is_some_and(|uri| !uri.is_empty() && !uri.starts_with(SYSTEM_BACKGROUNDS));
        values.insert(key.field.clone(), value);
    }
    // 직접 고른 사진은 포맷하면 지워지므로 처음부터 골라 두지 않는다.
    Ok(Some(Reading { values, selected_by_default: changed && !personal_file }))
}

/// 없는 스키마나 키를 읽으면 `gsettings`가 실패한다.
fn get(runner: &dyn Runner, program: Program, key: &Key) -> Result<Option<String>, RunError> {
    match runner.run(program, &["get", &key.schema, &key.key]) {
        Ok(text) => Ok(Some(text.trim().to_string())),
        Err(RunError::Failed(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::fake::FakeRunner;

    fn runner(dark: &str, background: &str) -> FakeRunner {
        let mut runner = FakeRunner::default();
        let keys = [
            ("org.gnome.desktop.interface color-scheme", dark, "'default'"),
            ("org.gnome.desktop.interface gtk-theme", "'Yaru'", "'Yaru'"),
            ("org.gnome.desktop.interface icon-theme", "'Yaru'", "'Yaru'"),
            ("org.gnome.desktop.background picture-uri-dark", background, "'file:///usr/share/backgrounds/a.png'"),
            ("org.gnome.desktop.background picture-uri", background, "'file:///usr/share/backgrounds/a.png'"),
            ("org.gnome.desktop.background picture-options", "'zoom'", "'zoom'"),
        ];
        for (key, value, default) in keys {
            runner = runner
                .with(Program::Gsettings, &format!("get {key}"), &format!("{value}\n"))
                .with(Program::GsettingsDefaults, &format!("get {key}"), &format!("{default}\n"));
        }
        // 나머지 키는 이 PC에 없다.
        runner
            .failing(Program::Gsettings, RunError::Failed("No such key".into()))
            .failing(Program::GsettingsDefaults, RunError::Failed("No such key".into()))
    }

    #[test]
    fn selects_only_what_the_user_changed() {
        let scan = scan(&runner("'prefer-dark'", "'file:///usr/share/backgrounds/a.png'")).unwrap();
        let items: Vec<_> = scan.items.iter().map(|i| (i.id.as_str(), i.selected_by_default)).collect();
        assert_eq!(items, [("appearance.darkMode", true), ("appearance.background", false)]);
        assert_eq!(scan.settings[0].values["colorScheme"], "prefer-dark");
        // 없는 선택 키는 값에서만 빠진다.
        assert!(!scan.settings[0].values.contains_key("accentColor"));
        assert_eq!(scan.warnings[0].params["count"], "13");
    }

    #[test]
    fn does_not_select_a_personal_photo() {
        let picked = |uri| scan(&runner("'default'", uri)).unwrap().items[1].selected_by_default;
        assert!(!picked("'file:///home/user/photo.jpg'"));
        assert!(picked("'file:///usr/share/backgrounds/b.png'"));
    }

    #[test]
    fn every_listed_setting_has_a_unique_id_and_keys() {
        let list: SettingList = serde_json::from_str(LIST).unwrap();
        let ids: std::collections::HashSet<_> = list.settings.iter().map(|s| &s.id).collect();
        assert_eq!(ids.len(), list.settings.len());
        assert!(list.settings.iter().all(|s| s.keys.iter().any(|k| !k.optional)));
    }
}
