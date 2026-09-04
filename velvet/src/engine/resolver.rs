use crate::engine::models::Environment;

pub fn resolve_variables(text: &str, active_env: Option<&Environment>) -> Result<String, Vec<String>> {
    static RE: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"\{\{([^}]+)}}").unwrap());
    let mut missing_vars = Vec::new();
    let resolved = RE.replace_all(text, |caps: &regex::Captures| {
        let var_name = &caps[1];
        if let Some(env) = active_env {
            if let Some(val) = env.variables.get(var_name) {
                return val.clone();
            }
        }
        // Fallback for demonstration if no env is active or var not found
        match var_name {
            "base_url" => return "https://httpbin.org".to_string(),
            "host" => return "httpbin.org".to_string(),
            _ => {}
        }
        
        missing_vars.push(var_name.to_string());
        caps[0].to_string()
    })
    .to_string();

    if !missing_vars.is_empty() {
        return Err(missing_vars);
    }
    Ok(resolved)
}

/// Scans a URL for `{name}` path-parameter tokens, returning each token's
/// byte span (start, end) and name. `{{name}}` env-var blocks (see
/// `resolve_variables`) are skipped entirely so the two syntaxes never
/// collide.
fn scan_path_param_tokens(url: &str) -> Vec<(usize, usize, String)> {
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
pub fn resolve_path_params(url: &str, path_params: &[(String, String)]) -> Result<String, Vec<String>> {
    let tokens = scan_path_param_tokens(url);
    if tokens.is_empty() {
        return Ok(url.to_string());
    }

    let mut missing = Vec::new();
    let mut result = String::with_capacity(url.len());
    let mut last_end = 0;
    for (start, end, name) in &tokens {
        let value = path_params.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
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
