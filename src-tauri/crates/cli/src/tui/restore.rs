//! 복원하기: 프로필 열기 → 미리보기 → 복원 진행 → 결과

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Instant,
};

use program_memory_core::{
    ApiError, ErrorCode,
    journal::Level,
    profile::Found,
    restore::{Command, Control, Event, Phase, Restore, Status, Summary},
};
use ratatui::{
    Frame,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    layout::{Constraint, Layout, Rect},
    text::Line,
    widgets::ListState,
};

use super::{
    Answer, Next, View,
    log::LogLine,
    record::expand_home,
    widgets::{BOLD, Checklist, Dialog, Input, Row, Screen, fit, fold, list, move_in, text},
};
use crate::{
    flow::{self, Here, Opened, Progress},
    messages::Lang,
    report::{self, Report},
    term::clean,
};

pub struct RestoreView {
    lang: Lang,
    step: Step,
    log: Vec<LogLine>,
    opened: Option<(Here, Opened)>,
    checklist: Checklist,
    progress: Progress,
    started_at: String,
}

enum Step {
    Open(OpenStep),
    Preview {
        /// 시작할지 묻는 창
        asking: Option<Dialog>,
        error: Option<ApiError>,
    },
    Running(Running),
    Report {
        restore: Box<Restore>,
        summary: Summary,
        /// 다시 시도하지 못한 까닭이나 저장한 파일
        note: String,
        up: usize,
    },
}

struct OpenStep {
    /// 찾는 중이면 있다.
    searching: Option<Receiver<Result<Found, ApiError>>>,
    found: Found,
    state: ListState,
    typing: Option<Input>,
    error: Option<ApiError>,
}

enum Message {
    Event(Event),
    Password(Answer),
    Done(Box<Restore>, Result<Summary, ApiError>),
}

struct Running {
    messages: Receiver<Message>,
    control: Arc<Control>,
    phase: Phase,
    password: Option<Answer>,
    /// 지금 하는 항목을 시작한 때
    since: Instant,
    asking: Option<Dialog>,
    is_stopping: bool,
    /// 다시 시도하는 중이면 그 전의 결과
    before: Option<Summary>,
}

impl RestoreView {
    pub fn new(lang: Lang) -> Self {
        let (sender, searching) = mpsc::channel();
        thread::spawn(move || {
            let (home, here) = lang.pick(("홈 폴더", "지금 폴더"), ("Home folder", "This folder"));
            // 화면을 떠났으면 받을 곳이 없을 뿐이다.
            let _ = sender.send(flow::find_profiles(home, here));
        });
        Self::with(lang, Step::Open(OpenStep::new(Some(searching))))
    }

    fn with(lang: Lang, step: Step) -> Self {
        Self {
            lang,
            step,
            log: vec![],
            opened: None,
            checklist: Checklist::default(),
            progress: Progress::default(),
            started_at: String::new(),
        }
    }

    fn open(&mut self, path: &Path) {
        let result = flow::here().and_then(|here| flow::open(&here, path).map(|opened| (here, opened)));
        match result {
            Ok((here, opened)) => self.show(here, opened),
            Err(error) => {
                self.log.push(LogLine::error(Level::Error, self.lang, &error));
                if let Step::Open(open) = &mut self.step {
                    open.error = Some(error);
                }
            }
        }
    }

    fn show(&mut self, here: Here, opened: Opened) {
        let lang = self.lang;
        let name = clean(&opened.summary.file_name);
        self.log.push(LogLine::new(Level::Done, lang.pick(format!("프로필 엶: {name}"), format!("Opened {name}"))));
        self.log.extend(opened.plan.warnings.iter().map(|w| LogLine::error(Level::Warning, lang, w)));
        let mut rows = Vec::new();
        for item in opened.items().into_iter().filter(|i| i.selected) {
            let remark = opened.remark(lang, &item.id);
            let gap = if remark.is_empty() { "" } else { " · " };
            rows.push(Row { note: format!("{}{gap}{remark}", lang.origin(&item)), locked: false, item });
        }
        // 할 수 없는 것도 이유와 함께 보여 준다.
        for (name, reason) in flow::unavailable(&opened.plan) {
            if let Some(item) = opened.items().into_iter().find(|i| i.name == name && !i.selected) {
                rows.push(Row { note: format!("{}: {}", lang.pick("복원 불가", "Cannot restore"), lang.reason(reason)), locked: true, item });
            }
        }
        self.checklist = Checklist::new(rows);
        self.opened = Some((here, opened));
        self.step = Step::Preview { asking: None, error: None };
    }

    /// 무엇이 설치되는지 마지막으로 보여 주고 묻는다.
    fn ask_to_start(&mut self) {
        let lang = self.lang;
        let Some((_, opened)) = &self.opened else { return };
        let count = self.checklist.count().0;
        let mut question = lang.pick(format!("프로그램 {count}개를 설치합니다."), format!("{count} programs will be installed."));
        let repositories = flow::repositories(&opened.plan, &self.checklist.items());
        if !repositories.is_empty() {
            question += &format!("\n\n{}\n", lang.repositories_to_add(repositories.len()));
            let uris: Vec<_> = repositories.iter().flat_map(|r| &r.uris).collect();
            // 창에 다 들어가지 않으면 몇 개가 더 있는지 알린다.
            for uri in uris.iter().take(6) {
                question += &format!("  {}\n", clean(uri));
            }
            if let Some(more) = uris.len().checked_sub(6).filter(|n| *n > 0) {
                question += &lang.pick(format!("  그 밖에 {more}개\n"), format!("  and {more} more\n"));
            }
            question += &format!("\n{}", lang.repository_warning());
        }
        let answers = lang.pick(["돌아가기", "시작하기"], ["Go back", "Start"]);
        self.step = Step::Preview { asking: Some(Dialog::new(&question, &answers)), error: None };
    }

    fn start(&mut self) {
        let Some((_, opened)) = &self.opened else { return };
        let ids: Vec<String> = flow::selected(&self.checklist.items());
        self.started_at = report::now();
        self.progress = Progress::default();
        match flow::start(opened, &ids) {
            Ok(restore) => self.step = Step::Running(Running::start(restore, None, None)),
            Err(error) => self.step = Step::Preview { asking: None, error: Some(error) },
        }
    }

    fn retry(&mut self) {
        let left = |status| matches!(status, Status::Failed | Status::Skipped);
        let ids: Vec<_> = self.progress.tasks.iter().filter(|t| left(t.status)).map(|t| t.id.clone()).collect();
        if ids.is_empty() {
            return;
        }
        let step = std::mem::replace(&mut self.step, Step::Preview { asking: None, error: None });
        if let Step::Report { restore, summary, .. } = step {
            self.step = Step::Running(Running::start(*restore, Some(ids), Some(summary)));
        }
    }

    fn save_log(&mut self) {
        let Some((here, opened)) = &self.opened else { return };
        let items = self.checklist.items();
        let report =
            Report { lang: self.lang, here, opened, items: &items, progress: &self.progress, started_at: &self.started_at };
        // 지금 폴더에 쓸 수 없으면 홈 폴더에 쓴다.
        let folders = [std::env::current_dir().ok(), std::env::home_dir()];
        let mut result = Err(ApiError::new(program_memory_core::ErrorCode::NotWritable));
        for dir in folders.into_iter().flatten() {
            result = flow::check_dir(&dir).and_then(|(dir, _)| report.save(&dir));
            if result.is_ok() {
                break;
            }
        }
        if let Step::Report { note, .. } = &mut self.step {
            *note = match result {
                Ok(path) => format!("{}: {}", self.lang.pick("저장했습니다", "Saved"), clean(&path.to_string_lossy())),
                Err(error) => clean(&self.lang.error(&error).sentence()),
            };
        }
    }

    fn name(&self, id: &str) -> String {
        let item = self.checklist.rows.iter().find(|r| r.item.id == id);
        item.map_or_else(|| id.into(), |r| r.item.name.clone())
    }

    fn key_in_open(&mut self, key: KeyEvent) -> Next {
        let Step::Open(open) = &mut self.step else { return Next::Stay };
        if let Some(input) = &mut open.typing {
            match key.code {
                KeyCode::Esc => open.typing = None,
                KeyCode::Enter if input.text.trim().is_empty() => {}
                KeyCode::Enter => {
                    let path = expand_home(&input.text);
                    self.open(&path);
                }
                _ => {
                    open.error = None;
                    input.key(key);
                }
            }
            return Next::Stay;
        }
        if move_in(&mut open.state, key.code, open.found.profiles.len() + 1) {
            open.error = None;
            return Next::Stay;
        }
        match key.code {
            KeyCode::Esc => return Next::Home,
            KeyCode::Enter => match open.state.selected().and_then(|at| open.found.profiles.get(at)) {
                Some(profile) => {
                    let path = PathBuf::from(&profile.path);
                    self.open(&path);
                }
                None => {
                    open.error = None;
                    open.typing = Some(Input::default());
                }
            },
            _ => {}
        }
        Next::Stay
    }

    fn key_in_preview(&mut self, key: KeyEvent) -> Next {
        let Step::Preview { asking, error } = &mut self.step else { return Next::Stay };
        if let Some(dialog) = asking {
            match dialog.key(key) {
                Some(1) => self.start(),
                Some(_) => *asking = None,
                None => {}
            }
            return Next::Stay;
        }
        *error = None;
        if self.checklist.key(key) {
            return Next::Stay;
        }
        match key.code {
            KeyCode::Enter if self.checklist.count().0 > 0 => self.ask_to_start(),
            // 할 것이 없으면 끝난 것과 같다.
            KeyCode::Enter if self.checklist.count().1 == 0 => return Next::Home,
            KeyCode::Esc => return Next::Restore,
            _ => {}
        }
        Next::Stay
    }

    fn receive(&mut self) {
        let lang = self.lang;
        loop {
            let Step::Running(running) = &mut self.step else { return };
            let message = match running.messages.try_recv() {
                Ok(message) => message,
                Err(_) => return,
            };
            match message {
                Message::Password(answer) => {
                    running.password = Some(answer);
                    // 화면을 비우고 묻는 동안에는 더 받지 않는다.
                    return;
                }
                Message::Event(event) => {
                    match &event {
                        Event::Phase { phase } => {
                            running.phase = *phase;
                            running.since = Instant::now();
                        }
                        Event::Task { task } if task.status == Status::Running => running.since = Instant::now(),
                        Event::Log { entry } => {
                            let line = LogLine {
                                time: report::local_time(&entry.time, "%H:%M"),
                                level: entry.level,
                                message: lang.log(entry, &|id| self.name(id)),
                            };
                            self.log.push(line);
                        }
                        _ => {}
                    }
                    self.progress.apply(event);
                }
                Message::Done(restore, Ok(summary)) => {
                    self.step = Step::Report { restore, summary, note: String::new(), up: 0 };
                }
                Message::Done(restore, Err(error)) => {
                    self.log.push(LogLine::error(Level::Warning, lang, &error));
                    let before = running.before;
                    self.step = match before {
                        // 다시 시도하지 못했으면 앞의 결과가 그대로다.
                        Some(summary) => Step::Report { restore, summary, note: clean(&lang.error(&error).sentence()), up: 0 },
                        None => Step::Preview { asking: None, error: Some(error) },
                    };
                }
            }
        }
    }

    fn draw_running(&mut self, frame: &mut Frame, area: Rect) {
        let lang = self.lang;
        let Step::Running(running) = &self.step else { return };
        let tasks = &self.progress.tasks;
        let is_over = |status| matches!(status, Status::Done | Status::Failed | Status::Skipped);
        let done = tasks.iter().filter(|t| is_over(t.status)).count();
        let at = tasks.iter().position(|t| t.status == Status::Running);
        let doing = match (running.phase, at) {
            (Phase::Auth, _) => lang.pick("관리자 권한을 확인하는 중", "Checking administrator rights").to_string(),
            (_, Some(at)) => {
                let name = clean(&self.name(&tasks[at].id));
                lang.pick(format!("설치하는 중: {name}"), format!("Installing {name}"))
            }
            (Phase::Sources, _) => lang.pick("저장소 목록을 받는 중", "Getting the package lists").into(),
            _ => lang.pick("다음 것을 준비하는 중", "Preparing the next item").into(),
        };
        let seconds = running.since.elapsed().as_secs();
        let doing = lang.pick(format!("{doing} ({seconds}초)"), format!("{doing} ({seconds}s)"));
        let total = tasks.len().max(1);
        let bar = done * 40 / total;
        let head = vec![
            Line::styled(doing, BOLD),
            format!("[{}{}] {done}/{}", "#".repeat(bar), ".".repeat(40 - bar), tasks.len()).into(),
        ];
        let [top, _, body, foot] =
            Layout::vertical([Constraint::Length(2), Constraint::Length(1), Constraint::Fill(1), Constraint::Length(1)])
                .areas(area);
        text(frame, top, head);
        let rows = tasks.iter().map(|task| self.task_row(task, usize::from(body.width) - 2)).collect();
        let mut state = ListState::default().with_selected(Some(at.unwrap_or(done.min(tasks.len().saturating_sub(1)))));
        list(frame, body, rows, &mut state);
        if running.is_stopping {
            let note = lang.pick("하던 것을 마치고 멈춥니다. 잠시 기다려 주세요.", "Stopping after the current item. Please wait.");
            text(frame, foot, vec![Line::styled(note, BOLD)]);
        }
        if let Some(dialog) = &running.asking {
            dialog.draw(frame);
        }
    }

    fn task_row(&self, task: &program_memory_core::restore::Task, width: usize) -> String {
        let lang = self.lang;
        let status = match task.status {
            Status::Waiting => lang.pick("기다림", "waiting"),
            Status::Running => lang.pick("설치 중", "installing"),
            Status::Done => lang.pick("완료", "done"),
            Status::Failed => lang.pick("실패", "failed"),
            Status::Skipped => lang.pick("하지 않음", "not done"),
        };
        let why = task.error.as_ref().map(|e| lang.error(e).message).unwrap_or_default();
        let name = 30;
        format!("{} {} {}", fit(status, 10), fit(&self.name(&task.id), name), fit(&why, width.saturating_sub(name + 12)))
    }

    /// 되지 않은 것은 하나도 빠뜨리지 않고 이유와 함께 보여 준다.
    fn report_lines(&self, summary: &Summary, width: usize) -> Vec<String> {
        let lang = self.lang;
        let Some((_, opened)) = &self.opened else { return vec![] };
        let mut lines = Vec::new();
        let mut section = |title: String, body: Vec<String>| {
            if body.is_empty() {
                return;
            }
            lines.push(String::new());
            lines.push(title);
            for text in body {
                lines.extend(fold(&clean(&text), width.saturating_sub(2)).into_iter().map(|line| format!("  {line}")));
            }
        };
        let of = |status| self.progress.tasks.iter().filter(move |t| t.status == status);
        let failed = of(Status::Failed).map(|task| {
            let Some(error) = &task.error else { return self.name(&task.id) };
            let error = lang.error(error);
            let cause = error.cause.as_deref().map(|c| format!(" ({})", report::last_line(c))).unwrap_or_default();
            format!("{}: {}{cause}", self.name(&task.id), error.message)
        });
        section(lang.pick(format!("실패 {}개", summary.failed), format!("Failed: {}", summary.failed)), failed.collect());
        let skipped = of(Status::Skipped).map(|t| self.name(&t.id)).collect::<Vec<_>>().join(", ");
        section(
            lang.pick(format!("하지 않음 {}개", summary.skipped), format!("Not done: {}", summary.skipped)),
            Some(skipped).filter(|s| !s.is_empty()).into_iter().collect(),
        );
        let unavailable: Vec<_> =
            flow::unavailable(&opened.plan).map(|(name, reason)| format!("{name}: {}", lang.reason(reason))).collect();
        section(lang.cannot_restore(unavailable.len()), unavailable);
        let manual: Vec<_> = opened.plan.manual.iter().map(|m| m.name.clone()).collect();
        section(lang.install_yourself(manual.len()), Some(manual.join(", ")).filter(|s| !s.is_empty()).into_iter().collect());
        lines
    }
}

impl OpenStep {
    fn new(searching: Option<Receiver<Result<Found, ApiError>>>) -> Self {
        let state = ListState::default().with_selected(Some(0));
        Self { searching, found: Found::default(), state, typing: None, error: None }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect, lang: Lang) {
        let [head, body, foot] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1), Constraint::Length(5)]).areas(area);
        frame.render_widget(Line::styled(lang.pick("어떤 프로필로 복원할까요?", "Which profile should be restored?"), BOLD), head);
        let width = usize::from(body.width).saturating_sub(2);
        let mut rows: Vec<_> = self
            .found
            .profiles
            .iter()
            .map(|p| {
                let (name, date, os) = (width * 43 / 100, 11, 19);
                let place = p.drive_label.as_deref().unwrap_or_default();
                format!(
                    "{} {}{}{}",
                    fit(&p.file_name, name),
                    fit(&report::local_time(&p.created_at, "%Y-%m-%d"), date),
                    fit(&p.os, os),
                    fit(place, width.saturating_sub(name + date + os + 1))
                )
            })
            .collect();
        rows.push(lang.pick("파일 경로 적기", "Type the path of a file").into());
        list(frame, body, rows, &mut self.state);
        let mut lines: Vec<Line> = Vec::new();
        if let Some(input) = &self.typing {
            lines.push(Line::styled(format!("{}: {}_", lang.pick("파일", "File"), clean(&input.text)), BOLD));
        }
        if let Some(error) = &self.error {
            lines.push(clean(&lang.error(error).sentence()).into());
        } else if self.searching.is_some() {
            lines.push(lang.pick("연결된 드라이브와 홈 폴더에서 찾는 중입니다.", "Looking in the connected drives and your home folder.").into());
        } else if self.typing.is_none() {
            if let [broken, ..] = self.found.unreadable.as_slice() {
                let reason = lang.error(&broken.error).message;
                lines.push(clean(&format!("{}: {reason}", broken.path)).into());
            }
            lines.push(
                lang.pick(
                    "연결된 드라이브와 홈 폴더에서 찾았습니다. USB가 보이지 않으면 먼저 mount로 연결하세요.",
                    "Searched the connected drives and your home folder. If your USB drive is missing, mount it first.",
                )
                .into(),
            );
        }
        text(frame, foot, lines);
    }
}

impl Running {
    fn start(mut restore: Restore, retry: Option<Vec<String>>, before: Option<Summary>) -> Self {
        let (sender, messages) = mpsc::channel();
        let control = Arc::new(Control::default());
        let handle = control.clone();
        thread::spawn(move || {
            let connect = || ask(&sender);
            let emit = |event| {
                let _ = sender.send(Message::Event(event));
            };
            let result = flow::run(&mut restore, retry.as_deref(), &handle, &connect, &emit);
            let _ = sender.send(Message::Done(Box::new(restore), result));
        });
        Self::with(messages, control, before)
    }

    fn with(messages: Receiver<Message>, control: Arc<Control>, before: Option<Summary>) -> Self {
        let (phase, since) = (Phase::Auth, Instant::now());
        Self { messages, control, phase, password: None, since, asking: None, is_stopping: false, before }
    }

    fn stop(&mut self) {
        self.control.send(Command::Cancel);
        self.is_stopping = true;
        self.asking = None;
    }
}

/// 화면을 그리는 쪽에 암호를 물어 달라고 하고 기다린다.
fn ask(sender: &Sender<Message>) -> Result<Box<dyn program_memory_core::restore::link::Link>, ApiError> {
    let (answer, wait) = mpsc::channel();
    let _ = sender.send(Message::Password(answer));
    wait.recv().unwrap_or_else(|_| Err(ApiError::new(program_memory_core::ErrorCode::AuthCancelled)))
}

impl View for RestoreView {
    fn screen(&self) -> Screen {
        let lang = self.lang;
        let (back, log, go) = lang.pick(("이전", "로그", "이동"), ("Back", "Log", "Move"));
        let (step, keys) = match &self.step {
            Step::Open(open) => (
                lang.pick("1/4 프로필 열기", "1/4 Open"),
                match open.typing {
                    Some(_) => vec![("Enter", lang.pick("열기", "Open")), ("Esc", back)],
                    None => vec![("↑↓", go), ("Enter", lang.pick("열기", "Open")), ("Esc", back)],
                },
            ),
            Step::Preview { .. } if self.checklist.is_typing => (
                lang.pick("2/4 미리보기", "2/4 Preview"),
                vec![("Enter", lang.pick("찾기 끝", "Done")), ("Esc", lang.pick("찾기 지우기", "Clear"))],
            ),
            Step::Preview { .. } if self.checklist.count().1 == 0 => (
                lang.pick("2/4 미리보기", "2/4 Preview"),
                vec![("Enter", lang.pick("처음 화면", "Start screen")), ("l", log), ("Esc", back)],
            ),
            Step::Preview { .. } => (
                lang.pick("2/4 미리보기", "2/4 Preview"),
                vec![
                    ("↑↓", go),
                    ("Space", lang.pick("고르기", "Select")),
                    ("a", lang.pick("모두", "All")),
                    ("/", lang.pick("찾기", "Find")),
                    ("l", log),
                    ("Enter", lang.pick("설치", "Install")),
                    ("Esc", back),
                ],
            ),
            Step::Running(_) => {
                (lang.pick("3/4 복원 진행", "3/4 Installing"), vec![("l", log), ("q", lang.pick("멈추기", "Stop"))])
            }
            Step::Report { summary, .. } => {
                let mut keys = vec![("↑↓", go)];
                if summary.failed + summary.skipped > 0 {
                    keys.push(("r", lang.pick("다시 시도", "Try again")));
                }
                keys.extend([
                    ("s", lang.pick("결과 저장", "Save result")),
                    ("l", log),
                    ("Enter", lang.pick("처음 화면", "Start screen")),
                    ("q", lang.pick("끝내기", "Quit")),
                ]);
                (lang.pick("4/4 결과", "4/4 Result"), keys)
            }
        };
        Screen { title: lang.pick("복원하기", "Restore"), step: step.into(), keys }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        let lang = self.lang;
        match &mut self.step {
            Step::Open(open) => open.draw(frame, area, lang),
            Step::Preview { asking, error } => {
                let Some((here, opened)) = &self.opened else { return };
                let plan = &opened.plan;
                let mut head = vec![clean(&lang.recorded_on(&opened.summary))];
                if !opened.summary.same_os {
                    head.push(lang.other_version(&here.info.os_name));
                }
                // 다른 경고는 설치할 때 다시 확인하지만, 이것은 시작하기 전에 알아야 한다.
                let changed = plan.warnings.iter().find(|w| w.code == ErrorCode::ProfileChanged);
                head.extend(changed.map(|w| lang.error(w).sentence()));
                let present =
                    plan.programs.iter().filter(|p| p.verdict == program_memory_core::plan::Verdict::Present).count();
                let mut counts = Vec::new();
                if present > 0 {
                    counts.push(lang.already_here(present));
                }
                if !plan.manual.is_empty() {
                    counts.push(lang.install_yourself(plan.manual.len()));
                }
                if !plan.settings.is_empty() {
                    counts.push(lang.settings_not_here(plan.settings.len()));
                }
                if self.checklist.count().1 == 0 {
                    head.push(lang.pick("설치할 것이 없습니다.", "There is nothing to install.").into());
                }
                if !counts.is_empty() {
                    head.push(counts.join(" · "));
                }
                head.extend(error.as_ref().map(|e| clean(&lang.error(e).sentence())));
                let width = usize::from(area.width);
                let head: Vec<Line> = head.iter().flat_map(|line| fold(line, width)).map(Line::from).collect();
                let height = u16::try_from(head.len()).unwrap_or(u16::MAX);
                let [top, _, body] =
                    Layout::vertical([Constraint::Length(height), Constraint::Length(1), Constraint::Fill(1)]).areas(area);
                text(frame, top, head);
                if !self.checklist.rows.is_empty() {
                    self.checklist.draw(frame, body, lang);
                }
                if let Some(dialog) = asking {
                    dialog.draw(frame);
                }
            }
            Step::Running(_) => self.draw_running(frame, area),
            Step::Report { .. } => {
                let Step::Report { summary, note, up, .. } = &self.step else { return };
                let present = self.opened.as_ref().map_or(0, |(_, o)| flow::unavailable(&o.plan).count());
                let mut head = vec![Line::styled(lang.summary(summary, present), BOLD)];
                head.extend((!note.is_empty()).then(|| Line::from(note.clone())));
                let lines = self.report_lines(summary, usize::from(area.width));
                let [top, body] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(area);
                let up = (*up).min(lines.len().saturating_sub(usize::from(body.height)));
                text(frame, top, head);
                let shown = if lines.is_empty() {
                    vec![Line::default(), lang.pick("모두 설치했습니다.", "Everything was installed.").into()]
                } else {
                    lines.into_iter().skip(up).take(usize::from(body.height)).map(Line::from).collect()
                };
                text(frame, body, shown);
                if let Step::Report { up: now, .. } = &mut self.step {
                    *now = up;
                }
            }
        }
    }

    fn key(&mut self, key: KeyEvent) -> Next {
        match &mut self.step {
            Step::Open(_) => return self.key_in_open(key),
            Step::Preview { .. } => return self.key_in_preview(key),
            Step::Running(running) => {
                if let Some(dialog) = &mut running.asking {
                    match dialog.key(key) {
                        Some(1) => running.stop(),
                        Some(_) => running.asking = None,
                        None => {}
                    }
                    return Next::Stay;
                }
                let ctrl_c = key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
                if (ctrl_c || matches!(key.code, KeyCode::Char('q') | KeyCode::Esc)) && !running.is_stopping {
                    let question = self.lang.pick(
                        "지금 설치하는 것까지 마치고 멈출까요? 설치한 것은 그대로 있고, 나중에 이어서 할 수 있습니다.",
                        "Stop after the current item? What is installed stays, and you can continue later.",
                    );
                    running.asking = Some(Dialog::new(question, &self.lang.pick(["계속 설치", "멈추기"], ["Keep going", "Stop"])));
                }
            }
            Step::Report { up, .. } => match key.code {
                KeyCode::Up => *up = up.saturating_sub(1),
                KeyCode::Down => *up += 1,
                KeyCode::PageUp => *up = up.saturating_sub(10),
                KeyCode::PageDown => *up += 10,
                KeyCode::Char('r') => self.retry(),
                KeyCode::Char('s') => self.save_log(),
                KeyCode::Enter | KeyCode::Esc => return Next::Home,
                _ => {}
            },
        }
        Next::Stay
    }

    fn tick(&mut self) -> Next {
        self.receive();
        let Step::Open(open) = &mut self.step else { return Next::Stay };
        if let Some(result) = open.searching.as_ref().and_then(|s| s.try_recv().ok()) {
            open.searching = None;
            match result {
                Ok(found) => {
                    // 찾는 동안 "파일 경로 적기"에 가 있었어도 가장 최근 것부터 보여 준다.
                    open.found = found;
                    open.state.select(Some(0));
                }
                Err(error) => open.error = Some(error),
            }
        }
        Next::Stay
    }

    fn is_typing(&self) -> bool {
        match &self.step {
            Step::Open(open) => open.typing.is_some(),
            Step::Preview { .. } => self.checklist.is_typing,
            _ => false,
        }
    }

    fn log(&self) -> Option<&[LogLine]> {
        Some(&self.log)
    }

    fn is_busy(&self) -> bool {
        matches!(self.step, Step::Running(_))
    }

    fn stop(&mut self) {
        if let Step::Running(running) = &mut self.step {
            running.stop();
        }
    }

    fn wants_password(&mut self) -> Option<Answer> {
        let Step::Running(running) = &mut self.step else { return None };
        running.password.take()
    }
}

#[cfg(test)]
mod tests {
    use program_memory_core::{
        ErrorCode,
        model::{Manual, Source},
        plan::{Plan, PlanProgram, PlanRepository, Reason, Verdict},
        profile::{self, Profile},
        restore::Task,
    };

    use super::{super::shots::check, *};

    fn profile() -> Profile {
        let mut profile =
            profile::build(&Default::default(), &Default::default(), "0.3.0", flow::fake_here().source, None).unwrap();
        profile.created_at = "2026-12-30T11:00:00+09:00".into();
        profile
    }

    fn program(name: &str, source: Source, verdict: Verdict) -> PlanProgram {
        let external = source == Source::AptExternal;
        PlanProgram {
            id: name.into(),
            name: name.into(),
            source: Some(source),
            category: None,
            package: None,
            classic: source == Source::Snap,
            repository_label: external.then(|| "deb.nodesource.com".into()),
            replaces: false,
            needs_repository: external.then(|| "apt:node".into()),
            verdict,
        }
    }

    fn preview() -> RestoreView {
        preview_with(vec![])
    }

    fn preview_with(warnings: Vec<ApiError>) -> RestoreView {
        let plan = Plan {
            warnings,
            programs: vec![
                program("nginx", Source::Apt, Verdict::Ready),
                program("nodejs", Source::AptExternal, Verdict::CheckLater),
                program("kubectl", Source::Snap, Verdict::Ready),
                program("git", Source::Apt, Verdict::Present),
                program("p7zip-full", Source::Apt, Verdict::Unavailable(Reason::NotInRelease)),
            ],
            repositories: vec![PlanRepository {
                id: "apt:node".into(),
                name: "deb.nodesource.com".into(),
                uris: vec!["https://deb.nodesource.com/node_24.x".into()],
            }],
            manual: vec![Manual { id: "deb:mytool".into(), name: "mytool".into(), url: None }],
            ..Default::default()
        };
        let mut view = RestoreView::with(Lang::Ko, Step::Open(OpenStep::new(None)));
        view.show(flow::fake_here(), Opened::fake(plan, &["nginx", "nodejs", "kubectl"], profile()));
        view
    }

    fn task(id: &str, status: Status, error: Option<ApiError>) -> Task {
        Task { id: id.into(), status, error }
    }

    #[test]
    fn found_profiles() {
        let place = |file, label| profile::summary(Path::new(file), &profile(), Some(label), &flow::fake_here().source);
        let found = Found {
            profiles: vec![
                place("/mnt/usb/my-server-2026-12-30.pcprofile", "SanDisk Ultra"),
                place("/home/me/web.pcprofile", "홈 폴더"),
            ],
            ..Default::default()
        };
        let mut view = RestoreView::with(Lang::Ko, Step::Open(OpenStep { found, ..OpenStep::new(None) }));
        check(&mut view, "restore-open-ko");
        // 빈 경로로는 아무 일도 하지 않는다.
        for key in [KeyCode::Down, KeyCode::Down, KeyCode::Enter, KeyCode::Enter] {
            view.key(key.into());
        }
        assert!(matches!(&view.step, Step::Open(open) if open.typing.is_some() && open.error.is_none()));
    }

    #[test]
    fn preview_screens() {
        let mut view = preview();
        check(&mut view, "restore-preview-ko");
        view.key(KeyCode::Enter.into());
        check(&mut view, "restore-ask-ko");
        check(&mut preview_with(vec![ApiError::new(ErrorCode::ProfileChanged)]), "restore-changed-ko");
        // 저장소가 필요한 것을 빼면 저장소도 묻지 않는다.
        view.key(KeyCode::Esc.into());
        view.key(KeyCode::Down.into());
        view.key(KeyCode::Char(' ').into());
        let (_, opened) = view.opened.as_ref().unwrap();
        assert!(flow::repositories(&opened.plan, &view.checklist.items()).is_empty());
    }

    #[test]
    fn progress_and_report_screens() {
        let mut view = preview();
        let failed = ApiError::new(ErrorCode::Network).detail("Err:1 ...\nE: Could not resolve 'deb.nodesource.com'");
        let (sender, messages) = mpsc::channel();
        view.step = Step::Running(Running::with(messages, Arc::default(), None));
        let tasks = ["nginx", "nodejs", "kubectl"].map(|id| task(id, Status::Waiting, None)).to_vec();
        let send = |event| sender.send(Message::Event(event)).unwrap();
        send(Event::Started { restore_id: "r".into(), tasks });
        send(Event::Phase { phase: Phase::Install });
        send(Event::Task { task: task("nginx", Status::Done, None) });
        send(Event::Task { task: task("nodejs", Status::Running, None) });
        view.tick();
        assert!(view.is_busy());
        check(&mut view, "restore-running-ko");

        view.key(KeyCode::Char('q').into());
        view.key(KeyCode::Right.into());
        view.key(KeyCode::Enter.into());
        send(Event::Task { task: task("nodejs", Status::Failed, Some(failed)) });
        send(Event::Task { task: task("kubectl", Status::Skipped, None) });
        view.tick();
        check(&mut view, "restore-stopping-ko");

        let (_, opened) = view.opened.as_ref().unwrap();
        let restore = Box::new(flow::start(opened, &["nginx".into()]).unwrap());
        let summary = Summary { done: 1, failed: 1, skipped: 1 };
        view.step = Step::Report { restore, summary, note: String::new(), up: 0 };
        check(&mut view, "restore-report-ko");
    }

    #[test]
    fn a_refused_password_goes_back_to_the_preview() {
        let mut view = preview();
        let (_, opened) = view.opened.as_ref().unwrap();
        let restore = flow::start(opened, &["nginx".into()]).unwrap();
        let (sender, messages) = mpsc::channel();
        view.step = Step::Running(Running::with(messages, Arc::default(), None));
        sender.send(Message::Done(Box::new(restore), Err(ApiError::new(ErrorCode::AuthCancelled)))).unwrap();
        view.tick();
        assert!(matches!(&view.step, Step::Preview { error: Some(e), .. } if e.code == ErrorCode::AuthCancelled));
        assert_eq!(view.checklist.count(), (3, 3));
    }
}
