# Rename & Delete Any Folder

**Date:** 2026-06-05

## Problem

Rename is not available for any folder. Delete is only available for root-level collections. Users need both operations on any folder at any depth in the collection tree.

## Goals

- Add "Rename" to the context menu of every folder (root and nested).
- Add "Delete" to the context menu of every folder (root and nested).
- Inline rename: the folder name becomes an editable input in place; Enter confirms, Escape cancels.
- Delete shows a confirmation modal before removing.
- Two sibling folders with the same name must not accidentally trigger each other's rename or delete.

## Non-Goals

- Renaming or deleting requests (only folders).
- Bulk operations.

## Approach

Use a **`Vec<usize>` index path** to address every folder in the tree. An index path like `[0]` means `collections[0]`; `[0, 2]` means `collections[0].items[2]`. This is positionally unambiguous regardless of name collisions at any level.

---

## Data Layer (`engine/models.rs`)

Two new functions, following the same conventions as `add_item_to_path` and `update_request_at_path`:

### `rename_folder_at_index_path`

```
pub fn rename_folder_at_index_path(
    items: &mut Vec<CollectionItem>,
    index_path: &[usize],
    new_name: String,
) -> bool
```

- Navigate `items[index_path[0]]`, recurse with `index_path[1..]`.
- At the leaf, update `name` on the matching `CollectionItem::Folder`.
- Returns `true` on success, `false` if path is out of bounds or points to a request.

### `delete_folder_at_index_path`

```
pub fn delete_folder_at_index_path(
    items: &mut Vec<CollectionItem>,
    index_path: &[usize],
) -> bool
```

- Navigate to the parent (`index_path[..last]`), then call `parent_items.remove(last_index)`.
- Returns `true` on success.

---

## Component Layer (`components/sidebar.rs`)

### New signals in `Sidebar`

| Signal | Type | Purpose |
|---|---|---|
| `renaming_folder` | `Signal<Option<Vec<usize>>>` | Index path of the folder in rename mode (at most one at a time) |
| `rename_value` | `Signal<String>` | Live text of the rename input |
| `folder_to_delete` | `Signal<Option<Vec<usize>>>` | Replaces `collection_to_delete: Signal<Option<usize>>`; holds the index path of the folder pending deletion |

`collection_to_delete` is removed and replaced entirely by `folder_to_delete`.

### `CollectionEntry` — new props

| Prop | Type | Notes |
|---|---|---|
| `index_path` | `Vec<usize>` | Built as `vec![root_idx]` at root; `[...parent, child_idx]` for nested (using `enumerate` on `folder_items`) |
| `renaming_folder` | `Signal<Option<Vec<usize>>>` | Passed down |
| `rename_value` | `Signal<String>` | Passed down |
| `folder_to_delete` | `Signal<Option<Vec<usize>>>` | Passed down |

`root_idx: Option<usize>` is kept as-is (still needed for the "Update from URL" action).

### Context menu changes

Every folder (root and nested) gets:

- **Rename** item — sets `renaming_folder` to this folder's `index_path`, seeds `rename_value` with the current `folder_name`. Closes the menu.
- **Delete** item — sets `folder_to_delete` to this folder's `index_path`. Closes the menu.

The "Delete" item currently gated behind `if let Some(idx) = root_idx` is ungated. "Update from URL" remains gated behind `root_idx` + `source_url` (no change).

### Inline rename rendering

When `renaming_folder.read() == Some(index_path)`, replace the name `span` with:

```
input {
    autofocus: true,
    value: "{rename_value}",
    oninput: |e| rename_value.set(e.value()),
    onkeydown: |e| match e.key() {
        Key::Enter  => confirm_rename(),
        Key::Escape => renaming_folder.set(None),
        _           => {}
    },
    onblur: |_| renaming_folder.set(None),  // cancel on focus loss
}
```

`confirm_rename()`:
1. Trim `rename_value`; if empty, cancel.
2. Call `rename_folder_at_index_path(&mut app_data.write().collections, &index_path, trimmed)`.
3. Clear `renaming_folder`.

### Delete confirmation modal

Generalised from the current root-only modal:

- Reads the folder name by traversing `index_path` through `app_data.read().collections`.
- On confirm, calls `delete_folder_at_index_path(&mut app_data.write().collections, &index_path)`.
- Clears `folder_to_delete`.

---

## Edge Cases

| Scenario | Behaviour |
|---|---|
| Two sibling folders with the same name | Index path addresses by position, not name — no collision |
| Rename to empty string | No-op; rename is cancelled |
| Delete folder with nested children | Removes the whole subtree (standard `Vec::remove`) |
| Click outside rename input | `onblur` cancels rename |
| Rename while another folder's menu is open | `menu_open_collection` is cleared when rename starts |
