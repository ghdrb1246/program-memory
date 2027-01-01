//! 기록하기: 스캔 → 항목 선택 → 저장 위치 → 저장 완료

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
};

use program_memory_core::{
    ApiError,
    journal::Level,
    platform::ubuntu::drives::Place,
    scan::ScanEvent,
};
use ratatui::{
    Frame,
    crossterm::event::{KeyCode, KeyEvent},
    layout::{Constraint, Layout, Rect},
    text::Line,
    widgets::ListState,
};

use super::{
    Next, View,
    log::LogLine,
    widgets::{BOLD, Checklist, Dialog, Input, Row, Screen, fit, list, move_in, text},
};
use crate::{
    flow::{self, Here, Item, Kind, Scanned},
    messages::Lang,
    term::clean,
};

type Found = Result<(Here, Scanned), ApiError>;

enum Message {
    Event(ScanEvent),
    Done(Box<Found>),
}

pub struct Record {
    lang: Lang,
    step: Step,
    log: Vec<LogLine>,
    /// 화면을 떠나면 스캔을 멈춘다.
    cancel: Arc<AtomicBool>,
    pub found: Option<(Here, Scanned)>,
    pub checklist: Checklist,
}

enum Step {
    Scan { messages: Receiver<Message>, percent: u8 },
    ScanFailed(ApiError),
    Select,
    Place(Places),
    Saved { path: PathBuf, place: Place },
}

/// 저장할 곳 고르기
pub struct Places {
    pub options: Vec<Choice>,
    pub state: ListState,
    /// 폴더를 직접 적는 중이면 있다.
    pub typing: Option<Input>,
    pub error: Option<ApiError>,
    /// 안전하지 않은 곳에 저장할지 묻는 창
    pub asking: Option<(Dialog, PathBuf, Place)>,
}

pub struct Choice {
    /// 없으면 직접 적기
    pub path: Option<PathBuf>,
    pub label: String,
    pub place: Place,
}

impl Drop for Record {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Record {
    pub fn new(lang: Lang) -> Self {
        let mut record = Self::empty(lang);
        record.scan();
        record
    }

    fn empty(lang: Lang) -> Self {
        Self { lang, step: Step::Select, log: vec![], cancel: Arc::default(), found: None, checklist: Checklist::default() }
    }

    fn scan(&mut self) {
        let (sender, messages) = mpsc::channel();
        self.cancel = Arc::default();
        let cancel = self.cancel.clone();
        thread::spawn(move || {
            let scan = || {
                let here = flow::here()?;
                let events = std::sync::Mutex::new(sender.clone());
                let scanned = flow::scan(&here, cancel, &|event| {
                    if let Ok(events) = events.lock() {
                        // 화면을 떠났으면 받을 곳이 없을 뿐이다.
                        let _ = events.send(Message::Event(event));
                    }
                })?;
                Ok((here, scanned))
            };
            let _ = sender.send(Message::Done(Box::new(scan())));
        });
        self.step = Step::Scan { messages, percent: 0 };
    }

    /// 스캔이 끝나 고를 것을 보여 준다.
    fn show(&mut self, here: Here, scanned: Scanned) {
        let lang = self.lang;
        let items = scanned.items();
        let count = |f: &dyn Fn(Kind) -> bool| items.iter().filter(|i| f(i.kind)).count();
        let programs = count(&|k| matches!(k, Kind::Program(_)));
        self.log.push(LogLine::new(Level::Done, lang.programs_found(programs)));
        self.log.extend(scanned.result.warnings.iter().map(|w| LogLine::error(Level::Warning, lang, w)));
        let row = |item: Item| {
            let note = match item.kind {
                Kind::Program(_) => lang.origin(&item),
                Kind::Setting => lang.pick("GNOME 설정", "GNOME setting").into(),
                Kind::Manual => lang.pick("파일로 설치함. 이름만 남깁니다", "from a file, only the name is kept").into(),
            };
            Row { note, locked: false, item }
        };
        self.checklist = Checklist::new(items.into_iter().map(row).collect());
        self.found = Some((here, scanned));
        self.step = Step::Select;
    }

    fn warnings(&self) -> usize {
        self.log.iter().filter(|l| l.level == Level::Warning).count()
    }

    fn try_place(&mut self, dir: &Path) {
        let Step::Place(places) = &mut self.step else { return };
        match flow::check_dir(dir) {
            Err(error) => places.error = Some(error),
            Ok((path, state)) if state.place == Place::Safe => self.save(&path, Place::Safe),
            Ok((path, state)) => {
                let lang = self.lang;
                let question = format!("{}\n\n{}", clean(&path.to_string_lossy()), lang.unsafe_place(state.place));
                let answers = lang.pick(["다른 곳 고르기", "그래도 여기에 저장"], ["Choose another", "Save here anyway"]);
                places.asking = Some((Dialog::new(&question, &answers), path, state.place));
            }
        }
    }

    fn save(&mut self, dir: &Path, place: Place) {
        let Some((here, scanned)) = &self.found else { return };
        let ids: HashSet<_> = flow::selected(&self.checklist.items());
        match flow::save(here, scanned, &ids, dir, place) {
            Ok(path) => {
                let message = format!("{}: {}", self.lang.pick("저장했습니다", "Saved"), path.display());
                self.log.push(LogLine::new(Level::Done, message));
                self.step = Step::Saved { path, place };
            }
            Err(error) => {
                self.log.push(LogLine::error(Level::Error, self.lang, &error));
                if let Step::Place(places) = &mut self.step {
                    places.error = Some(error);
                }
            }
        }
    }

    fn key_in_places(&mut self, key: KeyEvent) -> Next {
        let Step::Place(places) = &mut self.step else { return Next::Stay };
        if let Some((dialog, path, place)) = &mut places.asking {
            if let Some(answer) = dialog.key(key) {
                let (path, place) = (path.clone(), *place);
                places.asking = None;
                if answer == 1 {
                    self.save(&path, place);
                }
            }
            return Next::Stay;
        }
        if let Some(input) = &mut places.typing {
            match key.code {
                KeyCode::Esc => places.typing = None,
                KeyCode::Enter => {
                    let path = expand_home(&input.text);
                    self.try_place(&path);
                }
                _ => {
                    places.error = None;
                    input.key(key);
                }
            }
            return Next::Stay;
        }
        if move_in(&mut places.state, key.code, places.options.len()) {
            places.error = None;
            return Next::Stay;
        }
        match key.code {
            KeyCode::Esc => self.step = Step::Select,
            KeyCode::Enter => match places.state.selected().and_then(|at| places.options.get(at)).map(|o| o.path.clone()) {
                Some(Some(path)) => self.try_place(&path),
                Some(None) => {
                    places.error = None;
                    places.typing = Some(Input::default());
                }
                None => {}
            },
            _ => {}
        }
        Next::Stay
    }
}

/// 직접 적은 경로의 `~`를 홈 폴더로 바꾼다.
pub fn expand_home(text: &str) -> PathBuf {
    match (text.strip_prefix('~').filter(|rest| rest.is_empty() || rest.starts_with('/')), std::env::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest.trim_start_matches('/')),
        _ => text.into(),
    }
}

impl Places {
    fn new(lang: Lang) -> Self {
        let mut options: Vec<_> = flow::drives()
            .into_iter()
            .map(|d| Choice {
                label: format!("{} {}", d.label, d.size.unwrap_or_default()),
                place: d.place,
                path: Some(d.path.into()),
            })
            .collect();
        if let Some(path) = std::env::current_dir().ok().or_else(std::env::home_dir) {
            let place = flow::check_dir(&path).map_or(Place::Unknown, |(_, state)| state.place);
            options.push(Choice { label: lang.pick("지금 폴더", "This folder").into(), path: Some(path), place });
        }
        options.push(Choice { label: lang.pick("다른 폴더 적기", "Type another folder").into(), path: None, place: Place::Unknown });
        Self { options, state: ListState::default().with_selected(Some(0)), typing: None, error: None, asking: None }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect, lang: Lang) {
        let [head, body, foot] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1), Constraint::Length(6)]).areas(area);
        frame.render_widget(Line::styled(lang.pick("어디에 저장할까요?", "Where should it be saved?"), BOLD), head);
        let width = usize::from(body.width).saturating_sub(2);
        let rows = self.options.iter().map(|option| {
            let Some(path) = &option.path else { return option.label.clone() };
            let safety = match option.place {
                Place::Safe => lang.pick("포맷해도 남음", "survives a reinstall"),
                Place::SystemDisk => lang.pick("포맷하면 지워짐", "erased by a reinstall"),
                Place::Memory => lang.pick("끄면 지워짐", "erased when turned off"),
                Place::Unknown => lang.pick("포맷하면 지워질 수 있음", "may be erased"),
            };
            let (label, note) = (width * 3 / 10, 24);
            format!("{} {} {safety}", fit(&option.label, label), fit(&path.to_string_lossy(), width - label - note - 2))
        });
        let rows = rows.collect();
        list(frame, body, rows, &mut self.state);
        let mut lines: Vec<Line> = Vec::new();
        if let Some(input) = &self.typing {
            lines.push(Line::styled(format!("{}: {}_", lang.pick("폴더", "Folder"), clean(&input.text)), BOLD));
        }
        match &self.error {
            Some(error) => lines.push(clean(&lang.error(error).sentence()).into()),
            None if self.typing.is_none() => lines.push(
                lang.pick(
                    "서버는 USB를 꽂아도 저절로 연결하지 않습니다. 목록에 없으면 먼저 mount로 연결하세요. \
                     USB가 없으면 지금 폴더에 저장한 뒤 다른 컴퓨터로 복사해도 됩니다.",
                    "Servers do not mount USB drives by themselves. If yours is missing, mount it first. \
                     Without one, save to this folder and copy the file to another computer.",
                )
                .into(),
            ),
            None => {}
        }
        text(frame, foot, lines);
    }
}

impl View for Record {
    fn screen(&self) -> Screen {
        let lang = self.lang;
        let (back, next, log) = lang.pick(("이전", "다음", "로그"), ("Back", "Next", "Log"));
        let (step, keys) = match &self.step {
            Step::Scan { .. } => (lang.pick("1/3 스캔", "1/3 Scan"), vec![("Esc", back)]),
            Step::ScanFailed(_) => (lang.pick("1/3 스캔", "1/3 Scan"), vec![("Enter", lang.pick("다시 하기", "Try again")), ("Esc", back)]),
            Step::Select if self.checklist.is_typing => (
                lang.pick("2/3 항목 선택", "2/3 Choose"),
                vec![("Enter", lang.pick("찾기 끝", "Done")), ("Esc", lang.pick("찾기 지우기", "Clear"))],
            ),
            Step::Select => (
                lang.pick("2/3 항목 선택", "2/3 Choose"),
                vec![
                    ("↑↓", lang.pick("이동", "Move")),
                    ("Space", lang.pick("고르기", "Select")),
                    ("a", lang.pick("모두", "All")),
                    ("/", lang.pick("찾기", "Find")),
                    ("l", log),
                    ("Enter", next),
                    ("Esc", back),
                ],
            ),
            Step::Place(places) => (
                lang.pick("3/3 저장 위치", "3/3 Save"),
                match places.typing {
                    Some(_) => vec![("Enter", lang.pick("저장", "Save")), ("Esc", back)],
                    None => vec![("↑↓", lang.pick("이동", "Move")), ("Enter", lang.pick("저장", "Save")), ("l", log), ("Esc", back)],
                },
            ),
            Step::Saved { .. } => (
                lang.pick("저장 완료", "Saved"),
                vec![("Enter", lang.pick("처음 화면", "Start screen")), ("l", log), ("q", lang.pick("끝내기", "Quit"))],
            ),
        };
        Screen { title: lang.pick("기록하기", "Record"), step: step.into(), keys }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        let lang = self.lang;
        let warnings = self.warnings();
        match &mut self.step {
            Step::Scan { percent, .. } => {
                let done = usize::from(*percent) * 40 / 100;
                let bar = format!("[{}{}] {percent}%", "#".repeat(done), ".".repeat(40 - done));
                let head = lang.pick("직접 설치한 프로그램을 찾는 중입니다.", "Looking for the programs you installed.");
                text(frame, area, vec![Line::default(), Line::styled(head, BOLD), Line::default(), bar.into()]);
            }
            Step::ScanFailed(error) => {
                text(frame, area, vec![Line::default(), clean(&lang.error(error).sentence()).into()]);
            }
            Step::Select if self.checklist.rows.is_empty() => {
                let os = self.found.as_ref().map(|(here, _)| here.info.os_name.as_str()).unwrap_or_default();
                text(frame, area, vec![Line::default(), lang.no_programs(os).into()]);
            }
            Step::Select => {
                let [body, foot] =
                    Layout::vertical([Constraint::Fill(1), Constraint::Length(u16::from(warnings > 0))]).areas(area);
                self.checklist.draw(frame, body, lang);
                let note = lang.pick(
                    format!("알아 둘 것이 {warnings}개 있습니다. l을 눌러 보세요."),
                    format!("Notes: {warnings}. Press l to read them."),
                );
                text(frame, foot, vec![note.into()]);
            }
            Step::Place(places) => {
                places.draw(frame, area, lang);
                if let Some((dialog, ..)) = &places.asking {
                    dialog.draw(frame);
                }
            }
            Step::Saved { path, place } => {
                let mut lines = vec![
                    Line::default(),
                    Line::styled(lang.pick("저장했습니다", "Saved"), BOLD),
                    clean(&path.to_string_lossy()).into(),
                    Line::default(),
                ];
                lines.extend(lang.after_save(path, *place).lines().map(|line| Line::from(line.to_string())));
                text(frame, area, lines);
            }
        }
    }

    fn key(&mut self, key: KeyEvent) -> Next {
        match &self.step {
            Step::Scan { .. } if key.code == KeyCode::Esc => return Next::Home,
            Step::Scan { .. } => {}
            Step::ScanFailed(_) => match key.code {
                KeyCode::Enter => self.scan(),
                KeyCode::Esc => return Next::Home,
                _ => {}
            },
            Step::Select => {
                if self.checklist.key(key) {
                    return Next::Stay;
                }
                match key.code {
                    KeyCode::Enter if self.checklist.count().0 > 0 => self.step = Step::Place(Places::new(self.lang)),
                    KeyCode::Esc => return Next::Home,
                    _ => {}
                }
            }
            Step::Place(_) => return self.key_in_places(key),
            Step::Saved { .. } if matches!(key.code, KeyCode::Enter | KeyCode::Esc) => return Next::Home,
            Step::Saved { .. } => {}
        }
        Next::Stay
    }

    fn tick(&mut self) -> Next {
        let Step::Scan { messages, percent } = &mut self.step else { return Next::Stay };
        let mut done = None;
        for message in messages.try_iter() {
            match message {
                Message::Event(ScanEvent::Progress { percent: now }) => *percent = now,
                Message::Event(_) => {}
                Message::Done(found) => done = Some(*found),
            }
        }
        match done {
            None => {}
            Some(Ok((here, scanned))) => self.show(here, scanned),
            Some(Err(error)) => {
                self.log.push(LogLine::error(Level::Error, self.lang, &error));
                self.step = Step::ScanFailed(error);
            }
        }
        Next::Stay
    }

    fn is_typing(&self) -> bool {
        match &self.step {
            Step::Select => self.checklist.is_typing,
            Step::Place(places) => places.typing.is_some(),
            _ => false,
        }
    }

    fn before_leaving(&self) -> Option<&'static str> {
        let unsaved = matches!(self.step, Step::Select | Step::Place(_)) && !self.checklist.rows.is_empty();
        unsaved.then(|| {
            self.lang.pick("아직 저장하지 않았습니다. 기록을 그만둘까요?", "Nothing has been saved yet. Leave anyway?")
        })
    }

    fn log(&self) -> Option<&[LogLine]> {
        (!matches!(self.step, Step::Scan { .. })).then_some(&self.log)
    }
}

#[cfg(test)]
mod tests {
    use program_memory_core::{
        ErrorCode,
        model::{ManualItem, ProgramItem, ScanResult, Source},
    };

    use super::{super::shots::check, *};

    fn programs() -> ScanResult {
        let program = |name: &str, source, label: Option<&str>| ProgramItem {
            id: name.into(),
            name: name.into(),
            source,
            category: None,
            repository_label: label.map(Into::into),
            selected_by_default: true,
        };
        ScanResult {
            programs: vec![
                program("nginx", Source::Apt, None),
                program("postgresql", Source::Apt, None),
                program("nodejs", Source::AptExternal, Some("deb.nodesource.com")),
                program("kubectl", Source::Snap, None),
            ],
            manual: vec![ManualItem { id: "deb:mytool".into(), name: "mytool".into(), selected_by_default: true }],
            warnings: vec![ApiError::new(ErrorCode::AptListsMissing)],
            ..Default::default()
        }
    }

    fn record(lang: Lang) -> Record {
        let mut record = Record::empty(lang);
        record.show(crate::flow::fake_here(), Scanned::fake(programs()));
        record
    }

    #[test]
    fn select_screen() {
        for lang in [Lang::Ko, Lang::En] {
            let mut view = record(lang);
            view.key(KeyCode::Down.into());
            view.key(KeyCode::Char(' ').into());
            check(&mut view, lang.pick("record-select-ko", "record-select-en"));
        }
    }

    #[test]
    fn place_and_saved_screens() {
        let mut view = record(Lang::Ko);
        let option = |label: &str, path: Option<&str>, place| Choice { label: label.into(), path: path.map(Into::into), place };
        let options = vec![
            option("SanDisk Ultra 57.3G", Some("/mnt/usb"), Place::Safe),
            option("지금 폴더", Some("/home/me"), Place::SystemDisk),
            option("다른 폴더 적기", None, Place::Unknown),
        ];
        let state = ListState::default().with_selected(Some(1));
        view.step = Step::Place(Places { options, state, typing: None, error: None, asking: None });
        check(&mut view, "record-place-ko");
        if let Step::Place(places) = &mut view.step {
            let question = format!("/home/me\n\n{}", Lang::Ko.unsafe_place(Place::SystemDisk));
            places.asking = Some((Dialog::new(&question, &["다른 곳 고르기", "그래도 여기에 저장"]), "/home/me".into(), Place::SystemDisk));
        }
        check(&mut view, "record-ask-ko");
        view.step = Step::Saved { path: "/mnt/usb/my-server-2026-12-30.pcprofile".into(), place: Place::Safe };
        check(&mut view, "record-saved-ko");
    }

    #[test]
    fn asks_before_losing_the_selection() {
        let mut view = record(Lang::Ko);
        assert!(view.before_leaving().is_some());
        view.step = Step::Saved { path: "/a".into(), place: Place::Safe };
        assert!(view.before_leaving().is_none());
    }

    #[test]
    fn nothing_selected_cannot_be_saved() {
        let mut view = record(Lang::Ko);
        view.key(KeyCode::Char('a').into());
        view.key(KeyCode::Enter.into());
        assert!(matches!(view.step, Step::Select));
    }

    #[test]
    fn a_wrong_folder_is_told_right_there() {
        let mut view = record(Lang::Ko);
        view.step = Step::Place(Places { options: vec![], state: ListState::default(), typing: Some(Input::default()), error: None, asking: None });
        "/no/such".chars().for_each(|c| _ = view.key(KeyCode::Char(c).into()));
        view.key(KeyCode::Enter.into());
        let Step::Place(places) = &view.step else { panic!() };
        assert_eq!(places.error.as_ref().unwrap().code, ErrorCode::NotWritable);
    }
}
