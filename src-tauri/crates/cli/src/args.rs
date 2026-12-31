//! 명령줄 읽기.

use std::{ffi::OsString, path::PathBuf};

use crate::messages::Lang;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Scan,
    Save { dir: PathBuf },
    Help,
    Version,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// 뺄 항목의 이름이나 출처
    pub exclude: Vec<String>,
    pub yes: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Args {
    /// 명령을 적지 않았으면 `None`
    pub command: Option<Command>,
    pub options: Options,
    pub lang: Option<Lang>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ArgError {
    UnknownCommand(String),
    UnknownOption(String),
    /// 이 명령에는 쓸 수 없는 옵션
    NotForCommand(&'static str),
    MissingValue(&'static str),
    BadLang(String),
    MissingFolder,
    TooMany(String),
}

/// 오류가 나도 그때까지 읽은 언어로 알릴 수 있게 언어를 함께 돌려준다.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> (Option<Lang>, Result<Args, ArgError>) {
    let mut lang = None;
    let result = read(args, &mut lang);
    (lang, result.map(|(command, options)| Args { command, options, lang }))
}

fn read(
    args: impl IntoIterator<Item = OsString>,
    lang: &mut Option<Lang>,
) -> Result<(Option<Command>, Options), ArgError> {
    let mut args = args.into_iter();
    let mut options = Options::default();
    let mut words: Vec<OsString> = Vec::new();
    let mut only_words = false;
    let mut wanted = None;
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy().into_owned();
        if only_words || !text.starts_with('-') || text == "-" {
            words.push(arg);
            continue;
        }
        let (name, attached) = match text.split_once('=') {
            Some((name, value)) => (name.to_string(), Some(value.to_string())),
            None => (text.clone(), None),
        };
        let mut value = |option| {
            let next = attached.clone().or_else(|| args.next().map(|v| v.to_string_lossy().into_owned()));
            next.filter(|v| !v.is_empty()).ok_or(ArgError::MissingValue(option))
        };
        match name.as_str() {
            "--exclude" => options.exclude.push(value("--exclude")?),
            "--lang" => {
                let value = value("--lang")?;
                *lang = Some(Lang::parse(&value).ok_or(ArgError::BadLang(value))?);
            }
            _ if attached.is_some() => return Err(ArgError::UnknownOption(text)),
            "--" => only_words = true,
            "--yes" | "-y" => options.yes = true,
            "--help" | "-h" => wanted = Some(Command::Help),
            "--version" | "-V" => wanted = Some(Command::Version),
            _ => return Err(ArgError::UnknownOption(text)),
        }
    }
    if wanted.is_some() {
        return Ok((wanted, options));
    }
    let mut words = words.into_iter();
    let Some(name) = words.next() else {
        return if options == Options::default() { Ok((None, options)) } else { Err(ArgError::UnknownCommand(String::new())) };
    };
    let command = match name.to_string_lossy().as_ref() {
        "scan" => Command::Scan,
        "save" => Command::Save { dir: words.next().ok_or(ArgError::MissingFolder)?.into() },
        "help" => Command::Help,
        other => return Err(ArgError::UnknownCommand(other.into())),
    };
    if let Some(extra) = words.next() {
        return Err(ArgError::TooMany(extra.to_string_lossy().into_owned()));
    }
    // 듣지 않는 옵션을 조용히 넘기면 뺐다고 믿게 된다.
    if options.yes && command == Command::Scan {
        return Err(ArgError::NotForCommand("--yes"));
    }
    Ok((Some(command), options))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<Args, ArgError> {
        parse(line.split_whitespace().map(OsString::from)).1
    }

    #[test]
    fn reads_commands_and_options_in_any_order() {
        let args = read("--lang en save --exclude snap /mnt/usb --exclude=git -y").unwrap();
        assert_eq!(args.command, Some(Command::Save { dir: "/mnt/usb".into() }));
        assert_eq!(args.options, Options { exclude: vec!["snap".into(), "git".into()], yes: true });
        assert_eq!(args.lang, Some(Lang::En));
    }

    #[test]
    fn no_command_is_not_an_error() {
        assert_eq!(read("").unwrap().command, None);
        assert_eq!(read("--lang ko").unwrap().command, None);
        assert_eq!(read("save --help").unwrap().command, Some(Command::Help));
    }

    #[test]
    fn a_folder_can_start_with_a_dash() {
        assert_eq!(read("save -- -backup").unwrap().command, Some(Command::Save { dir: "-backup".into() }));
    }

    #[test]
    fn never_ignores_what_it_does_not_understand() {
        assert_eq!(read("format").unwrap_err(), ArgError::UnknownCommand("format".into()));
        assert_eq!(read("scan --exclud git").unwrap_err(), ArgError::UnknownOption("--exclud".into()));
        assert_eq!(read("scan --yes=1").unwrap_err(), ArgError::UnknownOption("--yes=1".into()));
        assert_eq!(read("scan --yes").unwrap_err(), ArgError::NotForCommand("--yes"));
        assert_eq!(read("save").unwrap_err(), ArgError::MissingFolder);
        assert_eq!(read("save a b").unwrap_err(), ArgError::TooMany("b".into()));
        assert_eq!(read("scan --exclude").unwrap_err(), ArgError::MissingValue("--exclude"));
        assert_eq!(read("--yes").unwrap_err(), ArgError::UnknownCommand(String::new()));
    }

    #[test]
    fn tells_errors_in_the_language_asked_for() {
        let (lang, result) = parse(["--lang", "en", "x"].map(OsString::from));
        assert_eq!(lang, Some(Lang::En));
        assert!(result.is_err());
    }
}
