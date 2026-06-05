# Rename & Delete Any Folder — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add "Rename" and "Delete" to the context menu of every folder in the collection tree (root and nested), using index-path addressing to prevent same-name collisions.

**Architecture:** Two new model functions (`rename_folder_at_index_path`, `delete_folder_at_index_path`) navigate the tree by positional index rather than by name. The sidebar tracks a single `renaming_folder: Signal<Option<Vec<usize>>>` for inline rename and a `folder_to_delete: Signal<Option<Vec<usize>>>` for delete confirmation. `CollectionEntry` receives its `index_path: Vec<usize>` as a prop, built via `enumerate` at each level.

**Tech Stack:** Rust, Dioxus 0.6 (signals, RSX), existing `CollectionItem` enum in `engine/models.rs`.

---

## File Map

| File | Changes |
|---|---|
| `velvet/src/engine/models.rs` | Add `rename_folder_at_index_path`, `delete_folder_at_index_path`, `get_folder_name_at_index_path`; add unit tests |
| `velvet/src/components/sidebar.rs` | Replace `collection_to_delete` signal; add `renaming_folder`, `rename_value`, `folder_to_delete` signals; add `index_path` + new signal props to `CollectionEntry`; update context menu, folder row rendering, delete modal |

---

## Task 1: Data functions — `rename_folder_at_index_path`

**Files:**
- Modify: `velvet/src/engine/models.rs`

- [ ] **Step 1: Write the failing tests**

Add inside the existing `#[cfg(test)] mod tests { ... }` block at the bottom of `velvet/src/engine/models.rs`:

```rust
#[test]
fn rename_folder_root_by_index() {
    let mut items = vec![
        CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
        CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
    ];
    assert!(rename_folder_at_index_path(&mut items, &[1], "B".to_string()));
    // index 0 is untouched
    assert!(matches!(&items[0], CollectionItem::Folder { name, .. } if name == "A"));
    // index 1 is renamed
    assert!(matches!(&items[1], CollectionItem::Folder { name, .. } if name == "B"));
}

#[test]
fn rename_folder_nested_by_index() {
    let mut items = vec![
        CollectionItem::Folder {
            name: "Root".to_string(),
            items: vec![
                CollectionItem::Folder { name: "Child".to_string(), items: vec![], source_url: None },
            ],
            source_url: None,
        },
    ];
    assert!(rename_folder_at_index_path(&mut items, &[0, 0], "NewChild".to_string()));
    if let CollectionItem::Folder { items: children, .. } = &items[0] {
        assert!(matches!(&children[0], CollectionItem::Folder { name, .. } if name == "NewChild"));
    } else {
        panic!("expected folder");
    }
}

#[test]
fn rename_folder_out_of_bounds_returns_false() {
    let mut items = vec![
        CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
    ];
    assert!(!rename_folder_at_index_path(&mut items, &[5], "B".to_string()));
}

#[test]
fn rename_folder_empty_path_returns_false() {
    let mut items = vec![
        CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
    ];
    assert!(!rename_folder_at_index_path(&mut items, &[], "B".to_string()));
}
```

- [ ] **Step 2: Run tests — expect compile error (function not yet defined)**

```bash
cd velvet && cargo test engine::models::tests::rename_folder 2>&1 | tail -20
```

Expected: error `cannot find function rename_folder_at_index_path`.

- [ ] **Step 3: Implement `rename_folder_at_index_path`**

Add before the `#[cfg(test)]` block in `velvet/src/engine/models.rs`:

```rust
pub fn rename_folder_at_index_path(
    items: &mut Vec<CollectionItem>,
    index_path: &[usize],
    new_name: String,
) -> bool {
    if index_path.is_empty() {
        return false;
    }
    let idx = index_path[0];
    if idx >= items.len() {
        return false;
    }
    if index_path.len() == 1 {
        if let CollectionItem::Folder { name, .. } = &mut items[idx] {
            *name = new_name;
            return true;
        }
        return false;
    }
    if let CollectionItem::Folder { items: sub_items, .. } = &mut items[idx] {
        return rename_folder_at_index_path(sub_items, &index_path[1..], new_name);
    }
    false
}
```

- [ ] **Step 4: Run tests — expect PASS**

```bash
cd velvet && cargo test engine::models::tests::rename_folder 2>&1 | tail -10
```

Expected: all 4 `rename_folder_*` tests pass.

- [ ] **Step 5: Commit**

```bash
git add velvet/src/engine/models.rs
git commit -m "feat: add rename_folder_at_index_path to models"
```

---

## Task 2: Data functions — `delete_folder_at_index_path` and `get_folder_name_at_index_path`

**Files:**
- Modify: `velvet/src/engine/models.rs`

- [ ] **Step 1: Write the failing tests**

Add inside the `#[cfg(test)] mod tests` block:

```rust
#[test]
fn delete_folder_root_by_index() {
    let mut items = vec![
        CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
        CollectionItem::Folder { name: "B".to_string(), items: vec![], source_url: None },
    ];
    assert!(delete_folder_at_index_path(&mut items, &[0]));
    assert_eq!(items.len(), 1);
    assert!(matches!(&items[0], CollectionItem::Folder { name, .. } if name == "B"));
}

#[test]
fn delete_folder_same_name_siblings_uses_index() {
    let mut items = vec![
        CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
        CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
    ];
    // delete the first "A" by index
    assert!(delete_folder_at_index_path(&mut items, &[0]));
    assert_eq!(items.len(), 1);
    assert!(matches!(&items[0], CollectionItem::Folder { name, .. } if name == "A"));
}

#[test]
fn delete_folder_nested_by_index() {
    let mut items = vec![
        CollectionItem::Folder {
            name: "Root".to_string(),
            items: vec![
                CollectionItem::Folder { name: "Child".to_string(), items: vec![], source_url: None },
            ],
            source_url: None,
        },
    ];
    assert!(delete_folder_at_index_path(&mut items, &[0, 0]));
    if let CollectionItem::Folder { items: children, .. } = &items[0] {
        assert!(children.is_empty());
    } else {
        panic!("expected folder");
    }
}

#[test]
fn delete_folder_out_of_bounds_returns_false() {
    let mut items = vec![
        CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
    ];
    assert!(!delete_folder_at_index_path(&mut items, &[5]));
}

#[test]
fn get_folder_name_root() {
    let items = vec![
        CollectionItem::Folder { name: "Alpha".to_string(), items: vec![], source_url: None },
    ];
    assert_eq!(get_folder_name_at_index_path(&items, &[0]), Some("Alpha".to_string()));
}

#[test]
fn get_folder_name_nested() {
    let items = vec![
        CollectionItem::Folder {
            name: "Root".to_string(),
            items: vec![
                CollectionItem::Folder { name: "Sub".to_string(), items: vec![], source_url: None },
            ],
            source_url: None,
        },
    ];
    assert_eq!(get_folder_name_at_index_path(&items, &[0, 0]), Some("Sub".to_string()));
}

#[test]
fn get_folder_name_out_of_bounds() {
    let items = vec![
        CollectionItem::Folder { name: "A".to_string(), items: vec![], source_url: None },
    ];
    assert_eq!(get_folder_name_at_index_path(&items, &[9]), None);
}
```

- [ ] **Step 2: Run tests — expect compile error**

```bash
cd velvet && cargo test engine::models::tests::delete_folder 2>&1 | tail -10
cd velvet && cargo test engine::models::tests::get_folder_name 2>&1 | tail -10
```

Expected: errors `cannot find function delete_folder_at_index_path` and `get_folder_name_at_index_path`.

- [ ] **Step 3: Implement `delete_folder_at_index_path`**

Add to `velvet/src/engine/models.rs` (after `rename_folder_at_index_path`):

```rust
pub fn delete_folder_at_index_path(
    items: &mut Vec<CollectionItem>,
    index_path: &[usize],
) -> bool {
    if index_path.is_empty() {
        return false;
    }
    let idx = index_path[0];
    if idx >= items.len() {
        return false;
    }
    if index_path.len() == 1 {
        if matches!(items[idx], CollectionItem::Folder { .. }) {
            items.remove(idx);
            return true;
        }
        return false;
    }
    if let CollectionItem::Folder { items: sub_items, .. } = &mut items[idx] {
        return delete_folder_at_index_path(sub_items, &index_path[1..]);
    }
    false
}
```

- [ ] **Step 4: Implement `get_folder_name_at_index_path`**

Add to `velvet/src/engine/models.rs` (after `delete_folder_at_index_path`):

```rust
pub fn get_folder_name_at_index_path(
    items: &[CollectionItem],
    index_path: &[usize],
) -> Option<String> {
    if index_path.is_empty() {
        return None;
    }
    let idx = index_path[0];
    if let Some(CollectionItem::Folder { name, items: sub_items, .. }) = items.get(idx) {
        if index_path.len() == 1 {
            Some(name.clone())
        } else {
            get_folder_name_at_index_path(sub_items, &index_path[1..])
        }
    } else {
        None
    }
}
```

- [ ] **Step 5: Run all tests — expect PASS**

```bash
cd velvet && cargo test 2>&1 | tail -15
```

Expected: all tests pass (17 existing + 11 new = 28).

- [ ] **Step 6: Commit**

```bash
git add velvet/src/engine/models.rs
git commit -m "feat: add delete and name-lookup functions by index path"
```

---

## Task 3: Update Sidebar signals and `CollectionEntry` props

**Files:**
- Modify: `velvet/src/components/sidebar.rs`

- [ ] **Step 1: Update imports at top of `sidebar.rs`**

Replace the existing models import line:

```rust
use crate::engine::models::{AppData, Workspace, AppView, HttpMethod, CollectionItem, Environment, switch_workspace, create_workspace};
```

with:

```rust
use crate::engine::models::{AppData, Workspace, AppView, HttpMethod, CollectionItem, Environment, switch_workspace, create_workspace, rename_folder_at_index_path, delete_folder_at_index_path, get_folder_name_at_index_path};
```

- [ ] **Step 2: Replace `collection_to_delete` signal; add `renaming_folder`, `rename_value`, `folder_to_delete`**

In `Sidebar`, find and remove:
```rust
let mut collection_to_delete = use_signal(|| Option::<usize>::None);
```

Add in its place:
```rust
let mut folder_to_delete = use_signal(|| Option::<Vec<usize>>::None);
let mut renaming_folder = use_signal(|| Option::<Vec<usize>>::None);
let mut rename_value = use_signal(|| String::new());
```

- [ ] **Step 3: Replace the delete confirmation modal**

Find the entire `let modal = if let Some(idx_to_del) = collection_to_delete.read().clone() { ... } else { rsx! {} };` block and replace it with:

```rust
let modal = if let Some(path) = folder_to_delete.read().clone() {
    let col_name = get_folder_name_at_index_path(&app_data.read().collections, &path)
        .unwrap_or_else(|| "Unknown".to_string());
    let path_for_delete = path.clone();
    rsx! {
        div {
            class: "fixed inset-0 bg-slate-900/80 backdrop-blur-sm z-[60] flex items-center justify-center p-4",
            onclick: move |_| folder_to_delete.set(None),
            div {
                class: "bg-slate-800 border border-slate-700 w-full max-w-sm rounded-xl shadow-2xl overflow-hidden flex flex-col",
                onclick: move |e| e.stop_propagation(),
                div { class: "p-6 flex flex-col gap-4",
                    div { class: "flex items-center gap-3 text-red-500",
                        Trash2 { size: 24 }
                        h3 { class: "font-bold text-lg text-slate-100", "Delete Folder" }
                    }
                    p { class: "text-sm text-slate-400",
                        "Are you sure you want to delete '"
                        span { class: "text-slate-200 font-medium", "{col_name}" }
                        "'? This action cannot be undone."
                    }
                }
                div { class: "p-4 bg-slate-800/50 border-t border-slate-700 flex justify-end gap-3",
                    button {
                        class: "px-4 py-2 text-sm font-medium text-slate-400 hover:text-slate-200 transition-colors",
                        onclick: move |_| folder_to_delete.set(None),
                        "Cancel"
                    }
                    button {
                        class: "px-4 py-2 bg-red-600 hover:bg-red-500 text-white rounded-lg text-sm font-bold transition-colors",
                        onclick: move |_| {
                            delete_folder_at_index_path(&mut app_data.write().collections, &path_for_delete);
                            folder_to_delete.set(None);
                        },
                        "Delete"
                    }
                }
            }
        }
    }
} else {
    rsx! {}
};
```

- [ ] **Step 4: Update the root-level `CollectionEntry` call**

Find the `for (idx, item) in collections.iter().cloned().enumerate()` loop in `Sidebar` (inside the `if active_view == AppView::Collections` block) and update the `CollectionEntry` call to:
- Replace `collection_to_delete: collection_to_delete` with `folder_to_delete: folder_to_delete`
- Add three new props: `index_path`, `renaming_folder`, `rename_value`

```rust
for (idx, item) in collections.iter().cloned().enumerate() {
    CollectionEntry {
        item: item,
        parent_path: String::new(),
        parent_state_key: String::new(),
        depth: 0,
        app_data: app_data,
        workspace: workspace,
        expanded_collections: expanded_collections,
        root_idx: Some(idx),
        menu_open_collection: menu_open_collection,
        is_updating_collection: is_updating_collection,
        folder_to_delete: folder_to_delete,
        update_error: update_error,
        is_creating_nested_folder: is_creating_nested_folder,
        is_creating_nested_request: is_creating_nested_request,
        index_path: vec![idx],
        renaming_folder: renaming_folder,
        rename_value: rename_value,
    }
}
```

- [ ] **Step 5: Add new props to `CollectionEntry` component signature**

Find the `#[component] fn CollectionEntry(` definition and:
- Replace `collection_to_delete: Signal<Option<usize>>,` with `folder_to_delete: Signal<Option<Vec<usize>>>,`
- Add three new props after `is_creating_nested_request`:

```rust
#[component]
fn CollectionEntry(
    item: CollectionItem,
    parent_path: String,
    parent_state_key: String,
    depth: usize,
    app_data: Signal<AppData>,
    workspace: Signal<Workspace>,
    expanded_collections: Signal<std::collections::HashSet<String>>,
    root_idx: Option<usize>,
    menu_open_collection: Signal<Option<String>>,
    is_updating_collection: Signal<Option<usize>>,
    folder_to_delete: Signal<Option<Vec<usize>>>,
    update_error: Signal<Option<String>>,
    is_creating_nested_folder: Signal<Option<(String, String)>>,
    is_creating_nested_request: Signal<Option<(String, String)>>,
    index_path: Vec<usize>,
    renaming_folder: Signal<Option<Vec<usize>>>,
    rename_value: Signal<String>,
) -> Element {
```

- [ ] **Step 6: Update the nested `CollectionEntry` call to pass new props**

Inside `CollectionEntry`'s folder branch, find the nested `for child in folder_items.iter().cloned()` loop and change it to use `enumerate`. Replace the entire nested loop:

```rust
for (child_idx, child) in folder_items.iter().cloned().enumerate() {
    {
        let mut child_path = index_path.clone();
        child_path.push(child_idx);
        rsx! {
            CollectionEntry {
                item: child,
                parent_path: nav_path.clone(),
                parent_state_key: state_key.clone(),
                depth: depth + 1,
                app_data: app_data,
                workspace: workspace,
                expanded_collections: expanded_collections,
                root_idx: None,
                menu_open_collection: menu_open_collection,
                is_updating_collection: is_updating_collection,
                folder_to_delete: folder_to_delete,
                update_error: update_error,
                is_creating_nested_folder: is_creating_nested_folder,
                is_creating_nested_request: is_creating_nested_request,
                index_path: child_path,
                renaming_folder: renaming_folder,
                rename_value: rename_value,
            }
        }
    }
}
```

- [ ] **Step 7: Verify compile**

```bash
cd velvet && cargo build -p velvet 2>&1 | grep -E "^error" | head -20
```

Expected: no errors. Fix any compile errors before proceeding.

- [ ] **Step 8: Commit**

```bash
git add velvet/src/components/sidebar.rs velvet/src/engine/models.rs
git commit -m "refactor: generalise folder signals to index-path based addressing"
```

---

## Task 4: Add Rename — context menu item and inline input

**Files:**
- Modify: `velvet/src/components/sidebar.rs`

- [ ] **Step 1: Capture needed clones before the RSX block in `CollectionEntry`'s folder branch**

After the existing `let sk_for_new_req = state_key.clone();` line, add:

```rust
let index_path_for_rename = index_path.clone();
let folder_name_for_rename = folder_name.clone();
let index_path_for_display = index_path.clone();
```

- [ ] **Step 2: Add "Rename" button to the context menu**

Inside the context menu `div` (the one with `class: "absolute right-0 top-full ..."`), add the Rename button **before** the existing "New Folder" button:

```rust
button {
    class: "w-full text-left px-3 py-1.5 text-[0.65rem] text-slate-300 hover:bg-slate-700 flex items-center gap-2 border-b border-slate-700",
    onclick: move |e| {
        e.stop_propagation();
        rename_value.set(folder_name_for_rename.clone());
        renaming_folder.set(Some(index_path_for_rename.clone()));
        menu_open_collection.set(None);
    },
    Pencil { size: 10 }
    "Rename"
}
```

- [ ] **Step 3: Replace the static name span with conditional inline-edit rendering**

Find the folder name span inside the folder row div:
```rust
span { class: "font-medium truncate flex-1", "{folder_name}" }
```

Replace it with:

```rust
if renaming_folder.read().as_ref() == Some(&index_path_for_display) {
    {
        let index_path_for_confirm = index_path_for_display.clone();
        rsx! {
            input {
                class: "font-medium flex-1 bg-slate-700 text-slate-100 text-[0.7rem] rounded px-1 outline-none border border-blue-500 min-w-0",
                autofocus: true,
                value: "{rename_value}",
                onclick: move |e| e.stop_propagation(),
                oninput: move |e| rename_value.set(e.value()),
                onkeydown: move |e| {
                    if e.key() == Key::Enter {
                        let trimmed = rename_value.read().trim().to_string();
                        if !trimmed.is_empty() {
                            rename_folder_at_index_path(
                                &mut app_data.write().collections,
                                &index_path_for_confirm,
                                trimmed,
                            );
                        }
                        renaming_folder.set(None);
                    } else if e.key() == Key::Escape {
                        renaming_folder.set(None);
                    }
                },
                onblur: move |_| renaming_folder.set(None),
            }
        }
    }
} else {
    rsx! {
        span { class: "font-medium truncate flex-1", "{folder_name}" }
    }
}
```

- [ ] **Step 4: Verify compile**

```bash
cd velvet && cargo build -p velvet 2>&1 | grep -E "^error" | head -20
```

Expected: no errors.

- [ ] **Step 5: Commit**

```bash
git add velvet/src/components/sidebar.rs
git commit -m "feat: add inline rename to all folders via context menu"
```

---

## Task 5: Add Delete to all folders

**Files:**
- Modify: `velvet/src/components/sidebar.rs`

- [ ] **Step 1: Capture index path clone for delete**

After the existing clones added in Task 4, add:

```rust
let index_path_for_delete = index_path.clone();
```

- [ ] **Step 2: Ungate the Delete button from `root_idx`**

Find the existing Delete button block inside the context menu. It currently looks like:

```rust
if let Some(idx) = root_idx {
    if let Some(url) = current_source_url.clone() {
        // Update button ...
    }
    button {
        class: "w-full text-left px-3 py-1.5 text-[0.65rem] text-red-400 hover:bg-slate-700 flex items-center gap-2",
        onclick: move |e| {
            e.stop_propagation();
            collection_to_delete.set(Some(idx));
            menu_open_collection.set(None);
        },
        Trash2 { size: 10 }
        "Delete"
    }
}
```

Replace the entire `if let Some(idx) = root_idx` block with:

```rust
if let Some(idx) = root_idx {
    if let Some(url) = current_source_url.clone() {
        button {
            class: "w-full text-left px-3 py-1.5 text-[0.65rem] text-blue-400 hover:bg-slate-700 flex items-center gap-2",
            onclick: move |e| {
                e.stop_propagation();
                let url = url.clone();
                is_updating_collection.set(Some(idx));
                menu_open_collection.set(None);

                spawn(async move {
                    match reqwest::get(&url).await {
                        Ok(resp) => {
                            match resp.text().await {
                                Ok(text) => {
                                    match parse_openapi(&text, Some(url)) {
                                        Ok(new_col) => {
                                            let mut data = app_data.write();
                                            if idx < data.collections.len() {
                                                data.collections[idx] = new_col;
                                            }
                                        }
                                        Err(e) => {
                                            update_error.set(Some(format!("Failed to parse: {}", e)));
                                        }
                                    }
                                }
                                Err(e) => {
                                    update_error.set(Some(format!("Failed to read: {}", e)));
                                }
                            }
                        }
                        Err(e) => {
                            update_error.set(Some(format!("Failed to fetch: {}", e)));
                        }
                    }
                    is_updating_collection.set(None);
                });
            },
            RotateCw { size: 10 }
            "Update"
        }
    }
}
button {
    class: "w-full text-left px-3 py-1.5 text-[0.65rem] text-red-400 hover:bg-slate-700 flex items-center gap-2",
    onclick: move |e| {
        e.stop_propagation();
        folder_to_delete.set(Some(index_path_for_delete.clone()));
        menu_open_collection.set(None);
    },
    Trash2 { size: 10 }
    "Delete"
}
```

- [ ] **Step 3: Verify compile**

```bash
cd velvet && cargo build -p velvet 2>&1 | grep -E "^error" | head -20
```

Expected: no errors.

- [ ] **Step 4: Run all tests**

```bash
cd velvet && cargo test 2>&1 | tail -15
```

Expected: all 28 tests pass.

- [ ] **Step 5: Commit**

```bash
git add velvet/src/components/sidebar.rs
git commit -m "feat: add delete to all nested folders"
```
