//! 화면에 보내는 오류. 문장이 아니라 코드를 보내고, 문구는 화면이 고른다.

use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// 다른 스캔이 진행 중
    Busy,
    /// 사용자가 스캔을 멈춤
    Cancelled,
    /// 출처 하나를 읽지 못함 (`source`)
    SourceFailed,
    /// 주소에 아이디와 암호가 있어 담지 않은 저장소 (`repository`)
    RepositoryHasCredentials,
    /// 형식이 달라 담지 못한 저장소 (`repository`)
    RepositoryNotSupported,
    /// 서명 키를 찾지 못한 저장소 (`repository`)
    RepositoryKeyMissing,
    /// 이 OS 버전에 없어 읽지 못한 설정 (`count`)
    SettingsMissing,
    /// 저장소 목록을 받은 적이 없어 패키지의 출처를 알 수 없음
    AptListsMissing,
    /// 이 OS 버전의 기본 패키지 목록이 없음 (`version`)
    BaselineMissing,
    /// 지난 스캔에서 고른 항목
    StaleId,
    /// 파일 이름에 쓸 수 없는 글자가 있음
    BadFileName,
    /// 같은 이름의 파일이 있음
    FileExists,
    NoSpace,
    /// 폴더가 없거나 쓸 수 없음
    NotWritable,
    /// 쓴 내용을 다시 읽었더니 다름
    VerifyFailed,
    NotReadable,
    /// 만든 설치 파일이 이 앱의 것이 아니거나 깨짐
    BadInstaller,
    /// 앱이 `.deb`로 설치되지 않았거나 설치된 파일을 읽지 못해 설치 파일을 만들 수 없음
    InstallerUnavailable,
    /// 프로필이 아니거나 깨짐
    BadProfile,
    /// 기록한 뒤 프로필의 내용이 바뀜
    ProfileChanged,
    /// 더 새로운 앱이 만든 프로필
    NewerProfile,
    /// 인터넷이나 서버에 연결하지 못함
    Network,
    /// 저장소에 없음
    NotFound,
    /// 다른 설치가 오래 끝나지 않음
    PkgLocked,
    InstallFailed,
    /// 저장소를 추가하지 못함
    SourceRejected,
    /// 설치하려면 이미 있는 패키지를 지워야 함
    WouldRemove,
    /// 설정 목록이 받아들이지 않는 값
    BadValue,
    /// 바꾸기 전 값을 저장하지 못해 바꾸지 않음
    BackupFailed,
    /// 사용자가 암호 창을 닫음
    AuthCancelled,
    /// 암호가 틀렸거나 관리자 권한이 없는 계정
    NotAuthorized,
    Internal,
}

impl fmt::Display for ErrorCode {
    /// 화면에 보내는 이름. 예: "SOURCE_FAILED"
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.serialize(f)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiError {
    pub code: ErrorCode,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
    /// 명령이 남긴 원문. 로그에서만 보여 준다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl ApiError {
    pub fn new(code: ErrorCode) -> Self {
        Self { code, params: BTreeMap::new(), detail: None }
    }

    pub fn param(mut self, key: &str, value: impl Into<String>) -> Self {
        self.params.insert(key.into(), value.into());
        self
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}
