//! 화면마다 함께 쓰는 것: 틀, 고르는 목록, 물어보는 창, 글자 받기.

use ratatui::{
    Frame,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, List, ListState, Paragraph, Wrap},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{flow::Item, messages::Lang, term::clean};

pub const BOLD: Style = Style::new().add_modifier(Modifier::BOLD);

/// 틀에 보여 줄 것
pub struct Screen {
    pub title: &'static str,
    /// 예: "2/3 항목 선택"
    pub step: String,
    /// 지금 쓸 수 있는 글쇠와 하는 일
    pub keys: Vec<(&'static str, &'static str)>,
}

/// 틀을 그리고 안쪽 넓이를 돌려준다. 맨 아래 줄에는 쓸 수 있는 글쇠를 늘 보여 준다.
pub fn frame(frame: &mut Frame, screen: &Screen) -> Rect {
    let [top, bottom] = Layout::vertical([Constraint::Fill(1), Constraint::Length(2)]).areas(frame.area());
    let block = Block::bordered()
        .border_type(BorderType::Plain)
        .title(Line::styled(format!(" {} ", screen.title), BOLD))
        .title(Line::from(format!(" {} ", screen.step)).alignment(Alignment::Right));
    let inner = block.inner(top);
    frame.render_widget(block, top);
    let mut keys = Vec::new();
    for (key, label) in &screen.keys {
        keys.extend([Span::styled(*key, BOLD), Span::raw(format!(" {label}   "))]);
    }
    frame.render_widget(Paragraph::new(Line::from(keys)).wrap(Wrap { trim: true }), pad(bottom, 1));
    pad(inner, 1)
}

/// 왼쪽과 오른쪽을 비운다.
fn pad(area: Rect, by: u16) -> Rect {
    Rect { x: area.x + by, width: area.width.saturating_sub(by * 2), ..area }
}

pub fn too_small(frame: &mut Frame, lang: Lang, (width, height): (u16, u16)) {
    let area = frame.area();
    let text = lang.pick(
        format!("창이 작아 다 보여 드릴 수 없습니다. {width}×{height}보다 크게 늘려 주세요. 지금은 {}×{}입니다.", area.width, area.height),
        format!("The window is too small. Make it at least {width}x{height}. It is {}x{} now.", area.width, area.height),
    );
    frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), area);
}

pub fn text(frame: &mut Frame, area: Rect, lines: Vec<Line>) {
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}

/// `width`칸에 맞춰 자르거나 빈칸으로 채운다. 한글은 두 칸이다.
pub fn fit(text: &str, width: usize) -> String {
    let text = clean(text);
    let full = text.width();
    if full <= width {
        return text + &" ".repeat(width - full);
    }
    let mut out = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = c.width().unwrap_or(0);
        if used + w + 3 > width {
            break;
        }
        out.push(c);
        used += w;
    }
    out.push_str("...");
    out + &" ".repeat(width.saturating_sub(used + 3))
}

/// 위아래로 움직이는 글쇠. 움직였으면 참.
pub fn move_in(state: &mut ListState, key: KeyCode, len: usize) -> bool {
    let Some(last) = len.checked_sub(1) else { return false };
    let now = state.selected().unwrap_or(0).min(last);
    let to = match key {
        KeyCode::Up => now.saturating_sub(1),
        KeyCode::Down => now + 1,
        KeyCode::PageUp => now.saturating_sub(10),
        KeyCode::PageDown => now + 10,
        KeyCode::Home => 0,
        KeyCode::End => last,
        _ => return false,
    };
    state.select(Some(to.min(last)));
    true
}

/// 한 줄짜리 목록. 고른 줄은 색이 아니라 `>`로도 알 수 있다.
pub fn list(frame: &mut Frame, area: Rect, rows: Vec<String>, state: &mut ListState) {
    let style = Style::new().add_modifier(Modifier::REVERSED);
    frame.render_stateful_widget(List::new(rows).highlight_symbol("> ").highlight_style(style), area, state);
}

/// 물어보는 창. 처음에는 아무것도 잃지 않는 첫 번째 답에 가 있다.
pub struct Dialog {
    question: String,
    answers: Vec<String>,
    at: usize,
}

impl Dialog {
    pub fn new(question: &str, answers: &[&str]) -> Self {
        Self { question: question.into(), answers: answers.iter().map(ToString::to_string).collect(), at: 0 }
    }

    /// 고른 답. `Esc`는 첫 번째 답과 같다.
    pub fn key(&mut self, key: KeyEvent) -> Option<usize> {
        match key.code {
            KeyCode::Left | KeyCode::Up | KeyCode::BackTab => self.at = self.at.saturating_sub(1),
            KeyCode::Right | KeyCode::Down | KeyCode::Tab => self.at = (self.at + 1).min(self.answers.len() - 1),
            KeyCode::Enter => return Some(self.at),
            KeyCode::Esc => return Some(0),
            _ => {}
        }
        None
    }

    pub fn draw(&self, frame: &mut Frame) {
        let area = frame.area();
        let width = 64.min(area.width);
        let question: Vec<_> = fold(&self.question, usize::from(width) - 4).into_iter().map(Line::from).collect();
        // 위아래 테두리, 빈 줄, 답
        let height = u16::try_from(question.len()).unwrap_or(u16::MAX).saturating_add(4).min(area.height);
        let place = Rect { x: (area.width - width) / 2, y: (area.height - height) / 2, width, height };
        frame.render_widget(Clear, place);
        let block = Block::bordered().border_type(BorderType::Double);
        let inner = pad(block.inner(place), 1);
        frame.render_widget(block, place);
        let [top, _, bottom] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1), Constraint::Length(1)]).areas(inner);
        frame.render_widget(Paragraph::new(question), top);
        let mut spans = Vec::new();
        for (i, answer) in self.answers.iter().enumerate() {
            let (mark, style) = if i == self.at { (">", Style::new().add_modifier(Modifier::REVERSED)) } else { (" ", Style::new()) };
            spans.extend([Span::styled(format!("{mark} {answer} "), style), Span::raw("   ")]);
        }
        spans.push(Span::raw("(←→, Enter)"));
        frame.render_widget(Line::from(spans), bottom);
    }
}

/// 낱말 단위로 `width`칸에 맞춰 나눈다. 한 줄보다 긴 낱말은 글자 단위로 자른다. 앞의 빈칸은 그대로 둔다.
pub fn fold(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for source in text.lines() {
        let mut line = String::new();
        let mut used = 0;
        for word in source.split_inclusive(' ') {
            if used > 0 && used + word.trim_end().width() > width {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            for c in word.chars() {
                let w = c.width().unwrap_or(0);
                if used + w > width {
                    lines.push(std::mem::take(&mut line));
                    used = 0;
                    if c == ' ' {
                        continue;
                    }
                }
                line.push(c);
                used += w;
            }
        }
        lines.push(line);
    }
    lines
}

#[derive(Default)]
pub struct Input {
    pub text: String,
}

impl Input {
    pub fn key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Backspace => {
                self.text.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => self.text.clear(),
            KeyCode::Char(c) if !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) => self.text.push(c),
            _ => {}
        }
    }
}

/// 고르는 목록의 한 줄
pub struct Row {
    pub item: Item,
    /// 이름 옆에 보이는 말
    pub note: String,
    /// 고를 수 없음. 왜인지 `note`에 적는다.
    pub locked: bool,
}

/// 찾고, 하나씩 또는 한꺼번에 고르는 목록
#[derive(Default)]
pub struct Checklist {
    pub rows: Vec<Row>,
    pub find: Input,
    pub is_typing: bool,
    state: ListState,
}

impl Checklist {
    pub fn new(rows: Vec<Row>) -> Self {
        Self { rows, state: ListState::default().with_selected(Some(0)), ..Default::default() }
    }

    pub fn items(&self) -> Vec<Item> {
        self.rows.iter().map(|row| row.item.clone()).collect()
    }

    /// 고를 수 있는 것 가운데 고른 수와 모든 수
    pub fn count(&self) -> (usize, usize) {
        let free = || self.rows.iter().filter(|r| !r.locked);
        (free().filter(|r| r.item.selected).count(), free().count())
    }

    fn visible(&self) -> Vec<usize> {
        let word = self.find.text.to_lowercase();
        let has = |row: &Row| row.item.name.to_lowercase().contains(&word) || row.note.to_lowercase().contains(&word);
        (0..self.rows.len()).filter(|&i| word.is_empty() || has(&self.rows[i])).collect()
    }

    /// 목록이 쓴 글쇠면 참
    pub fn key(&mut self, key: KeyEvent) -> bool {
        let visible = self.visible();
        if move_in(&mut self.state, key.code, visible.len()) {
            return true;
        }
        match key.code {
            KeyCode::Esc if self.is_typing || !self.find.text.is_empty() => {
                self.is_typing = false;
                self.find.text.clear();
            }
            KeyCode::Enter if self.is_typing => self.is_typing = false,
            _ if self.is_typing => {
                self.find.key(key);
                self.state.select(Some(0));
            }
            KeyCode::Char('/') => self.is_typing = true,
            KeyCode::Char(' ') => {
                if let Some(row) = self.state.selected().and_then(|at| visible.get(at)).map(|&i| &mut self.rows[i]) {
                    row.item.selected ^= !row.locked;
                }
            }
            // 찾는 중이면 보이는 것만 바꾼다.
            KeyCode::Char('a') => {
                let free: Vec<_> = visible.into_iter().filter(|&i| !self.rows[i].locked).collect();
                let all = free.iter().all(|&i| self.rows[i].item.selected);
                free.into_iter().for_each(|i| self.rows[i].item.selected = !all);
            }
            _ => return false,
        }
        true
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect, lang: Lang) {
        let [head, body] = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(area);
        let (chosen, total) = self.count();
        let count = lang.pick(format!("{total}개 중 {chosen}개 고름"), format!("{chosen} of {total} selected"));
        let find = match (self.is_typing, self.find.text.as_str()) {
            (false, "") => String::new(),
            (typing, word) => {
                let cursor = if typing { "_" } else { "" };
                format!("   {}: {}{cursor}", lang.pick("찾기", "Find"), clean(word))
            }
        };
        frame.render_widget(Line::from(vec![Span::styled(count, BOLD), Span::raw(find)]), head);
        let visible = self.visible();
        if visible.is_empty() {
            return text(frame, body, vec![lang.pick("찾는 이름이 없습니다.", "Nothing matches.").into()]);
        }
        let width = usize::from(body.width).saturating_sub(6);
        let name = width * 2 / 5;
        let rows = visible.iter().map(|&i| {
            let Row { item, note, locked } = &self.rows[i];
            let mark = match (locked, item.selected) {
                (true, _) => " - ",
                (_, true) => "[x]",
                _ => "[ ]",
            };
            format!("{mark} {}{}", fit(&item.name, name), fit(note, width - name))
        });
        let rows = rows.collect();
        list(frame, body, rows, &mut self.state);
    }
}

#[cfg(test)]
mod tests {
    use program_memory_core::model::Source;

    use super::*;
    use crate::flow::Kind;

    fn press(list: &mut Checklist, keys: &str) {
        for c in keys.chars() {
            let code = match c {
                '↓' => KeyCode::Down,
                '⏎' => KeyCode::Enter,
                '⎋' => KeyCode::Esc,
                c => KeyCode::Char(c),
            };
            list.key(code.into());
        }
    }

    fn list(names: &[&str]) -> Checklist {
        let row = |name: &&str| Row {
            item: Item {
                id: format!("apt:{name}"),
                name: name.to_string(),
                kind: Kind::Program(Some(Source::Apt)),
                repository: None,
                selected: *name != "gone",
            },
            note: "apt".into(),
            locked: *name == "gone",
        };
        Checklist::new(names.iter().map(row).collect())
    }

    fn chosen(list: &Checklist) -> Vec<&str> {
        list.rows.iter().filter(|r| r.item.selected).map(|r| r.item.name.as_str()).collect()
    }

    #[test]
    fn chooses_with_the_keyboard() {
        let mut l = list(&["git", "htop", "gone"]);
        press(&mut l, "↓ ");
        assert_eq!(chosen(&l), ["git"]);
        press(&mut l, "a");
        assert_eq!(chosen(&l), ["git", "htop"]);
        press(&mut l, "a");
        assert_eq!((chosen(&l).len(), l.count()), (0, (0, 2)));
        // 복원할 수 없는 것은 고를 수 없다.
        press(&mut l, "↓↓ ");
        assert!(chosen(&l).is_empty());
    }

    #[test]
    fn finding_only_changes_what_is_shown() {
        let mut l = list(&["git", "htop", "gitk"]);
        press(&mut l, "/gi⏎a");
        assert_eq!(chosen(&l), ["htop"]);
        // 찾는 동안에는 a와 빈칸도 글자다.
        press(&mut l, "⎋/a ⎋");
        assert_eq!((l.is_typing, l.visible().len(), chosen(&l).len()), (false, 3, 1));
    }

    #[test]
    fn korean_letters_take_two_columns() {
        assert_eq!(fit("한글", 6), "한글  ");
        assert_eq!(fit("한글이름", 7), "한글...");
        assert_eq!(fit("a\u{1b}[31mb", 8), "a[31mb  ");
    }

    #[test]
    fn folds_between_words() {
        assert_eq!(fold("가나 다라 마바", 7), ["가나 ", "다라 ", "마바"]);
        assert_eq!(fold("  원인: abcdefghij", 8), ["  원인: ", "abcdefgh", "ij"]);
        assert_eq!(fold("a\n\nb", 8), ["a", "", "b"]);
    }

    #[test]
    fn a_dialog_starts_at_the_harmless_answer() {
        let mut d = Dialog::new("?", &["stay", "leave"]);
        assert_eq!(d.key(KeyCode::Enter.into()), Some(0));
        d.key(KeyCode::Right.into());
        assert_eq!(d.key(KeyCode::Enter.into()), Some(1));
        assert_eq!(d.key(KeyCode::Esc.into()), Some(0));
    }
}
