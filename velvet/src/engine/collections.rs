//! Operations on the collection tree that address items by index path (the
//! position of each ancestor in its parent's `items`), plus keeping open
//! tabs pointed at the right saved request when the tree changes.
//!
//! Tabs refer to a saved request by `(folder name path, request name)`, e.g.
//! `("Auth API/User Management", "Get User Profile")`, so renaming, moving or
//! deleting an item has to retarget the tabs that point into it.

use crate::engine::models::{CollectionItem, Tab};

pub fn item_name(item: &CollectionItem) -> &str {
    match item {
        CollectionItem::Folder { name, .. } => name,
        CollectionItem::Request(name, _) => name,
    }
}

pub fn item_at<'a>(
    items: &'a [CollectionItem],
    index_path: &[usize],
) -> Option<&'a CollectionItem> {
    let (&first, rest) = index_path.split_first()?;
    let item = items.get(first)?;
    if rest.is_empty() {
        return Some(item);
    }
    match item {
        CollectionItem::Folder { items, .. } => item_at(items, rest),
        CollectionItem::Request(..) => None,
    }
}

fn item_at_mut<'a>(
    items: &'a mut [CollectionItem],
    index_path: &[usize],
) -> Option<&'a mut CollectionItem> {
    let (&first, rest) = index_path.split_first()?;
    let item = items.get_mut(first)?;
    if rest.is_empty() {
        return Some(item);
    }
    match item {
        CollectionItem::Folder { items, .. } => item_at_mut(items, rest),
        CollectionItem::Request(..) => None,
    }
}

/// Children of the folder at `folder_path`; an empty path is the root list.
pub fn folder_items<'a>(
    items: &'a [CollectionItem],
    folder_path: &[usize],
) -> Option<&'a [CollectionItem]> {
    if folder_path.is_empty() {
        return Some(items);
    }
    match item_at(items, folder_path)? {
        CollectionItem::Folder { items, .. } => Some(items),
        CollectionItem::Request(..) => None,
    }
}

fn folder_items_mut<'a>(
    items: &'a mut Vec<CollectionItem>,
    folder_path: &[usize],
) -> Option<&'a mut Vec<CollectionItem>> {
    if folder_path.is_empty() {
        return Some(items);
    }
    match item_at_mut(items, folder_path)? {
        CollectionItem::Folder { items, .. } => Some(items),
        CollectionItem::Request(..) => None,
    }
}

/// The `"A/B/C"` name path that tabs use for the folder at `folder_path`.
pub fn folder_name_path(items: &[CollectionItem], folder_path: &[usize]) -> Option<String> {
    let mut names = Vec::with_capacity(folder_path.len());
    for depth in 1..=folder_path.len() {
        names.push(item_name(item_at(items, &folder_path[..depth])?).to_string());
    }
    Some(names.join("/"))
}

/// Index path of the folder whose name path is `name_path` ("A/B").
pub fn find_folder_by_name_path(items: &[CollectionItem], name_path: &str) -> Option<Vec<usize>> {
    let mut current = items;
    let mut index_path = Vec::new();
    for segment in name_path.split('/').filter(|s| !s.is_empty()) {
        let (idx, children) = current
            .iter()
            .enumerate()
            .find_map(|(i, item)| match item {
                CollectionItem::Folder { name, items, .. } if name == segment => {
                    Some((i, items.as_slice()))
                }
                _ => None,
            })?;
        index_path.push(idx);
        current = children;
    }
    if index_path.is_empty() {
        None
    } else {
        Some(index_path)
    }
}

/// Whether a request called `name` already exists directly in the folder.
pub fn folder_has_request(items: &[CollectionItem], folder_path: &[usize], name: &str) -> bool {
    folder_items(items, folder_path)
        .map(|children| {
            children
                .iter()
                .any(|c| matches!(c, CollectionItem::Request(n, _) if n == name))
        })
        .unwrap_or(false)
}

/// `base`, or `base copy`, `base copy 2`, … whichever is free among the
/// same kind of item (folder or request) in `siblings`.
pub fn unique_copy_name(siblings: &[CollectionItem], base: &str, is_folder: bool) -> String {
    let taken = |candidate: &str| {
        siblings.iter().any(|s| {
            matches!(s, CollectionItem::Folder { .. }) == is_folder && item_name(s) == candidate
        })
    };
    let mut candidate = format!("{} copy", base);
    let mut n = 2;
    while taken(&candidate) {
        candidate = format!("{} copy {}", base, n);
        n += 1;
    }
    candidate
}

/// Renames the folder or request at `index_path`. Returns false if the path
/// is invalid or a sibling request already has that name (requests are
/// identified by name within their folder).
pub fn rename_item(items: &mut Vec<CollectionItem>, index_path: &[usize], new_name: &str) -> bool {
    let Some((&last, parent)) = index_path.split_last() else {
        return false;
    };
    let Some(siblings) = folder_items_mut(items, parent) else {
        return false;
    };
    let clash = siblings
        .iter()
        .enumerate()
        .any(|(i, s)| i != last && matches!(s, CollectionItem::Request(n, _) if n == new_name));
    match siblings.get_mut(last) {
        Some(CollectionItem::Folder { name, .. }) => {
            *name = new_name.to_string();
            true
        }
        Some(CollectionItem::Request(name, request)) if !clash => {
            *name = new_name.to_string();
            request.name = new_name.to_string();
            true
        }
        _ => false,
    }
}

pub fn remove_item(
    items: &mut Vec<CollectionItem>,
    index_path: &[usize],
) -> Option<CollectionItem> {
    let (&last, parent) = index_path.split_last()?;
    let siblings = folder_items_mut(items, parent)?;
    if last < siblings.len() {
        Some(siblings.remove(last))
    } else {
        None
    }
}

/// Inserts a copy of the item right after it, named "… copy". Returns the
/// copy's index path.
pub fn duplicate_item(items: &mut Vec<CollectionItem>, index_path: &[usize]) -> Option<Vec<usize>> {
    let (&last, parent) = index_path.split_last()?;
    let siblings = folder_items_mut(items, parent)?;
    let mut copy = siblings.get(last)?.clone();
    match &mut copy {
        CollectionItem::Folder { name, .. } => {
            *name = unique_copy_name(siblings, name, true);
        }
        CollectionItem::Request(name, request) => {
            *name = unique_copy_name(siblings, name, false);
            request.name = name.clone();
        }
    }
    siblings.insert(last + 1, copy);
    let mut new_path = parent.to_vec();
    new_path.push(last + 1);
    Some(new_path)
}

/// Appends `item` to the folder at `folder_path` (empty = top level).
pub fn append_to_folder(
    items: &mut Vec<CollectionItem>,
    folder_path: &[usize],
    item: CollectionItem,
) -> Option<Vec<usize>> {
    let children = folder_items_mut(items, folder_path)?;
    children.push(item);
    let mut new_path = folder_path.to_vec();
    new_path.push(children.len() - 1);
    Some(new_path)
}

/// Replaces the saved request at `index_path`, keeping its name.
pub fn replace_request(
    items: &mut Vec<CollectionItem>,
    index_path: &[usize],
    request: crate::engine::models::RequestState,
) -> bool {
    match item_at_mut(items, index_path) {
        Some(CollectionItem::Request(name, saved)) => {
            let mut request = request;
            request.name = name.clone();
            request.response = None;
            request.is_loading = false;
            *saved = request;
            true
        }
        _ => false,
    }
}

/// Why a move can't happen, for showing in the move dialog.
#[derive(Debug, Clone, PartialEq)]
pub enum MoveError {
    InvalidPath,
    IntoItself,
    RequestAtTopLevel,
    NameTaken(String),
}

impl std::fmt::Display for MoveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MoveError::InvalidPath => write!(f, "That item no longer exists."),
            MoveError::IntoItself => write!(f, "A folder can't be moved into itself."),
            MoveError::RequestAtTopLevel => {
                write!(f, "Requests have to live inside a collection or folder.")
            }
            MoveError::NameTaken(name) => write!(
                f,
                "The destination already has a request named \"{}\".",
                name
            ),
        }
    }
}

/// Checks a move without performing it.
pub fn check_move(
    items: &[CollectionItem],
    from: &[usize],
    to_folder: &[usize],
) -> Result<(), MoveError> {
    let item = item_at(items, from).ok_or(MoveError::InvalidPath)?;
    folder_items(items, to_folder).ok_or(MoveError::InvalidPath)?;
    if to_folder.starts_with(from) {
        return Err(MoveError::IntoItself);
    }
    if let CollectionItem::Request(name, _) = item {
        if to_folder.is_empty() {
            return Err(MoveError::RequestAtTopLevel);
        }
        if to_folder != &from[..from.len() - 1] && folder_has_request(items, to_folder, name) {
            return Err(MoveError::NameTaken(name.clone()));
        }
    }
    Ok(())
}

/// Moves the item at `from` to the end of the folder at `to_folder` (empty =
/// top level). Returns the item's new index path.
pub fn move_item(
    items: &mut Vec<CollectionItem>,
    from: &[usize],
    to_folder: &[usize],
) -> Result<Vec<usize>, MoveError> {
    check_move(items, from, to_folder)?;
    let item = remove_item(items, from).ok_or(MoveError::InvalidPath)?;
    let to_folder = path_after_removal(to_folder, from);
    append_to_folder(items, &to_folder, item).ok_or(MoveError::InvalidPath)
}

/// Adjusts `path` for the removal of the item at `removed`: a later sibling
/// of `removed` (or anything inside one) shifts up by one.
fn path_after_removal(path: &[usize], removed: &[usize]) -> Vec<usize> {
    let mut adjusted = path.to_vec();
    let depth = removed.len() - 1;
    if path.len() > depth && path[..depth] == removed[..depth] && path[depth] > removed[depth] {
        adjusted[depth] -= 1;
    }
    adjusted
}

/// Points tabs saved under folder `old_prefix` (or a subfolder of it) at
/// `new_prefix` instead; `None` turns them back into unsaved drafts.
pub fn retarget_folder_tabs(tabs: &mut [Tab], old_prefix: &str, new_prefix: Option<&str>) {
    for tab in tabs.iter_mut() {
        let Some((folder, name)) = tab.collection_ref.clone() else {
            continue;
        };
        let rest = if folder == old_prefix {
            Some("")
        } else {
            folder
                .strip_prefix(old_prefix)
                .filter(|r| r.starts_with('/'))
        };
        if let Some(rest) = rest {
            tab.collection_ref = new_prefix.map(|p| (format!("{}{}", p, rest), name));
        }
    }
}

/// Points tabs open on request `old` at `new`; `None` turns them into drafts.
pub fn retarget_request_tabs(
    tabs: &mut [Tab],
    old: &(String, String),
    new: Option<(String, String)>,
) {
    for tab in tabs.iter_mut() {
        if tab.collection_ref.as_ref() == Some(old) {
            tab.collection_ref = new.clone();
            if let Some((_, name)) = &new {
                tab.request.name = name.clone();
            }
        }
    }
}

/// What tabs use to address the item at `index_path`.
enum TabTarget {
    Folder(String),
    Request((String, String)),
}

fn tab_target(items: &[CollectionItem], index_path: &[usize]) -> Option<TabTarget> {
    match item_at(items, index_path)? {
        CollectionItem::Folder { .. } => folder_name_path(items, index_path).map(TabTarget::Folder),
        CollectionItem::Request(name, _) => {
            let parent = folder_name_path(items, &index_path[..index_path.len() - 1])?;
            Some(TabTarget::Request((parent, name.clone())))
        }
    }
}

/// Re-points tabs that addressed `before` (computed before a change) at the
/// item now at `after_path`, or turns them into drafts when it's gone.
fn retarget(
    items: &[CollectionItem],
    tabs: &mut [Tab],
    before: Option<TabTarget>,
    after_path: Option<&[usize]>,
) {
    let after = after_path.and_then(|p| tab_target(items, p));
    match (before, after) {
        (Some(TabTarget::Folder(old)), Some(TabTarget::Folder(new))) => {
            retarget_folder_tabs(tabs, &old, Some(&new))
        }
        (Some(TabTarget::Folder(old)), _) => retarget_folder_tabs(tabs, &old, None),
        (Some(TabTarget::Request(old)), Some(TabTarget::Request(new))) => {
            retarget_request_tabs(tabs, &old, Some(new))
        }
        (Some(TabTarget::Request(old)), _) => retarget_request_tabs(tabs, &old, None),
        (None, _) => {}
    }
}

/// [`rename_item`], keeping open tabs attached.
pub fn rename_item_and_tabs(
    items: &mut Vec<CollectionItem>,
    tabs: &mut [Tab],
    index_path: &[usize],
    new_name: &str,
) -> bool {
    let before = tab_target(items, index_path);
    let renamed = rename_item(items, index_path, new_name);
    if renamed {
        retarget(items, tabs, before, Some(index_path));
    }
    renamed
}

/// [`remove_item`]; tabs that were open on it become unsaved drafts.
pub fn remove_item_and_tabs(
    items: &mut Vec<CollectionItem>,
    tabs: &mut [Tab],
    index_path: &[usize],
) -> Option<CollectionItem> {
    let before = tab_target(items, index_path);
    let removed = remove_item(items, index_path)?;
    retarget(items, tabs, before, None);
    Some(removed)
}

/// [`move_item`], keeping open tabs attached.
pub fn move_item_and_tabs(
    items: &mut Vec<CollectionItem>,
    tabs: &mut [Tab],
    from: &[usize],
    to_folder: &[usize],
) -> Result<Vec<usize>, MoveError> {
    let before = tab_target(items, from);
    let new_path = move_item(items, from, to_folder)?;
    retarget(items, tabs, before, Some(&new_path));
    Ok(new_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::models::{HttpMethod, RequestState};

    fn req(name: &str) -> CollectionItem {
        let mut r = RequestState::new(HttpMethod::GET);
        r.name = name.to_string();
        CollectionItem::Request(name.to_string(), r)
    }

    fn folder(name: &str, items: Vec<CollectionItem>) -> CollectionItem {
        CollectionItem::Folder {
            name: name.to_string(),
            items,
            source_url: None,
            variables: vec![],
            auth: Default::default(),
        }
    }

    fn tree() -> Vec<CollectionItem> {
        vec![
            folder(
                "Auth",
                vec![
                    req("Login"),
                    folder("Users", vec![req("Get"), req("Delete")]),
                ],
            ),
            folder("Orders", vec![req("List")]),
        ]
    }

    fn tab(id: usize, folder: &str, name: &str) -> Tab {
        let mut request = RequestState::new(HttpMethod::GET);
        request.name = name.to_string();
        Tab {
            id,
            request,
            collection_ref: Some((folder.to_string(), name.to_string())),
        }
    }

    #[test]
    fn folder_name_path_and_lookup_agree() {
        let items = tree();
        assert_eq!(
            folder_name_path(&items, &[0, 1]).as_deref(),
            Some("Auth/Users")
        );
        assert_eq!(
            find_folder_by_name_path(&items, "Auth/Users"),
            Some(vec![0, 1])
        );
        assert_eq!(find_folder_by_name_path(&items, "Auth/Nope"), None);
    }

    #[test]
    fn rename_request_rejects_sibling_name_clash() {
        let mut items = tree();
        assert!(!rename_item(&mut items, &[0, 1, 0], "Delete"));
        assert!(rename_item(&mut items, &[0, 1, 0], "Fetch"));
        match item_at(&items, &[0, 1, 0]) {
            Some(CollectionItem::Request(name, r)) => {
                assert_eq!(name, "Fetch");
                assert_eq!(r.name, "Fetch");
            }
            other => panic!("unexpected {:?}", other),
        }
    }

    #[test]
    fn duplicate_names_copies_uniquely() {
        let mut items = tree();
        assert_eq!(duplicate_item(&mut items, &[0, 0]), Some(vec![0, 1]));
        assert_eq!(duplicate_item(&mut items, &[0, 0]), Some(vec![0, 1]));
        let names: Vec<&str> = folder_items(&items, &[0])
            .unwrap()
            .iter()
            .map(item_name)
            .collect();
        assert_eq!(names, vec!["Login", "Login copy 2", "Login copy", "Users"]);
    }

    #[test]
    fn move_request_between_folders() {
        let mut items = tree();
        assert_eq!(move_item(&mut items, &[0, 1, 1], &[1]), Ok(vec![1, 1]));
        assert_eq!(folder_items(&items, &[0, 1]).unwrap().len(), 1);
        assert_eq!(item_name(item_at(&items, &[1, 1]).unwrap()), "Delete");
    }

    #[test]
    fn move_adjusts_destination_after_removing_earlier_sibling() {
        let mut items = tree();
        // Move the whole "Auth" collection into "Orders", which shifts from index 1 to 0.
        assert_eq!(move_item(&mut items, &[0], &[1]), Ok(vec![0, 1]));
        assert_eq!(items.len(), 1);
        assert_eq!(
            folder_name_path(&items, &[0, 1, 1]).as_deref(),
            Some("Orders/Auth/Users")
        );
    }

    #[test]
    fn move_rejects_invalid_targets() {
        let mut items = tree();
        assert_eq!(
            move_item(&mut items, &[0], &[0, 1]),
            Err(MoveError::IntoItself)
        );
        assert_eq!(
            move_item(&mut items, &[0, 0], &[]),
            Err(MoveError::RequestAtTopLevel)
        );
        items[1] = folder("Orders", vec![req("Login")]);
        assert_eq!(
            move_item(&mut items, &[0, 0], &[1]),
            Err(MoveError::NameTaken("Login".to_string()))
        );
        assert_eq!(items, {
            let mut t = tree();
            t[1] = folder("Orders", vec![req("Login")]);
            t
        });
    }

    #[test]
    fn retarget_folder_tabs_rewrites_prefix_and_ignores_lookalikes() {
        let mut tabs = vec![
            tab(1, "Auth/Users", "Get"),
            tab(2, "Auth", "Login"),
            tab(3, "Authors", "X"),
        ];
        retarget_folder_tabs(&mut tabs, "Auth", Some("Identity"));
        assert_eq!(
            tabs[0].collection_ref,
            Some(("Identity/Users".to_string(), "Get".to_string()))
        );
        assert_eq!(
            tabs[1].collection_ref,
            Some(("Identity".to_string(), "Login".to_string()))
        );
        assert_eq!(
            tabs[2].collection_ref,
            Some(("Authors".to_string(), "X".to_string()))
        );

        retarget_folder_tabs(&mut tabs, "Identity/Users", None);
        assert_eq!(tabs[0].collection_ref, None);
    }

    #[test]
    fn rename_and_move_keep_tabs_attached() {
        let mut items = tree();
        let mut tabs = vec![tab(1, "Auth/Users", "Get"), tab(2, "Auth", "Login")];
        assert!(rename_item_and_tabs(
            &mut items,
            &mut tabs,
            &[0],
            "Identity"
        ));
        assert_eq!(
            tabs[0].collection_ref,
            Some(("Identity/Users".to_string(), "Get".to_string()))
        );

        move_item_and_tabs(&mut items, &mut tabs, &[0, 0], &[1]).unwrap();
        assert_eq!(
            tabs[1].collection_ref,
            Some(("Orders".to_string(), "Login".to_string()))
        );

        remove_item_and_tabs(&mut items, &mut tabs, &[0]);
        assert_eq!(tabs[0].collection_ref, None);
        assert_eq!(
            tabs[1].collection_ref,
            Some(("Orders".to_string(), "Login".to_string()))
        );
    }

    #[test]
    fn retarget_request_tabs_renames_open_tab() {
        let mut tabs = vec![tab(1, "Auth", "Login")];
        retarget_request_tabs(
            &mut tabs,
            &("Auth".to_string(), "Login".to_string()),
            Some(("Orders".to_string(), "Sign in".to_string())),
        );
        assert_eq!(
            tabs[0].collection_ref,
            Some(("Orders".to_string(), "Sign in".to_string()))
        );
        assert_eq!(tabs[0].request.name, "Sign in");
    }
}
