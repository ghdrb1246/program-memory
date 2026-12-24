//! 포맷 후 이 앱을 다시 설치할 `.deb`를 프로필 옆에 복사한다.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::{
    ApiError, ErrorCode,
    runner::{Program, RunError, Runner},
    safe_write,
};

/// `.deb`의 패키지 이름. tauri.linux.conf.json의 productName과 같다.
pub const PACKAGE: &str = "program-memory";
const FILE_NAME: &str = "program-memory-installer.deb";
const MAX_SIZE: u64 = 300 * 1024 * 1024;

/// `arch`는 이 PC의 패키지 구조 이름. 예: "amd64"
pub fn copy(runner: &dyn Runner, deb: &Path, dir: &Path, arch: &str) -> Result<PathBuf, ApiError> {
    check(runner, deb, arch)?;
    let to = dir.join(FILE_NAME);
    // 이미 복사해 둔 파일을 고르면 할 일이 없다.
    if fs::canonicalize(deb).ok().zip(fs::canonicalize(&to).ok()).is_some_and(|(a, b)| a == b) {
        return Ok(to);
    }
    let bytes = fs::read(deb).map_err(not_readable)?;
    safe_write::write(&to, &bytes)?;
    Ok(to)
}

fn check(runner: &dyn Runner, deb: &Path, arch: &str) -> Result<(), ApiError> {
    if !deb.is_absolute() {
        return Err(bad("절대 경로가 아님"));
    }
    let path = deb.to_string_lossy();
    let args = ["--field", &path, "Package", "Architecture"];
    let fields = runner.run(Program::DpkgDeb, &args).map_err(run_error)?;
    let has = |field: &str, value: &str| {
        fields.lines().any(|line| line.split_once(':').is_some_and(|(k, v)| k == field && v.trim() == value))
    };
    if !has("Package", PACKAGE) || !(has("Architecture", arch) || has("Architecture", "all")) {
        return Err(bad(&fields.lines().collect::<Vec<_>>().join(", ")));
    }
    if fs::metadata(deb).map_err(not_readable)?.len() > MAX_SIZE {
        return Err(bad("파일이 너무 큼"));
    }
    // 받다가 잘린 파일도 이름은 맞게 나온다. 끝까지 풀어 본다.
    runner.run(Program::DpkgDeb, &["--contents", &path]).map_err(run_error)?;
    Ok(())
}

fn run_error(error: RunError) -> ApiError {
    match error {
        RunError::Failed(message) => bad(&message),
        e => ApiError::new(ErrorCode::Internal).detail(e.to_string()),
    }
}

fn not_readable(error: io::Error) -> ApiError {
    ApiError::new(ErrorCode::NotReadable).detail(error.to_string())
}

fn bad(detail: &str) -> ApiError {
    ApiError::new(ErrorCode::BadInstaller).detail(detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::fake::FakeRunner;

    fn check_fields(fields: &str) -> Result<(), ApiError> {
        // 내용은 가짜 runner가 답하므로 있는 파일이면 된다.
        let deb = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let path = deb.to_string_lossy();
        let runner = FakeRunner::default()
            .with(Program::DpkgDeb, &format!("--field {path}"), fields)
            .with(Program::DpkgDeb, &format!("--contents {path}"), "");
        check(&runner, &deb, "amd64")
    }

    #[test]
    fn accepts_only_this_apps_installer() {
        check_fields("Package: program-memory\nArchitecture: amd64\n").unwrap();
        for other in [
            "Package: code\nArchitecture: amd64\n",
            "Package: program-memory-extra\nArchitecture: amd64\n",
            "Package: program-memory\nArchitecture: arm64\n",
            "",
        ] {
            assert_eq!(check_fields(other).unwrap_err().code, ErrorCode::BadInstaller, "{other}");
        }
    }

    #[test]
    fn a_broken_file_is_not_an_installer() {
        let runner = FakeRunner::default()
            .failing(Program::DpkgDeb, RunError::Failed("not a Debian format archive".into()));
        let error = check(&runner, Path::new("/a.deb"), "amd64").unwrap_err();
        assert_eq!(error.code, ErrorCode::BadInstaller);
    }
}
