//! 방향키로 고르는 터미널 화면. 처음 화면에서 기록하기와 복원하기 중 하나를 고르고, 끝나면 돌아온다.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use program_memory_core::restore::link;
use ratatui::{
    DefaultTerminal, Frame,
    crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    layout::Rect,
};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use signal_hook::consts::{SIGHUP, SIGINT};

use crate::{exit, messages::Lang, signals::Stop, term};

mod home;
mod log;
mod record;
mod restore;
#[cfg(test)]
mod shots;
mod widgets;

use log::{LogLine, LogView};
use widgets::{Dialog, Screen};

const TICK: Duration = Duration::from_millis(100);

/// 이보다 작으면 내용이 잘린다.
const MIN: (u16, u16) = (80, 24);

/// 화면을 다 그린 뒤 다음에 할 일
pub enum Next {
    Stay,
    Home,
    Record,
    Restore,
    Quit,
}

/// 처음 화면, 기록하기, 복원하기
pub trait View {
    fn screen(&self) -> Screen;
    fn draw(&mut self, frame: &mut Frame, area: Rect);
    fn key(&mut self, key: KeyEvent) -> Next;
    /// 뒤에서 도는 일이 보낸 것을 받는다.
    fn tick(&mut self) -> Next {
        Next::Stay
    }
    /// 글자를 받는 중이면 `q`와 `l`도 글자다.
    fn is_typing(&self) -> bool {
        false
    }
    /// 그만두면 잃는 것이 있으면 물어볼 말
    fn before_leaving(&self) -> Option<&'static str> {
        None
    }
    fn log(&self) -> Option<&[LogLine]> {
        None
    }
    /// 지금 끝내면 안 되는 일을 하고 있는지
    fn is_busy(&self) -> bool {
        false
    }
    /// 터미널이 없어졌거나 끝내라는 신호를 받음
    fn stop(&mut self) {}
    /// 관리자 암호를 기다리는 쪽. 있으면 화면을 잠시 비우고 `sudo`가 묻게 한다.
    fn wants_password(&mut self) -> Option<Answer> {
        None
    }
}

type Answer = std::sync::mpsc::Sender<Result<Box<dyn link::Link>, program_memory_core::ApiError>>;

/// 화면을 그리고 글쇠를 받을 수 있는 터미널인지
pub fn can_open() -> bool {
    term::can_ask() && std::env::var("TERM").is_ok_and(|t| !t.is_empty() && t != "dumb")
}

pub fn run(lang: Lang, stop: &Stop) -> i32 {
    let ended = Arc::new(AtomicBool::new(false));
    let hung_up = Arc::new(AtomicBool::new(false));
    let (on_end, on_hang_up) = (ended.clone(), hung_up.clone());
    let on_signal = move |signal| {
        // 화면이 떠 있으면 Ctrl+C는 글쇠로 온다. 신호로 오는 것은 암호를 묻는 sudo가 받을 것이다.
        if signal != SIGINT {
            on_hang_up.fetch_or(signal == SIGHUP, Ordering::Relaxed);
            on_end.store(true, Ordering::Relaxed);
        }
    };
    stop.during(on_signal, || {
        let mut terminal = match ratatui::try_init() {
            Ok(terminal) => terminal,
            Err(e) => {
                ratatui::restore();
                term::error(&e.to_string());
                return exit::NOT_STARTED;
            }
        };
        let code = main_loop(&mut App::new(lang), &mut terminal, &ended, &hung_up);
        let _ = ratatui::try_restore();
        code
    })
}

fn main_loop(app: &mut App, terminal: &mut DefaultTerminal, ended: &AtomicBool, hung_up: &AtomicBool) -> i32 {
    // 접속이 끊기면 그리지도 읽지도 못하지만, 하던 설치는 마쳐야 한다.
    let mut gone = false;
    loop {
        gone |= hung_up.load(Ordering::Relaxed);
        if gone || ended.load(Ordering::Relaxed) {
            app.view.stop();
            if !app.view.is_busy() {
                return exit::STOPPED;
            }
        }
        app.tick();
        if let Some(answer) = app.view.wants_password() {
            let _ = answer.send(ask_password(app.lang, terminal));
            continue;
        }
        if gone {
            thread::sleep(TICK);
            continue;
        }
        gone |= terminal.draw(|frame| app.draw(frame)).is_err();
        match wait_for_input() {
            Input::Nothing => {}
            Input::Gone => gone = true,
            Input::Ready => gone |= read_keys(app).is_err(),
        }
        if app.is_over {
            return exit::OK;
        }
    }
}

enum Input {
    Nothing,
    Ready,
    /// 터미널이 없어짐
    Gone,
}

/// crossterm은 없어진 터미널을 읽으면 돌아오지 않는다(0.29). 그래서 읽을 것이 있는지 먼저 직접 본다.
fn wait_for_input() -> Input {
    let stdin = std::io::stdin();
    let mut fds = [PollFd::new(&stdin, PollFlags::IN)];
    let tick = Timespec { tv_sec: 0, tv_nsec: TICK.subsec_nanos().into() };
    // 창 크기가 바뀌어도 신호 때문에 깬다. 다시 그리면 된다.
    if !poll(&mut fds, Some(&tick)).is_ok_and(|ready| ready > 0) {
        return Input::Nothing;
    }
    if fds[0].revents().intersects(PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL) { Input::Gone } else { Input::Ready }
}

fn read_keys(app: &mut App) -> std::io::Result<()> {
    let mut is_empty = true;
    while !app.is_over && event::poll(Duration::ZERO)? {
        is_empty = false;
        if let Event::Key(key) = event::read()?
            && key.kind != KeyEventKind::Release
        {
            app.key(key);
        }
    }
    if is_empty {
        // 글쇠 하나가 나뉘어 오는 중이다. 나머지를 기다린다.
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

/// 암호는 앱이 받지 않는다. 보통 터미널로 돌아가 `sudo`가 직접 묻게 한다.
fn ask_password(lang: Lang, terminal: &mut DefaultTerminal) -> Result<Box<dyn link::Link>, program_memory_core::ApiError> {
    let _ = ratatui::try_restore();
    term::line(lang.pick(
        "프로그램을 설치하려면 관리자 암호가 필요합니다. 그만두려면 Ctrl+C를 누르세요.",
        "Installing programs needs the administrator password. Press Ctrl+C to go back.",
    ));
    let link = link::sudo();
    if let Ok(new) = ratatui::try_init() {
        *terminal = new;
    }
    link
}

struct App {
    lang: Lang,
    view: Box<dyn View>,
    log: Option<LogView>,
    /// 그만둘지 묻는 창과, 그러겠다고 하면 할 일
    leaving: Option<(Dialog, Next)>,
    is_over: bool,
}

impl App {
    fn new(lang: Lang) -> Self {
        Self { lang, view: Box::new(home::Home::new(lang)), log: None, leaving: None, is_over: false }
    }

    fn tick(&mut self) {
        let next = self.view.tick();
        self.go(next);
    }

    fn go(&mut self, next: Next) {
        self.view = match next {
            Next::Stay => return,
            Next::Home => Box::new(home::Home::new(self.lang)),
            Next::Record => Box::new(record::Record::new(self.lang)),
            Next::Restore => Box::new(restore::RestoreView::new(self.lang)),
            Next::Quit => {
                self.is_over = true;
                return;
            }
        };
        self.log = None;
        self.leaving = None;
    }

    fn leave(&mut self, next: Next) {
        match self.view.before_leaving() {
            None => self.go(next),
            Some(question) => {
                let (stay, leave) = self.lang.pick(("계속하기", "그만두기"), ("Keep going", "Leave"));
                self.leaving = Some((Dialog::new(question, &[stay, leave]), next));
            }
        }
    }

    fn key(&mut self, key: KeyEvent) {
        if let Some((dialog, _)) = &mut self.leaving {
            match dialog.key(key) {
                Some(1) => {
                    if let Some((_, next)) = self.leaving.take() {
                        self.go(next);
                    }
                }
                Some(_) => self.leaving = None,
                None => {}
            }
            return;
        }
        let ctrl_c = key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
        let quit = ctrl_c || (key.code == KeyCode::Char('q') && !self.view.is_typing());
        // 설치하는 중에는 복원 화면이 멈출지 묻는다.
        if quit && !self.view.is_busy() {
            return self.leave(Next::Quit);
        }
        if let Some(log) = &mut self.log {
            if log.key(key) {
                self.log = None;
            }
            return;
        }
        if key.code == KeyCode::Char('l') && !self.view.is_typing() && self.view.log().is_some() {
            self.log = Some(LogView::default());
            return;
        }
        match self.view.key(key) {
            // 끝까지 한 뒤가 아니면 잃는 것이 있다.
            Next::Home => self.leave(Next::Home),
            next => self.go(next),
        }
    }

    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        if area.width < MIN.0 || area.height < MIN.1 {
            return widgets::too_small(frame, self.lang, MIN);
        }
        match (&mut self.log, self.view.log()) {
            (Some(log), Some(lines)) => {
                let inner = widgets::frame(frame, &log.screen(self.lang));
                log.draw(frame, inner, self.lang, lines);
            }
            _ => {
                let inner = widgets::frame(frame, &self.view.screen());
                self.view.draw(frame, inner);
            }
        }
        if let Some((dialog, _)) = &self.leaving {
            dialog.draw(frame);
        }
    }
}
