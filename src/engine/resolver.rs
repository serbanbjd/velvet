use crate::engine::models::Environment;

pub fn resolve_variables(text: &str, active_env: Option<&Environment>) -> String {
    static RE: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"\{\{([^}]+)}}").unwrap());
    RE.replace_all(text, |caps: &regex::Captures| {
        let var_name = &caps[1];
        if let Some(env) = active_env {
            if let Some(val) = env.variables.get(var_name) {
                return val.clone();
            }
        }
        // Fallback for demonstration if no env is active or var not found
        match var_name {
            "base_url" => "https://httpbin.org",
            "host" => "httpbin.org",
            _ => "unknown_var",
        }
        .to_string()
    })
    .to_string()
}
