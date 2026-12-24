use std::path::PathBuf;

pub mod apt;
pub mod baseline;
pub mod drives;
pub mod flatpak;
mod gvariant;
pub mod installer;
pub mod keys;
pub mod settings;
pub mod settings_write;
pub mod snap;
pub mod sources;

/// 읽을 파일의 위치. 시험할 때 임시 폴더로 바꾼다.
#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
    pub home: Option<PathBuf>,
}

impl Paths {
    pub fn system() -> Self {
        Self { root: "/".into(), home: std::env::home_dir() }
    }
}
