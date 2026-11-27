//! Environment export / import in the Postman environment format, which
//! Postman, Insomnia, Bruno and Hoppscotch can all read and write.

use crate::engine::format::parse_json_or_yaml;
use crate::engine::models::{EnvVariable, Environment};
use serde_json::{json, Value};

/// Serialises `env` as a Postman environment. Only initial values are
/// written: current values are local to this machine, as in Postman.
pub fn export_environment(env: &Environment) -> String {
    let values: Vec<Value> = env
        .variables
        .iter()
        .map(|v| {
            let mut entry = json!({
                "key": v.key,
                "value": v.initial_value,
                "type": if v.secret { "secret" } else { "default" },
                "enabled": v.enabled,
            });
            if !v.description.is_empty() {
                entry["description"] = json!(v.description);
            }
            entry
        })
        .collect();
    let doc = json!({
        "name": env.name,
        "values": values,
        "_postman_variable_scope": "environment",
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

/// Parses a Postman environment (`{name, values: [...]}`), or a flat
/// `{key: value}` object as a fallback, into an inactive environment.
pub fn import_environment(content: &str, fallback_name: &str) -> Result<Environment, String> {
    let doc = parse_json_or_yaml(content).map_err(|e| format!("Not valid JSON or YAML: {}", e))?;
    let name = doc["name"]
        .as_str()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or(fallback_name)
        .to_string();

    if let Some(values) = doc["values"].as_array() {
        let mut env = Environment::new(name);
        for entry in values {
            let Some(key) = entry["key"].as_str() else {
                continue;
            };
            env.variables.push(EnvVariable {
                key: key.to_string(),
                initial_value: scalar_to_string(&entry["value"]),
                enabled: entry["enabled"].as_bool().unwrap_or(true),
                secret: entry["type"].as_str() == Some("secret"),
                description: entry["description"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                ..EnvVariable::default()
            });
        }
        return Ok(env);
    }

    match doc.as_object() {
        Some(obj) if !obj.is_empty() => {
            let mut env = Environment::new(fallback_name);
            env.variables = obj
                .iter()
                .filter(|(_, v)| !v.is_object() && !v.is_array())
                .map(|(k, v)| EnvVariable::new(k.clone(), scalar_to_string(v)))
                .collect();
            Ok(env)
        }
        _ => Err(
            "This file doesn't look like an environment: expected a Postman environment export."
                .to_string(),
        ),
    }
}

fn scalar_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_then_import_roundtrips_and_drops_current_values() {
        let mut env = Environment::new("Production");
        let mut token = EnvVariable::new("token", "shared");
        token.current_value = "local-only".to_string();
        token.secret = true;
        token.description = "API token".to_string();
        let mut off = EnvVariable::new("debug", "1");
        off.enabled = false;
        env.variables = vec![
            EnvVariable::new("base_url", "https://api.example.com"),
            token,
            off,
        ];

        let exported = export_environment(&env);
        assert!(!exported.contains("local-only"));

        let imported = import_environment(&exported, "Fallback").unwrap();
        assert_eq!(imported.name, "Production");
        assert_eq!(imported.variables.len(), 3);
        assert_eq!(imported.variables[0].key, "base_url");
        assert!(imported.variables[1].secret);
        assert_eq!(imported.variables[1].initial_value, "shared");
        assert_eq!(imported.variables[1].current_value, "");
        assert_eq!(imported.variables[1].description, "API token");
        assert!(!imported.variables[2].enabled);
    }

    #[test]
    fn import_accepts_flat_object() {
        let env = import_environment(r#"{"host": "example.com", "port": 8080}"#, "local").unwrap();
        assert_eq!(env.name, "local");
        assert_eq!(env.value_of("port"), Some("8080"));
    }

    #[test]
    fn import_rejects_non_environment() {
        assert!(import_environment("[1, 2]", "x").is_err());
    }
}
