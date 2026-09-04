use crate::engine::models::{RequestState, ResponseData, Environment, HttpMethod, AuthType, BodyType, split_url};
use crate::engine::resolver::{resolve_variables, resolve_path_params};

fn error_response(body: String) -> ResponseData {
    ResponseData {
        status: 0,
        status_text: "Error".to_string(),
        body,
        time_ms: 0,
        size_bytes: 0,
    }
}

/// Resolves `url` to the final address to send the request to: substitutes
/// `{name}` path-param tokens first, then `{{name}}` environment variables,
/// then validates the result is non-empty and has a protocol. Kept
/// synchronous and side-effect-free so it's unit testable without an async
/// runtime.
fn resolve_request_url(
    url: &str,
    path_params: &[(String, String)],
    active_env: Option<&Environment>,
) -> Result<String, ResponseData> {
    let path_resolved = resolve_path_params(url, path_params).map_err(|missing| {
        error_response(format!(
            "Request failed: the following path parameters are not defined: {}",
            missing.join(", ")
        ))
    })?;

    let resolved_url = resolve_variables(&path_resolved, active_env).map_err(|missing| {
        error_response(format!(
            "Request failed: the following variables are not defined: {}",
            missing.join(", ")
        ))
    })?;

    if resolved_url.trim().is_empty() {
        return Err(error_response("Request failed: URL is empty".to_string()));
    }

    if !resolved_url.contains("://") {
        return Err(error_response(format!(
            "Request failed: Invalid URL '{}' - missing protocol (e.g., http:// or https://)",
            resolved_url
        )));
    }

    Ok(resolved_url)
}

pub async fn send_request(client: reqwest::Client, req: RequestState, active_env: Option<Environment>) -> ResponseData {
    let resolved_url = match resolve_request_url(&req.url, &req.path_params, active_env.as_ref()) {
        Ok(url) => url,
        Err(response) => return response,
    };

    let method = match req.method {
        HttpMethod::GET => reqwest::Method::GET,
        HttpMethod::POST => reqwest::Method::POST,
        HttpMethod::PUT => reqwest::Method::PUT,
        HttpMethod::DELETE => reqwest::Method::DELETE,
        HttpMethod::PATCH => reqwest::Method::PATCH,
    };

    // Strip the query string from the URL; params are the source of truth.
    // For backward compat, merge: req.params non-empty value wins, URL query fills in empty values,
    // and URL-only params are appended so old saved requests keep working.
    let (base_url, url_params) = split_url(&resolved_url);
    let mut request_builder = client.request(method, &base_url);

    let mut query_params: Vec<(String, String)> = Vec::new();
    let mut seen_keys: Vec<String> = Vec::new();

    for (k, v) in &req.params {
        if k.is_empty() {
            continue;
        }
        let resolved_k = match resolve_variables(k, active_env.as_ref()) {
            Ok(val) => val,
            Err(missing) => {
                return ResponseData {
                    status: 0,
                    status_text: "Error".to_string(),
                    body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                    time_ms: 0,
                    size_bytes: 0,
                };
            }
        };
        // When params tab has an empty value, fall back to the value in the URL query string.
        let effective_v = if v.is_empty() {
            url_params.iter().find(|(uk, _)| uk == k).map(|(_, uv)| uv.as_str()).unwrap_or("").to_string()
        } else {
            v.clone()
        };
        let resolved_v = match resolve_variables(&effective_v, active_env.as_ref()) {
            Ok(val) => val,
            Err(missing) => {
                return ResponseData {
                    status: 0,
                    status_text: "Error".to_string(),
                    body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                    time_ms: 0,
                    size_bytes: 0,
                };
            }
        };
        seen_keys.push(resolved_k.clone());
        query_params.push((resolved_k, resolved_v));
    }

    // Include URL-only params not already handled via req.params (backward compat for old saves).
    for (k, v) in &url_params {
        if k.is_empty() || seen_keys.iter().any(|sk| sk == k) {
            continue;
        }
        let resolved_k = match resolve_variables(k, active_env.as_ref()) {
            Ok(val) => val,
            Err(missing) => {
                return ResponseData {
                    status: 0,
                    status_text: "Error".to_string(),
                    body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                    time_ms: 0,
                    size_bytes: 0,
                };
            }
        };
        let resolved_v = match resolve_variables(v, active_env.as_ref()) {
            Ok(val) => val,
            Err(missing) => {
                return ResponseData {
                    status: 0,
                    status_text: "Error".to_string(),
                    body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                    time_ms: 0,
                    size_bytes: 0,
                };
            }
        };
        query_params.push((resolved_k, resolved_v));
    }

    if !query_params.is_empty() {
        request_builder = request_builder.query(&query_params);
    }

    for (k, v) in &req.headers {
        if (req.body.body_type == BodyType::Multipart || req.body.body_type == BodyType::UrlEncoded) 
            && k.to_lowercase() == "content-type" 
        {
            continue;
        }

        // Skip common authentication headers if a dedicated Auth type is active to avoid conflicts
        if req.auth.auth_type != AuthType::None {
            let k_lower = k.to_lowercase();
            if k_lower == "authorization" || k_lower == "authentication" {
                continue;
            }
        }

        let resolved_k = match resolve_variables(k, active_env.as_ref()) {
            Ok(val) => val,
            Err(missing) => {
                return ResponseData {
                    status: 0,
                    status_text: "Error".to_string(),
                    body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                    time_ms: 0,
                    size_bytes: 0,
                };
            }
        };
        let resolved_v = match resolve_variables(v, active_env.as_ref()) {
            Ok(val) => val,
            Err(missing) => {
                return ResponseData {
                    status: 0,
                    status_text: "Error".to_string(),
                    body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                    time_ms: 0,
                    size_bytes: 0,
                };
            }
        };
        request_builder = request_builder.header(resolved_k, resolved_v);
    }

    match req.auth.auth_type {
        AuthType::Bearer => {
            let token = match resolve_variables(&req.auth.bearer_token, active_env.as_ref()) {
                Ok(val) => val,
                Err(missing) => {
                    return ResponseData {
                        status: 0,
                        status_text: "Error".to_string(),
                        body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                        time_ms: 0,
                        size_bytes: 0,
                    };
                }
            };
            request_builder = request_builder.bearer_auth(token);
        }
        AuthType::Basic => {
            let user = match resolve_variables(&req.auth.basic_username, active_env.as_ref()) {
                Ok(val) => val,
                Err(missing) => {
                    return ResponseData {
                        status: 0,
                        status_text: "Error".to_string(),
                        body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                        time_ms: 0,
                        size_bytes: 0,
                    };
                }
            };
            let pass = match resolve_variables(&req.auth.basic_password, active_env.as_ref()) {
                Ok(val) => val,
                Err(missing) => {
                    return ResponseData {
                        status: 0,
                        status_text: "Error".to_string(),
                        body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                        time_ms: 0,
                        size_bytes: 0,
                    };
                }
            };
            request_builder = request_builder.basic_auth(user, Some(pass));
        }
        AuthType::None => {}
    }

    match &req.body.body_type {
        BodyType::Multipart => {
            let mut form = reqwest::multipart::Form::new();
            for field in &req.body.multipart_fields {
                let resolved_k = match resolve_variables(&field.key, active_env.as_ref()) {
                    Ok(val) => val,
                    Err(missing) => {
                        return ResponseData {
                            status: 0,
                            status_text: "Error".to_string(),
                            body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                            time_ms: 0,
                            size_bytes: 0,
                        };
                    }
                };
                let resolved_v = match resolve_variables(&field.value, active_env.as_ref()) {
                    Ok(val) => val,
                    Err(missing) => {
                        return ResponseData {
                            status: 0,
                            status_text: "Error".to_string(),
                            body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                            time_ms: 0,
                            size_bytes: 0,
                        };
                    }
                };

                if field.is_file {
                    match std::fs::read(&resolved_v) {
                        Ok(bytes) => {
                            let filename = std::path::Path::new(&resolved_v)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("file")
                                .to_string();
                            form = form.part(resolved_k, reqwest::multipart::Part::bytes(bytes).file_name(filename));
                        }
                        Err(e) => {
                            return ResponseData {
                                status: 0,
                                status_text: "Error".to_string(),
                                body: format!("Request failed: failed to read file '{}': {}", resolved_v, e),
                                time_ms: 0,
                                size_bytes: 0,
                            };
                        }
                    }
                } else {
                    form = form.text(resolved_k, resolved_v);
                }
            }
            request_builder = request_builder.multipart(form);
        }
        BodyType::UrlEncoded => {
            let mut fields = Vec::new();
            for (k, v) in &req.body.url_encoded_fields {
                let resolved_k = match resolve_variables(k, active_env.as_ref()) {
                    Ok(val) => val,
                    Err(missing) => {
                        return ResponseData {
                            status: 0,
                            status_text: "Error".to_string(),
                            body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                            time_ms: 0,
                            size_bytes: 0,
                        };
                    }
                };
                let resolved_v = match resolve_variables(v, active_env.as_ref()) {
                    Ok(val) => val,
                    Err(missing) => {
                        return ResponseData {
                            status: 0,
                            status_text: "Error".to_string(),
                            body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                            time_ms: 0,
                            size_bytes: 0,
                        };
                    }
                };
                fields.push((resolved_k, resolved_v));
            }
            request_builder = request_builder.form(&fields);
        }
        BodyType::Binary => {
            let resolved_path = match resolve_variables(&req.body.binary_file_path, active_env.as_ref()) {
                Ok(val) => val,
                Err(missing) => {
                    return ResponseData {
                        status: 0,
                        status_text: "Error".to_string(),
                        body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                        time_ms: 0,
                        size_bytes: 0,
                    };
                }
            };
            if !resolved_path.is_empty() {
                match std::fs::read(&resolved_path) {
                    Ok(bytes) => {
                        request_builder = request_builder.body(bytes);
                    }
                    Err(e) => {
                        return ResponseData {
                            status: 0,
                            status_text: "Error".to_string(),
                            body: format!("Request failed: failed to read file '{}': {}", resolved_path, e),
                            time_ms: 0,
                            size_bytes: 0,
                        };
                    }
                }
            }
        }
        BodyType::Raw => {
            let resolved_body = match resolve_variables(&req.body.raw_content, active_env.as_ref()) {
                Ok(val) => val,
                Err(missing) => {
                    return ResponseData {
                        status: 0,
                        status_text: "Error".to_string(),
                        body: format!("Request failed: the following variables are not defined: {}", missing.join(", ")),
                        time_ms: 0,
                        size_bytes: 0,
                    };
                }
            };
            request_builder = request_builder.body(resolved_body);
        }
        BodyType::None => {}
    }

    let start_time = web_time::Instant::now();
    let response = request_builder.send().await;
    let time_ms = start_time.elapsed().as_millis() as u64;

    match response {
        Ok(res) => {
            let status = res.status().as_u16();
            let status_text = res.status().canonical_reason().unwrap_or("Unknown").to_string();

            // Note: res.text() consumes the response body
            let body = res.text().await.unwrap_or_else(|_| "".to_string());
            let size_bytes = body.len();

            ResponseData {
                status,
                status_text,
                body,
                time_ms,
                size_bytes,
            }
        }
        Err(err) => {
            ResponseData {
                status: 0,
                status_text: "Error".to_string(),
                body: format!("Request failed: {}", err),
                time_ms,
                size_bytes: 0,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_with(vars: &[(&str, &str)]) -> Environment {
        Environment {
            name: "test".to_string(),
            variables: vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<HashMap<_, _>>(),
            is_active: true,
        }
    }

    #[test]
    fn resolve_request_url_substitutes_path_params_before_env_vars() {
        let env = env_with(&[("base_url", "https://api.example.com")]);
        let path_params = vec![("case_type".to_string(), "CIV-1".to_string())];
        let result = resolve_request_url("{{base_url}}/case/{case_type}", &path_params, Some(&env));
        assert_eq!(result, Ok("https://api.example.com/case/CIV-1".to_string()));
    }

    #[test]
    fn resolve_request_url_errors_on_missing_path_param() {
        let result = resolve_request_url("https://api.com/case/{case_type}", &[], None);
        let response = result.expect_err("expected missing path parameter to error");
        assert!(response.body.contains("the following path parameters are not defined: case_type"));
    }

    #[test]
    fn resolve_request_url_errors_on_empty_url() {
        let result = resolve_request_url("", &[], None);
        let response = result.expect_err("expected empty url to error");
        assert_eq!(response.body, "Request failed: URL is empty");
    }

    #[test]
    fn resolve_request_url_errors_on_missing_protocol() {
        let result = resolve_request_url("api.com/case", &[], None);
        let response = result.expect_err("expected missing protocol to error");
        assert!(response.body.contains("missing protocol"));
    }
}
