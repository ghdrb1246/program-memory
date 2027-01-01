//! 처음 화면. 기록하기와 복원하기는 따로 도는 흐름이라 여기서 하나만 고른다.

use ratatui::{
    Frame,
    crossterm::event::{KeyCode, KeyEvent},
    layout::{Constraint, Layout, Rect},
    text::Line,
    widgets::ListState,
};

use super::{
    Next, View,
    widgets::{BOLD, Screen, list, move_in, text},
};
use crate::{
    flow::{self, APP_VERSION},
    messages::Lang,
};

pub struct Home {
    lang: Lang,
    os: String,
    state: ListState,
}

impl Home {
    pub fn new(lang: Lang) -> Self {
        let os = flow::here().map(|here| here.info.os_name).unwrap_or_default();
        Self { lang, os, state: ListState::default().with_selected(Some(0)) }
    }
}

impl View for Home {
    fn screen(&self) -> Screen {
        let lang = self.lang;
        Screen {
            title: lang.pick("프로그램 기억", "Program Memory"),
            step: format!("{} · {APP_VERSION}", self.os),
            keys: vec![("↑↓", lang.pick("이동", "Move")), ("Enter", lang.pick("시작", "Start")), ("q", lang.pick("끝내기", "Quit"))],
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        let lang = self.lang;
        let [_, head, body, foot] =
            Layout::vertical([Constraint::Length(1), Constraint::Length(2), Constraint::Length(4), Constraint::Fill(1)])
                .areas(area);
        frame.render_widget(Line::styled(lang.pick("무엇을 할까요?", "What would you like to do?"), BOLD), head);
        let rows = choices(lang).map(String::from).to_vec();
        list(frame, body, rows, &mut self.state);
        text(
            frame,
            foot,
            vec![
                lang.pick(
                    "저장하는 것은 프로그램 목록뿐입니다. /etc의 설정 파일, 데이터베이스 등은 따로 백업하세요.",
                    "Only the list of programs is saved. Back up /etc, databases and other data yourself.",
                )
                .into(),
            ],
        );
    }

    fn key(&mut self, key: KeyEvent) -> Next {
        if move_in(&mut self.state, key.code, 2) || key.code != KeyCode::Enter {
            return Next::Stay;
        }
        if self.state.selected() == Some(1) { Next::Restore } else { Next::Record }
    }
}

/// 80칸 화면에서 한 줄에 들어가야 한다.
fn choices(lang: Lang) -> [&'static str; 2] {
    lang.pick(
        [
            "기록하기    포맷하기 전에, 직접 설치한 프로그램을 파일로 저장합니다",
            "복원하기    다시 설치한 뒤에, 저장한 파일로 프로그램을 설치합니다",
        ],
        [
            "Record      Before you reinstall, save a list of your programs to a file",
            "Restore     After you reinstall, install the programs from the saved file",
        ],
    )
}

#[cfg(test)]
mod tests {
    use unicode_width::UnicodeWidthStr;

    use super::*;

    #[test]
    fn choices_fit_on_a_line() {
        for text in [Lang::Ko, Lang::En].map(choices).as_flattened() {
            // 테두리와 "> "를 뺀 폭
            assert!(text.width() <= 74, "{text}");
        }
    }
}
