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
