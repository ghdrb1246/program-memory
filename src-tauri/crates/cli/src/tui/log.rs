//! 이번 작업의 로그. 아무 화면에서나 `l`로 연다.

use program_memory_core::{ApiError, journal::Level, time};
use ratatui::{
    Frame,
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    text::Line,
};

use super::widgets::{Screen, fold, text};
use crate::{
    messages::{Lang, Message, cause_label},
    term::clean,
};

pub struct LogLine {
    /// "21:40"
    pub time: String,
    pub level: Level,
    pub message: Message,
}

impl LogLine {
    pub fn new(level: Level, message: impl Into<String>) -> Self {
        let message = Message { message: message.into(), ..Default::default() };
        Self { time: time::now("%H:%M"), level, message }
    }

    pub fn error(level: Level, lang: Lang, error: &ApiError) -> Self {
        Self { message: lang.error(error), ..Self::new(level, "") }
    }
}

#[derive(Default)]
pub struct LogView {
    /// 끝에서부터 올라간 줄 수. 새 줄이 생기면 따라 내려간다.
    up: usize,
}

impl LogView {
    /// 닫으라고 했으면 참
    pub fn key(&mut self, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Up => self.up = self.up.saturating_add(1),
            KeyCode::Down => self.up = self.up.saturating_sub(1),
            KeyCode::PageUp => self.up = self.up.saturating_add(10),
            KeyCode::PageDown => self.up = self.up.saturating_sub(10),
            KeyCode::Home => self.up = usize::MAX,
            KeyCode::End => self.up = 0,
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('l') => return true,
            _ => {}
        }
        false
    }

    pub fn screen(&self, lang: Lang) -> Screen {
        Screen {
            title: lang.pick("이번 작업 로그", "Log"),
            step: String::new(),
            keys: vec![("↑↓", lang.pick("움직이기", "Scroll")), ("Esc", lang.pick("닫기", "Close"))],
        }
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect, lang: Lang, log: &[LogLine]) {
        let width = usize::from(area.width);
        let mut lines = Vec::new();
        for LogLine { time, level, message } in log {
            let cause = cause_label(lang, *level);
            let level = match level {
                Level::Error => lang.pick("오류", "Error  "),
                Level::Warning => lang.pick("경고", "Warning"),
                Level::Info => lang.pick("정보", "Info   "),
                Level::Done => lang.pick("완료", "Done   "),
            };
            lines.extend(fold(&format!("{time}  {level}  {}", clean(&message.message)), width));
            for (label, body) in [(cause, &message.cause), (lang.pick("할 수 있는 일", "What to do"), &message.action)] {
                let Some(body) = body else { continue };
                for (i, line) in body.trim().lines().enumerate() {
                    let label = if i == 0 { format!("{label}: ") } else { "  ".into() };
                    let folded = fold(&format!("{label}{}", clean(line)), width.saturating_sub(7));
                    lines.extend(folded.into_iter().map(|line| format!("       {line}")));
                }
            }
        }
        if lines.is_empty() {
            lines.push(lang.pick("아직 남은 것이 없습니다.", "Nothing yet.").into());
        }
        let height = usize::from(area.height);
        let most = lines.len().saturating_sub(height);
        self.up = self.up.min(most);
        let shown = lines.into_iter().skip(most - self.up).take(height).map(Line::from).collect();
        text(frame, area, shown);
    }
}
