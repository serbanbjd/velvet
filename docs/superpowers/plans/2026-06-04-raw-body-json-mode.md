# Raw Body JSON Mode Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a JSON/Text toggle to the raw body editor with live overlay syntax highlighting and a Beautify button.

**Architecture:** Two pure helper functions (`detect_json_mode`, `beautify_json`) are added to `workbench.rs` and unit-tested. A `raw_format` signal is hoisted to the top of `Workbench()`. In the `BodyType::Raw` arm, a sub-toolbar provides the toggle and Beautify button; the editor switches between a plain textarea (Text mode) and an overlay stack — a highlighted `<pre>` beneath a transparent `<textarea>` — (JSON mode). Scroll sync is handled via a one-liner `eval()` call in `onscroll`.

**Tech Stack:** Dioxus 0.7.4 desktop, Tailwind CSS, serde_json, html-escape, regex (all already in Cargo.toml)

---

## Files

| File | Change |
|------|--------|
| `velvet/src/components/workbench.rs` | Add two helper fns + tests, hoist signal, replace Raw arm UI |

---

### Task 1: Helper functions with TDD

**Files:**
- Modify: `velvet/src/components/workbench.rs`

- [ ] **Step 1: Write failing tests**

Add to the bottom of `velvet/src/components/workbench.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_json_mode_matches_application_json() {
        let headers = vec![
            ("Content-Type".to_string(), "application/json".to_string()),
        ];
        assert!(detect_json_mode(&headers));
    }

    #[test]
    fn detect_json_mode_is_case_insensitive() {
        let headers = vec![
            ("content-type".to_string(), "Application/JSON; charset=utf-8".to_string()),
        ];
        assert!(detect_json_mode(&headers));
    }

    #[test]
    fn detect_json_mode_returns_false_for_other_content_types() {
        let headers = vec![
            ("Content-Type".to_string(), "text/plain".to_string()),
            ("Accept".to_string(), "application/json".to_string()),
        ];
        assert!(!detect_json_mode(&headers));
    }

    #[test]
    fn detect_json_mode_returns_false_for_empty_headers() {
        assert!(!detect_json_mode(&[]));
    }

    #[test]
    fn beautify_json_formats_compact_json() {
        let result = beautify_json(r#"{"a":1,"b":"hello"}"#).unwrap();
        assert!(result.contains("  \"a\": 1"));
        assert!(result.contains("  \"b\": \"hello\""));
    }

    #[test]
    fn beautify_json_returns_none_for_invalid_input() {
        assert!(beautify_json("not json").is_none());
        assert!(beautify_json("").is_none());
        assert!(beautify_json("{bad: json}").is_none());
    }

    #[test]
    fn beautify_json_handles_already_pretty_json() {
        let input = "{\n  \"a\": 1\n}";
        let result = beautify_json(input).unwrap();
        assert!(result.contains("\"a\": 1"));
    }
}
```

- [ ] **Step 2: Run tests — expect compile failure**

```bash
cd velvet && cargo test components::workbench::tests 2>&1 | tail -20
```

Expected: compile error — `detect_json_mode` and `beautify_json` not found.

- [ ] **Step 3: Implement the helpers**

Add these two functions to `velvet/src/components/workbench.rs`, **before the `Workbench` component** (after the `use` imports):

```rust
pub fn detect_json_mode(headers: &[(String, String)]) -> bool {
    headers.iter().any(|(key, value)| {
        key.to_lowercase() == "content-type"
            && value.to_lowercase().contains("application/json")
    })
}

pub fn beautify_json(input: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(input)
        .ok()
        .and_then(|value| serde_json::to_string_pretty(&value).ok())
}
```

- [ ] **Step 4: Run tests — expect pass**

```bash
cd velvet && cargo test components::workbench::tests 2>&1 | tail -20
```

Expected:
```
test components::workbench::tests::beautify_json_formats_compact_json ... ok
test components::workbench::tests::beautify_json_handles_already_pretty_json ... ok
test components::workbench::tests::beautify_json_returns_none_for_invalid_input ... ok
test components::workbench::tests::detect_json_mode_is_case_insensitive ... ok
test components::workbench::tests::detect_json_mode_matches_application_json ... ok
test components::workbench::tests::detect_json_mode_returns_false_for_empty_headers ... ok
test components::workbench::tests::detect_json_mode_returns_false_for_other_content_types ... ok
test result: ok. 7 passed; 0 failed
```

- [ ] **Step 5: Run full test suite to confirm no regressions**

```bash
cd velvet && cargo test 2>&1 | tail -10
```

Expected: all existing 6 tests + 7 new = 13 passed.

- [ ] **Step 6: Commit**

```bash
git add velvet/src/components/workbench.rs
git commit -m "feat: add detect_json_mode and beautify_json helpers"
```

---

### Task 2: Sub-toolbar (toggle + Beautify button)

**Files:**
- Modify: `velvet/src/components/workbench.rs:1-15` (imports + signal declarations)
- Modify: `velvet/src/components/workbench.rs` (BodyType::Raw arm)

- [ ] **Step 1: Add the `highlight_json` import**

At the top of `velvet/src/components/workbench.rs`, change the existing import block from:

```rust
use dioxus::prelude::*;
use crate::engine::models::{...};
use crate::engine::networking::send_request;
```

to:

```rust
use dioxus::prelude::*;
use crate::engine::models::{Workspace, AppData, HttpMethod, CollectionItem, AuthType, BodyType, MultipartField, update_request_at_path, update_request_name_at_path, split_url, build_url_with_params};
use crate::engine::networking::send_request;
use crate::components::response_viewer::highlight_json;
```

- [ ] **Step 2: Hoist the `raw_format` signal**

In the `Workbench` component, add `raw_format` alongside the other `use_signal` calls at the top (after line 13, `let mut is_editing_name = use_signal(|| false);`):

```rust
let mut raw_format = use_signal(|| (usize::MAX, None::<bool>));
```

The tuple is `(last_seen_tab_id, user_override)`. `None` means auto-detect from Content-Type; `Some(true/false)` means the user explicitly picked JSON or Text.

- [ ] **Step 3: Replace the `BodyType::Raw` arm**

Find this block (around line 507):

```rust
BodyType::Raw => rsx! {
    textarea {
        class: "flex-1 bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 font-mono resize-none h-64",
        placeholder: "Request body (e.g. JSON)...",
        value: "{tab.request.body.raw_content}",
        oninput: move |evt| {
            let mut ws = workspace.write();
            let active_id = ws.active_tab_id;
            if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                t.request.body.raw_content = evt.value();
            }
        }
    }
},
```

Replace with (sub-toolbar only — overlay comes in Task 3):

```rust
BodyType::Raw => {
    let raw_content = tab.request.body.raw_content.clone();
    let tab_id = tab.id;
    let tab_headers = tab.request.headers.clone();

    let (last_tab_id, user_override) = *raw_format.read();
    let is_json_mode = if last_tab_id == tab_id {
        user_override.unwrap_or_else(|| detect_json_mode(&tab_headers))
    } else {
        detect_json_mode(&tab_headers)
    };

    rsx! {
        div { class: "flex flex-col gap-2",
            // Sub-toolbar
            div { class: "flex items-center justify-between",
                div { class: "flex gap-1",
                    button {
                        class: if is_json_mode {
                            "px-2 py-0.5 rounded text-xs bg-blue-600/30 text-blue-400"
                        } else {
                            "px-2 py-0.5 rounded text-xs text-slate-400 hover:text-slate-200 hover:bg-slate-700"
                        },
                        onclick: move |_| { raw_format.set((tab_id, Some(true))); },
                        "JSON"
                    }
                    button {
                        class: if !is_json_mode {
                            "px-2 py-0.5 rounded text-xs bg-blue-600/30 text-blue-400"
                        } else {
                            "px-2 py-0.5 rounded text-xs text-slate-400 hover:text-slate-200 hover:bg-slate-700"
                        },
                        onclick: move |_| { raw_format.set((tab_id, Some(false))); },
                        "Text"
                    }
                }
                if is_json_mode {
                    button {
                        class: "px-2 py-0.5 rounded text-xs text-slate-400 hover:text-slate-200 hover:bg-slate-700",
                        onclick: move |_| {
                            let current = {
                                let ws = workspace.read();
                                let active_id = ws.active_tab_id;
                                ws.tabs.iter()
                                    .find(|t| t.id == active_id)
                                    .map(|t| t.request.body.raw_content.clone())
                                    .unwrap_or_default()
                            };
                            if let Some(pretty) = beautify_json(&current) {
                                let mut ws = workspace.write();
                                let active_id = ws.active_tab_id;
                                if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                                    t.request.body.raw_content = pretty;
                                }
                            }
                        },
                        "Beautify"
                    }
                }
            }
            // Placeholder editor — will be replaced in Task 3
            textarea {
                class: "h-64 bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 font-mono text-sm resize-none",
                placeholder: "Request body...",
                value: "{raw_content}",
                oninput: move |evt| {
                    let mut ws = workspace.write();
                    let active_id = ws.active_tab_id;
                    if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                        t.request.body.raw_content = evt.value();
                    }
                }
            }
        }
    }
},
```

- [ ] **Step 4: Build and run**

```bash
cd velvet && dx serve --platform desktop 2>&1 | head -5
```

Expected: app launches. Open the Body tab of any request, select Raw. Verify:
- "JSON" and "Text" buttons appear above the textarea
- Clicking JSON/Text highlights the active button in blue
- Beautify button appears only when JSON is active
- Beautify button reformats valid JSON in the textarea; does nothing on invalid input
- Switching tabs resets the toggle to auto-detect (check with a tab whose headers include `Content-Type: application/json`)

- [ ] **Step 5: Commit**

```bash
git add velvet/src/components/workbench.rs
git commit -m "feat: add JSON/Text sub-toolbar to raw body editor"
```

---

### Task 3: Overlay editor with scroll sync

**Files:**
- Modify: `velvet/src/components/workbench.rs` (BodyType::Raw arm — editor section only)

- [ ] **Step 1: Replace the placeholder textarea with the conditional overlay**

Find the `// Placeholder editor — will be replaced in Task 3` comment and its `textarea { ... }` block inside the `BodyType::Raw` arm. Replace just that textarea section with:

```rust
// Editor: overlay (JSON mode) or plain textarea (Text mode)
if is_json_mode {
    let highlighted = highlight_json(&raw_content);
    div { class: "relative h-64 rounded border border-slate-700 bg-slate-800",
        pre {
            id: "raw-body-pre",
            class: "absolute inset-0 px-3 py-2 font-mono text-sm overflow-hidden pointer-events-none whitespace-pre-wrap break-words text-slate-200",
            dangerous_inner_html: "{highlighted}"
        }
        textarea {
            id: "raw-body-textarea",
            class: "absolute inset-0 px-3 py-2 font-mono text-sm bg-transparent text-transparent caret-white resize-none overflow-y-auto focus:outline-none z-10",
            value: "{raw_content}",
            oninput: move |evt| {
                let mut ws = workspace.write();
                let active_id = ws.active_tab_id;
                if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                    t.request.body.raw_content = evt.value();
                }
            },
            onscroll: move |_| {
                let _ = eval(r"
                    const ta = document.getElementById('raw-body-textarea');
                    const pre = document.getElementById('raw-body-pre');
                    if (ta && pre) {
                        pre.scrollTop = ta.scrollTop;
                        pre.scrollLeft = ta.scrollLeft;
                    }
                ");
            }
        }
    }
} else {
    textarea {
        class: "h-64 bg-slate-800 border border-slate-700 text-slate-200 px-3 py-2 rounded focus:outline-none focus:border-blue-500 font-mono text-sm resize-none",
        placeholder: "Request body...",
        value: "{raw_content}",
        oninput: move |evt| {
            let mut ws = workspace.write();
            let active_id = ws.active_tab_id;
            if let Some(t) = ws.tabs.iter_mut().find(|t| t.id == active_id) {
                t.request.body.raw_content = evt.value();
            }
        }
    }
}
```

- [ ] **Step 2: Build and run**

```bash
cd velvet && dx serve --platform desktop 2>&1 | head -5
```

Expected: app launches without error.

- [ ] **Step 3: Verify overlay behaviour**

Manually test:
1. Select Raw body type, click JSON mode
2. Type `{"name": "Alice", "age": 30}` — keys should appear in blue, string values in green, number in orange
3. Type multiline JSON (use Enter for newlines) — confirm highlights scroll correctly with the text
4. Long content (paste 50+ lines of JSON) — scrolling keeps highlights aligned with the cursor
5. Click Beautify — JSON reformats to pretty-printed multiline
6. Switch to Text mode — plain white textarea, no overlay
7. Switch tabs — toggle resets to auto-detect based on Content-Type header

- [ ] **Step 4: Run full test suite**

```bash
cd velvet && cargo test 2>&1 | tail -10
```

Expected: 13 passed, 0 failed.

- [ ] **Step 5: Commit**

```bash
git add velvet/src/components/workbench.rs
git commit -m "feat: overlay JSON syntax highlighting for raw body editor"
```
