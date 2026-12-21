//! Turning command-line flags into a `RequestState`, the same shape the app
//! saves for a request.

use crate::engine::models::{
    build_url_with_params, escape_query_text, percent_decode, rows, split_url, sync_path_params,
    ApiKeyLocation, AuthConfig, AuthType, BodyType, HttpMethod, KeyValue, MultipartField,
    RequestBody, RequestState,
};
use anyhow::{anyhow, bail, Context, Result};
use clap::Args;

#[derive(Args, Debug, Clone)]
pub struct RequestArgs {
    /// HTTP method: GET, POST, PUT, PATCH or DELETE
    #[arg(short = 'X', long, default_value = "GET")]
    pub method: String,
    /// URL; may contain {{variables}} and {path_params}
    #[arg(long)]
    pub url: String,
    /// Header as "Name: value" (repeatable)
    #[arg(short = 'H', long = "header")]
    pub headers: Vec<String>,
    /// Query parameter as key=value (repeatable)
    #[arg(short = 'q', long = "query")]
    pub query: Vec<String>,
    /// Value for a {name} token in the URL, as name=value (repeatable)
    #[arg(long = "path-param")]
    pub path_params: Vec<String>,
    /// Raw JSON body; also sets Content-Type: application/json
    #[arg(long, group = "body_kind")]
    pub json_body: Option<String>,
    /// Raw body text
    #[arg(long, group = "body_kind")]
    pub body: Option<String>,
    /// Raw body read from a file (its contents are saved, not the path)
    #[arg(long, group = "body_kind")]
    pub body_file: Option<String>,
    /// URL-encoded form field as key=value (repeatable)
    #[arg(long = "form", group = "body_kind")]
    pub form: Vec<String>,
    /// Multipart field as key=value, or key=@path for a file (repeatable)
    #[arg(long = "multipart", group = "body_kind")]
    pub multipart: Vec<String>,
    /// Bearer token (may be a {{variable}})
    #[arg(long, group = "auth_kind")]
    pub bearer: Option<String>,
    /// Basic auth as user:password (may contain {{variables}})
    #[arg(long, group = "auth_kind")]
    pub basic: Option<String>,
    /// API key as name=value, sent as a header (may contain {{variables}})
    #[arg(long, group = "auth_kind", value_name = "NAME=VALUE")]
    pub api_key: Option<String>,
    /// Send the --api-key as a query parameter instead of a header
    #[arg(long, requires = "api_key")]
    pub api_key_in_query: bool,
    /// Send no auth, even if the collection has some (the default is to use
    /// its folders' or collection's auth)
    #[arg(long, group = "auth_kind")]
    pub no_auth: bool,
}

/// `--api-key name=value` as an auth config.
pub fn api_key_auth(spec: &str, in_query: bool) -> Result<AuthConfig> {
    let (name, value) = key_value(spec, "--api-key")?;
    if name.is_empty() {
        bail!("--api-key '{}' needs a name before '='", spec);
    }
    Ok(AuthConfig {
        auth_type: AuthType::ApiKey,
        api_key_name: name,
        api_key_value: value,
        api_key_in: if in_query {
            ApiKeyLocation::Query
        } else {
            ApiKeyLocation::Header
        },
        ..AuthConfig::default()
    })
}

fn key_value(s: &str, flag: &str) -> Result<(String, String)> {
    let (k, v) = s
        .split_once('=')
        .ok_or_else(|| anyhow!("{} '{}' must look like key=value", flag, s))?;
    Ok((k.trim().to_string(), v.to_string()))
}

pub fn parse_method(s: &str) -> Result<HttpMethod> {
    serde_json::from_value(serde_json::Value::String(s.to_uppercase())).map_err(|_| {
        anyhow!(
            "unsupported method '{}': use GET, POST, PUT, PATCH or DELETE",
            s
        )
    })
}

pub fn has_header(headers: &[KeyValue], name: &str) -> bool {
    headers
        .iter()
        .any(|h| h.enabled && h.key.eq_ignore_ascii_case(name))
}

impl RequestArgs {
    pub fn build(&self, name: &str) -> Result<RequestState> {
        let mut request = RequestState::new(parse_method(&self.method)?);
        request.name = name.to_string();

        // The URL's own pairs are in URL form already and are kept as
        // written; the params table holds them decoded. A `--query` value is
        // plain text, so what the URL would read differently (`&`, `#`, `%`,
        // `+`) is escaped there.
        let (base, mut url_pairs) = split_url(self.url.trim());
        let mut params: Vec<(String, String)> = url_pairs
            .iter()
            .map(|(k, v)| (percent_decode(k), percent_decode(v)))
            .collect();
        for q in &self.query {
            let (k, v) = key_value(q, "--query")?;
            url_pairs.push((escape_query_text(&k, true), escape_query_text(&v, false)));
            params.push((k, v));
        }
        request.url = build_url_with_params(&base, &url_pairs);
        request.params = rows(params);

        let given: Vec<(String, String)> = self
            .path_params
            .iter()
            .map(|p| key_value(p, "--path-param"))
            .collect::<Result<_>>()?;
        if let Some((unknown, _)) = given
            .iter()
            .find(|(k, _)| !request.url.contains(&format!("{{{}}}", k)))
        {
            bail!(
                "--path-param '{}' has no {{{}}} token in the URL",
                unknown,
                unknown
            );
        }
        request.path_params = sync_path_params(&request.url, &given);

        for h in &self.headers {
            let (k, v) = h
                .split_once(':')
                .ok_or_else(|| anyhow!("header '{}' must look like 'Name: value'", h))?;
            request.headers.push(KeyValue::new(k.trim(), v.trim()));
        }

        request.body = self.build_body(&mut request.headers)?;
        request.auth = self.build_auth()?;
        Ok(request)
    }

    fn build_body(&self, headers: &mut Vec<KeyValue>) -> Result<RequestBody> {
        let mut body = RequestBody::default();
        if let Some(json) = &self.json_body {
            // Bodies with {{variables}} are only valid JSON after resolution.
            if !json.contains("{{") {
                serde_json::from_str::<serde_json::Value>(json)
                    .context("--json-body is not valid JSON")?;
            }
            body.body_type = BodyType::Raw;
            body.raw_content = json.clone();
            if !has_header(headers, "content-type") {
                headers.push(KeyValue::new("Content-Type", "application/json"));
            }
        } else if let Some(text) = &self.body {
            body.body_type = BodyType::Raw;
            body.raw_content = text.clone();
        } else if let Some(path) = &self.body_file {
            body.body_type = BodyType::Raw;
            body.raw_content = std::fs::read_to_string(path)
                .with_context(|| format!("could not read {}", path))?;
        } else if !self.form.is_empty() {
            body.body_type = BodyType::UrlEncoded;
            body.url_encoded_fields = self
                .form
                .iter()
                .map(|f| key_value(f, "--form").map(KeyValue::from))
                .collect::<Result<_>>()?;
        } else if !self.multipart.is_empty() {
            body.body_type = BodyType::Multipart;
            for field in &self.multipart {
                let (key, value) = key_value(field, "--multipart")?;
                let (value, is_file) = match value.strip_prefix('@') {
                    Some(path) => (path.to_string(), true),
                    None => (value, false),
                };
                body.multipart_fields.push(MultipartField {
                    key,
                    value,
                    is_file,
                    enabled: true,
                    description: String::new(),
                });
            }
        }
        Ok(body)
    }

    fn build_auth(&self) -> Result<AuthConfig> {
        if self.no_auth {
            return Ok(AuthConfig::default());
        }
        let mut auth = AuthConfig::inherit();
        if let Some(token) = &self.bearer {
            auth.auth_type = AuthType::Bearer;
            auth.bearer_token = token.clone();
        } else if let Some(credentials) = &self.basic {
            let (user, pass) = credentials
                .split_once(':')
                .ok_or_else(|| anyhow!("--basic must look like user:password"))?;
            auth.auth_type = AuthType::Basic;
            auth.basic_username = user.to_string();
            auth.basic_password = pass.to_string();
        } else if let Some(spec) = &self.api_key {
            auth = api_key_auth(spec, self.api_key_in_query)?;
        }
        Ok(auth)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Wrapper {
        #[command(flatten)]
        args: RequestArgs,
    }

    fn build(argv: &[&str]) -> Result<RequestState> {
        let mut full = vec!["test"];
        full.extend_from_slice(argv);
        Wrapper::parse_from(full).args.build("Req")
    }

    #[test]
    fn merges_url_query_with_query_flags() {
        let r = build(&["--url", "{{base_url}}/users?page=1", "-q", "limit=10"]).unwrap();
        assert_eq!(r.url, "{{base_url}}/users?page=1&limit=10");
        assert_eq!(r.params, vec![("page", "1"), ("limit", "10")]);
        assert_eq!(r.method, HttpMethod::GET);
    }

    #[test]
    fn query_flag_with_ampersand_stays_one_param() {
        let r = build(&["--url", "https://x/y", "-q", "q=tom & jerry=1"]).unwrap();
        assert_eq!(r.url, "https://x/y?q=tom %26 jerry=1");
        assert_eq!(r.params, vec![("q", "tom & jerry=1")]);
    }

    #[test]
    fn an_encoded_url_query_is_kept_and_its_rows_are_plain() {
        let r = build(&[
            "--url",
            "http://x/y?q=a%20b&filter%5Bs%5D=1",
            "-q",
            "pct=50%+1",
        ])
        .unwrap();
        assert_eq!(r.url, "http://x/y?q=a%20b&filter%5Bs%5D=1&pct=50%25%2B1");
        assert_eq!(
            r.params,
            vec![("q", "a b"), ("filter[s]", "1"), ("pct", "50%+1")]
        );
    }

    #[test]
    fn json_body_sets_content_type_and_accepts_variables() {
        let r = build(&[
            "-X",
            "post",
            "--url",
            "https://x/y",
            "--json-body",
            r#"{"id": {{id}}}"#,
        ])
        .unwrap();
        assert_eq!(r.method, HttpMethod::POST);
        assert_eq!(r.body.body_type, BodyType::Raw);
        assert!(has_header(&r.headers, "content-type"));
    }

    #[test]
    fn api_key_auth_goes_in_a_header_or_the_query() {
        let r = build(&["--url", "https://x", "--api-key", "X-API-Key={{key}}"]).unwrap();
        assert_eq!(r.auth.auth_type, AuthType::ApiKey);
        assert_eq!(r.auth.api_key_name, "X-API-Key");
        assert_eq!(r.auth.api_key_value, "{{key}}");
        assert_eq!(r.auth.api_key_in, ApiKeyLocation::Header);
        let r = build(&[
            "--url",
            "https://x",
            "--api-key",
            "api_key=abc",
            "--api-key-in-query",
        ])
        .unwrap();
        assert_eq!(r.auth.api_key_in, ApiKeyLocation::Query);
        assert!(build(&["--url", "https://x", "--api-key", "=abc"]).is_err());
        let missing_key =
            Wrapper::try_parse_from(["test", "--url", "https://x", "--api-key-in-query"]);
        assert!(missing_key.is_err());
    }

    #[test]
    fn rejects_invalid_json_body() {
        assert!(build(&["--url", "https://x", "--json-body", "{nope"]).is_err());
    }

    #[test]
    fn path_params_must_match_url_tokens() {
        let r = build(&["--url", "https://x/users/{id}", "--path-param", "id=7"]).unwrap();
        assert_eq!(r.path_params, vec![("id".into(), "7".into())]);
        assert!(build(&["--url", "https://x/users", "--path-param", "id=7"]).is_err());
    }

    #[test]
    fn parses_headers_and_basic_auth() {
        let r = build(&[
            "--url",
            "https://x",
            "-H",
            "X-Api-Key: {{key}}",
            "--basic",
            "me:{{pw}}",
        ])
        .unwrap();
        assert_eq!(r.headers, vec![("X-Api-Key", "{{key}}")]);
        assert_eq!(r.auth.auth_type, AuthType::Basic);
        assert_eq!(r.auth.basic_password, "{{pw}}");
    }

    #[test]
    fn requests_inherit_collection_auth_unless_told_otherwise() {
        assert_eq!(
            build(&["--url", "https://x"]).unwrap().auth.auth_type,
            AuthType::Inherit
        );
        assert_eq!(
            build(&["--url", "https://x", "--no-auth"])
                .unwrap()
                .auth
                .auth_type,
            AuthType::None
        );
    }
}
