//! 프로필 파일을 읽고 쓴다.

use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use serde_json::Value;

use super::{FORMAT, Profile, check, checksum};
use crate::{ApiError, ErrorCode, safe_write, system::PROFILE_SCHEMA_VERSION};

pub const EXTENSION: &str = ".pcprofile";

const MAX_SIZE: u64 = 32 * 1024 * 1024;

/// USB에 흔한 FAT와 Windows에서 못 쓰는 글자
const FORBIDDEN: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// 사용자가 적은 이름을 확인하고 확장자를 붙인다.
pub fn file_name(input: &str) -> Result<String, ApiError> {
    let name = input.trim();
    let stem = name.strip_suffix(EXTENSION).unwrap_or(name);
    let bad = stem.is_empty()
        || stem.starts_with('.')
        || stem.ends_with(['.', ' '])
        || stem.contains(FORBIDDEN)
        || stem.contains(char::is_control)
        || stem.len() + EXTENSION.len() > 255;
    if bad {
        return Err(ApiError::new(ErrorCode::BadFileName));
    }
    Ok(format!("{stem}{EXTENSION}"))
}

/// `overwrite`가 아니면 같은 이름의 파일을 건드리지 않는다.
pub fn save(profile: &Profile, dir: &Path, name: &str, overwrite: bool) -> Result<PathBuf, ApiError> {
    let path = dir.join(file_name(name)?);
    if path.exists() && !(overwrite && path.is_file()) {
        return Err(ApiError::new(ErrorCode::FileExists));
    }
    let internal = |e: serde_json::Error| ApiError::new(ErrorCode::Internal).detail(e.to_string());
    let content = serde_json::to_value(profile).map_err(internal)?;
    let profile = Profile { checksum: Some(checksum::of(&content)), ..profile.clone() };
    let mut bytes = serde_json::to_vec_pretty(&profile).map_err(internal)?;
    bytes.push(b'\n');

    // 저장하고도 못 여는 파일이 되지 않도록 쓰기 전에 읽어 본다.
    if parse(&bytes)? != profile {
        return Err(ApiError::new(ErrorCode::VerifyFailed));
    }
    safe_write::write(&path, &bytes)?;
    Ok(path)
}

pub fn read(path: &Path) -> Result<Profile, ApiError> {
    // 장치나 파이프를 열면 읽기가 끝나지 않는다.
    if !path.is_file() {
        return Err(ApiError::new(ErrorCode::NotReadable));
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_SIZE + 1).read_to_end(&mut bytes))
        .map_err(|e| ApiError::new(ErrorCode::NotReadable).detail(e.to_string()))?;
    if bytes.len() as u64 > MAX_SIZE {
        return Err(bad("32MB보다 큼"));
    }
    parse(&bytes)
}

fn parse(bytes: &[u8]) -> Result<Profile, ApiError> {
    let value: Value = serde_json::from_slice(bytes).map_err(|e| bad(e.to_string()))?;
    if value["format"] != FORMAT {
        return Err(bad("format"));
    }
    // 새 형식은 모양이 달라 못 읽을 수 있으므로 버전부터 본다.
    match value["schemaVersion"].as_u64() {
        Some(version) if version == u64::from(PROFILE_SCHEMA_VERSION) => {}
        Some(version) if version > u64::from(PROFILE_SCHEMA_VERSION) => {
            return Err(ApiError::new(ErrorCode::NewerProfile));
        }
        _ => return Err(bad("schemaVersion")),
    }
    let is_changed = value.get(checksum::FIELD).is_some_and(|written| *written != checksum::of(&value));
    let mut profile: Profile = serde_json::from_value(value).map_err(|e| bad(e.to_string()))?;
    check::profile(&profile).map_err(bad)?;
    profile.is_changed = is_changed;
    Ok(profile)
}

fn bad(detail: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::BadProfile).detail(detail)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;

    use super::*;

    const EXAMPLE: &str = include_str!("../../../../../schemas/examples/profile-v1.pcprofile");

    fn example() -> Value {
        serde_json::from_str(EXAMPLE).unwrap()
    }

    fn parse_value(value: &Value) -> Result<Profile, ApiError> {
        parse(value.to_string().as_bytes())
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("program-memory-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn example_survives_reading_and_writing() {
        let profile = parse(EXAMPLE.as_bytes()).unwrap();
        assert_eq!(serde_json::to_value(&profile).unwrap(), example());
    }

    #[test]
    fn notices_a_changed_letter() {
        let dir = temp_dir("checksum");
        let path = save(&parse(EXAMPLE.as_bytes()).unwrap(), &dir, "a", false).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert!(text.contains("\"checksum\": \"sha256:"));
        let is_changed = |text: &str| parse(text.as_bytes()).unwrap().is_changed;
        assert!(!is_changed(&text));
        assert!(is_changed(&text.replacen("noble", "nobel", 1)));
        // 모양만 바뀌었거나 확인 값이 없던 때의 프로필
        assert!(!is_changed(&serde_json::from_str::<Value>(&text).unwrap().to_string()));
        assert!(!is_changed(EXAMPLE));
    }

    #[test]
    fn accepts_unknown_fields_and_managers() {
        let mut value = example();
        value["later"] = json!(1);
        value["packages"][0] = json!({ "id": "brew:git", "manager": "brew", "name": "git", "label": "Git", "x": 1 });
        assert_eq!(parse_value(&value).unwrap().packages[0].manager, "brew");
    }

    #[test]
    fn rejects_values_that_break_the_rules() {
        let cases = [
            ("/format", json!("other")),
            ("/schemaVersion", json!("1")),
            ("/createdAt", json!("yesterday")),
            ("/source/os", json!("linux")),
            ("/packages/0/name", json!("--allow-unauthenticated")),
            ("/packages/0/name", json!("git; rm -rf ~")),
            ("/packages/0/name", json!("git\n")),
            ("/packages/0/label", json!("evil\u{202e}tig")),
            ("/packages/0/label", json!("Fire\u{200b}fox")),
            ("/source/name", json!("Ubuntu\u{2066}24.04")),
            ("/packages/0/id", json!("apt:obs-studio")),
            ("/packages/1/repository", json!("apt:missing")),
            ("/packages/3/channel", json!("--dangerous")),
            ("/packages/3/classic", json!("yes")),
            ("/packages/4/scope", json!("root")),
            ("/packages/4/repository", Value::Null),
            ("/repositories/0/uris/0", json!("https://me:pw@example.com/")),
            ("/repositories/0/uris/0", json!("file:///etc")),
            ("/repositories/0/uris/0", json!("https://a.com/\nTrusted: yes")),
            ("/repositories/0/suites/0", json!("noble\nTrusted: yes")),
            ("/repositories/0/signingKey", json!("trust me")),
            ("/repositories/0/kind", json!("flatpak")),
            ("/repositories/0/types", json!([])),
            ("/repositories/2/remote", json!("--user")),
            ("/settings/0/id", json!("org.gnome.x y")),
            ("/settings/0/values", json!({})),
            ("/settings/0/values/colorScheme", json!({ "a": 1 })),
            ("/recordLog/0/code", json!("done")),
        ];
        for (pointer, bad) in cases {
            let mut value = example();
            *value.pointer_mut(pointer).unwrap() = bad.clone();
            let error = parse_value(&value).expect_err(&format!("{pointer} = {bad}"));
            assert_eq!(error.code, ErrorCode::BadProfile, "{pointer}");
        }
    }

    #[test]
    fn required_fields_must_be_present() {
        for field in ["repositories", "packages", "settings", "manual", "recordLog", "source"] {
            let mut value = example();
            value.as_object_mut().unwrap().remove(field);
            assert_eq!(parse_value(&value).unwrap_err().code, ErrorCode::BadProfile, "{field}");
        }
        let mut value = example();
        value["repositories"][0].as_object_mut().unwrap().remove("signingKey");
        assert!(parse_value(&value).is_err());
    }

    #[test]
    fn asks_to_update_for_newer_profiles() {
        let newer = json!({ "format": FORMAT, "schemaVersion": 2 });
        assert_eq!(parse_value(&newer).unwrap_err().code, ErrorCode::NewerProfile);
    }

    #[test]
    fn checks_file_names() {
        assert_eq!(file_name(" 내 PC ").unwrap(), "내 PC.pcprofile");
        assert_eq!(file_name("a.pcprofile").unwrap(), "a.pcprofile");
        let long = "가".repeat(100);
        for bad in ["", ".pcprofile", "../a", "a:b", "a?", ".hidden", "a.", "a\nb", &long] {
            assert_eq!(file_name(bad).unwrap_err().code, ErrorCode::BadFileName, "{bad:?}");
        }
    }

    #[test]
    fn overwrites_only_when_asked_and_leaves_no_temp_file() {
        let dir = temp_dir("save");
        let mut profile = parse(EXAMPLE.as_bytes()).unwrap();
        let path = save(&profile, &dir, "a", false).unwrap();

        profile.app_version = "9.9.9".into();
        assert_eq!(save(&profile, &dir, "a", false).unwrap_err().code, ErrorCode::FileExists);
        assert_ne!(read(&path).unwrap(), profile);
        save(&profile, &dir, "a", true).unwrap();
        assert_eq!(Profile { checksum: None, ..read(&path).unwrap() }, profile);

        let files = fs::read_dir(&dir).unwrap().count();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(files, 1);
    }

    #[test]
    fn never_replaces_a_folder() {
        let dir = temp_dir("folder");
        fs::create_dir_all(dir.join("a.pcprofile")).unwrap();
        let profile = parse(EXAMPLE.as_bytes()).unwrap();
        let error = save(&profile, &dir, "a", true).unwrap_err();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(error.code, ErrorCode::FileExists);
    }

    #[test]
    fn tells_why_it_could_not_save() {
        let profile = parse(EXAMPLE.as_bytes()).unwrap();
        let error = save(&profile, Path::new("/nonexistent"), "a", false).unwrap_err();
        assert_eq!(error.code, ErrorCode::NotWritable);
    }
}
