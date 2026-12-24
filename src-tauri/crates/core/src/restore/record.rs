//! 복원 기록. 앱 데이터 폴더에 한 줄씩 덧붙여, 도중에 끊겨도 무엇을 했는지 남는다.

use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
};

use crate::{ApiError, ErrorCode, journal::LogEntry};

#[derive(Debug)]
pub struct Record {
    log: File,
}

impl Record {
    /// `base/<id>/`를 새로 만든다.
    pub fn create(base: &Path, id: &str) -> Result<Self, ApiError> {
        let create = || -> io::Result<Self> {
            fs::create_dir_all(base)?;
            let dir = base.join(id);
            DirBuilder::new().mode(0o700).create(&dir)?;
            let log = OpenOptions::new().append(true).create_new(true).mode(0o600).open(dir.join("log.jsonl"))?;
            Ok(Self { log })
        };
        create().map_err(|e| {
            let full = e.kind() == io::ErrorKind::StorageFull;
            ApiError::new(if full { ErrorCode::NoSpace } else { ErrorCode::NotWritable }).detail(e.to_string())
        })
    }

    /// 기록하지 못해도 복원은 계속한다.
    pub fn write(&mut self, entry: &LogEntry) {
        if let Ok(mut line) = serde_json::to_vec(entry) {
            line.push(b'\n');
            let _ = self.log.write_all(&line).and_then(|()| self.log.sync_data());
        }
    }
}
