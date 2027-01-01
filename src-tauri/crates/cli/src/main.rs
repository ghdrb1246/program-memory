//! 프로그램 기억의 터미널 앱. 화면이 없는 Ubuntu 서버에서 쓴다 (docs/sprint12-plan.md).

use std::process::ExitCode;

mod args;
mod commands;
mod flow;
mod messages;
mod report;
mod signals;
mod term;
mod tui;

use args::Command;
use messages::Lang;

/// 종료 코드. 스크립트가 쓰므로 뜻을 바꾸지 않는다.
mod exit {
    pub const OK: i32 = 0;
    /// 일부가 실패함
    pub const SOME_FAILED: i32 = 1;
    /// 시작하지 못함. 바뀐 것이 없다.
    pub const NOT_STARTED: i32 = 2;
    /// 사용자가 그만둠
    pub const STOPPED: i32 = 130;
}

fn main() -> ExitCode {
    let (lang, args) = args::parse(std::env::args_os().skip(1));
    let lang = lang.unwrap_or_else(|| Lang::for_terminal(std::env::var("TERM").ok().as_deref()));
    let code = match args {
        Ok(args) => run(lang, &args),
        Err(error) => {
            term::error(&lang.arg_error(&error));
            exit::NOT_STARTED
        }
    };
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

fn run(lang: Lang, args: &args::Args) -> i32 {
    let stop = match signals::Stop::listen() {
        Ok(stop) => stop,
        Err(e) => {
            term::error(&e.to_string());
            return exit::NOT_STARTED;
        }
    };
    match &args.command {
        Some(Command::Scan) => commands::scan(lang, &args.options),
        Some(Command::Save { dir }) => commands::save(lang, &args.options, dir),
        Some(Command::Preview { profile }) => commands::preview(lang, &args.options, profile),
        Some(Command::Restore { profile }) => commands::restore(lang, &args.options, profile, &stop),
        Some(Command::Version) => {
            term::line(&format!("program-memory-cli {}", flow::APP_VERSION));
            exit::OK
        }
        // 직접 보면서 고를 수 있는 터미널이면 화면을 연다.
        None if tui::can_open() => tui::run(lang, &stop),
        Some(Command::Help) | None => {
            term::line(lang.usage());
            exit::OK
        }
    }
}
