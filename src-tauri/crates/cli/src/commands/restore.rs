//! `preview`와 `restore`

use std::{
    cell::RefCell,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use program_memory_core::{
    journal::Level,
    model::Source,
    plan::Verdict,
    restore::{Command, Control, Event, Phase, Status, Summary, link},
};

use super::fail;
use crate::{
    args::Options,
    exit,
    flow::{self, Here, Item, Kind, Opened, Progress},
    messages::Lang,
    report,
    signals::Stop,
    term::{self, clean},
};

const WIDTH: usize = 76;

pub fn preview(lang: Lang, options: &Options, path: &Path) -> i32 {
    match read(lang, options, path) {
        Ok((here, opened, items)) => {
            show(lang, &here, &opened, &items);
            exit::OK
        }
        Err(code) => code,
    }
}

pub fn restore(lang: Lang, options: &Options, path: &Path, stop: &Stop) -> i32 {
    // 복원하고 나서 로그를 남길 수 없다고 하지 않게 먼저 본다.
    let log_dir = match options.log.as_deref().map(flow::check_dir).transpose() {
        Ok(dir) => dir.map(|(dir, _)| dir),
        Err(error) => return fail(lang, &error),
    };
    let (here, opened, items) = match read(lang, options, path) {
        Ok(found) => found,
        Err(code) => return code,
    };
    show(lang, &here, &opened, &items);
    term::line("");
    let ids: Vec<String> = flow::selected(&items);
    if ids.is_empty() {
        term::line(lang.pick("설치할 것이 없습니다.", "There is nothing to install."));
        return exit::OK;
    }
    if !flow::repositories(&opened.plan, &items).is_empty() {
        term::line(lang.repository_warning());
    }
    if !options.yes {
        if !term::can_ask() {
            term::error(lang.pick(
                "물어볼 수 없어 시작하지 않았습니다. 미리보기를 확인했으면 --yes를 붙이세요.",
                "Not started, because there is no terminal to ask on. Check the preview, then add --yes.",
            ));
            return exit::NOT_STARTED;
        }
        if !term::confirm(lang.pick("시작할까요?", "Start?")) {
            term::line(lang.pick("시작하지 않았습니다. 바뀐 것이 없습니다.", "Not started. Nothing was changed."));
            return exit::STOPPED;
        }
    }

    let started_at = report::now();
    let printer = RefCell::new(Printer { lang, items: &items, progress: Progress::default(), number: 0 });
    let result = run(lang, &opened, &ids, stop, &printer);
    let progress = printer.into_inner().progress;
    let summary = match result {
        Ok(summary) => summary,
        Err(error) => {
            fail(lang, &error);
            term::error(lang.pick("바뀐 것이 없습니다.", "Nothing was changed."));
            return exit::NOT_STARTED;
        }
    };
    term::line("");
    term::line(&lang.summary(&summary, flow::unavailable(&opened.plan).count()));
    if summary.failed + summary.skipped > 0 {
        term::line(lang.pick(
            "같은 명령을 다시 실행하면 남은 것만 이어서 합니다.",
            "Run the same command again to continue with what is left.",
        ));
    }
    if let Some(dir) = log_dir {
        let report = report::Report { lang, here: &here, opened: &opened, items: &items, progress: &progress, started_at: &started_at };
        match report.save(&dir) {
            Ok(path) => {
                term::line(&format!("{}: {}", lang.pick("로그를 저장했습니다", "Log saved"), clean(&path.to_string_lossy())));
            }
            // 복원은 끝났으므로 종료 코드는 복원의 결과를 따른다.
            Err(error) => term::error(&clean(&lang.error(&error).sentence())),
        }
    }
    match summary {
        Summary { skipped: 1.., .. } => exit::STOPPED,
        Summary { failed: 1.., .. } => exit::SOME_FAILED,
        _ => exit::OK,
    }
}

fn run(
    lang: Lang,
    opened: &Opened,
    ids: &[String],
    stop: &Stop,
    printer: &RefCell<Printer>,
) -> Result<Summary, program_memory_core::ApiError> {
    let mut restore = flow::start(opened, ids)?;
    let control = Arc::new(Control::default());
    // 암호를 묻는 동안의 Ctrl+C는 sudo가 받아 끝난다. 그때는 아직 하던 것이 없다.
    let working = Arc::new(AtomicBool::new(false));
    let (handle, is_working) = (control.clone(), working.clone());
    let on_stop = move |_| {
        handle.send(Command::Cancel);
        if is_working.load(Ordering::Relaxed) {
            term::line("");
            term::line(lang.pick("하던 것을 마치고 멈춥니다. 잠시 기다려 주세요.", "Stopping after the current item. Please wait."));
        }
    };
    let emit = |event: Event| {
        if matches!(event, Event::Phase { phase: Phase::Sources | Phase::Install }) {
            working.store(true, Ordering::Relaxed);
        }
        printer.borrow_mut().on(event);
    };
    stop.during(on_stop, || flow::run(&mut restore, &control, &link::sudo, &emit))
}

/// 항목마다 한 줄. 접속이 느리거나 출력을 파일로 보내도 읽을 수 있게 줄을 고쳐 쓰지 않는다.
struct Printer<'a> {
    lang: Lang,
    items: &'a [Item],
    progress: Progress,
    number: usize,
}

impl Printer<'_> {
    fn on(&mut self, event: Event) {
        let lang = self.lang;
        match &event {
            Event::Phase { phase: Phase::Sources } => {
                term::line(lang.pick("저장소 목록을 받는 중입니다.", "Getting the package lists."));
            }
            Event::Task { task } if task.status == Status::Running => {
                self.number += 1;
                let total = self.progress.tasks.len();
                let width = total.to_string().len();
                term::print(&format!("[{:>width$}/{total}] {} ... ", self.number, clean(self.name(&task.id))));
            }
            Event::Task { task } if task.status == Status::Done => term::line(lang.pick("완료", "done")),
            Event::Task { task } if task.status == Status::Failed => {
                let error = task.error.as_ref().map(|e| lang.error(e)).unwrap_or_default();
                term::line(&format!("{}: {}", lang.pick("실패", "failed"), clean(&error.message)));
                if let Some(cause) = error.cause {
                    term::line(&format!("      {}", clean(last_line(&cause))));
                }
            }
            // 항목의 결과는 위에서 이미 보여 주었다.
            Event::Log { entry }
                if matches!(entry.code.as_str(), "REPOSITORY_ADDED" | "REPOSITORY_FAILED") || entry.level == Level::Warning =>
            {
                term::line(&format!("  {}", clean(&lang.log(entry, &|id| id.to_string()).message)));
            }
            _ => {}
        }
        self.progress.apply(event);
    }

    fn name<'a>(&'a self, id: &'a str) -> &'a str {
        self.items.iter().find(|i| i.id == id).map_or(id, |i| &i.name)
    }
}

/// `apt`는 마지막 줄에 까닭을 적는다. 전체는 로그에 있다.
fn last_line(cause: &str) -> &str {
    cause.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or(cause).trim()
}

fn read(lang: Lang, options: &Options, path: &Path) -> Result<(Here, Opened, Vec<Item>), i32> {
    let read = || {
        let here = flow::here()?;
        let opened = flow::open(&here, path)?;
        Ok((here, opened))
    };
    let (here, opened) = read().map_err(|error| fail(lang, &error))?;
    let mut items = opened.items();
    flow::exclude(&mut items, &options.exclude).map_err(|name| {
        term::error(&lang.nothing_to_exclude(&clean(&name)));
        exit::NOT_STARTED
    })?;
    Ok((here, opened, items))
}

fn show(lang: Lang, here: &Here, opened: &Opened, items: &[Item]) {
    let plan = &opened.plan;
    let title = |text: String| {
        term::line("");
        term::line(&text);
    };
    term::line(&clean(&lang.recorded_on(&opened.summary)));
    if !opened.summary.same_os {
        term::line(&lang.other_version(&here.info.os_name));
    }

    let chosen: Vec<_> = items.iter().filter(|i| i.selected).collect();
    if !chosen.is_empty() {
        title(lang.to_install(chosen.len()));
        // 추가 설명이 없는 것은 한 줄에 이어 적는다.
        let (plain, special): (Vec<&Item>, Vec<&Item>) =
            chosen.iter().partition(|i| i.kind == Kind::Program(Some(Source::Apt)) && i.repository.is_none());
        let names: Vec<_> = plain.iter().map(|i| clean(&i.name)).collect();
        for line in wrap(&names, WIDTH - 2) {
            term::line(&format!("  {line}"));
        }
        for item in special {
            let classic = if opened.is_classic(&item.id) { lang.pick(", 제한 없이 실행", ", runs without restrictions") } else { "" };
            term::line(&format!("  {} ({}{classic})", clean(&item.name), clean(&lang.origin(item))));
        }
    }
    let repositories = flow::repositories(plan, items);
    if !repositories.is_empty() {
        title(lang.repositories_to_add(repositories.len()));
        for uri in repositories.iter().flat_map(|r| &r.uris) {
            term::line(&format!("  {}", clean(uri)));
        }
    }
    let present = plan.programs.iter().filter(|p| p.verdict == Verdict::Present).count();
    if present > 0 {
        title(lang.already_here(present));
    }
    let unavailable: Vec<_> = flow::unavailable(plan).collect();
    if !unavailable.is_empty() {
        title(lang.cannot_restore(unavailable.len()));
        for (name, reason) in unavailable {
            term::line(&format!("  {}: {}", clean(name), lang.reason(reason)));
        }
    }
    if !plan.settings.is_empty() {
        title(lang.settings_not_here(plan.settings.len()));
    }
    if !plan.manual.is_empty() {
        title(lang.install_yourself(plan.manual.len()));
        let names: Vec<_> = plan.manual.iter().map(|m| clean(&m.name)).collect();
        for line in wrap(&names, WIDTH - 2) {
            term::line(&format!("  {line}"));
        }
    }
    if !plan.warnings.is_empty() {
        title(lang.pick("알아 둘 것", "Notes").into());
        for warning in &plan.warnings {
            term::line(&format!("  {}", clean(&lang.error(warning).sentence())));
        }
    }
}

/// "a, b, c"를 `width`를 넘지 않게 나눈다.
fn wrap(names: &[String], width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let word = if i + 1 < names.len() { format!("{name},") } else { name.clone() };
        match lines.last_mut().filter(|line| line.chars().count() + 1 + word.chars().count() <= width) {
            Some(line) => {
                line.push(' ');
                line.push_str(&word);
            }
            None => lines.push(word),
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_long_lists() {
        let names = ["nginx", "postgresql", "redis"].map(String::from);
        assert_eq!(wrap(&names, 18), ["nginx, postgresql,", "redis"]);
        assert_eq!(wrap(&names[..1], 2), ["nginx"]);
    }

    #[test]
    fn shows_the_line_that_tells_why() {
        assert_eq!(last_line("Reading...\nE: Unable to fetch\n\n"), "E: Unable to fetch");
    }
}
