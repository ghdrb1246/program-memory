//! 프로필에 사용자 이름이 남지 않게 한다.

use std::path::Path;

use serde_json::{Map, Value};

/// 사용자 이름이 들어가는 경로와 대신 적을 값. 복원할 때 새 이름으로 바꾼다.
pub struct HomePaths(Vec<(String, &'static str)>);

impl HomePaths {
    pub fn new(home: Option<&Path>) -> Self {
        let Some(home) = home.filter(|h| h.parent().is_some()) else { return Self(Vec::new()) };
        let mut paths = vec![(home.to_string_lossy().into_owned(), "~")];
        if let Some(user) = home.file_name().and_then(|name| name.to_str()) {
            // USB는 "/media/<이름>/<드라이브>"에 연결된다.
            paths.push((format!("/media/{user}"), "/media/~"));
        }
        Self(paths)
    }

    pub fn hide(&self, text: &str) -> String {
        self.0.iter().fold(text.to_string(), |text, (path, short)| replace(&text, path, short))
    }

    pub fn hide_in_values(&self, values: &Map<String, Value>) -> Map<String, Value> {
        values.iter().map(|(key, value)| (key.clone(), self.hide_in_value(value))).collect()
    }

    fn hide_in_value(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => self.hide(text).into(),
            Value::Array(items) => items.iter().map(|item| self.hide_in_value(item)).collect(),
            other => other.clone(),
        }
    }
}

/// `path`가 폴더 이름 하나로 끝나는 곳만 바꾼다. "/home/a"가 "/home/ab"를 건드리지 않는다.
fn replace(text: &str, path: &str, short: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(path) {
        let (before, found) = rest.split_at(at);
        let after = &found[path.len()..];
        let ends = !after.starts_with(|c: char| c.is_alphanumeric() || "._-".contains(c));
        result.push_str(before);
        result.push_str(if ends { short } else { path });
        rest = after;
    }
    result + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_only_this_users_paths() {
        let paths = HomePaths::new(Some(Path::new("/home/kim")));
        for (text, expected) in [
            ("file:///home/kim/a.png", "file://~/a.png"),
            ("/home/kim", "~"),
            ("'/home/kim': denied, /home/kim/x", "'~': denied, ~/x"),
            ("/home/kimchi/a", "/home/kimchi/a"),
            ("/media/kim/USB/a.png", "/media/~/USB/a.png"),
            ("/usr/share/a.png", "/usr/share/a.png"),
        ] {
            assert_eq!(paths.hide(text), expected);
        }
    }

    #[test]
    fn does_nothing_without_a_home() {
        assert_eq!(HomePaths::new(None).hide("/a"), "/a");
        assert_eq!(HomePaths::new(Some(Path::new("/"))).hide("/a"), "/a");
    }
}
