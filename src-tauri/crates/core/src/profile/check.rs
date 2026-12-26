//! 프로필에 적힌 값이 규격에 맞는지 본다. schemas/profile-v1.schema.json과 같은 규칙이다.
//! 복원할 때 이름이 명령의 인자로 쓰이므로 옵션이나 셸 글자처럼 보이는 값은 모두 거절한다.

use std::{collections::HashSet, sync::LazyLock};

use regex::Regex;
use serde_json::Value;

use super::Profile;
use crate::{
    journal::{LogEntry, Step},
    model::{Manual, Package, PackageDetail, Repository, RepositoryKind, RepositorySource, Setting},
};

/// 어느 칸이 왜 틀렸는지. 로그에만 남긴다.
type Check = Result<(), String>;

const MAX_SHORT: usize = 255;
const MAX_URL: usize = 2048;
const MAX_KEY: usize = 262_144;

macro_rules! pattern {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new($pattern).expect("고정된 정규식"));
    };
}

/// 화면에 보이지 않거나 글자 순서를 뒤집어 다른 이름처럼 보이게 하는 문자
const HIDDEN: &str = r"\x00-\x1f\x7f-\u{9f}\u{61c}\u{200b}\u{200e}\u{200f}\u{2028}-\u{202e}\u{2060}-\u{2069}\u{feff}";

pattern!(TEXT, &format!("^[^{HIDDEN}]+$"));
pattern!(HIDDEN_CHARS, &format!("[{HIDDEN}]"));
pattern!(TOKEN, r"^[A-Za-z0-9./][A-Za-z0-9._/+-]*$");
pattern!(URL, r"^https?://[^\s@/?#]+(/[^\s]*)?$");
pattern!(REPOSITORY_ID, r"^(ppa|apt|flatpak):[A-Za-z0-9][A-Za-z0-9._/-]*$");
pattern!(REMOTE, r"^[A-Za-z0-9][A-Za-z0-9._-]*$");
pattern!(APT_NAME, r"^[a-z0-9][a-z0-9+.-]+(:[a-z0-9]+)?$");
pattern!(SNAP_NAME, r"^[a-z0-9]+(-[a-z0-9]+)*(_[a-z0-9]{1,10})?$");
pattern!(FLATPAK_NAME, r"^[A-Za-z_][A-Za-z0-9_-]*(\.[A-Za-z0-9_-]+){2,}$");
pattern!(SETTING_ID, r"^[a-z][A-Za-z0-9]*(\.[a-z][A-Za-z0-9]*)+$");
pattern!(LOG_CODE, r"^[A-Z][A-Z0-9_]*$");
pattern!(BASE64, r"^[A-Za-z0-9+/=]+$");
pattern!(
    ARMOR,
    r"^-----BEGIN PGP PUBLIC KEY BLOCK-----[A-Za-z0-9+/=:.,()<>@ \r\n_-]*-----END PGP PUBLIC KEY BLOCK-----\s*$"
);

pub fn profile(profile: &Profile) -> Check {
    ensure(!profile.app_version.is_empty(), "appVersion")?;
    time("createdAt", &profile.created_at)?;
    let source = &profile.source;
    ensure(matches!(source.os.as_str(), "ubuntu" | "macos" | "windows"), "source.os")?;
    matches("source.version", &source.version, &TEXT, MAX_SHORT)?;
    matches("source.name", &source.name, &TEXT, MAX_SHORT)?;
    ensure(!source.arch.is_empty(), "source.arch")?;

    ensure(profile.repositories.len() <= 500, "repositories: 너무 많음")?;
    ensure(profile.packages.len() <= 10_000, "packages: 너무 많음")?;
    ensure(profile.settings.len() <= 1_000, "settings: 너무 많음")?;
    ensure(profile.manual.len() <= 1_000, "manual: 너무 많음")?;
    ensure(profile.record_log.len() <= 10_000, "recordLog: 너무 많음")?;

    profile.repositories.iter().try_for_each(repository)?;
    profile.packages.iter().try_for_each(package)?;
    profile.settings.iter().try_for_each(setting)?;
    profile.manual.iter().try_for_each(manual)?;
    profile.record_log.iter().try_for_each(log_entry)?;

    let repositories = unique(profile.repositories.iter().map(|r| r.id.as_str()))?;
    unique(
        (profile.packages.iter().map(|p| p.id.as_str()))
            .chain(profile.settings.iter().map(|s| s.id.as_str()))
            .chain(profile.manual.iter().map(|m| m.id.as_str())),
    )?;
    for package in &profile.packages {
        if let Some(id) = &package.repository {
            ensure(repositories.contains(id.as_str()), format!("{}: 저장소 {id}가 없음", package.id))?;
        }
    }
    Ok(())
}

pub fn repository(repository: &Repository) -> Check {
    let id = &repository.id;
    ensure(id.len() <= 300 && REPOSITORY_ID.is_match(id), format!("저장소 ID {id:?}"))?;
    matches("label", &repository.label, &TEXT, MAX_SHORT)?;
    match (&repository.source, repository.kind) {
        (
            RepositorySource::Apt { types, uris, suites, components, architectures, signing_key },
            RepositoryKind::Ppa | RepositoryKind::Apt,
        ) => {
            ensure(!types.is_empty() && !uris.is_empty() && !suites.is_empty(), format!("{id}: 빈 칸"))?;
            ensure(types.iter().all(|t| t == "deb" || t == "deb-src"), format!("{id}: types"))?;
            uris.iter().try_for_each(|uri| matches("uris", uri, &URL, MAX_URL))?;
            for token in suites.iter().chain(components).chain(architectures) {
                matches(id, token, &TOKEN, MAX_SHORT)?;
            }
            key(id, signing_key, &ARMOR)
        }
        (RepositorySource::Flatpak { remote, url, signing_key }, RepositoryKind::Flatpak) => {
            self::remote(remote)?;
            matches("url", url, &URL, MAX_URL)?;
            key(id, signing_key, &BASE64)
        }
        _ => Err(format!("{id}: kind와 내용이 다름")),
    }
}

/// 모르는 `manager`는 통과한다. 복원할 때 그 항목만 "복원 불가"로 보인다.
pub fn package(package: &Package) -> Check {
    let id = &package.id;
    ensure(!id.is_empty() && id.len() <= 600, format!("패키지 ID {id:?}"))?;
    matches("name", &package.name, &TEXT, MAX_SHORT)?;
    matches("label", &package.label, &TEXT, MAX_SHORT)?;
    if let Some(repository) = &package.repository {
        matches("repository", repository, &REPOSITORY_ID, 300)?;
    }
    match (package.manager.as_str(), &package.detail) {
        ("", _) => Err(format!("{id}: manager")),
        ("apt", _) => matches("name", &package.name, &APT_NAME, MAX_SHORT),
        ("snap", Some(PackageDetail::Snap { channel, .. })) => {
            snap(&package.name, channel)
        }
        ("flatpak", Some(PackageDetail::Flatpak { branch, .. })) => {
            ensure(package.repository.is_some(), format!("{id}: repository"))?;
            flatpak(&package.name, branch)
        }
        ("snap" | "flatpak", _) => Err(format!("{id}: 필수 칸이 없음")),
        _ => Ok(()),
    }
}

/// 프로그램이 스스로 적은 이름을 프로필에 담을 수 있게 다듬는다.
pub fn clean(name: &str) -> String {
    HIDDEN_CHARS.replace_all(name, "").trim().chars().take(MAX_SHORT).collect()
}

/// 설치 명령에 넣을 이름. apt는 "curl-"를 curl을 지우라는 뜻으로 읽는다.
pub fn apt_name(name: &str) -> Check {
    matches("name", name, &APT_NAME, MAX_SHORT)?;
    ensure(!name.ends_with('-'), format!("name: {name:?}"))
}

pub fn snap(name: &str, channel: &str) -> Check {
    matches("name", name, &SNAP_NAME, MAX_SHORT)?;
    matches("channel", channel, &TOKEN, MAX_SHORT)
}

pub fn flatpak(name: &str, branch: &str) -> Check {
    matches("name", name, &FLATPAK_NAME, MAX_SHORT)?;
    matches("branch", branch, &TOKEN, MAX_SHORT)
}

pub fn remote(name: &str) -> Check {
    matches("remote", name, &REMOTE, MAX_SHORT)
}

fn setting(setting: &Setting) -> Check {
    matches("설정 ID", &setting.id, &SETTING_ID, MAX_SHORT)?;
    matches("label", &setting.label, &TEXT, MAX_SHORT)?;
    ensure(!setting.values.is_empty(), format!("{}: values", setting.id))?;
    ensure(setting.values.values().all(is_setting_value), format!("{}: 값의 종류", setting.id))
}

/// 참거짓, 수, 글, 글의 배열, 글 묶음의 배열
fn is_setting_value(value: &Value) -> bool {
    match value {
        Value::Bool(_) | Value::Number(_) | Value::String(_) => true,
        Value::Array(items) => items.iter().all(|item| match item {
            Value::String(_) => true,
            Value::Array(parts) => parts.iter().all(Value::is_string),
            _ => false,
        }),
        Value::Null | Value::Object(_) => false,
    }
}

fn manual(manual: &Manual) -> Check {
    ensure(!manual.id.is_empty(), "manual.id")?;
    matches("name", &manual.name, &TEXT, MAX_SHORT)?;
    manual.url.iter().try_for_each(|url| matches("url", url, &URL, MAX_URL))
}

fn log_entry(entry: &LogEntry) -> Check {
    time("recordLog.time", &entry.time)?;
    ensure(entry.step != Step::Restore, "recordLog.step")?;
    matches("recordLog.code", &entry.code, &LOG_CODE, MAX_SHORT)
}

fn key(id: &str, key: &Option<String>, pattern: &Regex) -> Check {
    match key {
        // 키 전체를 오류에 싣지 않는다.
        Some(key) => {
            ensure(key.len() <= MAX_KEY && pattern.is_match(key), format!("{id}: signingKey"))
        }
        None => Ok(()),
    }
}

fn time(field: &str, value: &str) -> Check {
    ensure(chrono::DateTime::parse_from_rfc3339(value).is_ok(), format!("{field}: 시각이 아님"))
}

fn matches(field: &str, value: &str, pattern: &Regex, max: usize) -> Check {
    ensure(
        value.chars().count() <= max && pattern.is_match(value),
        format!("{field}: {:?}", value.chars().take(80).collect::<String>()),
    )
}

fn unique<'a>(ids: impl Iterator<Item = &'a str>) -> Result<HashSet<&'a str>, String> {
    let mut seen = HashSet::new();
    for id in ids {
        ensure(seen.insert(id), format!("{id}: 겹치는 ID"))?;
    }
    Ok(seen)
}

fn ensure(ok: bool, message: impl Into<String>) -> Check {
    if ok { Ok(()) } else { Err(message.into()) }
}
