# Tab Persistence Design

**Date:** 2026-04-04
**Status:** Approved

## Problem

Open tabs are ephemeral — they are lost when the app is closed and restarted. Users expect to reopen the app and see the same tabs they had open, with the same request configuration (URL, method, headers, body, auth) and the same active tab selected.

## Goal

Persist open tabs (request configuration only, not response data) across app restarts, per workspace.

## Approach

Option A: extend `AppData` and `WorkspaceEntry` with tab state fields, strip responses before saving, and restore tabs on startup. Leverages the existing 1-second auto-save loop and serde infrastructure with minimal new code.

---

## Data Model Changes

Add three fields to both `AppData` and `WorkspaceEntry` in `src/engine/models.rs`:

```rust
#[serde(default)]
pub tabs: Vec<Tab>,
#[serde(default)]
pub active_tab_id: usize,
#[serde(default)]
pub next_tab_id: usize,
```

`#[serde(default)]` ensures backward compatibility: old save files without these fields deserialize cleanly, producing an empty `tabs` vec (the app then creates a default tab as today).

---

## Save Logic

The existing 1-second auto-save loop in `main.rs` already reads `app_data` and calls `save_app_data`. Extend it to:

1. Read `workspace.tabs`, `workspace.active_tab_id`, `workspace.next_tab_id` from the `Workspace` signal.
2. Clone the tabs and set `response = None` on each (user requested configuration-only persistence).
3. Write them into `app_data.tabs`, `app_data.active_tab_id`, `app_data.next_tab_id` before saving.

No new save trigger is needed.

---

## Load Logic

On startup, after loading `AppData`:

- If `app_data.tabs` is non-empty: populate the `Workspace` signal with those tabs, `active_tab_id`, and `next_tab_id`.
- If `app_data.tabs` is empty (first launch or migrated old save): run the existing default-tab creation unchanged.

---

## Workspace Switching

When switching workspaces, the app already saves current collections/environments into the outgoing `WorkspaceEntry`. Extend this to also:

1. Clone current tabs, strip responses, save into `WorkspaceEntry.tabs`, `WorkspaceEntry.active_tab_id`, `WorkspaceEntry.next_tab_id`.
2. When loading the incoming workspace, restore its tabs using the same load logic above.

This gives each workspace its own independent set of persisted tabs.

---

## What Is Not Persisted

- `RequestState.response` — stripped before saving (set to `None`)
- `RequestState.is_loading` — already `#[serde(skip)]`, not affected

---

## Files to Change

| File | Change |
|------|--------|
| `src/engine/models.rs` | Add `tabs`, `active_tab_id`, `next_tab_id` to `AppData` and `WorkspaceEntry` |
| `src/main.rs` | Extend auto-save loop to snapshot tab state; extend startup load to restore tabs; extend workspace-switch logic to save/restore tabs |
