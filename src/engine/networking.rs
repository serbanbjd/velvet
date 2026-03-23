use crate::engine::models::{RequestState, ResponseData, Environment, HttpMethod, AuthType};
use crate::engine::resolver::resolve_variables;

pub async fn send_request(client: reqwest::Client, req: RequestState, active_env: Option<Environment>) -> ResponseData {
    let resolved_url = match resolve_variables(&req.url, active_env.as_ref()) {
        Ok(url) => url,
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
    if resolved_url.trim().is_empty() {
        return ResponseData {
            status: 0,
            status_text: "Error".to_string(),
            body: "Request failed: URL is empty".to_string(),
            time_ms: 0,
            size_bytes: 0,
        };
    }

    if !resolved_url.contains("://") {
        return ResponseData {
            status: 0,
            status_text: "Error".to_string(),
            body: format!("Request failed: Invalid URL '{}' - missing protocol (e.g., http:// or https://)", resolved_url),
            time_ms: 0,
            size_bytes: 0,
        };
    }

    let method = match req.method {
        HttpMethod::GET => reqwest::Method::GET,
        HttpMethod::POST => reqwest::Method::POST,
        HttpMethod::PUT => reqwest::Method::PUT,
        HttpMethod::DELETE => reqwest::Method::DELETE,
        HttpMethod::PATCH => reqwest::Method::PATCH,
    };

    let mut request_builder = client.request(method, &resolved_url);

    let mut query_params = Vec::new();
    for (k, v) in &req.params {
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

    if req.body.body_type != crate::engine::models::BodyType::None {
        let body = &req.body.raw_content;
        let resolved_body = match resolve_variables(body, active_env.as_ref()) {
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
