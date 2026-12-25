//! 연결된 드라이브에서 프로필을 찾는다. 읽기만 한다.

use std::{
    collections::HashSet,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use chrono::DateTime;
use serde::Serialize;

use super::{EXTENSION, Profile, read};
use crate::{ApiError, system::ProfileSource};

/// 드라이브의 맨 위 폴더에서 몇 단계 아래까지 볼지
const DEPTH: usize = 3;
/// 드라이브 하나를 살펴보는 시간
pub const TIME_LIMIT: Duration = Duration::from_secs(2);

/// 살펴볼 드라이브
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub path: PathBuf,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub path: String,
    pub dir: String,
    pub file_name: String,
    /// 직접 연 파일에는 없다.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drive_label: Option<String>,
    /// RFC 3339
    pub created_at: String,
    /// 예: "Ubuntu 24.04.4 LTS"
    pub os: String,
    /// 지금 PC와 OS 버전이 같은지. 24.04.3과 24.04.4는 같다.
    pub same_os: bool,
    pub programs: usize,
    pub settings: usize,
    pub manual: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unreadable {
    pub path: String,
    pub error: ApiError,
}

#[derive(Debug, Default, Serialize)]
pub struct Found {
    /// 최근에 기록한 것부터
    pub profiles: Vec<Summary>,
    /// 확장자는 프로필이지만 열 수 없는 파일
    pub unreadable: Vec<Unreadable>,
    /// 살펴본 드라이브 수
    pub drives: usize,
    /// 모든 드라이브를 끝까지 봤는지
    pub complete: bool,
}

/// 드라이브마다 동시에 찾는다. 느린 드라이브 하나가 나머지를 늦추지 않는다.
pub fn find(places: &[Place], here: &ProfileSource, limit: Duration) -> Found {
    let searched: Vec<_> = thread::scope(|s| {
        let handles: Vec<_> = places.iter().map(|place| s.spawn(move || search(&place.path, limit))).collect();
        handles.into_iter().map(|handle| handle.join().unwrap_or_default()).collect()
    });

    let mut found = Found { drives: places.len(), complete: true, ..Default::default() };
    // 같은 드라이브가 두 곳에 연결되어 있으면 같은 파일이 두 번 나온다.
    let mut seen = HashSet::new();
    for (place, search) in places.iter().zip(searched) {
        found.complete &= search.complete;
        for (path, result) in search.files {
            if fs::metadata(&path).is_ok_and(|m| !seen.insert((m.dev(), m.ino()))) {
                continue;
            }
            match result {
                Ok(profile) => found.profiles.push(summary(&path, &profile, Some(&place.label), here)),
                Err(error) => {
                    found.unreadable.push(Unreadable { path: path.to_string_lossy().into(), error });
                }
            }
        }
    }
    found.profiles.sort_by_key(|p| std::cmp::Reverse(DateTime::parse_from_rfc3339(&p.created_at).ok()));
    found
}

pub fn summary(path: &Path, profile: &Profile, drive: Option<&str>, here: &ProfileSource) -> Summary {
    let text = |part: Option<&Path>| part.unwrap_or(Path::new("")).to_string_lossy().into_owned();
    Summary {
        path: text(Some(path)),
        dir: text(path.parent()),
        file_name: text(path.file_name().map(Path::new)),
        drive_label: drive.map(Into::into),
        created_at: profile.created_at.clone(),
        os: profile.source.name.clone(),
        same_os: profile.source.os == here.os && profile.source.version == here.version,
        programs: profile.packages.len(),
        settings: profile.settings.len(),
        manual: profile.manual.len(),
    }
}

#[derive(Default)]
struct Search {
    files: Vec<(PathBuf, Result<Profile, ApiError>)>,
    complete: bool,
}

/// 가까운 폴더부터 본다. 숨김 폴더와 링크는 따라가지 않는다.
fn search(root: &Path, limit: Duration) -> Search {
    let started = Instant::now();
    let mut found = Search { files: Vec::new(), complete: true };
    let mut folders = vec![root.to_path_buf()];
    for _ in 0..=DEPTH {
        let mut next = Vec::new();
        for folder in folders {
            let Ok(entries) = fs::read_dir(&folder) else { continue };
            for entry in entries.flatten() {
                if started.elapsed() > limit {
                    found.complete = false;
                    return found;
                }
                let name = entry.file_name();
                let name = name.to_string_lossy();
                let Ok(kind) = entry.file_type() else { continue };
                if name.starts_with('.') {
                    continue;
                }
                if kind.is_dir() {
                    next.push(entry.path());
                } else if kind.is_file() && name.ends_with(EXTENSION) {
                    found.files.push((entry.path(), read(&entry.path())));
                }
            }
        }
        folders = next;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ErrorCode;

    const EXAMPLE: &str = include_str!("../../../../../schemas/examples/profile-v1.pcprofile");

    fn here() -> ProfileSource {
        ProfileSource {
            os: "ubuntu".into(),
            version: "24.04".into(),
            name: "Ubuntu 24.04.9 LTS".into(),
            codename: Some("noble".into()),
            arch: "amd64".into(),
            desktop: None,
        }
    }

    /// 드라이브를 흉내 낸 폴더. 끝나면 지운다.
    struct Drive(PathBuf);

    impl Drive {
        fn new(name: &str, files: &[(&str, &str)]) -> Self {
            let root = std::env::temp_dir().join(format!("program-memory-find-{name}-{}", std::process::id()));
            fs::create_dir_all(&root).unwrap();
            for (path, text) in files {
                let path = root.join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            }
            Self(root)
        }

        fn place(&self) -> Place {
            Place { path: self.0.clone(), label: "USB".into() }
        }

        fn find(&self) -> Found {
            find(&[self.place()], &here(), TIME_LIMIT)
        }
    }

    impl Drop for Drive {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn names(found: &Found) -> Vec<&str> {
        found.profiles.iter().map(|p| p.file_name.as_str()).collect()
    }

    fn made_at(time: &str) -> String {
        let mut value: serde_json::Value = serde_json::from_str(EXAMPLE).unwrap();
        value["createdAt"] = time.into();
        value.to_string()
    }

    #[test]
    fn looks_three_folders_deep_and_skips_hidden_ones() {
        let drive = Drive::new(
            "depth",
            &[
                ("top.pcprofile", EXAMPLE),
                ("a/b/c/deep.pcprofile", EXAMPLE),
                ("a/b/c/d/too-deep.pcprofile", EXAMPLE),
                (".Trash/old.pcprofile", EXAMPLE),
                ("notes.txt", "x"),
            ],
        );
        std::os::unix::fs::symlink(&drive.0, drive.0.join("loop")).unwrap();
        let found = drive.find();
        let mut names = names(&found);
        names.sort_unstable();
        assert_eq!(names, ["deep.pcprofile", "top.pcprofile"]);
        assert!(found.complete && found.unreadable.is_empty());
    }

    #[test]
    fn newest_record_comes_first() {
        // 시간대가 달라도 실제 시각으로 비교한다.
        let drive = Drive::new(
            "order",
            &[
                ("old.pcprofile", &made_at("2026-12-24T09:00:00+09:00")),
                ("new.pcprofile", &made_at("2026-12-24T01:00:00+00:00")),
            ],
        );
        assert_eq!(names(&drive.find()), ["new.pcprofile", "old.pcprofile"]);
    }

    #[test]
    fn broken_files_come_with_a_reason() {
        let newer = r#"{"format":"program-memory-profile","schemaVersion":2}"#;
        let drive = Drive::new("broken", &[("a.pcprofile", "{"), ("b.pcprofile", newer), ("c.pcprofile", EXAMPLE)]);
        let found = drive.find();
        assert_eq!(names(&found), ["c.pcprofile"]);
        let mut codes: Vec<_> = found.unreadable.iter().map(|u| (&u.path, u.error.code)).collect();
        codes.sort_unstable_by_key(|(path, _)| path.to_string());
        assert_eq!([codes[0].1, codes[1].1], [ErrorCode::BadProfile, ErrorCode::NewerProfile]);
    }

    #[test]
    fn a_drive_connected_twice_counts_once() {
        let drive = Drive::new("twice", &[("a.pcprofile", EXAMPLE)]);
        assert_eq!(find(&[drive.place(), drive.place()], &here(), TIME_LIMIT).profiles.len(), 1);
    }

    #[test]
    fn says_when_it_ran_out_of_time() {
        let drive = Drive::new("slow", &[("a.pcprofile", EXAMPLE)]);
        assert!(!find(&[drive.place()], &here(), Duration::ZERO).complete);
    }

    #[test]
    fn point_releases_are_the_same_os() {
        let drive = Drive::new("os", &[("a.pcprofile", EXAMPLE)]);
        assert!(drive.find().profiles[0].same_os);
        let other = ProfileSource { version: "26.04".into(), ..here() };
        assert!(!find(&[drive.place()], &other, TIME_LIMIT).profiles[0].same_os);
    }
}
