use crate::models::Environment;

/// How deep a variable may reference other variables before resolution
/// gives up; also what stops `a = {{b}}`, `b = {{a}}` from looping forever.
const MAX_VARIABLE_DEPTH: usize = 8;

/// Interpolates `{{name}}` with the active environment's enabled variables.
/// A variable's value may itself contain `{{other}}` references, which are
/// resolved too. Returns the names of any variables that are undefined (or
/// nested too deeply / cyclic) instead of sending a half-resolved string.
pub fn resolve_variables(
    text: &str,
    active_env: Option<&Environment>,
) -> Result<String, Vec<String>> {
    let mut missing_vars = Vec::new();
    let resolved = resolve_with_depth(text, active_env, 0, &mut missing_vars);
    if !missing_vars.is_empty() {
        return Err(missing_vars);
    }
    Ok(resolved)
}

fn resolve_with_depth(
    text: &str,
    active_env: Option<&Environment>,
    depth: usize,
    missing_vars: &mut Vec<String>,
) -> String {
    static RE: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r"\{\{([^}]+)}}").unwrap());
    RE.replace_all(text, |caps: &regex::Captures| {
        let var_name = caps[1].trim();
        if let Some(value) = dynamic_value(var_name) {
            return value;
        }
        match active_env.and_then(|env| env.value_of(var_name)) {
            Some(value) if depth < MAX_VARIABLE_DEPTH => {
                resolve_with_depth(value, active_env, depth + 1, missing_vars)
            }
            _ => {
                if !missing_vars.iter().any(|m| m == var_name) {
                    missing_vars.push(var_name.to_string());
                }
                caps[0].to_string()
            }
        }
    })
    .to_string()
}

/// Built-in `{{$name}}` variables, with a short description for the UI.
/// Each occurrence gets a fresh value, every time a request is sent.
pub const DYNAMIC_VARIABLES: &[(&str, &str)] = &[
    ("$guid", "A random UUID (v4)"),
    ("$uuid", "A random UUID (v4)"),
    ("$timestamp", "Unix time in seconds"),
    ("$timestampMs", "Unix time in milliseconds"),
    ("$isoTimestamp", "The current UTC time in ISO 8601"),
    ("$randomInt", "A random integer from 0 to 1000"),
];

/// Whether `name` is one of the built-in [`DYNAMIC_VARIABLES`].
pub fn is_dynamic_variable(name: &str) -> bool {
    DYNAMIC_VARIABLES.iter().any(|(n, _)| *n == name)
}

/// The description of a built-in variable, for the UI.
pub fn dynamic_description(name: &str) -> Option<&'static str> {
    DYNAMIC_VARIABLES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, d)| *d)
}

/// A fresh value for a built-in variable, or `None` for any other name.
pub fn dynamic_value(name: &str) -> Option<String> {
    let since_epoch = || {
        web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .unwrap_or_default()
    };
    Some(match name {
        "$guid" | "$uuid" => random_uuid(),
        "$timestamp" => since_epoch().as_secs().to_string(),
        "$timestampMs" => since_epoch().as_millis().to_string(),
        "$isoTimestamp" => iso_timestamp(since_epoch().as_millis() as i64),
        "$randomInt" => fastrand::u32(0..=1000).to_string(),
        _ => return None,
    })
}

/// A version 4 UUID from 122 random bits.
fn random_uuid() -> String {
    let mut n = fastrand::u128(..);
    n = (n & !(0xF << 76)) | (0x4 << 76); // version 4
    n = (n & !(0x3 << 62)) | (0x2 << 62); // RFC 4122 variant
    let hex = format!("{n:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// Formats Unix milliseconds as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
fn iso_timestamp(millis: i64) -> String {
    let secs = millis.div_euclid(1000);
    let ms = millis.rem_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{ms:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Scans a URL for `{name}` path-parameter tokens, returning each token's
/// byte span (start, end) and name. `{{name}}` env-var blocks (see
/// `resolve_variables`) are skipped entirely so the two syntaxes never
/// collide.
pub(crate) fn scan_path_param_tokens(url: &str) -> Vec<(usize, usize, String)> {
    let bytes = url.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                // Double-brace env var block; skip past its closing "}}".
                match url[i..].find("}}") {
                    Some(rel_end) => {
                        i += rel_end + 2;
                        continue;
                    }
                    None => break,
                }
            }
            match url[i + 1..].find('}') {
                Some(rel_close) => {
                    let close = i + 1 + rel_close;
                    let name = &url[i + 1..close];
                    if !name.is_empty() {
                        tokens.push((i, close + 1, name.to_string()));
                    }
                    i = close + 1;
                    continue;
                }
                None => break,
            }
        }
        i += 1;
    }
    tokens
}

/// Returns the distinct `{name}` path-parameter names found in `url`, in
/// first-seen order.
pub fn extract_path_param_names(url: &str) -> Vec<String> {
    let mut names = Vec::new();
    for (_, _, name) in scan_path_param_tokens(url) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Substitutes each `{name}` token in `url` with its value from
/// `path_params`. Returns the names of any tokens whose value is missing or
/// empty rather than silently sending an unresolved URL.
pub fn resolve_path_params(
    url: &str,
    path_params: &[(String, String)],
) -> Result<String, Vec<String>> {
    let tokens = scan_path_param_tokens(url);
    if tokens.is_empty() {
        return Ok(url.to_string());
    }

    let mut missing = Vec::new();
    let mut result = String::with_capacity(url.len());
    let mut last_end = 0;
    for (start, end, name) in &tokens {
        let value = path_params
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str());
        match value {
            Some(v) if !v.is_empty() => {
                result.push_str(&url[last_end..*start]);
                result.push_str(v);
                last_end = *end;
            }
            _ => {
                if !missing.contains(name) {
                    missing.push(name.clone());
                }
            }
        }
    }

    if !missing.is_empty() {
        return Err(missing);
    }
    result.push_str(&url[last_end..]);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::EnvVariable;

    fn env(vars: &[(&str, &str)]) -> Environment {
        let mut env = Environment::new("test");
        env.variables = vars.iter().map(|(k, v)| EnvVariable::new(*k, *v)).collect();
        env
    }

    #[test]
    fn resolve_variables_errors_on_undefined_base_url_instead_of_falling_back() {
        assert_eq!(
            resolve_variables("{{base_url}}/x", None),
            Err(vec!["base_url".to_string()])
        );
    }

    #[test]
    fn resolve_variables_resolves_nested_references() {
        let env = env(&[
            ("scheme", "https"),
            ("host", "api.example.com"),
            ("base_url", "{{scheme}}://{{host}}"),
        ]);
        assert_eq!(
            resolve_variables("{{base_url}}/v1", Some(&env)),
            Ok("https://api.example.com/v1".to_string())
        );
    }

    #[test]
    fn resolve_variables_reports_cycles_as_missing() {
        let env = env(&[("a", "{{b}}"), ("b", "{{a}}")]);
        assert!(resolve_variables("{{a}}", Some(&env)).is_err());
    }

    #[test]
    fn resolve_variables_prefers_current_value_and_skips_disabled() {
        let mut env = env(&[("token", "initial"), ("off", "x")]);
        env.variables[0].current_value = "local".to_string();
        env.variables[1].enabled = false;
        assert_eq!(
            resolve_variables("{{token}}", Some(&env)),
            Ok("local".to_string())
        );
        assert_eq!(
            resolve_variables("{{off}}", Some(&env)),
            Err(vec!["off".to_string()])
        );
    }

    #[test]
    fn dynamic_variables_get_fresh_values_without_an_environment() {
        let out = resolve_variables("{{$guid}}|{{ $guid }}|{{$randomInt}}", None).unwrap();
        let parts: Vec<&str> = out.split('|').collect();
        assert_eq!(parts[0].len(), 36);
        assert_eq!(&parts[0][14..15], "4");
        assert!("89ab".contains(&parts[0][19..20]));
        assert_ne!(parts[0], parts[1]);
        assert!(parts[2].parse::<u32>().unwrap() <= 1000);
        assert!(resolve_variables("{{$timestamp}}", None)
            .unwrap()
            .parse::<u64>()
            .is_ok());
        assert_eq!(
            resolve_variables("{{$nope}}", None),
            Err(vec!["$nope".to_string()])
        );
    }

    #[test]
    fn dynamic_variables_work_inside_environment_values() {
        let env = env(&[("request_id", "req-{{$uuid}}")]);
        let out = resolve_variables("{{request_id}}", Some(&env)).unwrap();
        assert!(out.starts_with("req-") && out.len() == 40);
    }

    #[test]
    fn iso_timestamp_formats_utc() {
        assert_eq!(iso_timestamp(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_timestamp(1_709_251_199_123), "2024-02-29T23:59:59.123Z");
    }

    #[test]
    fn extract_path_param_names_finds_single_brace_token() {
        let names = extract_path_param_names("https://api.com/v1/case/{case_type}");
        assert_eq!(names, vec!["case_type".to_string()]);
    }

    #[test]
    fn extract_path_param_names_ignores_double_brace_env_vars() {
        let names = extract_path_param_names("https://{{base_url}}/v1/case/{case_type}");
        assert_eq!(names, vec!["case_type".to_string()]);
    }

    #[test]
    fn extract_path_param_names_dedupes_and_preserves_order() {
        let names = extract_path_param_names("/{a}/{b}/{a}");
        assert_eq!(names, vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn extract_path_param_names_empty_when_none_present() {
        let names = extract_path_param_names("https://api.com/v1/case");
        assert!(names.is_empty());
    }

    #[test]
    fn resolve_path_params_substitutes_known_values() {
        let path_params = vec![("case_type".to_string(), "CIV-123".to_string())];
        let result = resolve_path_params("https://api.com/v1/case/{case_type}", &path_params);
        assert_eq!(result, Ok("https://api.com/v1/case/CIV-123".to_string()));
    }

    #[test]
    fn resolve_path_params_errors_on_missing_value() {
        let result = resolve_path_params("https://api.com/v1/case/{case_type}", &[]);
        assert_eq!(result, Err(vec!["case_type".to_string()]));
    }

    #[test]
    fn resolve_path_params_errors_on_empty_value() {
        let path_params = vec![("case_type".to_string(), String::new())];
        let result = resolve_path_params("https://api.com/v1/case/{case_type}", &path_params);
        assert_eq!(result, Err(vec!["case_type".to_string()]));
    }

    #[test]
    fn resolve_path_params_leaves_env_var_braces_untouched() {
        let path_params = vec![("case_type".to_string(), "CIV-123".to_string())];
        let result = resolve_path_params("https://{{base_url}}/case/{case_type}", &path_params);
        assert_eq!(result, Ok("https://{{base_url}}/case/CIV-123".to_string()));
    }

    #[test]
    fn resolve_path_params_is_noop_when_url_has_no_tokens() {
        let result = resolve_path_params("https://api.com/v1/case", &[]);
        assert_eq!(result, Ok("https://api.com/v1/case".to_string()));
    }
}
