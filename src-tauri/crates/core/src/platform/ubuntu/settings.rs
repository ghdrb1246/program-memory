//! GNOME 설정. 목록 파일에 적은 키만 읽는다 (docs/gnome-settings.md).

use std::path::PathBuf;

use serde::Deserialize;
use serde_json::{Map, Value};

use super::{Paths, gvariant};
use crate::{
    error::{ApiError, ErrorCode},
    model::{Setting, SettingItem},
    plan::{PlanSetting, Reason, Verdict},
    privacy::HomePaths,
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
pub(super) struct Definition {
    pub id: String,
    label: String,
    pub keys: Vec<Key>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Key {
    /// 프로필의 `values` 안에서 쓰는 이름
    pub field: String,
    pub schema: String,
    pub key: String,
    /// OS 버전에 따라 없어도 되는 키
    #[serde(default)]
    pub optional: bool,
    /// 값이 파일 주소
    #[serde(default)]
    pub local_file: bool,
    /// 값이 앱 목록. 설치된 앱만 쓴다.
    #[serde(default)]
    pub desktop_files: bool,
    /// GVariant 종류
    #[serde(rename = "type")]
    pub kind: Kind,
    #[serde(default, rename = "enum")]
    pub allowed: Option<Vec<String>>,
    pub pattern: Option<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(super) enum Kind {
    #[serde(rename = "b")]
    Bool,
    #[serde(rename = "i")]
    Int,
    #[serde(rename = "u")]
    Uint,
    #[serde(rename = "d")]
    Double,
    #[serde(rename = "s")]
    Text,
    #[serde(rename = "as")]
    Texts,
    #[serde(rename = "a(ss)")]
    Pairs,
}

#[derive(Debug, Default)]
pub struct SettingsScan {
    pub items: Vec<SettingItem>,
    pub settings: Vec<Setting>,
    pub warnings: Vec<ApiError>,
}

pub(super) fn definitions() -> Result<Vec<Definition>, RunError> {
    let list: SettingList = serde_json::from_str(LIST).map_err(|e| RunError::Failed(e.to_string()))?;
    Ok(list.settings)
}

pub fn scan(runner: &dyn Runner) -> Result<SettingsScan, RunError> {
    let definitions = definitions()?;
    let mut scan = SettingsScan::default();
    let mut missing = Vec::new();
    for definition in definitions {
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
    // 하나도 없으면 GNOME이 없는 서버다. 빠진 것이 아니므로 알리지 않는다.
    if !missing.is_empty() && !scan.items.is_empty() {
        let count = missing.len().to_string();
        scan.warnings.push(
            ApiError::new(ErrorCode::SettingsMissing).param("count", &count).detail(missing.join(", ")),
        );
    }
    Ok(scan)
}

/// 프로필의 설정을 지금 값과 견준다.
pub fn compare(runner: &dyn Runner, paths: &Paths, wanted: &[Setting]) -> Result<Vec<PlanSetting>, RunError> {
    let definitions = definitions()?;
    let home = HomePaths::new(paths.home.as_deref());
    wanted
        .iter()
        .map(|setting| {
            let Some(definition) = definitions.iter().find(|d| d.id == setting.id) else {
                return Ok(unavailable(setting, Reason::UnknownItem));
            };
            let Some(current) = read(runner, &definition.keys)? else {
                return Ok(unavailable(setting, Reason::SettingMissing));
            };
            let current = home.hide_in_values(&current.values);
            // OS 버전에 따라 없는 키는 견주지 않는다.
            let same = setting.values.iter().all(|(field, value)| current.get(field).is_none_or(|c| c == value));
            let file_missing = definition.keys.iter().filter(|key| key.local_file).any(|key| {
                let uri = setting.values.get(&key.field).and_then(Value::as_str).unwrap_or_default();
                !uri.is_empty() && !local_path(&home.show(uri)).is_some_and(|path| path.is_file())
            });
            Ok(PlanSetting {
                id: setting.id.clone(),
                name: definition.label.clone(),
                values: setting.values.clone(),
                current_values: Some(current),
                verdict: match (same, file_missing) {
                    (true, _) => Verdict::Present,
                    (_, true) => Verdict::Unavailable(Reason::FileMissing),
                    _ => Verdict::Ready,
                },
            })
        })
        .collect()
}

pub fn unavailable(setting: &Setting, reason: Reason) -> PlanSetting {
    PlanSetting {
        id: setting.id.clone(),
        name: setting.label.clone(),
        values: setting.values.clone(),
        current_values: None,
        verdict: Verdict::Unavailable(reason),
    }
}

/// "file:///home/kim/%EC%82%B0.png" → "/home/kim/산.png"
pub(super) fn local_path(uri: &str) -> Option<PathBuf> {
    let mut rest = uri.strip_prefix("file://")?.as_bytes();
    let mut bytes = Vec::new();
    while let [first, tail @ ..] = rest {
        let escaped = (*first == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        bytes.push(escaped.unwrap_or(*first));
        rest = if escaped.is_some() { &tail[2..] } else { tail };
    }
    String::from_utf8(bytes).ok().map(PathBuf::from)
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
        let current = get(runner, Program::Gsettings, &key.schema, &key.key)?;
        let Some((text, value)) = current.and_then(|t| gvariant::parse(&t).map(|v| (t, v))) else {
            if key.optional {
                continue;
            }
            return Ok(None);
        };
        changed |= get(runner, Program::GsettingsDefaults, &key.schema, &key.key)?.is_none_or(|d| d != text);
        personal_file |= key.local_file
            && value.as_str().is_some_and(|uri| !uri.is_empty() && !uri.starts_with(SYSTEM_BACKGROUNDS));
        values.insert(key.field.clone(), value);
    }
    // 직접 고른 사진은 포맷하면 지워지므로 처음부터 골라 두지 않는다.
    Ok(Some(Reading { values, selected_by_default: changed && !personal_file }))
}

/// 없는 스키마나 키를 읽으면 `gsettings`가 실패한다.
pub(super) fn get(runner: &dyn Runner, program: Program, schema: &str, key: &str) -> Result<Option<String>, RunError> {
    match runner.run(program, &["get", schema, key]) {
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
    fn a_server_without_gnome_has_nothing_to_warn_about() {
        let runner = FakeRunner::default().failing(Program::Gsettings, RunError::Failed("No such schema".into()));
        let scan = scan(&runner).unwrap();
        assert!(scan.items.is_empty() && scan.warnings.is_empty());
    }

    #[test]
    fn does_not_select_a_personal_photo() {
        let picked = |uri| scan(&runner("'default'", uri)).unwrap().items[1].selected_by_default;
        assert!(!picked("'file:///home/user/photo.jpg'"));
        assert!(picked("'file:///usr/share/backgrounds/b.png'"));
    }

    fn compare_background(current: &str, wanted: &str) -> Verdict {
        let setting = |id: &str, values: Value| Setting {
            id: id.into(),
            label: id.into(),
            values: values.as_object().unwrap().clone(),
        };
        let paths = Paths { root: "/".into(), home: Some("/home/lee".into()) };
        let wanted = setting("appearance.background", serde_json::json!({ "light": wanted, "dark": wanted, "fit": "zoom" }));
        compare(&runner("'default'", current), &paths, &[wanted]).unwrap()[0].verdict
    }

    #[test]
    fn compares_with_the_current_value() {
        let here = concat!("file://", env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
        assert_eq!(compare_background("'file:///home/lee/a.png'", "file://~/a.png"), Verdict::Present);
        assert_eq!(compare_background("'file:///x.png'", here), Verdict::Ready);
        assert_eq!(compare_background("'file:///x.png'", "file://~/none.png"), Verdict::Unavailable(Reason::FileMissing));
    }

    #[test]
    fn explains_settings_this_pc_does_not_have() {
        let values = serde_json::json!({ "x": 1 }).as_object().unwrap().clone();
        let setting = |id: &str| Setting { id: id.into(), label: id.into(), values: values.clone() };
        let paths = Paths { root: "/".into(), home: None };
        let wanted = [setting("dock.position"), setting("later.setting")];
        let plan = compare(&runner("'default'", "''"), &paths, &wanted).unwrap();
        assert_eq!(plan[0].verdict, Verdict::Unavailable(Reason::SettingMissing));
        assert_eq!(plan[1].verdict, Verdict::Unavailable(Reason::UnknownItem));
    }

    #[test]
    fn reads_file_addresses() {
        assert_eq!(local_path("file:///a/%EC%82%B0%20b.png"), Some("/a/산 b.png".into()));
        assert_eq!(local_path("file:///a/100%"), Some("/a/100%".into()));
        assert_eq!(local_path("https://a.com/x.png"), None);
    }

    #[test]
    fn every_listed_setting_has_a_unique_id_and_keys() {
        let list: SettingList = serde_json::from_str(LIST).unwrap();
        let ids: std::collections::HashSet<_> = list.settings.iter().map(|s| &s.id).collect();
        assert_eq!(ids.len(), list.settings.len());
        assert!(list.settings.iter().all(|s| s.keys.iter().any(|k| !k.optional)));
    }
}
