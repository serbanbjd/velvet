//! "Copy as" code: a request written out as a cURL command, JavaScript
//! `fetch`, Python `requests` or Rust `reqwest` call.
//!
//! `{{variables}}` are filled in from the scope given, like the request
//! would be sent; a field whose variables aren't all defined (or that holds
//! a keychain secret this computer doesn't have) is written as typed, so
//! the snippet shows what is missing. OAuth tokens are not fetched: those
//! snippets carry an `<access token>` placeholder. The reverse direction,
//! importing a cURL command, is [`crate::curl`].

use crate::models::{
    percent_decode, split_url, ApiKeyLocation, AuthConfig, AuthType, BodyType, Environment,
    KeyValue, RequestState,
};
use crate::resolver::{resolve_path_params, resolve_variables};

/// The languages a request can be copied as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnippetLanguage {
    Curl,
    JavaScriptFetch,
    PythonRequests,
    RustReqwest,
}

impl SnippetLanguage {
    pub const ALL: [SnippetLanguage; 4] = [
        SnippetLanguage::Curl,
        SnippetLanguage::JavaScriptFetch,
        SnippetLanguage::PythonRequests,
        SnippetLanguage::RustReqwest,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SnippetLanguage::Curl => "cURL",
            SnippetLanguage::JavaScriptFetch => "JavaScript (fetch)",
            SnippetLanguage::PythonRequests => "Python (requests)",
            SnippetLanguage::RustReqwest => "Rust (reqwest)",
        }
    }

    /// Short name for the CLI's `--as` option.
    pub fn id(self) -> &'static str {
        match self {
            SnippetLanguage::Curl => "curl",
            SnippetLanguage::JavaScriptFetch => "fetch",
            SnippetLanguage::PythonRequests => "python",
            SnippetLanguage::RustReqwest => "rust",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|lang| lang.id().eq_ignore_ascii_case(id.trim()))
    }
}

/// The body, ready to write out.
enum Body {
    None,
    Raw(String),
    Form(Vec<(String, String)>),
    /// `(name, value, is_file)`.
    Multipart(Vec<(String, String, bool)>),
    File(String),
}

/// Everything a snippet needs, with variables filled in.
struct Prepared {
    method: &'static str,
    url: String,
    headers: Vec<(String, String)>,
    basic: Option<(String, String)>,
    body: Body,
}

/// `request` as code in `language`. `auth` is the auth the request really
/// uses (an inherited one already looked up, see
/// [`crate::variables::request_auth`]); `scope` fills in variables.
pub fn snippet(
    request: &RequestState,
    auth: &AuthConfig,
    scope: Option<&Environment>,
    language: SnippetLanguage,
) -> String {
    let prepared = prepare(request, auth, scope);
    match language {
        SnippetLanguage::Curl => curl(&prepared),
        SnippetLanguage::JavaScriptFetch => fetch(&prepared),
        SnippetLanguage::PythonRequests => python(&prepared),
        SnippetLanguage::RustReqwest => rust(&prepared),
    }
}

/// `text` with its variables filled in, or as typed if any is missing.
fn fill(text: &str, scope: Option<&Environment>) -> String {
    match resolve_variables(text, scope) {
        Ok(value) if !crate::secrets::is_unresolved(&value) => value,
        _ => text.to_string(),
    }
}

/// The enabled rows, as `(key, value)`.
fn on_rows(rows: &[KeyValue]) -> impl Iterator<Item = (&String, &String)> {
    rows.iter()
        .filter(|r| r.enabled)
        .map(|r| (&r.key, &r.value))
}

fn prepare(request: &RequestState, auth: &AuthConfig, scope: Option<&Environment>) -> Prepared {
    let url = resolve_path_params(&request.url, &request.path_params)
        .unwrap_or_else(|_| request.url.clone());
    // Same merge as sending: the params table wins over the URL's query,
    // and URL-only params are kept. The URL's pairs are split off and
    // decoded before variables are filled in (so a variable's `+` stays a
    // `+`), and everything is encoded the way sending does (reqwest's
    // `query`).
    let (base, url_params) = split_url(&url);
    let base = fill(&base, scope);
    let mut params = request.params.clone();
    crate::models::decode_raw_rows(&mut params, &url_params);
    let url_params: Vec<(String, String)> = url_params
        .into_iter()
        .map(|(k, v)| (percent_decode(&k), percent_decode(&v)))
        .collect();
    // A row that is turned off isn't sent, even if the URL still has it.
    let mut seen: Vec<String> = params
        .iter()
        .filter(|p| !p.enabled)
        .flat_map(|p| [percent_decode(&p.key), p.key.clone()])
        .collect();
    let mut query: Vec<(String, String)> = Vec::new();
    for (key, value) in on_rows(&params) {
        if key.is_empty() {
            continue;
        }
        let value = if value.is_empty() {
            let plain = percent_decode(key);
            url_params
                .iter()
                .find(|(k, _)| k == key || *k == plain)
                .map(|(_, v)| fill(v, scope))
                .unwrap_or_default()
        } else {
            fill(value, scope)
        };
        let key = fill(key, scope);
        // A table key may be stored decoded or in URL form (see
        // `networking::query_params`); either matches the URL's key.
        seen.push(percent_decode(&key));
        seen.push(key.clone());
        query.push((form_encode(&key), form_encode(&value)));
    }
    for (key, value) in url_params {
        let pairs =
            crate::networking::query_text_pairs(&key, (fill(&key, scope), fill(&value, scope)));
        for (key, value) in pairs {
            if !key.is_empty() && !seen.contains(&key) {
                query.push((form_encode(&key), form_encode(&value)));
            }
        }
    }

    let mut headers: Vec<(String, String)> = Vec::new();
    let mut basic = None;
    match auth.auth_type {
        AuthType::Bearer => headers.push((
            "Authorization".into(),
            format!("Bearer {}", fill(&auth.bearer_token, scope)),
        )),
        AuthType::Basic => {
            basic = Some((
                fill(&auth.basic_username, scope),
                fill(&auth.basic_password, scope),
            ))
        }
        AuthType::ClientCredentials | AuthType::AuthorizationCode => {
            headers.push(("Authorization".into(), "Bearer <access token>".into()))
        }
        AuthType::ApiKey if !auth.api_key_name.trim().is_empty() => {
            let name = fill(auth.api_key_name.trim(), scope);
            let value = fill(&auth.api_key_value, scope);
            match auth.api_key_in {
                ApiKeyLocation::Header => headers.push((name, value)),
                ApiKeyLocation::Query => query.push((form_encode(&name), form_encode(&value))),
            }
        }
        _ => {}
    }

    let form_body = matches!(
        request.body.body_type,
        BodyType::Multipart | BodyType::UrlEncoded
    );
    for (key, value) in on_rows(&request.headers) {
        if key.trim().is_empty()
            || auth.overrides_header(key)
            || (form_body && key.eq_ignore_ascii_case("content-type"))
        {
            continue;
        }
        headers.push((fill(key, scope), fill(value, scope)));
    }

    let body = match request.body.body_type {
        BodyType::None => Body::None,
        BodyType::Raw => Body::Raw(fill(&request.body.raw_content, scope)),
        BodyType::UrlEncoded => Body::Form(
            request
                .body
                .url_encoded_fields
                .iter()
                .filter(|r| r.enabled && !r.key.is_empty())
                .map(|r| (&r.key, &r.value))
                .map(|(k, v)| (fill(k, scope), fill(v, scope)))
                .collect(),
        ),
        BodyType::Multipart => Body::Multipart(
            request
                .body
                .multipart_fields
                .iter()
                .filter(|f| f.enabled && !f.key.is_empty())
                .map(|f| (fill(&f.key, scope), fill(&f.value, scope), f.is_file))
                .collect(),
        ),
        BodyType::Binary => Body::File(fill(&request.body.binary_file_path, scope)),
        BodyType::GraphQL => {
            let query = fill(&request.body.graphql_query, scope);
            let variables = fill(&request.body.graphql_variables, scope);
            // Variables that aren't valid JSON are left out of the snippet;
            // sending the request shows that error.
            let json = crate::models::graphql_json(&query, &variables)
                .or_else(|_| crate::models::graphql_json(&query, ""))
                .unwrap_or_default();
            if !headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            {
                headers.push(("Content-Type".to_string(), "application/json".to_string()));
            }
            Body::Raw(json)
        }
    };

    Prepared {
        method: request.method.as_str(),
        url: crate::models::build_url_with_params(&base, &query),
        headers,
        basic,
        body,
    }
}

/// `text` as a query string component, the way `application/x-www-form-urlencoded`
/// (and so reqwest's `query`) writes it: space as `+`, other reserved bytes
/// as `%XX`. A `{{variable}}` left unresolved is kept readable.
pub(crate) fn form_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start..].find("}}") else {
            break;
        };
        out.push_str(&encode_bytes(&rest[..start]));
        out.push_str(&rest[start..start + len + 2]);
        rest = &rest[start + len + 2..];
    }
    out.push_str(&encode_bytes(rest));
    out
}

fn encode_bytes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// `text` in single quotes for a POSIX shell.
fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn curl(p: &Prepared) -> String {
    let mut parts = vec![format!("curl {}", shell_quote(&p.url))];
    let has_body = !matches!(p.body, Body::None);
    // curl sends GET, or POST once there is a body.
    let implied = if has_body { "POST" } else { "GET" };
    // `-X HEAD` would wait for a body that never comes; `--head` doesn't.
    if p.method == "HEAD" && !has_body {
        parts.push("--head".to_string());
    } else if p.method != implied {
        parts.push(format!("-X {}", p.method));
    }
    for (key, value) in &p.headers {
        parts.push(format!("-H {}", shell_quote(&format!("{key}: {value}"))));
    }
    if let Some((user, pass)) = &p.basic {
        parts.push(format!("-u {}", shell_quote(&format!("{user}:{pass}"))));
    }
    match &p.body {
        Body::None => {}
        Body::Raw(text) => parts.push(format!("--data-raw {}", shell_quote(text))),
        Body::Form(fields) => {
            for (key, value) in fields {
                parts.push(format!(
                    "--data-urlencode {}",
                    shell_quote(&format!("{key}={value}"))
                ));
            }
        }
        Body::Multipart(fields) => {
            for (key, value, is_file) in fields {
                let at = if *is_file { "@" } else { "" };
                let flag = if *is_file { "-F" } else { "--form-string" };
                parts.push(format!(
                    "{flag} {}",
                    shell_quote(&format!("{key}={at}{value}"))
                ));
            }
        }
        Body::File(path) => parts.push(format!(
            "--data-binary {}",
            shell_quote(&format!("@{path}"))
        )),
    }
    parts.join(" \\\n  ")
}

/// A JSON string literal, which is also valid JavaScript and Python.
fn json_str(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

fn fetch(p: &Prepared) -> String {
    let mut headers = p.headers.clone();
    if let Some((user, pass)) = &p.basic {
        use base64::Engine as _;
        let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
        headers.push(("Authorization".into(), format!("Basic {encoded}")));
    }
    let mut out = String::new();
    let body = match &p.body {
        Body::None => None,
        Body::Raw(text) => Some(json_str(text)),
        Body::Form(fields) => {
            out.push_str("const body = new URLSearchParams();\n");
            for (key, value) in fields {
                out.push_str(&format!(
                    "body.append({}, {});\n",
                    json_str(key),
                    json_str(value)
                ));
            }
            out.push('\n');
            Some("body".to_string())
        }
        Body::Multipart(fields) => {
            out.push_str("const body = new FormData();\n");
            for (key, value, is_file) in fields {
                if *is_file {
                    out.push_str(&format!(
                        "body.append({}, fileInput.files[0]); // {}\n",
                        json_str(key),
                        value
                    ));
                } else {
                    out.push_str(&format!(
                        "body.append({}, {});\n",
                        json_str(key),
                        json_str(value)
                    ));
                }
            }
            out.push('\n');
            Some("body".to_string())
        }
        Body::File(path) => {
            out.push_str(&format!("// The body is the file {path}\n"));
            out.push_str("const body = fileInput.files[0];\n\n");
            Some("body".to_string())
        }
    };
    out.push_str(&format!(
        "const response = await fetch({}, {{\n",
        json_str(&p.url)
    ));
    out.push_str(&format!("  method: {},\n", json_str(p.method)));
    if !headers.is_empty() {
        out.push_str("  headers: {\n");
        for (key, value) in &headers {
            out.push_str(&format!("    {}: {},\n", json_str(key), json_str(value)));
        }
        out.push_str("  },\n");
    }
    if let Some(body) = body {
        out.push_str(&format!("  body: {body},\n"));
    }
    out.push_str("});\n\nconsole.log(response.status, await response.text());\n");
    out
}

fn python(p: &Prepared) -> String {
    let mut out = String::from("import requests\n\n");
    let mut args = vec![json_str(p.method), json_str(&p.url)];
    if !p.headers.is_empty() {
        let mut dict = String::from("headers={\n");
        for (key, value) in &p.headers {
            dict.push_str(&format!(
                "        {}: {},\n",
                json_str(key),
                json_str(value)
            ));
        }
        dict.push_str("    }");
        args.push(dict);
    }
    if let Some((user, pass)) = &p.basic {
        args.push(format!("auth=({}, {})", json_str(user), json_str(pass)));
    }
    match &p.body {
        Body::None => {}
        Body::Raw(text) => args.push(format!("data={}", json_str(text))),
        Body::Form(fields) => {
            let mut dict = String::from("data={\n");
            for (key, value) in fields {
                dict.push_str(&format!(
                    "        {}: {},\n",
                    json_str(key),
                    json_str(value)
                ));
            }
            dict.push_str("    }");
            args.push(dict);
        }
        Body::Multipart(fields) => {
            let mut data = String::from("data={\n");
            let mut files = String::from("files={\n");
            let (mut has_data, mut has_files) = (false, false);
            for (key, value, is_file) in fields {
                if *is_file {
                    has_files = true;
                    files.push_str(&format!(
                        "        {}: open({}, \"rb\"),\n",
                        json_str(key),
                        json_str(value)
                    ));
                } else {
                    has_data = true;
                    data.push_str(&format!(
                        "        {}: {},\n",
                        json_str(key),
                        json_str(value)
                    ));
                }
            }
            if has_data {
                args.push(data + "    }");
            }
            if has_files {
                args.push(files + "    }");
            }
        }
        Body::File(path) => args.push(format!("data=open({}, \"rb\")", json_str(path))),
    }
    out.push_str("response = requests.request(\n");
    for arg in args {
        out.push_str(&format!("    {arg},\n"));
    }
    out.push_str(")\n\nprint(response.status_code)\nprint(response.text)\n");
    out
}

/// A Rust string literal (`{:?}` escapes like the compiler expects).
fn rust_str(text: &str) -> String {
    format!("{text:?}")
}

fn rust(p: &Prepared) -> String {
    let mut out = String::from("let client = reqwest::Client::new();\n");
    let mut chain = vec![format!(
        ".request(reqwest::Method::{}, {})",
        p.method,
        rust_str(&p.url)
    )];
    for (key, value) in &p.headers {
        chain.push(format!(".header({}, {})", rust_str(key), rust_str(value)));
    }
    if let Some((user, pass)) = &p.basic {
        chain.push(format!(
            ".basic_auth({}, Some({}))",
            rust_str(user),
            rust_str(pass)
        ));
    }
    match &p.body {
        Body::None => {}
        Body::Raw(text) => chain.push(format!(".body({})", rust_str(text))),
        Body::Form(fields) => {
            let pairs: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("({}, {})", rust_str(k), rust_str(v)))
                .collect();
            chain.push(format!(".form(&[{}])", pairs.join(", ")));
        }
        Body::Multipart(fields) => {
            out.push_str("let form = reqwest::multipart::Form::new()");
            for (key, value, is_file) in fields {
                if *is_file {
                    out.push_str(&format!(
                        "\n    .file({}, {}).await?",
                        rust_str(key),
                        rust_str(value)
                    ));
                } else {
                    out.push_str(&format!(
                        "\n    .text({}, {})",
                        rust_str(key),
                        rust_str(value)
                    ));
                }
            }
            out.push_str(";\n");
            chain.push(".multipart(form)".to_string());
        }
        Body::File(path) => chain.push(format!(".body(std::fs::read({})?)", rust_str(path))),
    }
    chain.push(".send()".to_string());
    chain.push(".await?;".to_string());
    out.push_str("let response = client\n");
    for link in chain {
        out.push_str(&format!("    {link}\n"));
    }
    out.push_str("println!(\"{}\", response.status());\n");
    out.push_str("println!(\"{}\", response.text().await?);\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curl::parse_curl;
    use crate::models::{EnvVariable, HttpMethod, MultipartField};

    fn env(pairs: &[(&str, &str)]) -> Environment {
        Environment {
            name: "test".into(),
            variables: pairs
                .iter()
                .map(|(k, v)| EnvVariable::new(k.to_string(), v.to_string()))
                .collect(),
            is_active: true,
        }
    }

    fn json_post() -> RequestState {
        let mut req = RequestState::new(HttpMethod::POST);
        req.url = "{{base}}/users".into();
        req.params = vec![("page", "2").into()];
        req.headers = vec![("Content-Type", "application/json").into()];
        req.body.body_type = BodyType::Raw;
        req.body.raw_content = r#"{"name":"it's {{who}}"}"#.into();
        req.auth = AuthConfig {
            auth_type: AuthType::Bearer,
            bearer_token: "{{token}}".into(),
            ..AuthConfig::default()
        };
        req
    }

    #[test]
    fn a_curl_imported_plus_key_is_written_once() {
        let req = parse_curl("curl 'https://x.dev/s?a%2Bb=1'").unwrap();
        let text = snippet(&req, &req.auth, None, SnippetLanguage::Curl);
        assert!(text.starts_with("curl 'https://x.dev/s?a%2Bb=1'"), "{text}");
    }

    #[test]
    fn curl_fills_variables_and_round_trips() {
        let req = json_post();
        let scope = env(&[("base", "https://x.dev"), ("token", "t0k"), ("who", "Ana")]);
        let text = snippet(&req, &req.auth, Some(&scope), SnippetLanguage::Curl);
        assert!(text.starts_with("curl 'https://x.dev/users?page=2'"));
        assert!(text.contains("-H 'Authorization: Bearer t0k'"));
        assert!(text.contains(r#"--data-raw '{"name":"it'\''s Ana"}'"#));
        assert!(!text.contains("-X POST"));

        let back = parse_curl(&text).unwrap();
        assert_eq!(back.method, HttpMethod::POST);
        assert_eq!(back.url, "https://x.dev/users?page=2");
        assert_eq!(back.auth.bearer_token, "t0k");
        assert_eq!(back.body.raw_content, r#"{"name":"it's Ana"}"#);
    }

    #[test]
    fn graphql_is_sent_as_json() {
        let mut req = RequestState::new(HttpMethod::POST);
        req.url = "https://x.dev/graphql".into();
        req.body.body_type = BodyType::GraphQL;
        req.body.graphql_query = "query($id: ID!) { user(id: $id) { name } }".into();
        req.body.graphql_variables = "{\"id\": \"{{id}}\"}".into();
        let text = snippet(
            &req,
            &req.auth,
            Some(&env(&[("id", "7")])),
            SnippetLanguage::Curl,
        );
        assert!(
            text.contains("-H 'Content-Type: application/json'"),
            "{text}"
        );
        let back = parse_curl(&text).unwrap();
        let v: serde_json::Value = serde_json::from_str(&back.body.raw_content).unwrap();
        assert_eq!(v["variables"]["id"], "7");
        assert!(v["query"].as_str().unwrap().starts_with("query($id"));
    }

    #[test]
    fn head_uses_curls_head_flag() {
        let mut req = RequestState::new(HttpMethod::HEAD);
        req.url = "https://x.dev/a".into();
        let text = snippet(&req, &req.auth, None, SnippetLanguage::Curl);
        assert!(text.ends_with("--head"), "{text}");
        assert_eq!(parse_curl(&text).unwrap().method, HttpMethod::HEAD);
        let rust = snippet(&req, &req.auth, None, SnippetLanguage::RustReqwest);
        assert!(rust.contains("reqwest::Method::HEAD"));
    }

    #[test]
    fn a_variable_in_the_url_query_keeps_its_plus() {
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = "{{base}}/s?sig={{sig}}".into();
        let scope = env(&[("base", "https://x.dev"), ("sig", "a+b=")]);
        let text = snippet(&req, &req.auth, Some(&scope), SnippetLanguage::Curl);
        assert!(
            text.starts_with("curl 'https://x.dev/s?sig=a%2Bb%3D'"),
            "{text}"
        );
    }

    #[test]
    fn missing_variables_are_left_as_typed() {
        let req = json_post();
        let text = snippet(&req, &req.auth, None, SnippetLanguage::Curl);
        assert!(text.contains("{{base}}/users"));
        assert!(text.contains("Bearer {{token}}"));
    }

    #[test]
    fn url_query_matches_what_is_sent() {
        let req = crate::curl::parse_curl(
            "curl 'https://x.dev/s?filter%5Bstatus%5D=active&q=a%20b&t={{token}}'",
        )
        .unwrap();
        let text = snippet(&req, &AuthConfig::default(), None, SnippetLanguage::Curl);
        assert!(
            text.contains("'https://x.dev/s?filter%5Bstatus%5D=active&q=a+b&t={{token}}'"),
            "{text}"
        );
    }

    #[test]
    fn form_and_multipart_bodies() {
        let mut req = RequestState::new(HttpMethod::PUT);
        req.url = "https://x.dev/up".into();
        req.body.body_type = BodyType::Multipart;
        req.body.multipart_fields = vec![
            MultipartField {
                key: "file".into(),
                value: "/tmp/a.png".into(),
                is_file: true,
                enabled: true,
                description: String::new(),
            },
            MultipartField {
                key: "note".into(),
                value: "hi".into(),
                is_file: false,
                enabled: true,
                description: String::new(),
            },
        ];
        let auth = AuthConfig::default();
        let curl_text = snippet(&req, &auth, None, SnippetLanguage::Curl);
        assert!(curl_text.contains("-X PUT"));
        assert!(curl_text.contains("-F 'file=@/tmp/a.png'"));
        assert!(curl_text.contains("--form-string 'note=hi'"));
        let back = parse_curl(&curl_text).unwrap();
        assert_eq!(back.body.multipart_fields.len(), 2);

        let py = snippet(&req, &auth, None, SnippetLanguage::PythonRequests);
        assert!(py.contains("files={"));
        assert!(py.contains("\"file\": open(\"/tmp/a.png\", \"rb\")"));
        let rs = snippet(&req, &auth, None, SnippetLanguage::RustReqwest);
        assert!(rs.contains(".file(\"file\", \"/tmp/a.png\").await?"));
        assert!(rs.contains(".multipart(form)"));
    }

    #[test]
    fn basic_auth_and_api_key_in_query() {
        let mut req = RequestState::new(HttpMethod::GET);
        req.url = "https://x.dev/a".into();
        let basic = AuthConfig {
            auth_type: AuthType::Basic,
            basic_username: "me".into(),
            basic_password: "pw".into(),
            ..AuthConfig::default()
        };
        assert!(snippet(&req, &basic, None, SnippetLanguage::Curl).contains("-u 'me:pw'"));
        // base64("me:pw")
        assert!(
            snippet(&req, &basic, None, SnippetLanguage::JavaScriptFetch)
                .contains("\"Authorization\": \"Basic bWU6cHc=\"")
        );
        assert!(snippet(&req, &basic, None, SnippetLanguage::PythonRequests)
            .contains("auth=(\"me\", \"pw\")"));

        let key = AuthConfig {
            auth_type: AuthType::ApiKey,
            api_key_name: "key".into(),
            api_key_value: "v".into(),
            api_key_in: ApiKeyLocation::Query,
            ..AuthConfig::default()
        };
        let text = snippet(&req, &key, None, SnippetLanguage::RustReqwest);
        assert!(text.contains("reqwest::Method::GET, \"https://x.dev/a?key=v\""));
    }

    #[test]
    fn fetch_and_python_for_json() {
        let req = json_post();
        let scope = env(&[("base", "https://x.dev"), ("token", "t"), ("who", "B")]);
        let js = snippet(
            &req,
            &req.auth,
            Some(&scope),
            SnippetLanguage::JavaScriptFetch,
        );
        assert!(js.contains("await fetch(\"https://x.dev/users?page=2\""));
        assert!(js.contains("method: \"POST\""));
        assert!(js.contains(r#"body: "{\"name\":\"it's B\"}""#));
        let py = snippet(
            &req,
            &req.auth,
            Some(&scope),
            SnippetLanguage::PythonRequests,
        );
        assert!(py.contains("requests.request(\n    \"POST\",\n    \"https://x.dev/users?page=2\""));
    }

    #[test]
    fn table_params_are_encoded_like_a_send() {
        let req = parse_curl("curl -G https://x.dev/s --data-urlencode 'n=a b&c'").unwrap();
        let text = snippet(&req, &req.auth, None, SnippetLanguage::Curl);
        assert!(
            text.starts_with("curl 'https://x.dev/s?n=a+b%26c'"),
            "{text}"
        );
        let back = parse_curl(&text).unwrap();
        assert_eq!(back.params, req.params);
    }

    #[test]
    fn languages_have_ids() {
        for lang in SnippetLanguage::ALL {
            assert_eq!(SnippetLanguage::from_id(lang.id()), Some(lang));
        }
        assert_eq!(SnippetLanguage::from_id("nope"), None);
    }
}
