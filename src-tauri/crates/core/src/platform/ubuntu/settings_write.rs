//! GNOME 설정을 검사하고, 백업하고, 바꾸고, 되돌린다. 로그인한 사용자로 실행한다.

use std::path::PathBuf;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    Paths, gvariant,
    settings::{self, Key, Kind},
};
use crate::{
    ApiError, ErrorCode,
    model::Setting,
    plan::PlanSetting,
    privacy::HomePaths,
    runner::{Program, RunError, Runner},
};

/// 바꿀 키 하나
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    schema: String,
    key: String,
    /// `gsettings set`에 넘길 글
    text: String,
}

/// 검사를 마친 설정 하나
#[derive(Debug, Default)]
pub struct Prepared {
    pub changes: Vec<Change>,
    /// 설치되지 않아 뺀 즐겨찾기 앱
    pub dropped: Vec<String>,
}

/// 바꾸기 전 값
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    /// 설정의 `id`
    pub setting: String,
    schema: String,
    key: String,
    /// 기본값이었으면 `None`. 되돌릴 때 값을 쓰지 않고 초기화한다.
    value: Option<String>,
}

/// 프로필의 값을 설정 목록의 종류와 범위로 검사한다. 아직 아무것도 바꾸지 않는다.
pub fn prepare(runner: &dyn Runner, paths: &Paths, setting: &Setting) -> Result<Prepared, ApiError> {
    let definitions = settings::definitions().map_err(unreadable)?;
    let definition =
        definitions.iter().find(|d| d.id == setting.id).ok_or_else(|| bad(format!("{}: 모르는 설정", setting.id)))?;
    let mut prepared = Prepared::default();
    for key in &definition.keys {
        let Some(value) = setting.values.get(&key.field) else { continue };
        let name = format!("{}.{}", setting.id, key.field);
        if settings::get(runner, Program::Gsettings, &key.schema, &key.key).map_err(unreadable)?.is_none() {
            if key.optional {
                continue;
            }
            return Err(bad(format!("{name}: 이 PC에 없음")));
        }
        let text = if key.local_file {
            local_file(paths, value)
        } else if key.desktop_files {
            installed_apps(paths, key, value, &mut prepared.dropped)
        } else {
            render(key, value)
        };
        let text = text.ok_or_else(|| bad(format!("{name}: {value}")))?;
        prepared.changes.push(Change { schema: key.schema.clone(), key: key.key.clone(), text });
    }
    if prepared.changes.is_empty() {
        return Err(bad(format!("{}: 바꿀 값이 없음", setting.id)));
    }
    Ok(prepared)
}

/// 바꿀 키들의 지금 값
pub fn save(runner: &dyn Runner, setting: &str, changes: &[Change]) -> Result<Vec<Saved>, ApiError> {
    let read = |program, change: &Change| {
        let value = settings::get(runner, program, &change.schema, &change.key);
        value.map_err(|e| ApiError::new(ErrorCode::BackupFailed).detail(e.to_string()))
    };
    changes
        .iter()
        .map(|change| {
            let current = read(Program::Gsettings, change)?;
            let current = current.ok_or_else(|| ApiError::new(ErrorCode::BackupFailed).detail(&change.key))?;
            let default = read(Program::GsettingsDefaults, change)?;
            Ok(Saved {
                setting: setting.into(),
                schema: change.schema.clone(),
                key: change.key.clone(),
                value: (default.as_ref() != Some(&current)).then_some(current),
            })
        })
        .collect()
}

/// 하나라도 바꾸지 못하면 `saved`로 모두 되돌린다.
pub fn apply(runner: &dyn Runner, changes: &[Change], saved: &[Saved]) -> Result<(), ApiError> {
    let result = changes.iter().try_for_each(|change| write(runner, &change.schema, &change.key, &change.text));
    result.inspect_err(|_| {
        let _ = revert(runner, saved);
    })
}

/// 중간에 실패해도 나머지는 되돌린다.
pub fn revert(runner: &dyn Runner, saved: &[Saved]) -> Result<(), ApiError> {
    let revert = |saved: &Saved| match &saved.value {
        Some(value) => write(runner, &saved.schema, &saved.key, value),
        None => runner.change(Program::Gsettings, &["reset", &saved.schema, &saved.key]).map(drop).map_err(refused),
    };
    let results: Vec<_> = saved.iter().map(revert).collect();
    results.into_iter().collect()
}

/// 쓰고 다시 읽어 확인한다.
fn write(runner: &dyn Runner, schema: &str, key: &str, text: &str) -> Result<(), ApiError> {
    runner.change(Program::Gsettings, &["set", schema, key, text]).map_err(refused)?;
    let now = settings::get(runner, Program::Gsettings, schema, key).map_err(refused)?;
    let error = || ApiError::new(ErrorCode::InstallFailed).detail(format!("{key}: 바꾼 뒤에 읽은 값이 다름 ({now:?})"));
    reads_as(now.as_deref(), text).then_some(()).ok_or_else(error)
}

/// 앱이 바꾼 값이 그대로 있는지. 그 뒤에 사용자가 바꿨으면 `false`
pub fn is_unchanged(runner: &dyn Runner, changes: &[Change]) -> bool {
    changes.iter().all(|change| {
        let now = settings::get(runner, Program::Gsettings, &change.schema, &change.key);
        now.is_ok_and(|now| reads_as(now.as_deref(), &change.text))
    })
}

fn reads_as(now: Option<&str>, text: &str) -> bool {
    now.and_then(gvariant::parse).zip(gvariant::parse(text)).is_some_and(|(a, b)| same(&a, &b))
}

/// 1.1은 1.1000000000000001로 읽힌다.
fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => (a - b).abs() < 1e-6,
        _ => a == b,
    }
}

fn render(key: &Key, value: &Value) -> Option<String> {
    let in_range = |n: f64| key.min.is_none_or(|min| n >= min) && key.max.is_none_or(|max| n <= max);
    match key.kind {
        Kind::Bool => value.as_bool().map(|b| b.to_string()),
        Kind::Int | Kind::Uint => value.as_i64().filter(|n| in_range(*n as f64)).map(|n| n.to_string()),
        Kind::Double => value.as_f64().filter(|n| in_range(*n)).map(|n| format!("{n:?}")),
        Kind::Text => text(key, value),
        Kind::Texts => {
            let items: Option<Vec<_>> = value.as_array()?.iter().map(|item| text(key, item)).collect();
            Some(format!("@as [{}]", items?.join(", ")))
        }
        Kind::Pairs => {
            let pair = |item: &Value| match item.as_array()?.as_slice() {
                [a, b] => Some(format!("({}, {})", text(key, a)?, text(key, b)?)),
                _ => None,
            };
            let items: Option<Vec<_>> = value.as_array()?.iter().map(pair).collect();
            Some(format!("@a(ss) [{}]", items?.join(", ")))
        }
    }
}

fn text(key: &Key, value: &Value) -> Option<String> {
    let text = value.as_str()?;
    let allowed = key.allowed.as_ref().is_none_or(|allowed| allowed.iter().any(|a| a == text));
    let matches = key.pattern.as_ref().is_none_or(|p| Regex::new(p).is_ok_and(|p| p.is_match(text)));
    (allowed && matches).then(|| gvariant::quote(text)).flatten()
}

/// 이 PC에 있는 파일의 주소만 받는다. 비어 있으면 그림이 없다는 뜻이다.
fn local_file(paths: &Paths, value: &Value) -> Option<String> {
    let uri = HomePaths::new(paths.home.as_deref()).show(value.as_str()?);
    let exists = uri.is_empty() || settings::local_path(&uri).is_some_and(|path| path.is_file());
    exists.then(|| gvariant::quote(&uri)).flatten()
}

/// 이 PC에 없는 앱을 빼면 지금 값과 같은지
pub fn differs_only_in_missing_apps(paths: &Paths, setting: &PlanSetting) -> bool {
    let definition = settings::definitions().ok().and_then(|all| all.into_iter().find(|d| d.id == setting.id));
    let (Some(definition), Some(current)) = (definition, &setting.current_values) else { return false };
    let folders = application_folders(paths);
    let is_installed = |app: &Value| app.as_str().is_some_and(|app| folders.iter().any(|f| f.join(app).is_file()));
    setting.values.iter().all(|(field, wanted)| {
        let Some(now) = current.get(field) else { return true };
        let is_app_list = definition.keys.iter().any(|key| key.desktop_files && key.field == *field);
        match wanted.as_array().filter(|_| is_app_list) {
            // 하나도 없으면 비우지 않으므로 같다고 하지 않는다.
            Some(wanted) => now.as_array().is_some_and(|now| !now.is_empty() && wanted.iter().filter(|a| is_installed(a)).eq(now)),
            None => now == wanted,
        }
    })
}

/// 설치된 앱만 남긴다. 하나도 없으면 지금 목록을 비우지 않도록 실패한다.
fn installed_apps(paths: &Paths, key: &Key, value: &Value, dropped: &mut Vec<String>) -> Option<String> {
    render(key, value)?;
    let folders = application_folders(paths);
    let is_installed = |app: &str| folders.iter().any(|folder| folder.join(app).is_file());
    let wanted = value.as_array()?;
    let (kept, missing): (Vec<_>, Vec<_>) = wanted.iter().cloned().partition(|app| app.as_str().is_some_and(is_installed));
    dropped.extend(missing.iter().filter_map(Value::as_str).map(String::from));
    if kept.is_empty() && !wanted.is_empty() {
        return None;
    }
    render(key, &kept.into())
}

/// 앱의 `.desktop` 파일이 있는 폴더. apt, snap, flatpak(시스템, 사용자), 직접 만든 것
fn application_folders(paths: &Paths) -> Vec<PathBuf> {
    let system = [
        "usr/share/applications",
        "usr/local/share/applications",
        "var/lib/snapd/desktop/applications",
        "var/lib/flatpak/exports/share/applications",
    ];
    let user = [".local/share/applications", ".local/share/flatpak/exports/share/applications"];
    let user = paths.home.iter().flat_map(|home| user.map(|folder| home.join(folder)));
    system.map(|folder| paths.root.join(folder)).into_iter().chain(user).collect()
}

fn bad(why: String) -> ApiError {
    ApiError::new(ErrorCode::BadValue).detail(why)
}

fn unreadable(error: RunError) -> ApiError {
    bad(error.to_string())
}

fn refused(error: RunError) -> ApiError {
    ApiError::new(ErrorCode::InstallFailed).detail(error.to_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{
        collections::HashMap,
        fs,
        sync::{Arc, Mutex},
    };

    use serde_json::json;

    use super::*;

    /// 값을 기억하는 가짜 gsettings
    pub struct Store {
        pub values: Mutex<HashMap<String, String>>,
        defaults: HashMap<String, String>,
        /// 이 키는 쓰지 못한다.
        pub locked: Option<&'static str>,
    }

    impl Store {
        pub fn new() -> Self {
            let defaults = [
                ("org.gnome.desktop.interface color-scheme", "'default'"),
                ("org.gnome.desktop.interface gtk-theme", "'Yaru'"),
                ("org.gnome.desktop.interface icon-theme", "'Yaru'"),
                ("org.gnome.desktop.interface text-scaling-factor", "1.0"),
                ("org.gnome.desktop.background picture-uri", "''"),
                ("org.gnome.shell favorite-apps", "['a.desktop']"),
                ("org.gnome.desktop.input-sources sources", "[('xkb', 'us')]"),
                ("org.gnome.desktop.peripherals.keyboard delay", "uint32 500"),
            ];
            Self {
                values: Mutex::default(),
                defaults: defaults.map(|(key, value)| (key.into(), value.into())).into(),
                locked: None,
            }
        }
    }

    impl Runner for Store {
        fn run(&self, program: Program, args: &[&str]) -> Result<String, RunError> {
            let [action, schema, key, rest @ ..] = args else { return Ok(String::new()) };
            let name = format!("{schema} {key}");
            let default = self.defaults.get(&name).ok_or(RunError::Failed("No such key".into()))?;
            let mut values = self.values.lock().unwrap();
            match (*action, program) {
                ("get", Program::Gsettings) => Ok(values.get(&name).unwrap_or(default).clone()),
                ("get", _) => Ok(default.clone()),
                ("set", _) if self.locked != Some(key) => {
                    values.insert(name, rest[0].into());
                    Ok(String::new())
                }
                ("reset", _) => {
                    values.remove(&name);
                    Ok(String::new())
                }
                _ => Err(RunError::Failed("The key is not writable".into())),
            }
        }
    }

    impl Runner for Arc<Store> {
        fn run(&self, program: Program, args: &[&str]) -> Result<String, RunError> {
            (**self).run(program, args)
        }
    }

    fn setting(id: &str, values: Value) -> Setting {
        Setting { id: id.into(), label: id.into(), values: values.as_object().unwrap().clone() }
    }

    fn paths() -> Paths {
        Paths { root: "/nonexistent".into(), home: Some("/home/lee".into()) }
    }

    fn text(id: &str, values: Value) -> Result<String, ErrorCode> {
        let prepared = prepare(&Store::new(), &paths(), &setting(id, values));
        prepared.map(|p| p.changes.into_iter().map(|c| c.text).collect::<Vec<_>>().join(" ")).map_err(|e| e.code)
    }

    #[test]
    fn writes_every_type_the_way_gsettings_reads() {
        assert_eq!(text("appearance.darkMode", json!({ "colorScheme": "prefer-dark" })).unwrap(), "'prefer-dark'");
        assert_eq!(text("appearance.textScale", json!({ "scale": 1.25 })).unwrap(), "1.25");
        assert_eq!(text("appearance.textScale", json!({ "scale": 1 })).unwrap(), "1.0");
        let sources = json!({ "sources": [["xkb", "kr"], ["ibus", "hangul"]] });
        assert_eq!(text("input.sources", sources).unwrap(), "@a(ss) [('xkb', 'kr'), ('ibus', 'hangul')]");
        assert_eq!(text("input.sources", json!({ "sources": [] })).unwrap(), "@a(ss) []");
        assert_eq!(text("dock.favorites", json!({ "apps": [] })).unwrap(), "@as []");
        // 이 OS 버전에 없는 선택 키는 건너뛴다.
        let values = json!({ "colorScheme": "default", "accentColor": "red" });
        assert_eq!(text("appearance.darkMode", values).unwrap(), "'default'");
    }

    #[test]
    fn refuses_values_outside_the_list() {
        for (id, values) in [
            ("appearance.darkMode", json!({ "colorScheme": "purple" })),
            ("appearance.darkMode", json!({ "gtkTheme": "../../x" })),
            ("appearance.darkMode", json!({ "colorScheme": true })),
            ("appearance.textScale", json!({ "scale": 100 })),
            ("appearance.textScale", json!({ "scale": "1" })),
            ("keyboard.repeat", json!({ "delay": 500.5 })),
            ("keyboard.repeat", json!({ "delay": -1 })),
            ("input.sources", json!({ "sources": [["xkb"]] })),
            ("input.sources", json!({ "sources": [["xkb", "us'); x"]] })),
            ("dock.favorites", json!({ "apps": ["not-installed.desktop"] })),
            ("appearance.background", json!({ "light": "file:///nonexistent.png" })),
            ("appearance.background", json!({ "light": "https://example.com/a.png" })),
            ("dock.position", json!({ "position": "LEFT" })),
            ("no.such", json!({ "x": 1 })),
            ("appearance.textScale", json!({ "other": 1 })),
        ] {
            assert_eq!(text(id, values.clone()), Err(ErrorCode::BadValue), "{id} {values}");
        }
    }

    #[test]
    fn keeps_only_installed_favorites() {
        let root = std::env::temp_dir().join(format!("program-memory-favorites-{}", std::process::id()));
        let folder = root.join("usr/share/applications");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("b.desktop"), "").unwrap();
        let paths = Paths { root: root.clone(), home: None };
        let wanted = setting("dock.favorites", json!({ "apps": ["b.desktop", "gone.desktop"] }));
        let prepared = prepare(&Store::new(), &paths, &wanted).unwrap();
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(prepared.changes[0].text, "@as ['b.desktop']");
        assert_eq!(prepared.dropped, ["gone.desktop"]);
    }

    #[test]
    fn reverting_brings_back_the_values_before() {
        let store = Store::new();
        store.run(Program::Gsettings, &["set", "org.gnome.desktop.interface", "gtk-theme", "'Mine'"]).unwrap();
        let before = store.values.lock().unwrap().clone();
        let wanted = setting("appearance.darkMode", json!({ "colorScheme": "prefer-dark", "gtkTheme": "Yaru-dark" }));
        let changes = prepare(&store, &paths(), &wanted).unwrap().changes;
        let saved = save(&store, &wanted.id, &changes).unwrap();
        apply(&store, &changes, &saved).unwrap();
        assert_eq!(store.values.lock().unwrap()["org.gnome.desktop.interface color-scheme"], "'prefer-dark'");
        revert(&store, &saved).unwrap();
        // 기본값이던 키는 값을 쓰지 않은 상태로 돌아간다.
        assert_eq!(*store.values.lock().unwrap(), before);
    }

    #[test]
    fn does_not_leave_a_setting_half_changed() {
        let mut store = Store::new();
        store.locked = Some("gtk-theme");
        let wanted = setting("appearance.darkMode", json!({ "colorScheme": "prefer-dark", "gtkTheme": "Yaru-dark" }));
        let changes = prepare(&store, &paths(), &wanted).unwrap().changes;
        let saved = save(&store, &wanted.id, &changes).unwrap();
        assert_eq!(apply(&store, &changes, &saved).unwrap_err().code, ErrorCode::InstallFailed);
        assert!(store.values.lock().unwrap().is_empty());
    }
}
