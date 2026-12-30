//! 터미널에 글자를 내보내고 답을 받는다.

use std::io::{self, BufRead, IsTerminal, Write};

/// 접속이 끊겨 터미널이 없어져도 하던 복원은 계속해야 하므로 `println!`처럼 멈추지 않는다.
pub fn print(text: &str) {
    let mut out = io::stdout().lock();
    let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
}

pub fn line(text: &str) {
    print(&format!("{text}\n"));
}

pub fn error(text: &str) {
    let _ = writeln!(io::stderr().lock(), "{text}");
}

/// 물어보고 답을 받을 수 있는지
pub fn can_ask() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

/// `y`나 `yes`라고 했을 때만 참. 그냥 Enter는 아니오다.
pub fn confirm(question: &str) -> bool {
    print(&format!("{question} [y/N] "));
    let mut answer = String::new();
    let read = io::stdin().lock().read_line(&mut answer);
    if !matches!(read, Ok(n) if n > 0) {
        line("");
        return false;
    }
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes" | "예" | "네" | "ㅛ")
}

/// 프로필이나 명령의 출력에 섞인, 터미널을 조작하거나 글의 순서를 바꾸는 문자를 지운다.
pub fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if matches!(c, '\n' | '\t') { ' ' } else { c })
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_what_could_control_the_terminal() {
        assert_eq!(clean("a\u{1b}[2Jb\u{7}\u{9b}31mc"), "a[2Jb31mc");
        assert_eq!(clean("nginx\u{202e}exe"), "nginxexe");
        assert_eq!(clean("한글 이름\n둘째 줄"), "한글 이름 둘째 줄");
    }
}
