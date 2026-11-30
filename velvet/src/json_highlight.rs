//! Syntax highlighting and search marks for the response pane and the JSON
//! body editor, as HTML.
//!
//! The text is split into tokens first and search matches are found in the
//! text itself, so a search can never match inside the generated markup
//! (#118). Every span ends at a line break, which `with_line_numbers` in the
//! response viewer relies on.

/// What a byte of the text is, for its color.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    Key,
    Str,
    Number,
    Literal,
}

impl Kind {
    fn class(self) -> Option<&'static str> {
        match self {
            Kind::Plain => None,
            Kind::Key => Some("text-sky-300"),
            Kind::Str => Some("text-emerald-400"),
            Kind::Number => Some("text-amber-400"),
            Kind::Literal => Some("text-accent-ink"),
        }
    }
}

/// Classifies each byte of `text` as JSON. Works on text that isn't valid
/// JSON too: a string with no closing quote ends at the line break.
fn classify(text: &str) -> Vec<Kind> {
    let bytes = text.as_bytes();
    let mut kinds = vec![Kind::Plain; bytes.len()];
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                let start = i;
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' && bytes[i] != b'\n' {
                    // Skip the escaped character, but never a line break.
                    if bytes[i] == b'\\' && i + 1 < bytes.len() && bytes[i + 1] != b'\n' {
                        i += 1;
                    }
                    i += 1;
                }
                if i < bytes.len() && bytes[i] == b'"' {
                    i += 1;
                }
                // A string followed by a colon is an object key.
                let mut next = i;
                while next < bytes.len() && matches!(bytes[next], b' ' | b'\t' | b'\r') {
                    next += 1;
                }
                let kind = if bytes.get(next) == Some(&b':') {
                    Kind::Key
                } else {
                    Kind::Str
                };
                kinds[start..i].fill(kind);
            }
            b'-' | b'0'..=b'9' if i == 0 || !is_word(bytes[i - 1]) => {
                let start = i;
                if bytes[i] == b'-' {
                    i += 1;
                }
                let digits_start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_digit()
                        || matches!(bytes[i], b'.' | b'e' | b'E')
                        || (matches!(bytes[i], b'+' | b'-') && matches!(bytes[i - 1], b'e' | b'E')))
                {
                    i += 1;
                }
                let ends_cleanly = i >= bytes.len() || !is_word(bytes[i]);
                if i > digits_start && bytes[digits_start].is_ascii_digit() && ends_cleanly {
                    kinds[start..i].fill(Kind::Number);
                } else {
                    i = start + 1;
                }
            }
            b't' | b'f' | b'n' if i == 0 || !is_word(bytes[i - 1]) => {
                let rest = &text[i..];
                let word = ["true", "false", "null"]
                    .into_iter()
                    .find(|w| rest.starts_with(w));
                match word {
                    Some(w) if !bytes.get(i + w.len()).is_some_and(|b| is_word(*b)) => {
                        kinds[i..i + w.len()].fill(Kind::Literal);
                        i += w.len();
                    }
                    _ => i += 1,
                }
            }
            _ => i += 1,
        }
    }
    kinds
}

/// Byte ranges where `query` occurs in `text`, ignoring ASCII case, without
/// overlaps. Empty for an empty query.
pub fn find_matches(text: &str, query: &str) -> Vec<(usize, usize)> {
    let (hay, needle) = (text.as_bytes(), query.as_bytes());
    let mut found = Vec::new();
    if needle.is_empty() || needle.len() > hay.len() {
        return found;
    }
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        if hay[i..i + needle.len()].eq_ignore_ascii_case(needle) {
            found.push((i, i + needle.len()));
            i += needle.len();
        } else {
            i += 1;
        }
    }
    found
}

/// The HTML id of the mark for match `index`, to scroll it into view.
pub fn match_id(index: usize) -> String {
    format!("response-match-{index}")
}

/// `text` as escaped HTML, colored as JSON when `syntax` is set, with every
/// match of `query` marked and match `current` marked more strongly (and
/// given [`match_id`]). Returns the HTML and the number of matches.
pub fn render(text: &str, syntax: bool, query: &str, current: usize) -> (String, usize) {
    let kinds = if syntax {
        classify(text)
    } else {
        vec![Kind::Plain; text.len()]
    };
    let matches = find_matches(text, query);
    // Which match each byte is part of, if any.
    let mut in_match: Vec<Option<usize>> = vec![None; text.len()];
    for (n, (start, end)) in matches.iter().enumerate() {
        in_match[*start..*end].fill(Some(n));
    }

    let mut out = String::with_capacity(text.len() * 2);
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            out.push('\n');
            i += 1;
            continue;
        }
        // The longest run with the same color and match, on one line.
        let (kind, mark) = (kinds[i], in_match[i]);
        let mut end = i + 1;
        while end < bytes.len()
            && bytes[end] != b'\n'
            && kinds[end] == kind
            && in_match[end] == mark
        {
            end += 1;
        }
        // Runs end at ASCII bytes or match edges, so `end` is always a
        // character boundary.
        let escaped = html_escape::encode_text(&text[i..end]);
        let colored = match kind.class() {
            Some(class) => format!("<span class=\"{class}\">{escaped}</span>"),
            None => escaped.into_owned(),
        };
        match mark {
            Some(n) => {
                // Only the first piece of a match carries its id.
                let id = if i == matches[n].0 {
                    format!(" id=\"{}\"", match_id(n))
                } else {
                    String::new()
                };
                let class = if n == current {
                    "bg-amber-400/70 text-slate-950 rounded-sm"
                } else {
                    "bg-amber-400/30 rounded-sm"
                };
                out.push_str(&format!("<mark{id} class=\"{class}\">{colored}</mark>"));
            }
            None => out.push_str(&colored),
        }
        i = end;
    }
    (out, matches.len())
}

/// `text` colored as JSON, as HTML, with no search marks.
pub fn highlight_json(text: &str) -> String {
    render(text, true, "", 0).0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_keys_strings_numbers_and_literals() {
        let html = highlight_json(r#"{"a": "b", "n": -1.5e3, "ok": true, "x": null}"#);
        assert!(html.contains(r#"<span class="text-sky-300">"a"</span>"#));
        assert!(html.contains(r#"<span class="text-emerald-400">"b"</span>"#));
        assert!(html.contains(r#"<span class="text-amber-400">-1.5e3</span>"#));
        assert!(html.contains(r#"<span class="text-accent-ink">true</span>"#));
        assert!(html.contains(r#"<span class="text-accent-ink">null</span>"#));
    }

    #[test]
    fn handles_escaped_quotes_and_values_in_arrays() {
        let html = highlight_json(r#"["say \"hi\"", 3, false]"#);
        assert!(html.contains(r#"<span class="text-emerald-400">"say \"hi\""</span>"#));
        assert!(html.contains(r#"<span class="text-amber-400">3</span>"#));
        assert!(html.contains(r#"<span class="text-accent-ink">false</span>"#));
    }

    #[test]
    fn leaves_words_and_ids_alone() {
        // Not numbers or literals: part of a word.
        let html = highlight_json("abc123 nullable truest");
        assert_eq!(html, "abc123 nullable truest");
    }

    #[test]
    fn escapes_html_in_the_text() {
        let html = highlight_json(r#"{"<b>": "&"}"#);
        assert!(html.contains("&lt;b&gt;"));
        assert!(html.contains("&amp;"));
        assert!(!html.contains("<b>"));
    }

    #[test]
    fn search_never_matches_the_markup() {
        // "span" and "class" are in the markup, not in the text.
        let text = "{\n  \"name\": \"sky\"\n}";
        for query in ["span", "class", "text-sky", "<"] {
            let (html, count) = render(text, true, query, 0);
            assert_eq!(count, 0, "{query}");
            assert!(!html.contains("<mark"), "{query}");
        }
        let (html, count) = render(text, true, "sky", 0);
        assert_eq!(count, 1);
        assert!(html.contains(r#"<mark id="response-match-0""#));
        assert_eq!(
            html.matches("<span").count(),
            html.matches("</span>").count()
        );
    }

    #[test]
    fn search_ignores_case_and_marks_the_current_match() {
        let (html, count) = render("Token token TOKEN", false, "token", 1);
        assert_eq!(count, 3);
        assert_eq!(html.matches("<mark").count(), 3);
        assert!(html.contains(
            r#"<mark id="response-match-1" class="bg-amber-400/70 text-slate-950 rounded-sm">token</mark>"#
        ));
    }

    #[test]
    fn a_match_across_tokens_keeps_one_id() {
        // `": "` spans the end of a key, plain text and a string.
        let (html, count) = render(r#"{"a": "b"}"#, true, "a\": \"b", 0);
        assert_eq!(count, 1);
        assert_eq!(html.matches("id=\"response-match-0\"").count(), 1);
        assert!(html.matches("<mark").count() > 1);
    }

    #[test]
    fn spans_stop_at_line_breaks() {
        // An unterminated string doesn't run onto the next line.
        let html = highlight_json("\"open\n\"b\": 1");
        for line in html.split('\n') {
            assert_eq!(
                line.matches("<span").count(),
                line.matches("</span>").count()
            );
        }
    }

    #[test]
    fn multibyte_text_is_kept_intact() {
        let (html, count) = render(r#"{"café": "naïve ☕"}"#, true, "ï", 0);
        assert_eq!(count, 1);
        assert!(html.contains("café"));
        assert!(html.contains('☕'));
    }
}
