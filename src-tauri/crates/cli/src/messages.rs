//! 화면에 보이는 문구. 한국어와 영어가 있다. 한국어는 GUI의 src/services/messages.ts와 맞춘다.

use std::path::Path;

use program_memory_core::{
    ApiError, ErrorCode,
    journal::{Level, LogEntry},
    model::Source,
    plan::Reason,
    platform::ubuntu::drives::Place,
    profile::Summary,
    restore::Summary as Restored,
    time,
};

use crate::{
    args::ArgError,
    flow::{Item, Kind},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ko,
    En,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    pub message: String,
    pub cause: Option<String>,
    pub action: Option<String>,
}

/// 덧붙인 글의 이름. 잘된 일에 붙은 내용을 원인이라고 하지 않는다.
pub fn cause_label(lang: Lang, level: Level) -> &'static str {
    match level {
        Level::Error | Level::Warning => lang.pick("원인", "Cause"),
        Level::Info | Level::Done => lang.pick("자세히", "Details"),
    }
}

impl Message {
    /// "무엇이 일어남 (원인). 할 수 있는 일."
    pub fn sentence(&self) -> String {
        let cause = self.cause.as_ref().map(|c| format!(" ({c})")).unwrap_or_default();
        // 할 일은 데스크톱 앱의 단추와 같은 말("다시 시도하기")이라 문장으로 바꾼다.
        let action = self.action.as_ref().map(|a| match a.strip_suffix("하기") {
            Some(verb) => format!(" {verb}하세요."),
            None => format!(" {a}."),
        });
        let action = action.unwrap_or_default();
        format!("{}{cause}.{action}", self.message)
    }
}

impl Lang {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "ko" => Some(Self::Ko),
            "en" => Some(Self::En),
            _ => None,
        }
    }

    /// 서버의 모니터 화면은 한글 글꼴이 없어 네모로 나온다.
    pub fn for_terminal(term: Option<&str>) -> Self {
        if term == Some("linux") { Self::En } else { Self::Ko }
    }

    pub fn pick<T>(self, ko: T, en: T) -> T {
        match self {
            Self::Ko => ko,
            Self::En => en,
        }
    }

    pub fn usage(self) -> &'static str {
        self.pick(
            "\
포맷하기 전에 직접 설치한 프로그램을 기록하고, 다시 설치한 Ubuntu에 복원합니다.

사용법: program-memory-cli               방향키로 고르는 화면을 엽니다
        program-memory-cli <명령> [옵션]

기록하기
  scan                직접 설치한 프로그램을 보여 줍니다. 아무것도 바꾸지 않습니다
  save <폴더>         스캔하고 프로필을 저장합니다

복원하기
  preview <프로필>    무엇을 설치하는지 보여 줍니다. 아무것도 바꾸지 않습니다
  restore <프로필>    미리보기를 보여 주고, 물어본 뒤 설치합니다

옵션
  --exclude <이름>    이 항목을 뺍니다. 여러 번 쓸 수 있습니다
                      apt, snap, flatpak처럼 출처를 적으면 그 출처를 모두 뺍니다
  -y, --yes           묻지 않고 계속합니다. 관리자 암호는 그대로 묻습니다
  --log <폴더>        복원 결과와 로그를 파일로 저장합니다
  --lang <ko|en>      문구의 언어를 정합니다
  -h, --help          이 도움말을 보여 줍니다
  -V, --version       버전을 보여 줍니다",
            "\
Records the programs you installed before you reinstall Ubuntu, and restores them afterwards.

Usage: program-memory-cli                     Open a screen you control with the arrow keys
       program-memory-cli <command> [options]

Record
  scan                Show the programs you installed. Changes nothing
  save <folder>       Scan and save a profile

Restore
  preview <profile>   Show what would be installed. Changes nothing
  restore <profile>   Show the preview, ask, then install

Options
  --exclude <name>    Leave this item out. Can be used more than once
                      A source such as apt, snap or flatpak leaves out all of it
  -y, --yes           Do not ask, just continue. The password is still asked for
  --log <folder>      Save the result and the log of the restore to a file
  --lang <ko|en>      Choose the language
  -h, --help          Show this help
  -V, --version       Show the version",
        )
    }

    pub fn arg_error(self, error: &ArgError) -> String {
        let what = match error {
            ArgError::UnknownCommand(name) if name.is_empty() => {
                self.pick("명령을 적어 주세요.", "A command is missing.").into()
            }
            ArgError::UnknownCommand(name) => self.pick(format!("모르는 명령입니다: {name}"), format!("Unknown command: {name}")),
            ArgError::UnknownOption(name) => self.pick(format!("모르는 옵션입니다: {name}"), format!("Unknown option: {name}")),
            ArgError::NotForCommand(name) => {
                self.pick(format!("이 명령에는 {name}를 쓸 수 없습니다."), format!("{name} cannot be used with this command."))
            }
            ArgError::MissingValue(name) => self.pick(format!("{name} 뒤에 값이 없습니다."), format!("{name} needs a value.")),
            ArgError::BadLang(value) => self.pick(
                format!("--lang에는 ko나 en을 쓸 수 있습니다: {value}"),
                format!("--lang must be ko or en: {value}"),
            ),
            ArgError::MissingFolder => self.pick("저장할 폴더를 적어 주세요.", "Name the folder to save to.").into(),
            ArgError::MissingProfile => self.pick("프로필 파일을 적어 주세요.", "Name the profile file.").into(),
            ArgError::TooMany(extra) => self.pick(format!("필요 없는 값이 있습니다: {extra}"), format!("Unexpected value: {extra}")),
        };
        let what = crate::term::clean(&what);
        let help = self.pick("사용법은 program-memory-cli --help로 볼 수 있습니다.", "See program-memory-cli --help.");
        format!("{what}\n{help}")
    }

    pub fn nothing_to_exclude(self, name: &str) -> String {
        self.pick(
            format!("--exclude에 적은 \"{name}\"이(가) 목록에 없습니다. 이름을 확인해 주세요."),
            format!("\"{name}\" from --exclude is not in the list. Check the name."),
        )
    }

    /// 설정의 이름은 한국어로만 있어 영어에서는 ID를 쓴다.
    pub fn item_name<'a>(self, id: &'a str, name: &'a str, kind: Kind) -> &'a str {
        if self == Self::En && kind == Kind::Setting { id } else { name }
    }

    pub fn origin(self, item: &Item) -> String {
        match item.kind {
            Kind::Program(Some(Source::Snap)) => "snap".into(),
            Kind::Program(Some(Source::Flatpak)) => "flatpak".into(),
            Kind::Program(_) => item.repository.clone().unwrap_or_else(|| "apt".into()),
            Kind::Setting | Kind::Manual => String::new(),
        }
    }

    pub fn no_programs(self, os: &str) -> String {
        self.pick(format!("{os}에 직접 설치한 프로그램이 없습니다."), format!("You have not installed any programs on {os}."))
    }

    pub fn programs_found(self, count: usize) -> String {
        self.pick(format!("직접 설치한 프로그램 {count}개"), format!("Programs you installed: {count}"))
    }

    pub fn settings_found(self, count: usize) -> String {
        self.pick(format!("바꾼 설정 {count}개"), format!("Settings you changed: {count}"))
    }

    pub fn manual_found(self, count: usize) -> String {
        self.pick(
            format!("파일로 설치한 것 {count}개. 자동으로 복원할 수 없어 이름만 남깁니다"),
            format!("Installed from files: {count}. These cannot be restored, so only the names are kept"),
        )
    }

    pub fn unsafe_place(self, place: Place) -> &'static str {
        match place {
            Place::Safe => "",
            Place::SystemDisk => self.pick(
                "이 폴더는 포맷할 디스크 안에 있습니다. 포맷하면 프로필도 지워지니, 저장한 뒤 다른 컴퓨터로 옮겨야 합니다.",
                "This folder is on the system disk. Reinstalling erases it, so copy the profile to another computer afterwards.",
            ),
            Place::Memory => self.pick(
                "이 폴더는 메모리에 있습니다. 서버를 끄면 프로필이 지워집니다.",
                "This folder is in memory. The profile disappears when the server is turned off.",
            ),
            Place::Unknown => self.pick(
                "이 폴더가 포맷할 디스크에 있는지 확인하지 못했습니다. 저장한 뒤 다른 컴퓨터에도 복사해 두세요.",
                "Could not tell whether this folder is on the system disk. Copy the profile to another computer as well.",
            ),
        }
    }

    pub fn after_save(self, path: &Path, place: Place) -> String {
        let mut text = String::new();
        if place != Place::Safe {
            let file = shell_word(&crate::term::clean(&path.to_string_lossy()));
            let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
            let copy = |server: &str| format!("  scp {user}@{server}:{file} .");
            text = self.pick(
                format!("포맷하기 전에 다른 컴퓨터에서 이렇게 복사하세요.\n{}\n\n", copy("서버주소")),
                format!("Before you reinstall, copy it from another computer like this:\n{}\n\n", copy("server-address")),
            );
        }
        text + self.pick(
            "프로필에는 프로그램 목록만 있습니다. 이것들은 따로 백업하세요.\n  \
             /etc의 설정 파일, 사용자 계정, 데이터베이스, 웹사이트 파일, Docker의 자료",
            "The profile only lists programs. Back these up yourself:\n  \
             configuration files in /etc, user accounts, databases, website files, Docker data",
        )
    }

    pub fn recorded_on(self, profile: &Summary) -> String {
        let date = time::local(&profile.created_at, "%Y-%m-%d");
        self.pick(format!("{}에서 {date}에 기록한 프로필", profile.os), format!("Recorded on {} on {date}", profile.os))
    }

    pub fn other_version(self, os: &str) -> String {
        self.pick(
            format!("이 컴퓨터는 {os}입니다. 이 버전에 없는 프로그램은 설치하지 못할 수 있습니다."),
            format!("This computer runs {os}. Programs missing from this version may not be installed."),
        )
    }

    pub fn to_install(self, count: usize) -> String {
        self.pick(format!("새로 설치 {count}개"), format!("To install: {count}"))
    }

    pub fn repositories_to_add(self, count: usize) -> String {
        self.pick(format!("추가할 저장소 {count}개"), format!("Repositories to add: {count}"))
    }

    pub fn repository_warning(self) -> &'static str {
        self.pick(
            "추가한 저장소에서 받은 프로그램은 관리자 권한으로 설치됩니다. 모르는 주소가 있으면 그만두세요.",
            "Programs from added repositories are installed with administrator rights. Stop if you do not know an address.",
        )
    }

    pub fn already_here(self, count: usize) -> String {
        self.pick(format!("이미 있음 {count}개"), format!("Already here: {count}"))
    }

    pub fn cannot_restore(self, count: usize) -> String {
        self.pick(format!("복원 불가 {count}개"), format!("Cannot restore: {count}"))
    }

    pub fn settings_not_here(self, count: usize) -> String {
        self.pick(
            format!("GNOME 설정 {count}개는 데스크톱 앱에서만 복원합니다"),
            format!("{count} GNOME settings can only be restored in the desktop app"),
        )
    }

    pub fn install_yourself(self, count: usize) -> String {
        self.pick(format!("직접 설치할 것 {count}개"), format!("Install yourself: {count}"))
    }

    pub fn summary(self, result: &Restored, unavailable: usize) -> String {
        let Restored { done, failed, skipped } = result;
        let mut text = self.pick(format!("완료 {done}, 실패 {failed}"), format!("Done {done}, failed {failed}"));
        if *skipped > 0 {
            text += &self.pick(format!(", 하지 않음 {skipped}"), format!(", not done {skipped}"));
        }
        if unavailable > 0 {
            text += &self.pick(format!(", 복원 불가 {unavailable}"), format!(", cannot restore {unavailable}"));
        }
        text
    }

    pub fn reason(self, reason: Reason) -> &'static str {
        match reason {
            Reason::NoSigningKey => self.pick(
                "저장소의 서명 키가 프로필에 없어 안전하게 받을 수 없음",
                "the profile has no signing key for its repository",
            ),
            Reason::WrongArch => self.pick("이 컴퓨터의 CPU 종류를 지원하지 않음", "not made for this type of CPU"),
            Reason::NotInRelease => self.pick("이 Ubuntu 버전의 저장소에 없음", "not in the repositories of this Ubuntu version"),
            Reason::UnknownItem => self.pick("이 앱이 모르는 항목. 업데이트하면 될 수 있음", "unknown to this program. An update may help"),
            Reason::OtherOs => self.pick("다른 OS에서 기록한 항목", "recorded on another operating system"),
            Reason::SettingMissing => self.pick("이 컴퓨터에 없는 설정", "this computer does not have the setting"),
            Reason::FileMissing => self.pick("사진 파일이 이 컴퓨터에 없음", "the picture is not on this computer"),
        }
    }

    /// 복원하면서 코어가 남긴 코드를 문장으로 바꾼다. GUI의 src/services/restoreLog.ts와 맞춘다.
    pub fn log(self, entry: &LogEntry, name_of: &dyn Fn(&str) -> String) -> Message {
        let param = |key: &str| entry.params.get(key).map_or("", String::as_str);
        let plain = |ko: String, en: String| Message { message: self.pick(ko, en), ..Default::default() };
        let with = |message: Message, cause: &str| Message { cause: Some(cause.into()).filter(|c: &String| !c.is_empty()), ..message };
        let failed = |ko: String, en: String| {
            let error = serde_json::from_value(param("reason").into()).unwrap_or(ErrorCode::Internal);
            let error = ApiError { code: error, params: entry.params.clone(), detail: entry.detail.clone() };
            let reason = self.error(&error);
            Message { message: format!("{}: {}", self.pick(ko, en), reason.message), ..reason }
        };
        let detail = entry.detail.as_deref().unwrap_or_default();
        let (repository, count, item) = (param("repository"), param("count"), name_of(param("id")));
        match entry.code.as_str() {
            "RESTORE_STARTED" => plain(format!("항목 {count}개 복원 시작"), format!("Started restoring {count} items")),
            "RESTORE_ENDED" => {
                let (done, failed, skipped) = (param("done"), param("failed"), param("skipped"));
                plain(
                    format!("완료 {done}개, 실패 {failed}개, 하지 않음 {skipped}개"),
                    format!("{done} done, {failed} failed, {skipped} not done"),
                )
            }
            "REPOSITORY_ADDED" => with(
                plain(format!("{repository} 저장소를 추가함"), format!("Added the {repository} repository")),
                param("path"),
            ),
            "REPOSITORY_FAILED" => {
                failed(format!("{repository} 저장소 추가 실패"), format!("Could not add the {repository} repository"))
            }
            "REPOSITORY_REPLACED" => with(
                plain(
                    "프로그램이 스스로 저장소를 등록해, 앱이 추가한 것을 지움".into(),
                    "Removed an added repository, because the program registered its own".into(),
                ),
                param("path"),
            ),
            "INDEX_FAILED" => failed("일부 저장소의 목록을 받지 못함".into(), "Could not get some package lists".into()),
            "FLATPAK_ADDED" => plain("flatpak을 설치함".into(), "Installed flatpak".into()),
            "FLATPAK_FAILED" => failed("flatpak 설치 실패".into(), "Could not install flatpak".into()),
            "ITEM_DONE" => plain(format!("{item} 완료"), format!("{item} done")),
            "ITEM_FAILED" => failed(format!("{item} 실패"), format!("{item} failed")),
            code => with(plain(code.into(), code.into()), detail),
        }
    }

    pub fn error(self, error: &ApiError) -> Message {
        let ApiError { code, params, detail } = error;
        let param = |key: &str| params.get(key).map_or("", String::as_str);
        let new = |message: String, cause: Option<String>, action: &str| Message {
            message,
            cause: cause.filter(|c| !c.is_empty()),
            action: Some(action.to_string()).filter(|a| !a.is_empty()),
        };
        let cause = detail.clone();
        let say = |ko: &str, en: &str| self.pick(ko, en).to_string();
        let do_it = |ko: &'static str, en: &'static str| self.pick(ko, en);
        let install_yourself = do_it("이 저장소의 프로그램은 직접 설치하기", "Install the programs from this repository yourself");
        let repository = param("repository");
        match code {
            ErrorCode::Busy => new(say("다른 작업이 진행 중입니다", "Another task is running"), None, do_it("잠시 뒤 다시 시도하기", "Try again later")),
            ErrorCode::Cancelled => new(say("스캔을 멈췄습니다", "The scan was stopped"), None, ""),
            ErrorCode::SourceFailed => {
                let source = match param("source") {
                    "settings" => self.pick("GNOME 설정", "GNOME settings"),
                    source => source,
                };
                let message = self.pick(format!("{source} 목록을 읽지 못했습니다"), format!("Could not read the {source} list"));
                new(message, cause, do_it("다시 실행하기", "Run it again"))
            }
            ErrorCode::RepositoryHasCredentials => new(
                self.pick(format!("{repository} 저장소는 담지 않습니다"), format!("The {repository} repository is not saved")),
                Some(say("주소에 아이디와 암호가 들어 있음", "its address contains a user name and password")),
                install_yourself,
            ),
            ErrorCode::RepositoryKeyMissing => new(
                self.pick(
                    format!("{repository} 저장소의 서명 키를 찾지 못했습니다"),
                    format!("Could not find the signing key of the {repository} repository"),
                ),
                Some(say("키가 없으면 안전하게 복원할 수 없음", "it cannot be restored safely without the key")),
                install_yourself,
            ),
            ErrorCode::RepositoryNotSupported => new(
                self.pick(format!("{repository} 저장소는 담지 않습니다"), format!("The {repository} repository is not saved")),
                Some(say("지원하지 않는 형식의 저장소", "unsupported format")),
                install_yourself,
            ),
            ErrorCode::SettingsMissing => {
                let count = param("count");
                new(
                    self.pick(format!("설정 {count}개는 건너뛰었습니다"), format!("{count} settings were skipped")),
                    Some(say("이 Ubuntu에 없는 설정", "not in this version of Ubuntu")),
                    "",
                )
            }
            ErrorCode::AptListsMissing => new(
                say("저장소에 없는 프로그램을 가려내지 못했습니다", "Could not tell which programs are missing from the repositories"),
                Some(say("저장소 목록을 받은 적이 없음", "the package lists have not been downloaded")),
                do_it("sudo apt update를 한 번 실행한 뒤 다시 하기", "Run sudo apt update once, then try again"),
            ),
            ErrorCode::BaselineMissing => new(
                say(
                    "기본으로 깔린 프로그램이 목록에 섞여 있을 수 있습니다",
                    "The list may contain programs that came with Ubuntu",
                ),
                Some(self.pick(
                    format!("Ubuntu {}의 기본 목록이 없음", param("version")),
                    format!("there is no default list for Ubuntu {}", param("version")),
                )),
                do_it("필요 없는 항목을 빼기", "Leave out what you do not need"),
            ),
            ErrorCode::StaleId => new(say("고른 항목이 지난 작업의 것입니다", "The selection is out of date"), None, do_it("다시 실행하기", "Run it again")),
            ErrorCode::BadFileName => new(say("이 이름은 쓸 수 없습니다", "This name cannot be used"), None, do_it("다른 이름 적기", "Use another name")),
            ErrorCode::FileExists => new(say("같은 이름의 파일이 있습니다", "A file with this name already exists"), None, do_it("다른 폴더 고르기", "Choose another folder")),
            ErrorCode::NoSpace => new(say("저장할 공간이 부족합니다", "There is not enough space"), cause, do_it("공간을 비우거나 다른 폴더 고르기", "Free some space or choose another folder")),
            ErrorCode::NotWritable => new(say("이 위치에 저장할 수 없습니다", "Cannot save here"), cause, do_it("다른 폴더 고르기", "Choose another folder")),
            ErrorCode::VerifyFailed => new(
                say("저장한 내용이 원래와 다릅니다", "The saved file does not match"),
                Some(say("드라이브에 문제가 있을 수 있음", "the drive may be failing")),
                do_it("다른 드라이브에 저장하기", "Save to another drive"),
            ),
            ErrorCode::NotReadable => new(say("파일을 읽지 못했습니다", "Could not read the file"), cause, do_it("경로를 확인하기", "Check the path")),
            ErrorCode::BadInstaller => new(say("만든 설치 파일이 깨졌습니다", "The installer is damaged"), cause, do_it("다시 시도하기", "Try again")),
            ErrorCode::InstallerUnavailable => new(say("설치 파일을 만들지 못했습니다", "Could not make the installer"), cause, ""),
            ErrorCode::BadProfile => new(
                say("프로필 파일이 아니거나 내용이 깨졌습니다", "This is not a profile, or it is damaged"),
                cause,
                do_it("다른 파일 고르기", "Choose another file"),
            ),
            ErrorCode::ProfileChanged => new(
                say("기록한 뒤 프로필의 내용이 바뀌었습니다", "This profile was changed after it was saved"),
                None,
                do_it("직접 고친 것이 아니면 다른 사본으로 복원하기", "Unless you edited it yourself, open another copy"),
            ),
            ErrorCode::NewerProfile => new(
                say("더 새로운 버전의 앱이 만든 프로필입니다", "This profile was made by a newer version"),
                None,
                do_it("앱을 업데이트한 뒤 다시 열기", "Update this program and try again"),
            ),
            ErrorCode::Network => new(
                say("인터넷이나 서버에 연결하지 못했습니다", "Could not connect to the server"),
                cause,
                do_it("연결을 확인하고 다시 시도하기", "Check the connection and try again"),
            ),
            ErrorCode::NotFound => new(say("저장소에서 찾지 못했습니다", "Not found in the repositories"), cause, do_it("직접 설치하기", "Install it yourself")),
            ErrorCode::PkgLocked => new(
                say("다른 설치나 업데이트가 끝나지 않았습니다", "Another installation or update is still running"),
                cause,
                do_it("끝난 뒤 다시 시도하기", "Try again when it is done"),
            ),
            ErrorCode::InstallFailed => new(say("설치하거나 바꾸지 못했습니다", "Could not install or change it"), cause, do_it("원인을 보고 다시 시도하기", "Check the cause and try again")),
            ErrorCode::SourceRejected => {
                let message = if repository.is_empty() {
                    say("저장소를 추가하지 못했습니다", "Could not add the repository")
                } else {
                    self.pick(format!("{repository} 저장소를 추가하지 못했습니다"), format!("Could not add the {repository} repository"))
                };
                new(message, cause, do_it("다시 시도하거나 직접 설치하기", "Try again or install it yourself"))
            }
            ErrorCode::WouldRemove => new(
                say("이미 있는 다른 프로그램을 지워야 해서 설치하지 않았습니다", "Not installed, because it would remove another program"),
                cause,
                do_it("필요하면 직접 설치하기", "Install it yourself if you need it"),
            ),
            ErrorCode::BadValue => new(say("여기서 쓸 수 없는 값입니다", "This value cannot be used here"), cause, ""),
            ErrorCode::BackupFailed => new(
                say("바꾸기 전 값을 저장하지 못해 바꾸지 않았습니다", "Not changed, because the old value could not be saved"),
                cause,
                do_it("공간을 확인하고 다시 시도하기", "Check the free space and try again"),
            ),
            ErrorCode::AuthCancelled => new(say("암호를 넣지 않아 시작하지 않았습니다", "Not started, because no password was given"), None, ""),
            ErrorCode::NotAuthorized => new(
                say("관리자 권한을 얻지 못했습니다", "Could not get administrator rights"),
                cause,
                do_it("sudo를 쓸 수 있는 계정으로 다시 시도하기", "Try again with an account that can use sudo"),
            ),
            ErrorCode::Internal => new(say("알 수 없는 오류가 생겼습니다", "Something went wrong"), cause, do_it("다시 시도하기", "Try again")),
        }
    }
}

/// 다른 컴퓨터의 셸에 붙여 넣어도 뜻이 바뀌지 않게 감싼다.
fn shell_word(text: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || matches!(c, '/' | '.' | '-' | '_' | '+' | '@' | ':');
    if text.chars().all(plain) { text.into() } else { format!("'{}'", text.replace('\'', r"'\''")) }
}

#[cfg(test)]
mod tests {
    use program_memory_core::journal::{Level, Step};

    use super::*;

    #[test]
    fn the_console_without_korean_letters_speaks_english() {
        assert_eq!(Lang::for_terminal(Some("linux")), Lang::En);
        assert_eq!(Lang::for_terminal(Some("xterm-256color")), Lang::Ko);
        assert_eq!(Lang::for_terminal(None), Lang::Ko);
    }

    #[test]
    fn english_has_no_korean_in_it() {
        let text = [
            Lang::En.usage().to_string(),
            Lang::En.after_save(Path::new("/home/me/a.pcprofile"), Place::SystemDisk),
            Lang::En.arg_error(&ArgError::MissingFolder),
            Lang::En.error(&ApiError::new(ErrorCode::AptListsMissing)).sentence(),
        ];
        assert!(text.iter().all(|t| t.is_ascii()), "{text:?}");
    }

    #[test]
    fn success_has_details_not_a_cause() {
        assert_eq!([Level::Done, Level::Info, Level::Warning].map(|l| cause_label(Lang::Ko, l)), ["자세히", "자세히", "원인"]);
    }

    #[test]
    fn tells_what_happened_why_and_what_to_do() {
        let error = ApiError::new(ErrorCode::AptListsMissing);
        assert_eq!(
            Lang::Ko.error(&error).sentence(),
            "저장소에 없는 프로그램을 가려내지 못했습니다 (저장소 목록을 받은 적이 없음). sudo apt update를 한 번 실행한 뒤 다시 하세요."
        );
        assert_eq!(Lang::Ko.error(&ApiError::new(ErrorCode::Cancelled)).sentence(), "스캔을 멈췄습니다.");
    }

    #[test]
    fn explains_why_an_item_failed() {
        let entry = LogEntry::new(Step::Restore, Level::Error, "ITEM_FAILED").param("id", "apt:nginx").param("reason", "NETWORK");
        let message = Lang::Ko.log(&entry.detail("Could not resolve"), &|id| id.replace("apt:", ""));
        assert_eq!(message.message, "nginx 실패: 인터넷이나 서버에 연결하지 못했습니다");
        assert_eq!(message.cause.as_deref(), Some("Could not resolve"));
    }

    #[test]
    fn a_copied_command_keeps_its_meaning() {
        assert_eq!(shell_word("/home/me/a.pcprofile"), "/home/me/a.pcprofile");
        assert_eq!(shell_word("/mnt/my usb/$(x)'.pcprofile"), r"'/mnt/my usb/$(x)'\''.pcprofile'");
    }
}
