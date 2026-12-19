//! Turns a pasted `curl` command into a request.
//!
//! Covers what browser dev tools ("Copy as cURL"), API docs and Postman's
//! snippets produce: the method, URL, headers, `-d`/`--data*` bodies,
//! `-F` multipart forms, `-u` basic auth and `-G`. Options that only change
//! how curl itself behaves (`-L`, `-k`, `-s`, `--compressed`, ...) are
//! accepted and ignored. The reverse direction is [`crate::snippet`].

use crate::models::{
    percent_decode, split_url, AuthConfig, AuthType, BodyType, HttpMethod, KeyValue,
    MultipartField, RequestBody, RequestState,
};

/// Whether `text` looks like a curl command, so the URL bar knows to import
/// it instead of taking it as a URL.
pub fn looks_like_curl(text: &str) -> bool {
    let trimmed = text.trim_start();
    let trimmed = trimmed.strip_prefix('$').unwrap_or(trimmed).trim_start();
    let rest = trimmed
        .strip_prefix("curl.exe")
        .or_else(|| trimmed.strip_prefix("curl"));
    match rest {
        Some(rest) => {
            rest.is_empty()
                || rest.starts_with(|c: char| c.is_whitespace() || c == '\\' || c == '^')
        }
        None => false,
    }
}

/// Short options that take a value (the rest take none).
const SHORT_WITH_VALUE: &str = "XHduAebFomxwEcTryYKDUPQtzC";

/// Options that take a value and only affect curl itself.
const IGNORED_WITH_VALUE: &[&str] = &[
    "-U",
    "--proxy-user",
    "--retry-delay",
    "--retry-max-time",
    "--expect100-timeout",
    "--keepalive-time",
    "--local-port",
    "--noproxy",
    "--preproxy",
    "--proxy-header",
    "--socks5",
    "--socks5-hostname",
    "--tls-max",
    "--ciphers",
    "--cert-type",
    "--key-type",
    "--pass",
    "--crlfile",
    "--pinnedpubkey",
    "--dns-servers",
    "--netrc-file",
    "--connect-to",
    "--variable",
    "--aws-sigv4",
    "--request-target",
    "-P",
    "--ftp-port",
    "-Q",
    "--quote",
    "-t",
    "--telnet-option",
    "-z",
    "--time-cond",
    "-C",
    "--continue-at",
    "-o",
    "--output",
    "-m",
    "--max-time",
    "--connect-timeout",
    "-x",
    "--proxy",
    "--retry",
    "-w",
    "--write-out",
    "--cert",
    "-E",
    "--key",
    "--cacert",
    "--capath",
    "-c",
    "--cookie-jar",
    "--resolve",
    "--interface",
    "-T",
    "--upload-file",
    "--max-redirs",
    "-r",
    "--range",
    "-y",
    "--speed-time",
    "-Y",
    "--speed-limit",
    "--limit-rate",
    "-K",
    "--config",
    "--proto",
    "--proto-redir",
    "--dump-header",
    "-D",
    "--trace",
    "--trace-ascii",
    "--stderr",
    "--unix-socket",
];

/// Parses a curl command into a request named after its URL. The error
/// says what could not be understood.
pub fn parse_curl(command: &str) -> Result<RequestState, String> {
    let words = split_words(command)?;
    let mut words: std::collections::VecDeque<String> = words.into();
    match words.pop_front() {
        Some(first) if first == "curl" || first == "curl.exe" => {}
        Some(first) if first == "$" => {
            if words.pop_front().as_deref() != Some("curl") {
                return Err("this is not a curl command".to_string());
            }
        }
        _ => return Err("this is not a curl command".to_string()),
    }

    let mut method: Option<String> = None;
    let mut url: Option<String> = None;
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut data: Vec<String> = Vec::new();
    // `--data-binary @file`: send that file as the body.
    let mut data_file: Option<String> = None;
    let mut form: Vec<MultipartField> = Vec::new();
    let mut user: Option<String> = None;
    let mut get = false;
    let mut head = false;

    while let Some(word) = words.pop_front() {
        // Short flags can be grouped: `-sSX POST` is `-s -S -X POST`. Peel
        // off the first one and look at the rest again, unless it takes a
        // value, which is then the rest of the group (`-XPOST`) or the next
        // word.
        if word.len() > 2 && word.starts_with('-') && !word.starts_with("--") {
            let first = word[1..].chars().next().unwrap_or('-');
            if first.is_ascii_alphabetic() {
                let rest = &word[1 + first.len_utf8()..];
                if SHORT_WITH_VALUE.contains(first) {
                    // `-XPOST`, `-Ffile=@a.png`: the rest is the value.
                    words.push_front(rest.to_string());
                } else {
                    words.push_front(format!("-{rest}"));
                }
                words.push_front(format!("-{first}"));
                continue;
            }
        }
        // `--name=value` is the same as `--name value`.
        let (flag, inline) = match word.split_once('=') {
            Some((flag, value)) if word.starts_with("--") => (flag.to_string(), Some(value)),
            _ => (word.clone(), None),
        };
        let mut value = |name: &str| -> Result<String, String> {
            match inline {
                Some(v) => Ok(v.to_string()),
                None => words
                    .pop_front()
                    .ok_or_else(|| format!("{name} needs a value")),
            }
        };
        match flag.as_str() {
            "-X" | "--request" => method = Some(value(&flag)?),
            "-H" | "--header" => {
                if let Some(header) = parse_header(&value(&flag)?) {
                    headers.push(header);
                }
            }
            "--data-raw" | "--data-urlencode" => {
                let v = value(&flag)?;
                add_data(
                    if flag == "--data-urlencode" {
                        urlencode_data(&v)
                    } else {
                        v
                    },
                    false,
                    &mut data,
                    &mut data_file,
                )?;
            }
            // `@file` sends the file, as curl does.
            "-d" | "--data" | "--data-ascii" | "--data-binary" => {
                add_data(value(&flag)?, true, &mut data, &mut data_file)?;
            }
            "--json" => {
                add_data(value(&flag)?, true, &mut data, &mut data_file)?;
                headers.push(("Content-Type".into(), "application/json".into()));
                headers.push(("Accept".into(), "application/json".into()));
            }
            "-F" | "--form" | "--form-string" => {
                let v = value(&flag)?;
                let (key, val) = v.split_once('=').unwrap_or((v.as_str(), ""));
                let is_file = flag != "--form-string" && val.starts_with('@');
                let val = if is_file { &val[1..] } else { val };
                // `file=@path;type=image/png`: keep only the path.
                let val = if is_file {
                    val.split(';').next().unwrap_or(val)
                } else {
                    val
                };
                form.push(MultipartField {
                    key: key.to_string(),
                    value: val.to_string(),
                    is_file,
                    enabled: true,
                    description: String::new(),
                });
            }
            "-u" | "--user" => user = Some(value(&flag)?),
            "-A" | "--user-agent" => headers.push(("User-Agent".into(), value(&flag)?)),
            "-e" | "--referer" => headers.push(("Referer".into(), value(&flag)?)),
            "-b" | "--cookie" => {
                let v = value(&flag)?;
                // A value without `=` names a cookie file, which we can't read.
                if v.contains('=') {
                    headers.push(("Cookie".into(), v));
                }
            }
            "--oauth2-bearer" => {
                headers.push(("Authorization".into(), format!("Bearer {}", value(&flag)?)))
            }
            "--url" => url = Some(value(&flag)?),
            "-G" | "--get" => get = true,
            "-I" | "--head" => head = true,
            _ if IGNORED_WITH_VALUE.contains(&flag.as_str()) => {
                value(&flag)?;
            }
            // Anything else is a flag like -L, -k, -s, -v, --compressed.
            _ if flag.starts_with('-') && flag.len() > 1 => {}
            _ => {
                // A pasted command can lose its line breaks and leave an
                // escaped space ("\ ") where a continuation was.
                if url.is_none() && !word.trim().is_empty() {
                    url = Some(word);
                }
            }
        }
    }

    let url = url.ok_or_else(|| "the curl command has no URL".to_string())?;
    // A URL that starts with a variable (`{{base_url}}/users`, as Copy as
    // curl writes it) gets its scheme from the variable.
    let url = if url.contains("://") || url.trim_start().starts_with("{{") {
        url
    } else {
        // curl assumes http:// for a bare host.
        format!("http://{url}")
    };

    let has_body = !data.is_empty() || data_file.is_some() || !form.is_empty();
    let method_name = match (&method, head) {
        (Some(m), _) => m.to_uppercase(),
        (None, true) => "HEAD".to_string(),
        (None, false) if has_body && !get => "POST".to_string(),
        (None, false) => "GET".to_string(),
    };
    let method = HttpMethod::parse(&method_name)
        .ok_or_else(|| format!("Velvet can't send {method_name} requests yet"))?;

    let mut req = RequestState::new(method);
    let (base, params) = split_url(&url);
    // The table holds values as sent: sending encodes them again.
    let mut params: Vec<(String, String)> = params
        .into_iter()
        .map(|(k, v)| (percent_decode(&k), percent_decode(&v)))
        .collect();
    req.url = url.clone();
    if get && !data.is_empty() {
        let (_, extra) = split_url(&format!("?{}", data.join("&")));
        data.clear();
        // The URL keeps the encoded form; the params table holds the
        // values as sent (sending encodes them).
        let (_, mut in_url) = split_url(&url);
        in_url.extend(extra.iter().cloned());
        req.url = crate::models::build_url_with_params(&base, &in_url);
        params.extend(
            extra
                .into_iter()
                .map(|(k, v)| (percent_decode(&k), percent_decode(&v))),
        );
    }
    req.params = crate::models::rows(params);
    req.name = request_name(&base);

    // Basic auth from -u, or a Bearer / Basic Authorization header.
    req.auth = AuthConfig::default();
    if let Some(user) = user {
        let (name, pass) = user.split_once(':').unwrap_or((user.as_str(), ""));
        req.auth.auth_type = AuthType::Basic;
        req.auth.basic_username = name.to_string();
        req.auth.basic_password = pass.to_string();
    } else if let Some(pos) = headers
        .iter()
        .position(|(k, _)| k.eq_ignore_ascii_case("authorization"))
    {
        let value = headers[pos].1.trim();
        if let Some(token) = strip_prefix_ci(value, "Bearer ") {
            req.auth.auth_type = AuthType::Bearer;
            req.auth.bearer_token = token.trim().to_string();
            headers.remove(pos);
        } else if let Some((name, pass)) = strip_prefix_ci(value, "Basic ")
            .and_then(decode_basic)
            .and_then(|pair| {
                pair.split_once(':')
                    .map(|(a, b)| (a.to_string(), b.to_string()))
            })
        {
            req.auth.auth_type = AuthType::Basic;
            req.auth.basic_username = name;
            req.auth.basic_password = pass;
            headers.remove(pos);
        }
    }

    let content_type = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.to_lowercase());
    req.body = if !form.is_empty() {
        RequestBody {
            body_type: BodyType::Multipart,
            multipart_fields: form,
            ..RequestBody::default()
        }
    } else if let Some(path) = data_file {
        RequestBody {
            body_type: BodyType::Binary,
            binary_file_path: path,
            ..RequestBody::default()
        }
    } else if !data.is_empty() {
        let joined = data.join("&");
        let form_like = content_type
            .as_deref()
            .map(|ct| ct.contains("x-www-form-urlencoded"))
            .unwrap_or_else(|| looks_like_form(&joined));
        if form_like {
            let (_, fields) = split_url(&format!("?{joined}"));
            RequestBody {
                body_type: BodyType::UrlEncoded,
                url_encoded_fields: fields
                    .into_iter()
                    .map(|(k, v)| KeyValue::new(percent_decode(&k), percent_decode(&v)))
                    .collect(),
                ..RequestBody::default()
            }
        } else {
            // curl labels any `-d` data as a form. JSON-looking data is left
            // without a Content-Type, since commands often omit it by
            // mistake and the server then rejects the form label.
            let trimmed = joined.trim_start();
            if content_type.is_none() && !(trimmed.starts_with('{') || trimmed.starts_with('[')) {
                headers.push((
                    "Content-Type".into(),
                    "application/x-www-form-urlencoded".into(),
                ));
            }
            RequestBody {
                body_type: BodyType::Raw,
                raw_content: joined,
                ..RequestBody::default()
            }
        }
    } else {
        RequestBody::default()
    };
    // A form body type sets its own Content-Type.
    if matches!(
        req.body.body_type,
        BodyType::Multipart | BodyType::UrlEncoded
    ) {
        headers.retain(|(k, _)| !k.eq_ignore_ascii_case("content-type"));
    }
    req.headers = crate::models::rows(headers);
    Ok(req)
}

/// Adds one `-d`-style value to the body. With `file_refs`, `@path` names
/// a file to send (`@-`, stdin, can't be imported). A file body can't be
/// mixed with other data.
fn add_data(
    value: String,
    file_refs: bool,
    data: &mut Vec<String>,
    data_file: &mut Option<String>,
) -> Result<(), String> {
    let file = if file_refs {
        value.strip_prefix('@')
    } else {
        None
    };
    match file {
        Some("-") => Err("the body is read from stdin (@-), which Velvet can't import".to_string()),
        Some(path) if data.is_empty() && data_file.is_none() => {
            *data_file = Some(path.to_string());
            Ok(())
        }
        None if data_file.is_none() => {
            data.push(value);
            Ok(())
        }
        _ => Err("Velvet can't send a file body together with other data".to_string()),
    }
}

/// A name for an imported request: the method-free last path segments of
/// the URL, e.g. `users/42` for `https://api.example.com/v1/users/42`.
fn request_name(base_url: &str) -> String {
    let path = base_url
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(base_url);
    let mut parts = path.split('/');
    let host = parts.next().unwrap_or_default();
    let segments: Vec<&str> = parts.filter(|s| !s.is_empty()).collect();
    match segments.len() {
        0 => host.to_string(),
        1 => segments[0].to_string(),
        n => format!("{}/{}", segments[n - 2], segments[n - 1]),
    }
}

fn parse_header(text: &str) -> Option<(String, String)> {
    let (name, value) = text.split_once(':')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    Some((name.to_string(), value.trim().to_string()))
}

fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    // `get` instead of slicing: the header may start with non-ASCII text.
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

fn decode_basic(encoded: &str) -> Option<String> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .ok()?;
    String::from_utf8(bytes).ok()
}

/// `a=1&b=two`, with no characters a form value wouldn't have.
fn looks_like_form(data: &str) -> bool {
    !data.is_empty()
        && data.split('&').all(|pair| {
            let (key, _) = pair.split_once('=').unwrap_or((pair, ""));
            pair.contains('=')
                && !key.is_empty()
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-.[]%".contains(c))
        })
        && !data.contains(char::is_whitespace)
}

/// `--data-urlencode name=value` sends `value` percent-encoded.
fn urlencode_data(text: &str) -> String {
    match text.split_once('=') {
        Some((name, value)) if !name.is_empty() => format!("{name}={}", percent_encode(value)),
        Some((_, value)) => percent_encode(value),
        None => percent_encode(text),
    }
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Splits a shell command line into words the way a POSIX shell (and
/// Windows `cmd` with `^` continuations) would: single quotes are literal,
/// double quotes allow `\` escapes, `$'...'` understands `\n` and friends,
/// and a backslash or caret before a line break joins the lines.
fn split_words(command: &str) -> Result<Vec<String>, String> {
    // Windows cmd escapes with `^`: Chrome's "Copy as cURL (cmd)" writes
    // every quote as `^"`. In such a command `^x` is `x`, and `^` before a
    // line break continues the line.
    let unescaped;
    let trimmed = command.trim_start();
    let cmd_style = trimmed.starts_with("curl ^\"")
        || trimmed.starts_with("curl.exe ^\"")
        || command.contains(" ^\n")
        || command.contains(" ^\r\n");
    let command = if cmd_style {
        let mut out = String::with_capacity(command.len());
        let mut chars = command.chars().peekable();
        let take_break = |chars: &mut std::iter::Peekable<std::str::Chars>| -> bool {
            let mut took = false;
            if chars.peek() == Some(&'\r') {
                chars.next();
                took = true;
            }
            if chars.peek() == Some(&'\n') {
                chars.next();
                took = true;
            }
            took
        };
        while let Some(c) = chars.next() {
            match (c, chars.peek()) {
                ('^', Some('\r' | '\n')) => {
                    take_break(&mut chars);
                    // `^` and two line breaks is a newline inside a value;
                    // `^` and one is a line continuation.
                    if take_break(&mut chars) {
                        out.push('\n');
                    } else {
                        out.push(' ');
                    }
                }
                ('^', Some(_)) => out.push(chars.next().unwrap_or('^')),
                (c, _) => out.push(c),
            }
        }
        unescaped = out;
        unescaped.as_str()
    } else {
        command
    };
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_word = false;
    let mut chars = command.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '\\' | '^' if matches!(chars.peek(), Some('\n') | Some('\r')) => {
                // Line continuation.
                if chars.peek() == Some(&'\r') {
                    chars.next();
                }
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
            }
            '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                    in_word = true;
                }
            }
            '\'' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(ch) => current.push(ch),
                        None => return Err("a single quote is never closed".to_string()),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(ch @ ('"' | '\\' | '$' | '`')) => current.push(ch),
                            Some('\n') => {}
                            Some(ch) => {
                                current.push('\\');
                                current.push(ch);
                            }
                            None => return Err("a double quote is never closed".to_string()),
                        },
                        Some(ch) => current.push(ch),
                        None => return Err("a double quote is never closed".to_string()),
                    }
                }
            }
            '$' if chars.peek() == Some(&'\'') => {
                chars.next();
                in_word = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some('\\') => match chars.next() {
                            Some('n') => current.push('\n'),
                            Some('t') => current.push('\t'),
                            Some('r') => current.push('\r'),
                            Some(ch) => current.push(ch),
                            None => return Err("a quote is never closed".to_string()),
                        },
                        Some(ch) => current.push(ch),
                        None => return Err("a quote is never closed".to_string()),
                    }
                }
            }
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut current));
                    in_word = false;
                }
            }
            c => {
                current.push(c);
                in_word = true;
            }
        }
    }
    if in_word {
        words.push(current);
    }
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_curl_commands() {
        assert!(looks_like_curl("curl https://x.dev"));
        assert!(looks_like_curl("  $ curl -X POST x"));
        assert!(looks_like_curl("curl\\\n  'https://x.dev'"));
        assert!(!looks_like_curl("https://curl.se"));
        assert!(!looks_like_curl("curly"));
    }

    #[test]
    fn reads_chromes_cmd_copy() {
        let req = parse_curl(
            "curl ^\"https://x.dev/api?a=1^&b=2^\" ^\r\n  -H ^\"accept: application/json^\" ^\r\n  --data-raw ^\"^{^\\^\"n^\\^\":1^}^\"",
        )
        .unwrap();
        assert_eq!(req.url, "https://x.dev/api?a=1&b=2");
        assert_eq!(req.headers[0].key, "accept");
        assert_eq!(req.headers[0].value, "application/json");
        assert_eq!(req.body.raw_content, r#"{"n":1}"#);
    }

    #[test]
    fn reads_attached_values_of_every_short_option() {
        let req = parse_curl("curl -sFfile=@a.png -Amy-agent -bsid=1 https://x.dev/up").unwrap();
        assert_eq!(req.url, "https://x.dev/up");
        assert_eq!(req.body.multipart_fields[0].key, "file");
        assert_eq!(req.body.multipart_fields[0].value, "a.png");
        assert!(req
            .headers
            .iter()
            .any(|h| h.key == "User-Agent" && h.value == "my-agent"));
        assert!(req
            .headers
            .iter()
            .any(|h| h.key == "Cookie" && h.value == "sid=1"));
    }

    #[test]
    fn carets_in_a_posix_command_are_kept() {
        let req = parse_curl(r#"curl 'https://x.dev/c?q=a^b' -d '{"op":"^"}'"#).unwrap();
        assert_eq!(req.url, "https://x.dev/c?q=a^b");
        assert_eq!(req.body.raw_content, r#"{"op":"^"}"#);
        let req = parse_curl("curl ^\"https://x.dev^\" --data-raw ^\"line1^\n\nline2^\"").unwrap();
        assert_eq!(req.body.raw_content, "line1\nline2");
    }

    #[test]
    fn form_like_data_with_spaces_is_labelled_a_form() {
        let req = parse_curl("curl https://x.dev -d 'name=John Doe&msg=hi'").unwrap();
        assert!(req
            .headers
            .iter()
            .any(|h| h.key == "Content-Type" && h.value == "application/x-www-form-urlencoded"));
        let json = parse_curl(r#"curl https://x.dev -d '{"a":1}'"#).unwrap();
        assert!(json.headers.is_empty());
    }

    #[test]
    fn reads_grouped_short_flags() {
        let req = parse_curl("curl -sX POST https://api.x.dev/users -d '{}'").unwrap();
        assert_eq!(req.method, HttpMethod::POST);
        assert_eq!(req.url, "https://api.x.dev/users");

        let req = parse_curl("curl -sSLXPUT -kH 'X-A: 1' https://api.x.dev/u").unwrap();
        assert_eq!(req.method, HttpMethod::PUT);
        assert_eq!(req.url, "https://api.x.dev/u");
        assert_eq!(req.headers, vec![("X-A".to_string(), "1".to_string())]);

        let req =
            parse_curl("curl --proxy-user u:p --retry-delay 2 -so out.json https://api.x.dev/v")
                .unwrap();
        assert_eq!(req.url, "https://api.x.dev/v");

        let req = parse_curl("curl --oauth2-bearer t0k https://api.x.dev").unwrap();
        assert_eq!(req.auth.auth_type, AuthType::Bearer);
        assert_eq!(req.auth.bearer_token, "t0k");
    }

    #[test]
    fn parses_a_simple_get() {
        let req = parse_curl("curl https://api.example.com/v1/users/42").unwrap();
        assert_eq!(req.method, HttpMethod::GET);
        assert_eq!(req.url, "https://api.example.com/v1/users/42");
        assert_eq!(req.name, "users/42");
        assert_eq!(req.auth.auth_type, AuthType::None);
    }

    #[test]
    fn parses_chrome_copy_as_curl() {
        let cmd = r#"curl 'https://api.example.com/search?q=velvet&page=2' \
  -H 'accept: application/json' \
  -H 'authorization: Bearer abc.def' \
  -H 'content-type: application/json' \
  --data-raw '{"name":"it'\''s"}' \
  --compressed"#;
        let req = parse_curl(cmd).unwrap();
        assert_eq!(req.method, HttpMethod::POST);
        assert_eq!(req.url, "https://api.example.com/search?q=velvet&page=2");
        assert_eq!(req.params, vec![("q", "velvet"), ("page", "2")]);
        assert_eq!(req.auth.auth_type, AuthType::Bearer);
        assert_eq!(req.auth.bearer_token, "abc.def");
        assert_eq!(req.body.body_type, BodyType::Raw);
        assert_eq!(req.body.raw_content, r#"{"name":"it's"}"#);
        assert_eq!(
            req.headers,
            vec![
                ("accept", "application/json"),
                ("content-type", "application/json"),
            ]
        );
    }

    #[test]
    fn parses_form_data_and_basic_auth() {
        let req =
            parse_curl("curl -u me:secret -d name=Ana%20B -d age=30 https://x.dev/people").unwrap();
        assert_eq!(req.method, HttpMethod::POST);
        assert_eq!(req.auth.auth_type, AuthType::Basic);
        assert_eq!(req.auth.basic_username, "me");
        assert_eq!(req.auth.basic_password, "secret");
        assert_eq!(req.body.body_type, BodyType::UrlEncoded);
        assert_eq!(
            req.body.url_encoded_fields,
            vec![("name", "Ana B"), ("age", "30")]
        );
    }

    #[test]
    fn parses_multipart_and_explicit_method() {
        let req = parse_curl(
            "curl -XPUT https://x.dev/upload -F 'file=@/tmp/a.png;type=image/png' -F note=hi",
        )
        .unwrap();
        assert_eq!(req.method, HttpMethod::PUT);
        assert_eq!(req.body.body_type, BodyType::Multipart);
        assert_eq!(req.body.multipart_fields.len(), 2);
        assert!(req.body.multipart_fields[0].is_file);
        assert_eq!(req.body.multipart_fields[0].value, "/tmp/a.png");
        assert_eq!(req.body.multipart_fields[1].value, "hi");
    }

    #[test]
    fn get_moves_data_into_the_query() {
        let req = parse_curl("curl -G https://x.dev/s -d q=1 --data-urlencode 'n=a b'").unwrap();
        assert_eq!(req.method, HttpMethod::GET);
        assert_eq!(req.url, "https://x.dev/s?q=1&n=a%20b");
        assert_eq!(req.params[1], ("n", "a b"));
        assert_eq!(req.body.body_type, BodyType::None);
    }

    #[test]
    fn binary_file_body_and_ignored_options() {
        let req = parse_curl(
            "curl -s -L -o out.json --max-time 5 --data-binary @body.bin -H 'Content-Type: application/octet-stream' x.dev",
        )
        .unwrap();
        assert_eq!(req.url, "http://x.dev");
        assert_eq!(req.body.body_type, BodyType::Binary);
        assert_eq!(req.body.binary_file_path, "body.bin");
    }

    #[test]
    fn a_url_starting_with_a_variable_gets_no_scheme() {
        let req = parse_curl("curl '{{base}}/users?a=1' -H 'X: y'").unwrap();
        assert_eq!(req.url, "{{base}}/users?a=1");
        let req = parse_curl("curl {{host}}:8080/x").unwrap();
        assert_eq!(req.url, "{{host}}:8080/x");
    }

    #[test]
    fn windows_caret_continuations_and_inline_values() {
        let req =
            parse_curl("curl ^\r\n  --request=DELETE ^\r\n  --url=https://x.dev/a/1").unwrap();
        assert_eq!(req.method, HttpMethod::DELETE);
        assert_eq!(req.url, "https://x.dev/a/1");
    }

    #[test]
    fn a_command_pasted_without_its_line_breaks_still_parses() {
        let req = parse_curl("curl \\  'https://x.dev/a' \\  -H 'x-a: 1'").unwrap();
        assert_eq!(req.url, "https://x.dev/a");
        assert_eq!(req.headers, vec![("x-a", "1")]);
    }

    #[test]
    fn a_non_ascii_authorization_header_is_kept_as_a_header() {
        let req = parse_curl("curl https://x.dev -H 'Authorization: Токен abc'").unwrap();
        assert_eq!(req.auth.auth_type, AuthType::None);
        assert_eq!(req.headers[0].value, "Токен abc");
    }

    #[test]
    fn data_at_file_sends_the_file() {
        for cmd in [
            "curl https://x.dev -d @payload.json",
            "curl https://x.dev -d@payload.json",
            "curl https://x.dev --json @payload.json",
        ] {
            let req = parse_curl(cmd).unwrap();
            assert_eq!(req.body.body_type, BodyType::Binary, "{cmd}");
            assert_eq!(req.body.binary_file_path, "payload.json", "{cmd}");
        }
        // --data-raw takes @ literally.
        let req = parse_curl("curl https://x.dev --data-raw @me").unwrap();
        assert_eq!(req.body.raw_content, "@me");
        assert!(parse_curl("curl https://x.dev -d @a.json -d b=1")
            .unwrap_err()
            .contains("file body"));
        assert!(parse_curl("curl https://x.dev -d @-")
            .unwrap_err()
            .contains("stdin"));
    }

    #[test]
    fn non_json_data_stays_raw() {
        let req = parse_curl("curl https://x.dev -d 'hello world'").unwrap();
        assert_eq!(req.body.body_type, BodyType::Raw);
        assert_eq!(req.body.raw_content, "hello world");
    }

    #[test]
    fn reports_what_it_cannot_parse() {
        assert!(parse_curl("wget x").is_err());
        assert!(parse_curl("curl -H 'a: b'").unwrap_err().contains("no URL"));
        assert!(parse_curl("curl 'https://x").unwrap_err().contains("quote"));
        assert!(parse_curl("curl -X BREW https://x.dev")
            .unwrap_err()
            .contains("BREW"));
    }
}
