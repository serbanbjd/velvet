//! "Set variable from response": reads values out of a response with a
//! JSON path or a header name and stores them as variables, so a token or
//! id returned by one request can be sent by the next.

use crate::models::{
    AppData, CaptureResult, CaptureSource, EnvVariable, ResponseCapture, ResponseData,
};
use crate::variables::{lookup, variables_of_mut, VarSource};
use serde_json::Value;

/// Follows a JSON path such as `$.data.items[0].id`, `data.token`,
/// `[2].name` or `$["odd key"]`. The leading `$` is optional; `$` alone is
/// the whole document.
pub fn json_path<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    let path = path.trim();
    let mut rest = path.strip_prefix('$').unwrap_or(path);
    let mut current = root;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('[') {
            let close = after.find(']')?;
            let inside = after[..close].trim();
            current = if let Some(key) = quoted(inside) {
                current.get(key)?
            } else {
                current.get(inside.parse::<usize>().ok()?)?
            };
            rest = &after[close + 1..];
        } else {
            let after = rest.strip_prefix('.').unwrap_or(rest);
            let end = after.find(['.', '[']).unwrap_or(after.len());
            let key = &after[..end];
            if key.is_empty() {
                return None;
            }
            current = current.get(key)?;
            rest = &after[end..];
        }
    }
    Some(current)
}

fn quoted(s: &str) -> Option<&str> {
    ['"', '\'']
        .iter()
        .find_map(|q| s.strip_prefix(*q)?.strip_suffix(*q))
}

/// A JSON value as a variable value: strings without quotes, anything else
/// as compact JSON.
fn value_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Runs the enabled captures that name a variable against `response`.
/// Error responses (no status) capture nothing.
pub fn run_captures(captures: &[ResponseCapture], response: &ResponseData) -> Vec<CaptureResult> {
    if response.status == 0 {
        return Vec::new();
    }
    let mut body: Option<Option<Value>> = None;
    captures
        .iter()
        .filter(|c| c.enabled && !c.variable.trim().is_empty())
        .map(|c| {
            let value = match c.source {
                CaptureSource::Body => {
                    let json =
                        body.get_or_insert_with(|| serde_json::from_str(&response.body).ok());
                    match json {
                        None => Err("The response isn't JSON".to_string()),
                        Some(json) => json_path(json, &c.path)
                            .map(value_text)
                            .ok_or_else(|| format!("Nothing at {}", c.path.trim())),
                    }
                }
                CaptureSource::Header => {
                    let name = c.path.trim();
                    response
                        .headers
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(name))
                        .map(|(_, v)| v.clone())
                        .ok_or_else(|| format!("No {name} header"))
                }
            };
            CaptureResult {
                variable: c.variable.trim().to_string(),
                value: value.and_then(check_storable),
            }
        })
        .collect()
}

/// Refuses values that can't be stored as they are. Variable values are
/// themselves resolved, so a value containing `{{` would let the server
/// pull the user's other variables (secrets included) into a later request.
/// An empty current value falls back to the initial one, so storing "" would
/// silently send the old value.
fn check_storable(value: String) -> Result<String, String> {
    if value.contains("{{") {
        Err("Not stored: the value contains {{, which would be read as a variable".to_string())
    } else if value.is_empty() {
        Err("Not stored: the value is empty".to_string())
    } else {
        Ok(value)
    }
}

/// Stores a captured value as the current value of the variable `name`
/// where the request sees it (active environment first, then its
/// collection). A new variable goes to the active environment, or to the
/// request's collection when no environment is active. Returns false when
/// there is nowhere to put it.
pub fn store_captured(app: &mut AppData, at: Option<&[usize]>, name: &str, value: &str) -> bool {
    // `.env` values are read only: a capture into one of those names goes
    // where a new variable would.
    let source = lookup(app, at, name)
        .map(|info| info.source)
        .filter(|source| !matches!(source, VarSource::DotEnv(_)))
        .or_else(|| {
            app.environments
                .iter()
                .position(|e| e.is_active)
                .map(VarSource::Environment)
        })
        .or_else(|| {
            at.and_then(|at| at.first())
                .map(|&i| VarSource::Collection(vec![i]))
        });
    let Some(vars) = source.and_then(|s| variables_of_mut(app, &s)) else {
        return false;
    };
    match vars.iter_mut().rev().find(|v| v.enabled && v.key == name) {
        Some(var) => var.current_value = value.to_string(),
        None => vars.push(EnvVariable {
            current_value: value.to_string(),
            ..EnvVariable::new(name, "")
        }),
    }
    true
}

/// Runs a request's captures and stores the values it found. Returns what
/// each capture did; a value with nowhere to go becomes an error.
pub fn apply_captures(
    app: &mut AppData,
    at: Option<&[usize]>,
    captures: &[ResponseCapture],
    response: &ResponseData,
) -> Vec<CaptureResult> {
    let mut results = run_captures(captures, response);
    for result in &mut results {
        if let Ok(value) = &result.value {
            if !store_captured(app, at, &result.variable, value) {
                result.value = Err("No active environment to store it in".to_string());
            }
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{CollectionItem, Environment};
    use serde_json::json;

    fn capture(variable: &str, source: CaptureSource, path: &str) -> ResponseCapture {
        ResponseCapture {
            variable: variable.into(),
            source,
            path: path.into(),
            enabled: true,
        }
    }

    fn response(body: &str) -> ResponseData {
        ResponseData {
            status: 200,
            body: body.into(),
            headers: vec![("x-request-id".to_string(), "abc".to_string())],
            ..ResponseData::default()
        }
    }

    #[test]
    fn json_path_follows_keys_indexes_and_quoted_keys() {
        let doc = json!({"data": {"items": [{"id": 7}, {"id": 8}], "odd key": true}});
        assert_eq!(json_path(&doc, "$.data.items[1].id"), Some(&json!(8)));
        assert_eq!(json_path(&doc, "data.items[0].id"), Some(&json!(7)));
        assert_eq!(json_path(&doc, "$.data[\"odd key\"]"), Some(&json!(true)));
        assert_eq!(json_path(&doc, "$"), Some(&doc));
        assert_eq!(json_path(&json!([{"a": 1}]), "[0].a"), Some(&json!(1)));
        assert_eq!(json_path(&doc, "$.data.missing"), None);
        assert_eq!(json_path(&doc, "$.data.items[9]"), None);
        assert_eq!(json_path(&doc, "$..id"), None);
    }

    #[test]
    fn run_captures_reads_body_and_headers() {
        let captures = vec![
            capture("token", CaptureSource::Body, "$.auth.token"),
            capture("user", CaptureSource::Body, "$.auth.user"),
            capture("rid", CaptureSource::Header, "X-Request-Id"),
            capture("nope", CaptureSource::Body, "$.missing"),
            ResponseCapture {
                enabled: false,
                ..capture("off", CaptureSource::Body, "$")
            },
        ];
        let res = response(r#"{"auth": {"token": "t1", "user": {"id": 3}}}"#);
        let results = run_captures(&captures, &res);
        let values: Vec<_> = results
            .iter()
            .map(|r| (r.variable.as_str(), r.value.clone()))
            .collect();
        assert_eq!(
            values,
            vec![
                ("token", Ok("t1".to_string())),
                ("user", Ok(r#"{"id":3}"#.to_string())),
                ("rid", Ok("abc".to_string())),
                ("nope", Err("Nothing at $.missing".to_string())),
            ]
        );
        assert_eq!(
            run_captures(&captures[..1], &response("<html>"))[0].value,
            Err("The response isn't JSON".to_string())
        );
        assert!(run_captures(&captures, &ResponseData::default()).is_empty());
    }

    #[test]
    fn a_capture_into_a_dotenv_name_goes_to_the_environment() {
        let dir = std::env::temp_dir().join(format!("velvet-capture-{}", fastrand::u64(..)));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".env"), "TOKEN=old\n").unwrap();
        let mut env = Environment::new("dev");
        env.is_active = true;
        let mut app = AppData {
            environments: vec![env],
            collections: vec![crate::models::CollectionItem::Folder {
                name: "API".into(),
                items: Vec::new(),
                source_url: None,
                variables: Vec::new(),
                auth: Default::default(),
                path: Some(dir.to_string_lossy().into_owned()),
                scripts: Default::default(),
                headers: Vec::new(),
                description: String::new(),
            }],
            ..AppData::default()
        };
        assert!(store_captured(
            &mut app,
            Some(&[0]),
            "process.env.TOKEN",
            "new"
        ));
        assert_eq!(
            app.environments[0].value_of("process.env.TOKEN"),
            Some("new")
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn values_with_variables_or_nothing_in_them_are_not_stored() {
        let mut env = Environment::new("dev");
        env.is_active = true;
        env.variables.push(EnvVariable::new("user_id", "1"));
        env.variables.push(EnvVariable::new("cursor", "start"));
        let mut app = AppData {
            environments: vec![env],
            ..AppData::default()
        };
        let captures = vec![
            capture("user_id", CaptureSource::Body, "id"),
            capture("cursor", CaptureSource::Body, "next"),
        ];
        let results = apply_captures(
            &mut app,
            None,
            &captures,
            &response(r#"{"id":"{{prod_api_key}}","next":""}"#),
        );
        assert!(results.iter().all(|r| r.value.is_err()), "{results:?}");
        let vars = &app.environments[0].variables;
        assert_eq!(vars[0].current_value, "");
        assert_eq!(vars[1].current_value, "");
    }

    #[test]
    fn apply_captures_updates_existing_variables_and_adds_new_ones() {
        let mut env = Environment::new("dev");
        env.is_active = true;
        env.variables.push(EnvVariable::new("token", "initial"));
        let mut app = AppData {
            environments: vec![env],
            ..AppData::default()
        };
        let captures = vec![
            capture("token", CaptureSource::Body, "token"),
            capture("id", CaptureSource::Body, "id"),
        ];
        apply_captures(
            &mut app,
            None,
            &captures,
            &response(r#"{"token":"t2","id":5}"#),
        );
        let vars = &app.environments[0].variables;
        assert_eq!(vars[0].initial_value, "initial");
        assert_eq!(vars[0].current_value, "t2");
        assert_eq!(vars[1].key, "id");
        assert_eq!(vars[1].effective_value(), "5");
    }

    #[test]
    fn apply_captures_uses_the_collection_without_an_environment() {
        let mut app = AppData {
            collections: vec![CollectionItem::Folder {
                name: "Shop".into(),
                items: Vec::new(),
                source_url: None,
                variables: Vec::new(),
                auth: Default::default(),
                path: None,
                scripts: Default::default(),
                headers: Vec::new(),
                description: String::new(),
            }],
            ..AppData::default()
        };
        let captures = vec![capture("token", CaptureSource::Body, "token")];
        let results = apply_captures(
            &mut app,
            Some(&[0]),
            &captures,
            &response(r#"{"token":"x"}"#),
        );
        assert_eq!(results[0].value, Ok("x".to_string()));
        match &app.collections[0] {
            CollectionItem::Folder { variables, .. } => {
                assert_eq!(variables[0].effective_value(), "x")
            }
            _ => unreachable!(),
        }

        let results = apply_captures(&mut app, None, &captures, &response(r#"{"token":"y"}"#));
        assert_eq!(
            results[0].value,
            Err("No active environment to store it in".to_string())
        );
    }
}
