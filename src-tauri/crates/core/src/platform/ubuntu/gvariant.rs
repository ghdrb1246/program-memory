//! `gsettings get`이 내는 GVariant 글을 JSON 값으로 읽는다.
//! 설정 목록에 있는 종류(참거짓, 수, 글, 배열, 묶음)만 안다.

use serde_json::Value;

pub fn parse(text: &str) -> Option<Value> {
    let mut rest = text.trim();
    let value = value(&mut rest)?;
    rest.trim().is_empty().then_some(value)
}

/// 글을 GVariant로 적는다. 제어 문자는 설정 값에 쓰지 않는다.
pub fn quote(text: &str) -> Option<String> {
    let safe = !text.chars().any(char::is_control);
    safe.then(|| format!("'{}'", text.replace('\\', r"\\").replace('\'', r"\'")))
}

fn value(rest: &mut &str) -> Option<Value> {
    *rest = rest.trim_start();
    // "uint32 500", "@as []"처럼 앞에 붙는 종류 이름은 버린다.
    if rest.starts_with('@') || rest.starts_with("uint") || rest.starts_with("int") {
        *rest = rest.split_once(' ')?.1.trim_start();
    }
    match rest.chars().next()? {
        '[' => list(rest, ']'),
        '(' => list(rest, ')'),
        '\'' | '"' => string(rest).map(Value::from),
        _ => {
            let end = rest.find([',', ']', ')', ' ']).unwrap_or(rest.len());
            let (word, after) = rest.split_at(end);
            *rest = after;
            match word {
                "true" => Some(true.into()),
                "false" => Some(false.into()),
                _ => match word.parse::<i64>() {
                    Ok(number) => Some(number.into()),
                    // 무한대와 NaN은 JSON에 담을 수 없다.
                    Err(_) => serde_json::Number::from_f64(word.parse().ok()?).map(Value::from),
                },
            }
        }
    }
}

fn list(rest: &mut &str, close: char) -> Option<Value> {
    *rest = &rest[1..];
    let mut items = Vec::new();
    loop {
        *rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix(close) {
            *rest = after;
            return Some(items.into());
        }
        if !items.is_empty() {
            *rest = rest.strip_prefix(',')?.trim_start();
        }
        items.push(value(rest)?);
    }
}

fn string(rest: &mut &str) -> Option<String> {
    let mut chars = rest.chars();
    let quote = chars.next()?;
    let mut text = String::new();
    loop {
        match chars.next()? {
            c if c == quote => break,
            '\\' => text.push(match chars.next()? {
                'n' => '\n',
                't' => '\t',
                'u' => hex(&mut chars, 4)?,
                'U' => hex(&mut chars, 8)?,
                c => c,
            }),
            c => text.push(c),
        }
    }
    *rest = chars.as_str();
    Some(text)
}

fn hex(chars: &mut std::str::Chars, digits: usize) -> Option<char> {
    let code: String = chars.by_ref().take(digits).collect();
    char::from_u32(u32::from_str_radix(&code, 16).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_every_type_in_the_list() {
        for (text, expected) in [
            ("true", json!(true)),
            ("-1", json!(-1)),
            ("uint32 500", json!(500)),
            ("1.0", json!(1.0)),
            ("'prefer-dark'", json!("prefer-dark")),
            ("['a.desktop', 'b.desktop']", json!(["a.desktop", "b.desktop"])),
            ("@as []", json!([])),
            ("@a(ss) []", json!([])),
            ("[('xkb', 'us'), ('ibus', 'hangul')]", json!([["xkb", "us"], ["ibus", "hangul"]])),
            (r#""it's""#, json!("it's")),
            (r"'a\'b\\c\u00e9'", json!("a'b\\cé")),
        ] {
            assert_eq!(parse(text), Some(expected), "{text}");
        }
    }

    #[test]
    fn quoted_text_reads_back_the_same() {
        for text in ["", "a", "it's", r"a\'b\\", "', 'b", "산"] {
            assert_eq!(parse(&quote(text).unwrap()), Some(json!(text)), "{text}");
        }
        assert_eq!(quote("a\nb"), None);
    }

    #[test]
    fn rejects_broken_text() {
        for text in ["", "'a", "['a'", "['a' 'b']", "true false", "inf", "word"] {
            assert_eq!(parse(text), None, "{text}");
        }
    }
}
