//! 앱과 관리자 권한 도우미가 주고받는 말. 한 줄에 JSON 하나.
//! 명령이나 옵션을 담는 칸은 만들지 않는다.

use serde::{Deserialize, Serialize};

use crate::{ApiError, model::Repository, platform::ubuntu::apt::Origin};

/// 도우미가 하는 일. 여기 없는 일은 할 수 없다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Op {
    /// apt 저장소를 추가하고 그 저장소의 목록을 받아 본다.
    AddSource { repository: Repository },
    /// 모든 저장소의 목록을 받는다.
    UpdateIndex,
    /// `from`은 이 패키지를 받을 저장소. 비어 있으면 Ubuntu 기본 저장소에서만 받는다.
    InstallApt { name: String, from: Vec<Origin> },
    InstallSnap { name: String, channel: String, classic: bool },
    /// 모든 사용자가 쓰는 flatpak 저장소를 추가한다.
    AddRemote { repository: Repository },
    /// 모든 사용자가 쓰는 flatpak 앱. 사용자 것은 앱 본체가 설치한다.
    InstallFlatpak { name: String, branch: String, remote: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "kebab-case")]
pub enum Reply {
    /// 권한을 얻어 일을 받을 수 있음. 켜지면 먼저 보낸다.
    Ready,
    Done {
        /// 새로 만든 저장소 파일, 또는 추가한 flatpak 저장소의 ID
        #[serde(default, skip_serializing_if = "Option::is_none")]
        created: Option<String>,
        /// 다른 등록과 겹쳐 지운, 도우미가 만든 저장소 파일
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        removed: Vec<String>,
    },
    Failed { error: ApiError },
}

impl Reply {
    pub fn done() -> Self {
        Self::Done { created: None, removed: vec![] }
    }
}
