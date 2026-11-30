use serde_json::Value;

/// Parses `content` as JSON, falling back to YAML when it isn't valid JSON.
///
/// All of our import formats (OpenAPI, Postman, Insomnia) are commonly
/// exported as either JSON or YAML, so every importer should accept both.
/// JSON is tried first since it's stricter and the more common export
/// format; the reported error is the JSON parse error, since that's the
/// more informative one for someone who intended to paste/import JSON.
pub fn parse_json_or_yaml(content: &str) -> Result<Value, String> {
    match serde_json::from_str(content) {
        Ok(value) => Ok(value),
        Err(json_err) => {
            serde_norway::from_str(content).map_err(|_| format!("Failed to parse JSON: {}", json_err))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parses_plain_json() {
        let v = parse_json_or_yaml(r#"{"a": 1}"#).unwrap();
        assert_eq!(v["a"], 1);
    }

    #[test]
    fn test_falls_back_to_yaml() {
        let v = parse_json_or_yaml("a: 1\nb:\n  - x\n  - y\n").unwrap();
        assert_eq!(v["a"], 1);
        assert_eq!(v["b"][0], "x");
        assert_eq!(v["b"][1], "y");
    }

    #[test]
    fn test_reports_json_error_when_neither_parses() {
        let err = parse_json_or_yaml("not: valid: yaml: or: json: :::").unwrap_err();
        assert!(err.starts_with("Failed to parse JSON:"));
    }
}
