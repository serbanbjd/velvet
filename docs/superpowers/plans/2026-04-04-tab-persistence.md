# Tab Persistence Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Persist open tabs (request config only, no responses) across app restarts, per workspace.

**Architecture:** Add `tabs`, `active_tab_id`, and `next_tab_id` to `AppData` (the persisted struct). On startup, initialize `Workspace` from those fields instead of a hardcoded default. In the existing 1-second save loop, snapshot current workspace tabs (with responses stripped) into `AppData` before the file write. Also strip responses when saving tabs to `WorkspaceEntry` during workspace switching.

**Tech Stack:** Rust, Dioxus 0.7, serde/serde_json

---

### Context: what already works

`WorkspaceEntry` already has `tabs`, `active_tab_id`, `next_tab_id`. `switch_workspace()` and `create_workspace()` in `models.rs` already save/restore tabs when switching between workspaces. The gaps are:

1. `AppData` is missing these fields, so tabs in the *current* workspace aren't persisted to disk.
2. `Workspace` is initialized at startup with a hardcoded default tab instead of reading from `AppData`.
3. The auto-save loop doesn't snapshot workspace tabs into `AppData`.
4. `switch_workspace`/`create_workspace` save tabs including responses — they should strip them.

---

### File Map

| File | Change |
|------|--------|
| `src/engine/models.rs` | Add 3 fields to `AppData` + `Default`; strip responses in `switch_workspace` and `create_workspace` |
| `src/main.rs` | Initialize `Workspace` from loaded `AppData`; snapshot tabs in save loop |

---

### Task 1: Add tab fields to `AppData` and strip responses in workspace switching

**Files:**
- Modify: `src/engine/models.rs`

- [ ] **Step 1: Write the failing test**

Add at the bottom of `src/engine/models.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_data_tab_fields_roundtrip() {
        let mut data = AppData::default();
        data.tabs = vec![Tab {
            id: 3,
            collection_ref: None,
            request: RequestState::new(HttpMethod::POST),
        }];
        data.active_tab_id = 3;
        data.next_tab_id = 4;

        let json = serde_json::to_string(&data).unwrap();
        let loaded: AppData = serde_json::from_str(&json).unwrap();

        assert_eq!(loaded.tabs.len(), 1);
        assert_eq!(loaded.tabs[0].id, 3);
        assert_eq!(loaded.active_tab_id, 3);
        assert_eq!(loaded.next_tab_id, 4);
    }

    #[test]
    fn app_data_missing_tab_fields_deserialize_to_defaults() {
        // Simulates loading an old save file that has no tab fields
        let json = r#"{
            "collections": [],
            "environments": [],
            "history": [],
            "window_state": null,
            "active_workspace_name": "Default",
            "active_workspace_id": "123",
            "other_workspaces": []
        }"#;

        let loaded: AppData = serde_json::from_str(json).unwrap();
        assert!(loaded.tabs.is_empty());
        assert_eq!(loaded.active_tab_id, 0);
        assert_eq!(loaded.next_tab_id, 0);
    }

    #[test]
    fn saved_tabs_have_no_response() {
        let mut tab = Tab {
            id: 1,
            collection_ref: None,
            request: RequestState::new(HttpMethod::GET),
        };
        tab.request.response = Some(ResponseData {
            status: 200,
            status_text: "OK".to_string(),
            body: "hello".to_string(),
            time_ms: 42,
            size_bytes: 5,
        });

        // Simulate the stripping that happens before saving
        let mut stripped = tab.clone();
        stripped.request.response = None;

        assert!(stripped.request.response.is_none());
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

```bash
cargo test --lib 2>&1 | head -40
```

Expected: compile error — `AppData` doesn't have `tabs`, `active_tab_id`, `next_tab_id` fields yet.

- [ ] **Step 3: Add the three fields to `AppData`**

In `src/engine/models.rs`, locate the `AppData` struct (around line 54) and add three fields after `other_workspaces`:

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppData {
    pub collections: Vec<CollectionItem>,
    pub environments: Vec<Environment>,
    pub history: Vec<RequestState>,
    pub window_state: Option<WindowState>,
    #[serde(default = "default_workspace_name")]
    pub active_workspace_name: String,
    #[serde(default = "new_workspace_id")]
    pub active_workspace_id: String,
    #[serde(default)]
    pub other_workspaces: Vec<WorkspaceEntry>,
    #[serde(default)]
    pub tabs: Vec<Tab>,
    #[serde(default)]
    pub active_tab_id: usize,
    #[serde(default)]
    pub next_tab_id: usize,
}
```

- [ ] **Step 4: Update `AppData::default()` to include the new fields**

Locate `impl Default for AppData` (around line 80) and add the three fields:

```rust
impl Default for AppData {
    fn default() -> Self {
        Self {
            collections: Vec::new(),
            environments: Vec::new(),
            history: Vec::new(),
            window_state: None,
            active_workspace_name: default_workspace_name(),
            active_workspace_id: new_workspace_id(),
            other_workspaces: Vec::new(),
            tabs: Vec::new(),
            active_tab_id: 0,
            next_tab_id: 0,
        }
    }
}
```

- [ ] **Step 5: Strip responses in `switch_workspace` and `create_workspace`**

In `switch_workspace` (around line 226), the `current` WorkspaceEntry is built with `tabs: workspace.tabs.clone()`. Replace that line with response-stripped tabs. The function currently looks like:

```rust
let current = WorkspaceEntry {
    id: app_data.active_workspace_id.clone(),
    name: app_data.active_workspace_name.clone(),
    collections: app_data.collections.clone(),
    environments: app_data.environments.clone(),
    history: app_data.history.clone(),
    tabs: workspace.tabs.clone(),
    active_tab_id: workspace.active_tab_id,
    next_tab_id: workspace.next_tab_id,
    selected_env_index: workspace.selected_env_index,
};
```

Change the `tabs` line:

```rust
    tabs: workspace.tabs.iter().map(|t| {
        let mut tab = t.clone();
        tab.request.response = None;
        tab
    }).collect(),
```

Do the same in `create_workspace` (around line 262), which has an identical `current` WorkspaceEntry construction — apply the same `tabs` change there.

- [ ] **Step 6: Run tests to verify they pass**

```bash
cargo test --lib 2>&1
```

Expected output includes:
```
test engine::models::tests::app_data_tab_fields_roundtrip ... ok
test engine::models::tests::app_data_missing_tab_fields_deserialize_to_defaults ... ok
test engine::models::tests::saved_tabs_have_no_response ... ok
```

- [ ] **Step 7: Verify the project compiles**

```bash
cargo check 2>&1
```

Expected: no errors.

- [ ] **Step 8: Commit**

```bash
git add src/engine/models.rs
git commit -m "feat: add tab persistence fields to AppData; strip responses in workspace switching"
```

---

### Task 2: Initialize `Workspace` from saved `AppData` on startup

**Files:**
- Modify: `src/main.rs`

- [ ] **Step 1: Locate the workspace initialization**

In `src/main.rs`, around line 95, find:

```rust
let mut workspace = use_signal(|| Workspace {
    tabs: vec![Tab { id: 1, request: RequestState::new(HttpMethod::GET), collection_ref: None }],
    active_tab_id: 1,
    next_tab_id: 2,
    active_view: AppView::Collections,
    selected_env_index: None,
    sidebar_width: 256.0,
    response_height: 300.0,
});
```

- [ ] **Step 2: Replace with saved-tab-aware initialization**

Replace the block above with:

```rust
let mut workspace = use_signal(|| {
    let saved = load_app_data();
    let (tabs, active_tab_id, next_tab_id) = if saved.tabs.is_empty() {
        (
            vec![Tab { id: 1, request: RequestState::new(HttpMethod::GET), collection_ref: None }],
            1usize,
            2usize,
        )
    } else {
        (saved.tabs, saved.active_tab_id, saved.next_tab_id)
    };
    Workspace {
        tabs,
        active_tab_id,
        next_tab_id,
        active_view: AppView::Collections,
        selected_env_index: None,
        sidebar_width: 256.0,
        response_height: 300.0,
    }
});
```

- [ ] **Step 3: Verify the project compiles**

```bash
cargo check 2>&1
```

Expected: no errors.

- [ ] **Step 4: Commit**

```bash
git add src/main.rs
git commit -m "feat: restore tabs from saved AppData on startup"
```

---

### Task 3: Snapshot workspace tabs in the auto-save loop

**Files:**
- Modify: `src/main.rs`

- [ ] **Step 1: Locate the save loop**

In `src/main.rs`, around line 63, find the `use_effect` containing the `spawn(async move { loop { ... } })` that saves window state. It currently captures only `app_data` and reads `app_data.read()`.

- [ ] **Step 2: Add `workspace` capture and tab snapshotting**

The current effect closure only moves `app_data`. Add `workspace` to the capture by referencing it inside the closure body. Replace the entire `use_effect` block with:

```rust
use_effect(move || {
    // Periodically save window state and tabs
    spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            let window = dioxus::desktop::window();
            let size = window.inner_size();
            let pos = window.outer_position().map(|p| p.to_logical::<f64>(window.scale_factor())).unwrap_or(dioxus::desktop::LogicalPosition::new(0.0, 0.0));

            let new_state = WindowState {
                width: size.width as f64,
                height: size.height as f64,
                x: pos.x,
                y: pos.y,
            };

            let mut needs_update = false;
            {
                let current = app_data.read();
                if current.window_state.as_ref() != Some(&new_state) {
                    needs_update = true;
                }
            }

            if needs_update {
                app_data.write().window_state = Some(new_state);
            }

            // Snapshot current tabs (strip responses before persisting)
            let tabs_snapshot: Vec<Tab> = workspace.read().tabs.iter().map(|t| {
                let mut tab = t.clone();
                tab.request.response = None;
                tab
            }).collect();
            let active_tab_id = workspace.read().active_tab_id;
            let next_tab_id = workspace.read().next_tab_id;
            {
                let mut data = app_data.write();
                data.tabs = tabs_snapshot;
                data.active_tab_id = active_tab_id;
                data.next_tab_id = next_tab_id;
            }
        }
    });
});
```

- [ ] **Step 3: Verify the project compiles**

```bash
cargo check 2>&1
```

Expected: no errors.

- [ ] **Step 4: Build and manually test**

```bash
cargo build 2>&1 | tail -5
```

Then launch the app, open 2-3 tabs, set different URLs/methods on each, select a specific active tab, close the app, reopen it. Verify:
- The same tabs are present
- URLs, methods, headers, body, auth are all restored
- The correct tab is active
- No response data is visible (response panel is empty)

- [ ] **Step 5: Commit**

```bash
git add src/main.rs
git commit -m "feat: persist workspace tabs in auto-save loop"
```
