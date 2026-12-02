//! The collection runner: sends every request of a collection or folder in
//! order, through the same pipeline as Send ([`crate::pipeline`]), so a
//! capture or script in one request feeds the requests after it.
//!
//! A request passes when a response arrived with a status below 400, no
//! script failed and all its tests passed. The app shows the steps as they
//! finish; velvet-cli prints them and can write JUnit XML for CI.

use crate::collections::folder_items;
use crate::models::{CollectionItem, HttpMethod, RequestState};
use crate::network::Clients;
use crate::pipeline::{run_request, DataAccess, RunOutcome};

/// How to run a collection.
#[derive(Debug, Clone, PartialEq)]
pub struct RunnerOptions {
    /// How many times to run the whole list, at least 1.
    pub iterations: u32,
    /// Pause between requests, in milliseconds.
    pub delay_ms: u64,
    /// Stop at the first request that fails.
    pub stop_on_failure: bool,
}

impl Default for RunnerOptions {
    fn default() -> Self {
        Self {
            iterations: 1,
            delay_ms: 0,
            stop_on_failure: false,
        }
    }
}

/// One request the runner will send: where it is and what it is.
#[derive(Debug, Clone, PartialEq)]
pub struct RunnerItem {
    /// Folder names and the request name inside the run's root, joined
    /// with `/`, e.g. `Users/Get user`.
    pub path: String,
    pub request: RequestState,
}

/// One finished request of a run.
#[derive(Debug, Clone, PartialEq)]
pub struct RunnerStep {
    /// 1-based.
    pub iteration: u32,
    pub path: String,
    pub method: HttpMethod,
    /// The URL as written, with its `{{variables}}`.
    pub url: String,
    pub outcome: RunOutcome,
}

impl RunnerStep {
    pub fn passed(&self) -> bool {
        self.outcome.passed()
    }

    /// Why the request failed, in one line; empty when it passed.
    pub fn failure(&self) -> String {
        let res = &self.outcome.response;
        let report = &self.outcome.report;
        if res.status == 0 {
            return res.body.lines().next().unwrap_or_default().to_string();
        }
        let mut reasons = Vec::new();
        if res.status >= 400 {
            reasons.push(format!("status {} {}", res.status, res.status_text));
        }
        reasons.extend(
            report
                .errors
                .iter()
                .map(|e| e.lines().next().unwrap_or_default().to_string()),
        );
        reasons.extend(
            report
                .tests
                .iter()
                .filter_map(|t| t.error.as_ref().map(|e| format!("{}: {}", t.name, e))),
        );
        reasons.join("; ")
    }
}

/// The requests under `items`, depth first, in the order they're listed.
/// WebSocket requests are left out: they hold a connection open rather than
/// getting one response.
pub fn requests_in(items: &[CollectionItem]) -> Vec<RunnerItem> {
    fn walk(items: &[CollectionItem], prefix: &str, out: &mut Vec<RunnerItem>) {
        for item in items {
            match item {
                CollectionItem::Request(_, request) if request.is_websocket() => {}
                CollectionItem::Request(name, request) => out.push(RunnerItem {
                    path: format!("{prefix}{name}"),
                    request: request.clone(),
                }),
                CollectionItem::Folder { name, items, .. } => {
                    walk(items, &format!("{prefix}{name}/"), out)
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(items, "", &mut out);
    out
}

/// The requests of the folder at `folder_path` (an index path in
/// `collections`, the collection itself being one index long).
pub fn requests_at(collections: &[CollectionItem], folder_path: &[usize]) -> Vec<RunnerItem> {
    folder_items(collections, folder_path)
        .map(requests_in)
        .unwrap_or_default()
}

/// Runs `items` in order, `options.iterations` times, calling `on_step`
/// after each request. Returns every step. The list is taken as it was
/// when the run started; variables are read fresh for each request.
pub async fn run_collection(
    data: &impl DataAccess,
    clients: &Clients,
    items: &[RunnerItem],
    options: &RunnerOptions,
    mut on_step: impl FnMut(&RunnerStep),
) -> Vec<RunnerStep> {
    let mut steps = Vec::new();
    let mut first = true;
    'run: for iteration in 1..=options.iterations.max(1) {
        for item in items {
            if !first && options.delay_ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(options.delay_ms)).await;
            }
            first = false;
            let saved_id = (!item.request.id.is_empty()).then_some(item.request.id.as_str());
            let outcome = run_request(data, clients, item.request.clone(), saved_id, false).await;
            let step = RunnerStep {
                iteration,
                path: item.path.clone(),
                method: item.request.method.clone(),
                url: item.request.url.clone(),
                outcome,
            };
            on_step(&step);
            let failed = !step.passed();
            steps.push(step);
            if failed && options.stop_on_failure {
                break 'run;
            }
        }
    }
    steps
}

/// The run as JUnit XML, for CI: one test suite per iteration, one test
/// case per request, failures with their reason.
pub fn junit_xml(name: &str, steps: &[RunnerStep]) -> String {
    let esc = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let secs = |ms: u64| format!("{:.3}", ms as f64 / 1000.0);
    let total_ms: u64 = steps.iter().map(|s| s.outcome.response.time_ms).sum();
    let failures = steps.iter().filter(|s| !s.passed()).count();
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<testsuites name=\"{}\" tests=\"{}\" failures=\"{}\" time=\"{}\">\n",
        esc(name),
        steps.len(),
        failures,
        secs(total_ms)
    ));
    let mut iterations: Vec<u32> = steps.iter().map(|s| s.iteration).collect();
    iterations.dedup();
    for iteration in iterations {
        let suite: Vec<&RunnerStep> = steps.iter().filter(|s| s.iteration == iteration).collect();
        let suite_name = if steps.iter().any(|s| s.iteration > 1) {
            format!("{name} (iteration {iteration})")
        } else {
            name.to_string()
        };
        out.push_str(&format!(
            "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{}\" time=\"{}\">\n",
            esc(&suite_name),
            suite.len(),
            suite.iter().filter(|s| !s.passed()).count(),
            secs(suite.iter().map(|s| s.outcome.response.time_ms).sum())
        ));
        for step in suite {
            let case = format!(
                "    <testcase classname=\"{}\" name=\"{}\" time=\"{}\"",
                esc(name),
                esc(&step.path),
                secs(step.outcome.response.time_ms)
            );
            if step.passed() {
                out.push_str(&case);
                out.push_str("/>\n");
            } else {
                out.push_str(&case);
                out.push_str(">\n");
                out.push_str(&format!(
                    "      <failure message=\"{}\"/>\n",
                    esc(&step.failure())
                ));
                out.push_str("    </testcase>\n");
            }
        }
        out.push_str("  </testsuite>\n");
    }
    out.push_str("</testsuites>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        AppData, AuthConfig, CaptureSource, EnvVariable, Environment, ResponseCapture,
        ResponseData, TestResult,
    };
    use std::cell::RefCell;

    async fn server(
        replies: Vec<(u16, &'static str)>,
    ) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            let mut seen = Vec::new();
            for (status, body) in replies {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut buf = [0u8; 2048];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = stream.read(&mut buf).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&buf[..n]);
                }
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).await.unwrap();
                stream.write_all(body.as_bytes()).await.unwrap();
                seen.push(String::from_utf8_lossy(&request).into_owned());
            }
            seen
        });
        (url, task)
    }

    fn request(id: &str, url: &str) -> RequestState {
        let mut req = RequestState::new(HttpMethod::GET);
        req.id = id.into();
        req.url = url.into();
        req.auth = AuthConfig::default();
        req
    }

    fn app(base: &str, items: Vec<CollectionItem>) -> AppData {
        let mut env = Environment::new("dev");
        env.is_active = true;
        env.variables.push(EnvVariable::new("base", base));
        AppData {
            environments: vec![env],
            collections: vec![CollectionItem::Folder {
                name: "API".into(),
                items,
                source_url: None,
                variables: Vec::new(),
                auth: AuthConfig::default(),
                path: None,
                scripts: Default::default(),
                headers: Vec::new(),
                description: String::new(),
            }],
            ..AppData::default()
        }
    }

    #[test]
    fn lists_requests_depth_first_with_paths() {
        let items = vec![
            CollectionItem::Request("A".into(), request("a", "")),
            CollectionItem::Folder {
                name: "Users".into(),
                items: vec![CollectionItem::Request("B".into(), request("b", ""))],
                source_url: None,
                variables: Vec::new(),
                auth: AuthConfig::default(),
                path: None,
                scripts: Default::default(),
                headers: Vec::new(),
                description: String::new(),
            },
            CollectionItem::Request("C".into(), request("c", "")),
            // WebSocket requests aren't run.
            CollectionItem::Request("Socket".into(), RequestState::websocket()),
        ];
        let paths: Vec<String> = requests_in(&items).into_iter().map(|i| i.path).collect();
        assert_eq!(paths, vec!["A", "Users/B", "C"]);
        let data = app("x", items);
        assert_eq!(requests_at(&data.collections, &[0, 1]).len(), 1);
        assert_eq!(requests_at(&data.collections, &[0]).len(), 3);
        assert!(requests_at(&data.collections, &[5]).is_empty());
    }

    #[tokio::test]
    async fn runs_in_order_with_captures_iterations_and_stops_on_failure() {
        let mut login = request("login", "{{base}}/login");
        login.captures = vec![ResponseCapture {
            variable: "user".into(),
            source: CaptureSource::Body,
            path: "$.user".into(),
            enabled: true,
        }];
        let me = request("me", "{{base}}/users/{{user}}");
        let items = vec![
            CollectionItem::Request("Login".into(), login),
            CollectionItem::Request("Me".into(), me),
        ];

        let (url, server_task) = server(vec![
            (200, r#"{"user":"ana"}"#),
            (200, "{}"),
            (200, r#"{"user":"bob"}"#),
            (500, "{}"),
        ])
        .await;
        let data = RefCell::new(app(&url, items));
        let list = requests_at(&data.borrow().collections, &[0]);
        let clients = Clients::build(&Default::default(), None).unwrap();
        let mut seen_steps = 0;
        let options = RunnerOptions {
            iterations: 3,
            stop_on_failure: true,
            ..RunnerOptions::default()
        };
        let steps = run_collection(&data, &clients, &list, &options, |_| seen_steps += 1).await;
        // The 500 on iteration 2 stops the run before iteration 3.
        assert_eq!(steps.len(), 4);
        assert_eq!(seen_steps, 4);
        assert!(steps[..3].iter().all(|s| s.passed()));
        assert!(!steps[3].passed());
        assert_eq!(steps[3].iteration, 2);
        assert!(steps[3].failure().contains("status 500"));
        let requests = server_task.await.unwrap();
        assert!(
            requests[1].starts_with("GET /users/ana "),
            "{}",
            requests[1]
        );
        assert!(
            requests[3].starts_with("GET /users/bob "),
            "{}",
            requests[3]
        );
        // The runner doesn't fill the history.
        assert!(data.borrow().history.is_empty());
    }

    #[test]
    fn junit_marks_failures_and_escapes() {
        let step = |iteration, path: &str, status, test_error: Option<&str>| RunnerStep {
            iteration,
            path: path.into(),
            method: HttpMethod::GET,
            url: String::new(),
            outcome: RunOutcome {
                response: ResponseData {
                    status,
                    status_text: "S".into(),
                    time_ms: 1500,
                    ..ResponseData::default()
                },
                capture_results: Vec::new(),
                sent: crate::models::RequestState::new(HttpMethod::GET),
                scope: None,
                report: crate::models::ScriptReport {
                    tests: test_error
                        .map(|e| {
                            vec![TestResult {
                                name: "body ok".into(),
                                error: Some(e.into()),
                            }]
                        })
                        .unwrap_or_default(),
                    ..Default::default()
                },
            },
        };
        let xml = junit_xml(
            "Shop & Co",
            &[
                step(1, "Users/Get <me>", 200, None),
                step(1, "Orders", 200, Some("expected 3")),
                step(2, "Users/Get <me>", 404, None),
            ],
        );
        assert!(xml.contains(
            "<testsuites name=\"Shop &amp; Co\" tests=\"3\" failures=\"2\" time=\"4.500\">"
        ));
        assert!(xml.contains("name=\"Shop &amp; Co (iteration 2)\""));
        assert!(xml.contains("name=\"Users/Get &lt;me&gt;\" time=\"1.500\"/>"));
        assert!(xml.contains("<failure message=\"body ok: expected 3\"/>"));
        assert!(xml.contains("<failure message=\"status 404 S\"/>"));
    }
}
