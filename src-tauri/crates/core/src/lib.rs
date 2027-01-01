//! 프로그램 기억의 코어. 화면(Tauri)을 모르므로 `cargo test`만으로 시험할 수 있다.
//! 구조는 docs/architecture.md 4장을 따른다.

pub mod error;
pub mod journal;
pub mod log_file;
pub mod model;
pub mod plan;
pub mod platform;
pub mod privacy;
pub mod profile;
pub mod restore;
pub mod runner;
pub mod safe_write;
pub mod scan;
pub mod system;
pub mod time;

pub use error::{ApiError, ErrorCode};
