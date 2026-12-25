//! 도중에 멈춰도 반쪽짜리 파일이 남지 않게 쓴다.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use crate::{ApiError, ErrorCode};

/// 임시 파일에 쓰고, 다시 읽어 확인한 뒤 이름을 바꾼다. 실패하면 `path`에 있던 파일은 그대로다.
pub fn write(path: &Path, bytes: &[u8]) -> Result<(), ApiError> {
    let dir = path.parent().unwrap_or(Path::new("/"));
    let temp = TempFile::create(dir).map_err(write_error)?;
    temp.write(bytes).map_err(write_error)?;
    if fs::read(&temp.path).ok().as_deref() != Some(bytes) {
        return Err(ApiError::new(ErrorCode::VerifyFailed));
    }
    fs::rename(&temp.path, path).map_err(write_error)?;
    // 이름 바꾸기까지 디스크에 내려쓴다. 지원하지 않는 파일 시스템도 있어 실패는 무시한다.
    let _ = File::open(dir).and_then(|dir| dir.sync_all());
    Ok(())
}

fn write_error(error: io::Error) -> ApiError {
    use io::ErrorKind::*;
    let code = match error.kind() {
        StorageFull | QuotaExceeded | FileTooLarge => ErrorCode::NoSpace,
        _ => ErrorCode::NotWritable,
    };
    ApiError::new(code).detail(error.to_string())
}

/// 이름을 바꾸기 전에 버려지면 지워지는 파일
struct TempFile {
    path: PathBuf,
}

impl TempFile {
    fn create(dir: &Path) -> io::Result<Self> {
        let path = dir.join(format!(".program-memory-{}.tmp", std::process::id()));
        match fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        OpenOptions::new().write(true).create_new(true).open(&path)?;
        Ok(Self { path })
    }

    fn write(&self, bytes: &[u8]) -> io::Result<()> {
        let mut file = OpenOptions::new().write(true).open(&self.path)?;
        file.write_all(bytes)?;
        file.sync_all()
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        // 이름을 바꾼 뒤에는 이 경로에 파일이 없다.
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_why_it_could_not_write() {
        let error = write(Path::new("/nonexistent/a"), b"x").unwrap_err();
        assert_eq!(error.code, ErrorCode::NotWritable);
        assert_eq!(write_error(io::ErrorKind::StorageFull.into()).code, ErrorCode::NoSpace);
    }
}
