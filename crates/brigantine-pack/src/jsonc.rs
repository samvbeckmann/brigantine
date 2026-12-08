//! Lenient JSON: packs in the wild contain a byte-order mark, `//` and
//! `/* */` comments and trailing commas, which PopTracker accepts. This strips
//! them before handing the text to serde_json.

/// Removes a BOM, comments and trailing commas outside strings.
pub fn clean(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let stripped = strip_comments(text);
    strip_trailing_commas(&stripped)
}

pub fn parse(bytes: &[u8]) -> Result<serde_json::Value, serde_json::Error> {
    let text = String::from_utf8_lossy(bytes);
    // Most files are strict JSON; only clean the ones that need it.
    serde_json::from_str(text.trim_start_matches('\u{feff}')).or_else(|_| serde_json::from_str(&clean(&text)))
}

fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_str = false;
    while let Some(c) = chars.next() {
        if in_str {
            out.push(c);
            match c {
                '\\' => {
                    if let Some(n) = chars.next() {
                        out.push(n);
                    }
                }
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_str = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                for n in chars.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut prev = '\0';
                for n in chars.by_ref() {
                    if prev == '*' && n == '/' {
                        break;
                    }
                    if n == '\n' {
                        out.push('\n');
                    }
                    prev = n;
                }
                out.push(' ');
            }
            _ => out.push(c),
        }
    }
    out
}

fn strip_trailing_commas(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut in_str = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_str {
            out.push(c);
            if c == '\\' {
                if let Some(&n) = chars.get(i + 1) {
                    out.push(n);
                    i += 1;
                }
            } else if c == '"' {
                in_str = false;
            }
        } else if c == '"' {
            in_str = true;
            out.push(c);
        } else if c == ',' {
            let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
            if !matches!(next, Some('}') | Some(']')) {
                out.push(c);
            }
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_pack_quirks() {
        let text = "\u{feff}{\n  // comment\n  \"a\": \"http://x//y\", /* block, */\n  \"b\": [1, 2,],\n}";
        assert_eq!(parse(text.as_bytes()).unwrap(), json!({"a": "http://x//y", "b": [1, 2]}));
    }

    #[test]
    fn keeps_escaped_quotes() {
        let text = r#"{"a": "say \"hi\", // not a comment",}"#;
        assert_eq!(parse(text.as_bytes()).unwrap(), json!({"a": "say \"hi\", // not a comment"}));
    }
}
