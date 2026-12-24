//! 작업 로그. 문장이 아니라 코드를 남기고, 문구는 화면이 고른다.

use std::collections::BTreeMap;

use chrono::{Local, SecondsFormat};
use serde::{Deserialize, Serialize};

use crate::{ApiError, privacy::HomePaths};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    /// RFC 3339
    pub time: String,
    pub step: Step,
    pub level: Level,
    pub code: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
    /// 명령이 남긴 원문
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Scan,
    Select,
    Save,
    Restore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Warning,
    Info,
    Done,
}

impl LogEntry {
    pub fn new(step: Step, level: Level, code: &str) -> Self {
        Self { time: now(), step, level, code: code.into(), params: BTreeMap::new(), detail: None }
    }

    pub fn warning(step: Step, error: &ApiError) -> Self {
        Self {
            params: error.params.clone(),
            detail: error.detail.clone(),
            ..Self::new(step, Level::Warning, &error.code.to_string())
        }
    }

    pub fn param(mut self, key: &str, value: impl ToString) -> Self {
        self.params.insert(key.into(), value.to_string());
        self
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn hide_home(&self, home: &HomePaths) -> Self {
        Self { detail: self.detail.as_deref().map(|text| home.hide(text)), ..self.clone() }
    }
}

/// 지금 시각. 예: "2026-12-24T16:35:00+09:00"
pub fn now() -> String {
    Local::now().to_rfc3339_opts(SecondsFormat::Secs, false)
}
