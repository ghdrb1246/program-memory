//! 화면이 만든 로그 글을 사용자가 고른 곳에 저장한다.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

use crate::{ApiError, ErrorCode, privacy::HomePaths, safe_write};

pub const EXTENSION: &str = "txt";

const MAX_SIZE: usize = 1024 * 1024;

/// 저장한 경로를 돌려준다. 남에게 보낼 수 있는 파일이라 사용자 이름이 든 경로를 가린다.
pub fn save(picked: &Path, text: &str, home: Option<&Path>) -> Result<PathBuf, ApiError> {
    if text.len() > MAX_SIZE {
        return Err(ApiError::new(ErrorCode::Internal).detail("로그가 1MB보다 큼"));
    }
    let mut path = picked.to_path_buf();
    if path.extension() != Some(OsStr::new(EXTENSION)) {
        path.as_mut_os_string().push(format!(".{EXTENSION}"));
        // 덮어쓸지는 저장 창이 묻는데, 이 이름은 묻지 않았다.
        if path.exists() {
            return Err(ApiError::new(ErrorCode::FileExists));
        }
    }
    safe_write::write(&path, HomePaths::new(home).hide(text).as_bytes())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn with_dir(name: &str, test: impl FnOnce(&Path)) {
        let dir = std::env::temp_dir().join(format!("program-memory-log-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        test(&dir);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saves_as_text_without_the_users_name() {
        with_dir("save", |dir| {
            let home = Some(Path::new("/home/kim"));
            let path = save(&dir.join("log.txt"), "저장함: /media/kim/USB/a.pcprofile", home).unwrap();
            assert_eq!(path, dir.join("log.txt"));
            assert_eq!(fs::read_to_string(path).unwrap(), "저장함: /media/~/USB/a.pcprofile");
        });
    }

    #[test]
    fn only_writes_text_files() {
        with_dir("extension", |dir| {
            let (picked, added) = (dir.join("a.desktop"), dir.join("a.desktop.txt"));
            assert_eq!(save(&picked, "1", None).unwrap(), added);
            // 묻지 않은 이름은 덮어쓰지 않고, 고른 이름은 덮어쓴다.
            assert_eq!(save(&picked, "2", None).unwrap_err().code, ErrorCode::FileExists);
            save(&added, "2", None).unwrap();
            assert_eq!(fs::read_to_string(added).unwrap(), "2");
            assert!(!picked.exists());
        });
    }

    #[test]
    fn refuses_a_huge_text() {
        with_dir("size", |dir| {
            assert!(save(&dir.join("a.txt"), &"a".repeat(MAX_SIZE + 1), None).is_err());
            assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
        });
    }
}
