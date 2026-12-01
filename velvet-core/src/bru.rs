//! Reads a Bruno collection folder: `bruno.json`, `collection.bru`, one
//! `.bru` file per request, a `folder.bru` per folder and
//! `environments/*.bru`. Each file is parsed into the shape of Bruno's JSON
//! export, and [`crate::bruno`] maps that to a Velvet collection.
//!
//! A `.bru` file is a list of blocks: dictionaries (`headers { name: value }`,
//! `~` before a key disables it, `'''` starts a multi-line value), text
//! (`body:json { ... }`, indented two spaces, ending at a `}` in the first
//! column) and lists (`vars:secret [ a, b ]`).

use crate::bruno;
use crate::models::{CollectionItem, Environment};
use serde_json::{json, Map, Value};
use std::path::Path;

/// Whether `dir` is a Bruno collection (it has a `bruno.json`).
pub fn is_bruno_dir(dir: &Path) -> bool {
    dir.join("bruno.json").is_file()
}

/// Reads the Bruno collection in `dir` into a collection and its
/// environments.
pub fn parse_bruno_dir(dir: &Path) -> Result<(CollectionItem, Vec<Environment>), String> {
    // Absolute, so the `@file` paths joined onto it are too (see `resolve`).
    let dir = &std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
    let config = std::fs::read_to_string(dir.join("bruno.json")).map_err(|e| {
        format!(
            "{} is not a Bruno collection (no bruno.json): {e}",
            dir.display()
        )
    })?;
    let config: Value =
        serde_json::from_str(&config).map_err(|e| format!("bruno.json is not valid JSON: {e}"))?;
    let name = config["name"]
        .as_str()
        .filter(|n| !n.trim().is_empty())
        .map(str::to_string)
        .or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "Imported Collection".to_string());

    let root = match std::fs::read_to_string(dir.join("collection.bru")) {
        Ok(text) => folder_root(&parse_blocks(&text)),
        Err(_) => Value::Null,
    };

    let mut environments = Vec::new();
    let env_dir = dir.join("environments");
    for path in sorted_entries(&env_dir) {
        if path.extension().and_then(|e| e.to_str()) != Some("bru") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let name = file_stem(&path);
        environments.push(environment(&name, &parse_blocks(&text)));
    }

    let export = json!({
        "name": name,
        "items": read_items(dir, dir, true),
        "environments": environments,
        "root": root,
    });
    Ok(bruno::convert(&export))
}

/// The folders and requests in `dir`, as Bruno export items.
/// `root` is the collection folder, which Bruno's relative `@file(...)`
/// paths are relative to.
fn read_items(root: &Path, dir: &Path, top: bool) -> Vec<Value> {
    let mut items = Vec::new();
    for path in sorted_entries(dir) {
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if file_name.starts_with('.') || file_name == "node_modules" {
            continue;
        }
        if path.is_dir() {
            if top && file_name == "environments" {
                continue;
            }
            let folder_blocks = std::fs::read_to_string(path.join("folder.bru"))
                .map(|text| parse_blocks(&text))
                .unwrap_or_default();
            let meta = dict(&folder_blocks, "meta");
            let name = lookup(&meta, "name").unwrap_or(file_name);
            let mut folder = json!({
                "type": "folder",
                "name": name,
                "items": read_items(root, &path, false),
                "root": folder_root(&folder_blocks),
            });
            if let Some(seq) = lookup(&meta, "seq") {
                folder["seq"] = json!(seq);
            }
            items.push(folder);
        } else if path.extension().and_then(|e| e.to_str()) == Some("bru")
            && file_name != "folder.bru"
            && file_name != "collection.bru"
        {
            if let Ok(text) = std::fs::read_to_string(&path) {
                items.push(request_item(&parse_blocks(&text), &file_stem(&path), root));
            }
        }
    }
    items
}

fn sorted_entries(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .map(|entries| entries.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    paths.sort();
    paths
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// One block of a `.bru` file.
#[derive(Debug, Clone, PartialEq)]
enum Block {
    Dict(Vec<Pair>),
    Text(String),
    List(Vec<Pair>),
}

/// A dictionary entry or list item. `enabled` is false for a `~` prefix.
#[derive(Debug, Clone, PartialEq)]
struct Pair {
    key: String,
    value: String,
    enabled: bool,
}

/// Blocks whose content is free text rather than `key: value` lines.
fn is_text_block(name: &str) -> bool {
    matches!(name, "body" | "tests" | "docs" | "example")
        || (name.starts_with("body:")
            && !matches!(
                name,
                "body:form-urlencoded"
                    | "body:multipart-form"
                    | "body:file"
                    | "body:grpc"
                    | "body:ws"
            ))
        || name.starts_with("script:")
}

/// Splits a `.bru` file into named blocks, in file order. Lines outside a
/// block and blocks it can't read are skipped.
fn parse_blocks(text: &str) -> Vec<(String, Block)> {
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end_matches('\r')).collect();
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim_end();
        i += 1;
        if let Some(name) = line.strip_suffix('{').map(str::trim) {
            if name.is_empty() || name.contains(char::is_whitespace) {
                continue;
            }
            // The block ends at a `}` in the first column.
            let start = i;
            while i < lines.len() && lines[i].trim_end() != "}" {
                i += 1;
            }
            let body = &lines[start..i];
            i += 1; // past the `}`
            let block = if is_text_block(name) {
                Block::Text(outdent(body))
            } else {
                Block::Dict(parse_pairs(body))
            };
            blocks.push((name.to_string(), block));
        } else if let Some(name) = line.strip_suffix('[').map(str::trim) {
            if name.is_empty() || name.contains(char::is_whitespace) {
                continue;
            }
            let mut items = Vec::new();
            while i < lines.len() {
                let item_line = lines[i].trim();
                i += 1;
                if item_line == "]" {
                    break;
                }
                for item in item_line
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let (key, enabled) = match item.strip_prefix('~') {
                        Some(key) => (key, false),
                        None => (item, true),
                    };
                    items.push(Pair {
                        key: key.to_string(),
                        value: String::new(),
                        enabled,
                    });
                }
            }
            blocks.push((name.to_string(), Block::List(items)));
        }
    }
    blocks
}

/// A text block's content without the two spaces Bruno indents it by.
fn outdent(lines: &[&str]) -> String {
    let mut lines: Vec<&str> = lines
        .iter()
        .map(|l| l.strip_prefix("  ").unwrap_or(l))
        .collect();
    while lines.first().is_some_and(|l| l.trim().is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

fn parse_pairs(lines: &[&str]) -> Vec<Pair> {
    let mut pairs = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        i += 1;
        if line.is_empty() {
            continue;
        }
        if is_annotation(line) {
            // An annotation's argument can span lines, from
            // `@description('''` to `''')`.
            if line.matches("'''").count() == 1 {
                while i < lines.len() && !lines[i].contains("'''") {
                    i += 1;
                }
                i += 1;
            }
            continue;
        }
        let Some((raw_key, rest)) = split_key(line) else {
            continue;
        };
        let (key, enabled) = match raw_key.strip_prefix('~') {
            Some(key) => (key.to_string(), false),
            None => (raw_key, true),
        };
        let rest = rest.trim();
        let value = if rest == "'''" || rest.starts_with("''' ") {
            // A multi-line value, indented four spaces, up to a closing
            // `'''` (which may carry an `@contentType(...)` after it).
            let mut value_lines = Vec::new();
            while i < lines.len() {
                let l = lines[i];
                i += 1;
                if l.trim_start().starts_with("'''") {
                    break;
                }
                value_lines.push(l.get(4..).unwrap_or(l.trim_start()));
            }
            value_lines.join("\n")
        } else {
            rest.to_string()
        };
        pairs.push(Pair {
            key,
            value,
            enabled,
        });
    }
    pairs
}

/// `@description('...')` and similar lines that annotate the next pair. A
/// local variable (`@token: value`) is a pair, not an annotation.
fn is_annotation(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('@') else {
        return false;
    };
    let name_end = rest
        .find(|c: char| c == '(' || c == ':' || c.is_whitespace())
        .unwrap_or(rest.len());
    !rest[name_end..].trim_start().starts_with(':')
}

/// Splits `key: value`, reading a `"quoted key"` (which may contain `:`).
fn split_key(line: &str) -> Option<(String, &str)> {
    let (disabled, unprefixed) = match line.strip_prefix('~') {
        Some(rest) => ("~", rest),
        None => ("", line),
    };
    if let Some(quoted) = unprefixed.strip_prefix('"') {
        let mut key = String::new();
        let mut chars = quoted.char_indices();
        while let Some((idx, c)) = chars.next() {
            match c {
                '\\' => {
                    if let Some((_, next)) = chars.next() {
                        key.push(next);
                    }
                }
                '"' => {
                    let rest = quoted[idx + 1..].trim_start().strip_prefix(':')?;
                    return Some((format!("{disabled}{key}"), rest));
                }
                _ => key.push(c),
            }
        }
        return None;
    }
    let colon = line.find(':')?;
    let key = line[..colon].trim();
    if key.is_empty() || key == "~" {
        return None;
    }
    Some((key.to_string(), &line[colon + 1..]))
}

fn find<'a>(blocks: &'a [(String, Block)], name: &str) -> Option<&'a Block> {
    blocks.iter().find(|(n, _)| n == name).map(|(_, b)| b)
}

/// The pairs of the dictionary block `name` (empty when absent).
fn dict(blocks: &[(String, Block)], name: &str) -> Vec<Pair> {
    match find(blocks, name) {
        Some(Block::Dict(pairs)) => pairs.clone(),
        _ => Vec::new(),
    }
}

fn text_of(blocks: &[(String, Block)], name: &str) -> Option<String> {
    match find(blocks, name) {
        Some(Block::Text(text)) => Some(text.clone()),
        _ => None,
    }
}

fn lookup(pairs: &[Pair], key: &str) -> Option<String> {
    pairs
        .iter()
        .find(|p| p.key == key && p.enabled)
        .map(|p| p.value.clone())
}

/// Pairs as Bruno's `[{name, value, enabled}]`.
fn pair_list(pairs: &[Pair]) -> Value {
    Value::Array(
        pairs
            .iter()
            .map(|p| json!({ "name": p.key, "value": p.value, "enabled": p.enabled }))
            .collect(),
    )
}

/// `@local: value` variables are local to the request in Bruno; Velvet has
/// no such scope, so they are read as plain variables.
fn var_list(pairs: &[Pair]) -> Value {
    Value::Array(
        pairs
            .iter()
            .map(|p| {
                let name = p.key.strip_prefix('@').unwrap_or(&p.key);
                json!({ "name": name, "value": p.value, "enabled": p.enabled })
            })
            .collect(),
    )
}

const METHODS: [&str; 9] = [
    "get", "post", "put", "delete", "patch", "options", "head", "connect", "trace",
];

/// A request `.bru` file as a Bruno export item.
fn request_item(blocks: &[(String, Block)], file_stem: &str, root: &Path) -> Value {
    let meta = dict(blocks, "meta");
    let name = lookup(&meta, "name").unwrap_or_else(|| file_stem.to_string());
    let kind = lookup(&meta, "type").unwrap_or_else(|| "http".to_string());

    let (method, http) = blocks
        .iter()
        .find_map(|(n, b)| match b {
            Block::Dict(pairs) if METHODS.contains(&n.as_str()) => Some((n.clone(), pairs.clone())),
            Block::Dict(pairs) if n == "http" => {
                Some((lookup(pairs, "method").unwrap_or_default(), pairs.clone()))
            }
            _ => None,
        })
        .unwrap_or_default();

    let mut params = Vec::new();
    for (block, kind) in [
        ("params:query", "query"),
        ("query", "query"),
        ("params:path", "path"),
    ] {
        for p in dict(blocks, block) {
            params.push(
                json!({ "name": p.key, "value": p.value, "enabled": p.enabled, "type": kind }),
            );
        }
    }

    let mut request = Map::new();
    request.insert("method".into(), json!(method.to_uppercase()));
    request.insert(
        "url".into(),
        json!(lookup(&http, "url").unwrap_or_default()),
    );
    request.insert("params".into(), Value::Array(params));
    request.insert("headers".into(), pair_list(&dict(blocks, "headers")));
    let auth_mode = lookup(&http, "auth").unwrap_or_else(|| "none".to_string());
    request.insert("auth".into(), auth(blocks, &auth_mode));
    let body_mode = lookup(&http, "body").unwrap_or_else(|| "none".to_string());
    request.insert("body".into(), body(blocks, &body_mode, root));
    request.insert(
        "vars".into(),
        json!({
            "req": var_list(&dict(blocks, "vars:pre-request")),
            "res": var_list(&dict(blocks, "vars:post-response")),
        }),
    );

    request.insert(
        "docs".into(),
        json!(text_of(blocks, "docs").unwrap_or_default()),
    );

    let mut item = json!({
        "type": match kind.as_str() {
            "http" => "http-request",
            "graphql" => "graphql-request",
            // gRPC and WebSocket requests, which the mapping skips.
            other => other,
        },
        "name": name,
        "request": request,
    });
    if let Some(seq) = lookup(&meta, "seq") {
        item["seq"] = json!(seq);
    }
    item
}

/// `collection.bru` or `folder.bru` as an export item's `root`. Their auth
/// mode is in an `auth { mode: ... }` block.
fn folder_root(blocks: &[(String, Block)]) -> Value {
    let auth = match lookup(&dict(blocks, "auth"), "mode") {
        Some(mode) => self::auth(blocks, &mode),
        None => Value::Null,
    };
    json!({
        "request": {
            "headers": pair_list(&dict(blocks, "headers")),
            "auth": auth,
            "vars": { "req": var_list(&dict(blocks, "vars:pre-request")) },
        },
        "docs": text_of(blocks, "docs").unwrap_or_default(),
    })
}

fn auth(blocks: &[(String, Block)], mode: &str) -> Value {
    let mut auth = json!({ "mode": mode });
    let get = |block: &str, key: &str| lookup(&dict(blocks, block), key).unwrap_or_default();
    match mode {
        "bearer" => auth["bearer"] = json!({ "token": get("auth:bearer", "token") }),
        "basic" => {
            auth["basic"] = json!({
                "username": get("auth:basic", "username"),
                "password": get("auth:basic", "password"),
            })
        }
        "apikey" => {
            auth["apikey"] = json!({
                "key": get("auth:apikey", "key"),
                "value": get("auth:apikey", "value"),
                "placement": get("auth:apikey", "placement"),
            })
        }
        "oauth2" => {
            let o = |key: &str| get("auth:oauth2", key);
            auth["oauth2"] = json!({
                "grantType": o("grant_type"),
                "accessTokenUrl": o("access_token_url"),
                "authorizationUrl": o("authorization_url"),
                "clientId": o("client_id"),
                "clientSecret": o("client_secret"),
                "scope": o("scope"),
                "credentialsPlacement": o("credentials_placement"),
            })
        }
        _ => {}
    }
    auth
}

fn body(blocks: &[(String, Block)], mode: &str, root: &Path) -> Value {
    let mut body = json!({ "mode": mode });
    for (block, key) in [
        ("body:json", "json"),
        ("body:text", "text"),
        ("body:xml", "xml"),
        ("body:sparql", "sparql"),
    ] {
        if let Some(text) = text_of(blocks, block) {
            body[key] = json!(text);
        }
    }
    // A bare `body { ... }` block is JSON in older files.
    if let Some(text) = text_of(blocks, "body") {
        body["json"] = json!(text);
    }
    body["graphql"] = json!({
        "query": text_of(blocks, "body:graphql").unwrap_or_default(),
        "variables": text_of(blocks, "body:graphql:vars").unwrap_or_default(),
    });
    body["formUrlEncoded"] = pair_list(&dict(blocks, "body:form-urlencoded"));
    body["multipartForm"] = Value::Array(
        dict(blocks, "body:multipart-form")
            .iter()
            .map(|p| {
                let value = strip_content_type(&p.value);
                match file_ref(value) {
                    Some(paths) => json!({
                        "name": p.key, "type": "file", "enabled": p.enabled,
                        "value": paths
                            .split('|')
                            .filter(|s| !s.is_empty())
                            .map(|s| resolve(root, s))
                            .collect::<Vec<_>>(),
                    }),
                    None => json!({
                        "name": p.key, "type": "text", "enabled": p.enabled, "value": value,
                    }),
                }
            })
            .collect(),
    );
    body["file"] = Value::Array(
        dict(blocks, "body:file")
            .iter()
            .filter_map(|p| {
                let path = file_ref(strip_content_type(&p.value))?;
                Some(json!({ "filePath": resolve(root, path), "selected": p.enabled }))
            })
            .collect(),
    );
    body
}

/// A file path from a `.bru` file. Bruno writes files inside the collection
/// relative to its folder; Velvet would read those from its own working
/// directory, so they are made absolute. Absolute paths are kept.
fn resolve(root: &Path, path: &str) -> String {
    let p = Path::new(path);
    if p.is_absolute() {
        path.to_string()
    } else {
        root.join(p).to_string_lossy().into_owned()
    }
}

/// A value without a trailing `@contentType(...)`.
fn strip_content_type(value: &str) -> &str {
    match value.rfind("@contentType(") {
        Some(i) if value.trim_end().ends_with(')') => value[..i].trim_end(),
        _ => value,
    }
}

/// The path inside `@file(...)`.
fn file_ref(value: &str) -> Option<&str> {
    value.trim().strip_prefix("@file(")?.strip_suffix(')')
}

/// An `environments/<name>.bru` file. Secret variables (`vars:secret`)
/// keep their values on the machine they were set on, so they import empty.
fn environment(name: &str, blocks: &[(String, Block)]) -> Value {
    let mut variables: Vec<Value> = dict(blocks, "vars")
        .iter()
        .map(|p| json!({ "name": p.key, "value": p.value, "enabled": p.enabled, "secret": false }))
        .collect();
    if let Some(Block::List(secrets)) = find(blocks, "vars:secret") {
        for s in secrets {
            variables
                .push(json!({ "name": s.key, "value": "", "enabled": s.enabled, "secret": true }));
        }
    }
    json!({ "name": name, "variables": variables })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AuthType, BodyType, CaptureSource, HttpMethod, RequestState};
    use std::path::PathBuf;

    const LOGIN: &str = r#"meta {
  name: Log in
  type: http
  seq: 2
}

post {
  url: {{baseUrl}}/login?remember=1
  body: json
  auth: none
}

params:query {
  remember: 1
  ~debug: true
}

headers {
  X-Trace: abc
  ~X-Off: 1
  "X-Colon:Key": v
}

body:json {
  {
    "user": "{{user}}",
    "nested": {
      "a": 1
    }
  }
}

vars:post-response {
  token: res.body.token
}

script:pre-request {
  bru.setVar("x", 1);
}

tests {
  test("ok", function() {
    expect(res.status).to.equal(200);
  });
}
"#;

    const GET_USER: &str = r#"meta {
  name: Get user
  type: http
  seq: 1
}

get {
  url: {{baseUrl}}/users/:id
  body: none
  auth: inherit
}

params:path {
  id: 7
}

docs {
  Returns one user.

  - `id`: the user's id
}
"#;

    const FOLDER: &str = r#"meta {
  name: Users & roles
  seq: 1
}

auth {
  mode: bearer
}

auth:bearer {
  token: {{userToken}}
}

docs {
  Users and their roles.
}
"#;

    const COLLECTION: &str = r#"headers {
  Accept: application/json
}

auth {
  mode: apikey
}

auth:apikey {
  key: X-API-Key
  value: {{apiKey}}
  placement: header
}

vars:pre-request {
  user: ada
}

docs {
  The **Shop** API.
}
"#;

    const ENV: &str = r#"vars {
  baseUrl: http://localhost:3000
  cert: '''
    line one
    line two
  '''
}
vars:secret [
  apiKey,
  ~unused
]
"#;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "velvet-bru-test-{}-{}",
            std::process::id(),
            fastrand::u64(..)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_collection() -> PathBuf {
        let dir = temp_dir();
        let write = |path: &str, text: &str| {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "bruno.json",
            r#"{"version":"1","name":"Shop","type":"collection"}"#,
        );
        write("collection.bru", COLLECTION);
        write("Log in.bru", LOGIN);
        write("users/folder.bru", FOLDER);
        write("users/Get user.bru", GET_USER);
        write("environments/Local.bru", ENV);
        write(".git/HEAD", "ref: refs/heads/main");
        dir
    }

    fn request_of(item: &CollectionItem) -> &RequestState {
        match item {
            CollectionItem::Request(_, r) => r,
            _ => panic!("expected a request"),
        }
    }

    #[test]
    fn parses_dictionaries_text_and_lists() {
        let blocks = parse_blocks(LOGIN);
        let names: Vec<_> = blocks.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "meta",
                "post",
                "params:query",
                "headers",
                "body:json",
                "vars:post-response",
                "script:pre-request",
                "tests"
            ]
        );
        let headers = dict(&blocks, "headers");
        assert_eq!(headers[1].key, "X-Off");
        assert!(!headers[1].enabled);
        assert_eq!(headers[2].key, "X-Colon:Key");
        let json = text_of(&blocks, "body:json").unwrap();
        assert!(json.starts_with("{\n  \"user\""), "{json}");
        assert!(json.ends_with("\n}"), "{json}");
        serde_json::from_str::<Value>(&json).unwrap();

        let env = parse_blocks(ENV);
        assert_eq!(
            lookup(&dict(&env, "vars"), "cert").unwrap(),
            "line one\nline two"
        );
        let Some(Block::List(secrets)) = find(&env, "vars:secret") else {
            panic!("no secret list");
        };
        assert_eq!(secrets.len(), 2);
        assert!(!secrets[1].enabled);
    }

    #[test]
    fn annotations_are_skipped_but_local_vars_kept() {
        let blocks = parse_blocks(
            "vars:pre-request {\n  @description('a: b')\n  user: ada\n  @description('''\n    c: d\n  ''')\n  @local: x\n}\n",
        );
        let vars = dict(&blocks, "vars:pre-request");
        let keys: Vec<_> = vars.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, vec!["user", "@local"]);
    }

    #[test]
    fn reads_a_collection_folder() {
        let dir = sample_collection();
        assert!(is_bruno_dir(&dir));
        let (collection, envs) = parse_bruno_dir(&dir).unwrap();
        std::fs::remove_dir_all(&dir).ok();

        let CollectionItem::Folder {
            name,
            items,
            variables,
            auth,
            ..
        } = &collection
        else {
            panic!("expected a folder");
        };
        assert_eq!(name, "Shop");
        let CollectionItem::Folder { description, .. } = &collection else {
            unreachable!()
        };
        assert_eq!(description, "The **Shop** API.");
        assert_eq!(auth.auth_type, AuthType::ApiKey);
        assert_eq!(auth.api_key_name, "X-API-Key");
        assert_eq!(variables[0].key, "user");

        // The folder has seq 1 and the request seq 2.
        assert_eq!(items.len(), 2, "environments and .git are not items");
        let CollectionItem::Folder {
            name: folder_name,
            items: folder_items,
            ..
        } = &items[0]
        else {
            panic!("expected the users folder first");
        };
        assert_eq!(folder_name, "Users & roles");
        let get = request_of(&folder_items[0]);
        assert_eq!(get.method, HttpMethod::GET);
        assert_eq!(get.url, "{{baseUrl}}/users/{id}");
        assert_eq!(get.path_params, vec![("id".to_string(), "7".to_string())]);
        assert_eq!(get.auth.auth_type, AuthType::Bearer);
        assert_eq!(get.auth.bearer_token, "{{userToken}}");
        assert_eq!(get.headers, vec![("Accept", "application/json")]);
        assert_eq!(
            get.description,
            "Returns one user.\n\n- `id`: the user's id"
        );
        let CollectionItem::Folder { description, .. } = &items[0] else {
            unreachable!()
        };
        assert_eq!(description, "Users and their roles.");

        let login = request_of(&items[1]);
        assert_eq!(login.name, "Log in");
        assert_eq!(login.method, HttpMethod::POST);
        assert_eq!(login.params[0], ("remember", "1"));
        assert!(!login.params[1].enabled);
        assert_eq!(login.body.body_type, BodyType::Raw);
        assert!(login.body.raw_content.contains("\"nested\""));
        assert_eq!(login.auth.auth_type, AuthType::None);
        assert!(login.headers.iter().any(|r| *r == ("X-Trace", "abc")));
        assert!(login.headers.iter().any(|r| r.key == "X-Off" && !r.enabled));
        assert_eq!(login.captures[0].source, CaptureSource::Body);
        assert_eq!(login.captures[0].path, "$.token");

        assert_eq!(envs.len(), 1);
        assert_eq!(envs[0].name, "Local");
        assert_eq!(envs[0].value_of("baseUrl"), Some("http://localhost:3000"));
        let api_key = envs[0]
            .variables
            .iter()
            .find(|v| v.key == "apiKey")
            .unwrap();
        assert!(api_key.secret);
        assert_eq!(api_key.initial_value, "");
    }

    #[test]
    fn file_paths_are_absolute_for_a_relative_folder() {
        let rel = PathBuf::from(format!("bru-rel-test-{}", fastrand::u64(..)));
        std::fs::create_dir_all(&rel).unwrap();
        std::fs::write(rel.join("bruno.json"), r#"{"name":"R"}"#).unwrap();
        std::fs::write(
            rel.join("up.bru"),
            "meta {\n  name: up\n}\n\nput {\n  url: http://x\n  body: file\n}\n\nbody:file {\n  file: @file(files/a.bin)\n}\n",
        )
        .unwrap();
        let parsed = parse_bruno_dir(&rel);
        std::fs::remove_dir_all(&rel).ok();
        let (collection, _) = parsed.unwrap();
        let CollectionItem::Folder { items, .. } = &collection else {
            panic!("expected a folder");
        };
        let path = &request_of(&items[0]).body.binary_file_path;
        assert!(Path::new(path).is_absolute(), "{path}");
        assert!(path.ends_with("a.bin"), "{path}");
    }

    #[test]
    fn a_folder_without_bruno_json_is_refused() {
        let dir = temp_dir();
        assert!(!is_bruno_dir(&dir));
        assert!(parse_bruno_dir(&dir).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn reads_forms_files_and_graphql() {
        let blocks = parse_blocks(
            r#"meta {
  name: Upload
  type: http
}

post {
  url: http://x/upload
  body: multipartForm
  auth: none
}

body:multipart-form {
  note: hello
  doc: @file(/tmp/a.pdf|files/b.pdf) @contentType(application/pdf)
}
"#,
        );
        let item = request_item(&blocks, "upload", Path::new("/c"));
        let form = &item["request"]["body"]["multipartForm"];
        assert_eq!(form[0]["type"], "text");
        assert_eq!(form[1]["type"], "file");
        assert_eq!(form[1]["value"][0], "/tmp/a.pdf");
        assert_eq!(
            form[1]["value"][1],
            Path::new("/c")
                .join("files/b.pdf")
                .to_string_lossy()
                .as_ref()
        );

        let gql = parse_blocks(
            "meta {\n  name: Me\n  type: graphql\n}\n\npost {\n  url: http://x/graphql\n  body: graphql\n}\n\nbody:graphql {\n  { me { id } }\n}\n\nbody:graphql:vars {\n  {\"a\": 1}\n}\n",
        );
        let item = request_item(&gql, "me", Path::new("/c"));
        assert_eq!(item["type"], "graphql-request");
        assert_eq!(item["request"]["body"]["graphql"]["query"], "{ me { id } }");
        assert_eq!(
            item["request"]["body"]["graphql"]["variables"],
            "{\"a\": 1}"
        );
    }
}
