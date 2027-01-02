//! 명령이 남긴 말에서 실패한 이유를 고른다. 명령은 `LC_ALL=C.UTF-8`로 돌아 늘 영어다.

use crate::{ApiError, ErrorCode, runner::RunError};

/// 앱이 보낼 리 없는 값
pub fn rejected(why: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::Internal).detail(why)
}

pub fn failure(error: RunError) -> ApiError {
    match error {
        RunError::Failed(message) => ApiError::new(classify(&message)).detail(message),
        e @ RunError::Stalled(_) => ApiError::new(ErrorCode::Network).detail(e.to_string()),
        e => ApiError::new(ErrorCode::InstallFailed).detail(e.to_string()),
    }
}

pub fn classify(message: &str) -> ErrorCode {
    const LOCKED: &[&str] = &[
        "Could not get lock",
        "Unable to acquire the dpkg frontend lock",
        "Unable to lock directory",
        "lock was locked by another process",
        "change in progress",
        "not yet seeded",
    ];
    const FULL: &[&str] = &["No space left", "no space left", "You don't have enough free space", "Not enough disk space"];
    const MISSING: &[&str] = &[
        "Unable to locate package",
        "has no installation candidate",
        "\" not found",
        "is not available on",
        "No remote refs found",
        "Nothing matches",
    ];
    const OFFLINE: &[&str] = &[
        "Temporary failure resolving",
        "Could not resolve",
        "Couldn't resolve",
        "no such host",
        "Could not connect",
        "Couldn't connect",
        "unable to contact snap store",
        // snap이 이름을 찾지 못하거나, 연결을 거절당하거나, 시간이 넘었을 때
        "dial tcp",
        "Cannot initiate the connection",
        "Connection timed out",
        "Connection failed",
        "Network is unreachable",
        "Unable to fetch some archives",
    ];
    let has = |words: &[&str]| words.iter().any(|word| message.contains(word));
    if has(LOCKED) {
        ErrorCode::PkgLocked
    } else if has(FULL) {
        ErrorCode::NoSpace
    } else if has(&["remove is disabled"]) {
        ErrorCode::WouldRemove
    } else if has(OFFLINE) {
        ErrorCode::Network
    } else if has(MISSING) {
        ErrorCode::NotFound
    } else {
        ErrorCode::InstallFailed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_why_an_install_failed() {
        for (message, expected) in [
            ("E: Packages need to be removed but remove is disabled.", ErrorCode::WouldRemove),
            ("E: Could not get lock /var/lib/dpkg/lock-frontend. It is held by process 1", ErrorCode::PkgLocked),
            ("dpkg: error: dpkg frontend lock was locked by another process with pid 1", ErrorCode::PkgLocked),
            ("E: Failed to fetch http://x  Could not connect to x", ErrorCode::Network),
            ("E: You don't have enough free space in /var/cache/apt/archives/.", ErrorCode::NoSpace),
            ("error: snap \"nothere\" not found", ErrorCode::NotFound),
            ("error: snap \"code\" is not available on edge but is available to install on", ErrorCode::NotFound),
            ("error: unable to contact snap store", ErrorCode::Network),
            (
                "error: cannot install \"hello-world\": Post\n         \"https://api.snapcraft.io/v2/snaps/refresh\": dial tcp: lookup\n         api.snapcraft.io on 127.0.0.53:53: server misbehaving",
                ErrorCode::Network,
            ),
            ("error: Unable to load summary from remote x: Could not connect to server", ErrorCode::Network),
            ("error: No remote refs found for ‘org.x.App’", ErrorCode::NotFound),
            ("E: Sub-process /usr/bin/dpkg returned an error code (1)", ErrorCode::InstallFailed),
        ] {
            assert_eq!(classify(message), expected, "{message}");
        }
    }
}
