//! 프로필이 옮기는 동안 바뀌지 않았는지 보는 값. 일부러 고친 것을 막는 서명이 아니다.

use std::fmt::Write;

use serde_json::Value;
use sha2::{Digest, Sha256};

pub const FIELD: &str = "checksum";

/// `checksum`을 뺀 내용의 확인 값. 들여쓰기와 칸의 순서가 달라도 같다.
pub fn of(profile: &Value) -> String {
    let mut text = String::new();
    write(profile, true, &mut text);
    let mut result = String::from("sha256:");
    for byte in Sha256::digest(text) {
        let _ = write!(result, "{byte:02x}");
    }
    result
}

/// 프로그램마다 `serde_json`이 칸을 늘어놓는 순서가 다를 수 있어 직접 이름 순서로 쓴다.
fn write(value: &Value, is_top: bool, text: &mut String) {
    match value {
        Value::Object(fields) => {
            let mut fields: Vec<_> = fields.iter().filter(|(name, _)| !(is_top && *name == FIELD)).collect();
            fields.sort_unstable_by_key(|(name, _)| *name);
            text.push('{');
            for (name, value) in fields {
                let _ = write!(text, "{}:", Value::from(name.as_str()));
                write(value, false, text);
                text.push(',');
            }
            text.push('}');
        }
        Value::Array(items) => {
            text.push('[');
            for item in items {
                write(item, false, text);
                text.push(',');
            }
            text.push(']');
        }
        _ => {
            let _ = write!(text, "{value}");
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn stays_the_same_across_versions() {
        let value = json!({ "b": [1, 1.5, null], "a": { "이름": "x\n" }, "checksum": "sha256:0" });
        // printf '{"a":{"이름":"x\\n",},"b":[1,1.5,null,],}' | sha256sum
        assert_eq!(of(&value), "sha256:e6d81dd3a490ec6f13794a0a855473bcfe5cc4af1bfd00feaea05faa55620ac3");
    }

    #[test]
    fn covers_everything_but_itself() {
        let value = json!({ "a": { "checksum": 1 } });
        assert_eq!(of(&value), of(&json!({ "checksum": "x", "a": { "checksum": 1 } })));
        assert_ne!(of(&value), of(&json!({ "a": { "checksum": 2 } })));
    }
}
