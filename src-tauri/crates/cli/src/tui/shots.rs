//! 화면을 글자로 그려 저장해 둔 모양과 견준다. 모양을 일부러 바꿨으면
//! `UPDATE_SHOTS=1 cargo test -p program-memory-cli`로 다시 저장한다.

use std::{fs, path::Path};

use ratatui::{Terminal, backend::TestBackend};
use unicode_width::UnicodeWidthStr;

use super::{MIN, View, widgets};

pub fn draw(view: &mut dyn View, (width, height): (u16, u16)) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| {
            let inner = widgets::frame(frame, &view.screen());
            view.draw(frame, inner);
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    let mut text = String::new();
    for y in 0..height {
        let mut line = String::new();
        let mut x = 0;
        while x < width {
            let symbol = buffer[(x, y)].symbol();
            line.push_str(symbol);
            x += u16::try_from(symbol.width().max(1)).unwrap();
        }
        // 한글이 섞여도 오른쪽 테두리가 맞는지
        assert!(line.width() <= usize::from(width), "{line}");
        text += line.trim_end();
        text.push('\n');
    }
    text
}

pub fn check(view: &mut dyn View, name: &str) {
    // 큰 창에서도 그려지는지
    draw(view, (200, 60));
    let text = draw(view, MIN);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("shots/{name}.txt"));
    if std::env::var_os("UPDATE_SHOTS").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &text).unwrap();
    }
    let saved = fs::read_to_string(&path).unwrap_or_default();
    assert!(saved == text, "{name}의 모양이 바뀌었습니다.\n{text}");
}
