//! 포맷 후 이 앱을 다시 설치할 `.deb`를 만든다.
//!
//! 설치할 때 받은 파일은 PC에 남아 있지 않을 수 있어, 설치된 파일을 dpkg의 기록대로 다시 묶는다.

use std::{
    fs, io,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    ApiError, ErrorCode,
    runner::{Program, RunError, Runner},
    safe_write,
};

/// `.deb`의 패키지 이름. tauri.linux.conf.json의 productName과 같다.
pub const PACKAGE: &str = "program-memory";
/// 이 앱의 패키지. 서버에는 화면이 없는 것을 설치한다. 기록하고 복원하는 목록에서 뺀다.
pub const OWN_PACKAGES: &[&str] = &[PACKAGE, "program-memory-cli"];
const FILE_NAME: &str = "program-memory-installer.deb";
const MAX_SIZE: u64 = 300 * 1024 * 1024;

/// 설치 파일을 `dir`에 만들고 경로를 돌려준다. `root`는 앱이 설치된 곳으로, 시험할 때만 바꾼다.
/// `arch`는 이 PC의 패키지 구조 이름. 예: "amd64"
pub fn save(runner: &dyn Runner, root: &Path, dir: &Path, arch: &str) -> Result<PathBuf, ApiError> {
    if !dir.is_absolute() {
        return Err(ApiError::new(ErrorCode::NotWritable).detail("절대 경로가 아님"));
    }
    // 앱을 직접 빌드해 실행했으면 dpkg에 기록이 없다.
    let status = runner
        .run(Program::DpkgQuery, &["--status", PACKAGE])
        .map_err(|e| ApiError::new(ErrorCode::InstallerUnavailable).detail(e.to_string()))?;
    let staging = Staging::create().map_err(build_error)?;
    let tree = staging.0.join("tree");
    pack(runner, root, &tree, &status)?;

    let deb = staging.0.join(FILE_NAME);
    // 받는 PC에서 파일이 모두 root 소유가 되게 한다.
    let args = ["--root-owner-group", "-Zgzip", "--build", &tree.to_string_lossy(), &deb.to_string_lossy()];
    runner.run(Program::DpkgDeb, &args).map_err(build_error)?;
    check(runner, &deb, arch)?;

    let to = dir.join(FILE_NAME);
    safe_write::write(&to, &fs::read(&deb).map_err(build_error)?)?;
    Ok(to)
}

/// `dpkg-deb`가 묶을 폴더를 만든다.
fn pack(runner: &dyn Runner, root: &Path, tree: &Path, status: &str) -> Result<(), ApiError> {
    let debian = tree.join("DEBIAN");
    make_dir(tree).and_then(|()| make_dir(&debian)).map_err(build_error)?;
    let write = |name: &str, text: &str, mode: u32| {
        let path = debian.join(name);
        fs::write(&path, text).and_then(|()| fs::set_permissions(&path, fs::Permissions::from_mode(mode)))
    };
    write("control", &control(status), 0o644).map_err(build_error)?;

    let list = |args: &[&str]| runner.run(Program::DpkgQuery, args).map_err(build_error);
    for name in list(&["--control-list", PACKAGE])?.lines() {
        // 설치할 때 도는 스크립트는 실행할 수 있어야 한다.
        let mode = if matches!(name, "preinst" | "postinst" | "prerm" | "postrm" | "config") { 0o755 } else { 0o644 };
        write(name, &list(&["--control-show", PACKAGE, name])?, mode).map_err(build_error)?;
    }
    for path in list(&["--listfiles", PACKAGE])?.lines() {
        // 첫 줄은 "/."이고, 경로가 아닌 안내 줄이 섞일 수 있다.
        let Some(path) = path.strip_prefix('/').filter(|p| !matches!(*p, "" | ".")) else { continue };
        copy(&root.join(path), &tree.join(path)).map_err(|e| build_error(format!("/{path}: {e}")))?;
    }
    Ok(())
}

/// 설치된 상태를 적은 칸을 빼면 원래의 control 파일이다.
fn control(status: &str) -> String {
    let mut text = String::new();
    let mut skipping = false;
    for line in status.lines().filter(|l| !l.is_empty()) {
        if !line.starts_with([' ', '\t']) {
            skipping = ["Status:", "Conffiles:", "Config-Version:"].iter().any(|field| line.starts_with(field));
        }
        if !skipping {
            text.push_str(line);
            text.push('\n');
        }
    }
    text
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let kind = fs::symlink_metadata(from)?.file_type();
    if kind.is_dir() {
        make_dir(to)
    } else if kind.is_symlink() {
        std::os::unix::fs::symlink(fs::read_link(from)?, to)
    } else {
        // 권한도 함께 복사한다.
        fs::copy(from, to).map(drop)
    }
}

/// 사용자의 umask와 관계없이 누구나 읽을 수 있는 폴더
fn make_dir(path: &Path) -> io::Result<()> {
    fs::create_dir(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

/// 다 쓰면 지워지는, 다른 사용자가 볼 수 없는 폴더
struct Staging(PathBuf);

impl Staging {
    fn create() -> io::Result<Self> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let path = std::env::temp_dir().join(format!("program-memory-{}-{now}", std::process::id()));
        // 이미 있으면 남이 만든 것이므로 쓰지 않고 실패한다.
        fs::DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn check(runner: &dyn Runner, deb: &Path, arch: &str) -> Result<(), ApiError> {
    let path = deb.to_string_lossy();
    let args = ["--field", &path, "Package", "Architecture"];
    let fields = runner.run(Program::DpkgDeb, &args).map_err(run_error)?;
    let has = |field: &str, value: &str| {
        fields.lines().any(|line| line.split_once(':').is_some_and(|(k, v)| k == field && v.trim() == value))
    };
    if !has("Package", PACKAGE) || !(has("Architecture", arch) || has("Architecture", "all")) {
        return Err(bad(&fields.lines().collect::<Vec<_>>().join(", ")));
    }
    if fs::metadata(deb).map_err(build_error)?.len() > MAX_SIZE {
        return Err(bad("파일이 너무 큼"));
    }
    // 만들다가 잘린 파일도 이름은 맞게 나온다. 끝까지 풀어 본다.
    runner.run(Program::DpkgDeb, &["--contents", &path]).map_err(run_error)?;
    Ok(())
}

fn run_error(error: RunError) -> ApiError {
    match error {
        RunError::Failed(message) => bad(&message),
        e => ApiError::new(ErrorCode::Internal).detail(e.to_string()),
    }
}

fn build_error(error: impl ToString) -> ApiError {
    ApiError::new(ErrorCode::InstallerUnavailable).detail(error.to_string())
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

    #[test]
    fn an_app_that_was_not_installed_has_no_installer() {
        let runner = FakeRunner::default().failing(Program::DpkgQuery, RunError::Failed("not installed".into()));
        let error = save(&runner, Path::new("/"), Path::new("/tmp"), "amd64").unwrap_err();
        assert_eq!(error.code, ErrorCode::InstallerUnavailable);
    }

    #[test]
    fn packs_what_was_installed() {
        let staging = Staging::create().unwrap();
        let (root, tree) = (staging.0.join("root"), staging.0.join("tree"));
        fs::create_dir_all(root.join("usr/bin")).unwrap();
        let app = root.join("usr/bin/program-memory");
        fs::write(&app, "app").unwrap();
        fs::set_permissions(&app, fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink("program-memory", root.join("usr/bin/pm")).unwrap();
        let runner = FakeRunner::default()
            .with(Program::DpkgQuery, "--control-list", "md5sums\npostinst\n")
            .with(Program::DpkgQuery, "--control-show program-memory md5sums", "0  usr/bin/program-memory\n")
            .with(Program::DpkgQuery, "--control-show program-memory postinst", "#!/bin/sh\n")
            .with(Program::DpkgQuery, "--listfiles", "/.\n/usr\n/usr/bin\n/usr/bin/program-memory\n/usr/bin/pm\n");
        let status = "Package: program-memory\nStatus: install ok installed\nVersion: 0.1.0\nConffiles:\n /etc/x 0\n\
                      Description: short\n long\n";
        pack(&runner, &root, &tree, status).unwrap();

        let read = |path: &str| fs::read_to_string(tree.join(path)).unwrap();
        let mode = |path: &str| fs::metadata(tree.join(path)).unwrap().permissions().mode() & 0o777;
        assert_eq!(read("DEBIAN/control"), "Package: program-memory\nVersion: 0.1.0\nDescription: short\n long\n");
        assert_eq!(read("usr/bin/program-memory"), "app");
        assert_eq!(fs::read_link(tree.join("usr/bin/pm")).unwrap(), Path::new("program-memory"));
        assert_eq!((mode("usr/bin/program-memory"), mode("usr/bin"), mode("DEBIAN")), (0o755, 0o755, 0o755));
        assert_eq!((mode("DEBIAN/postinst"), mode("DEBIAN/md5sums")), (0o755, 0o644));
    }
}
