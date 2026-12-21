//! Operations on the collection tree that address items by index path (the
//! position of each ancestor in its parent's `items`), and the stable ids
//! that saved requests carry.
//!
//! Tabs refer to a saved request by its id ([`RequestState::id`]), so
//! renaming or moving folders and requests doesn't disconnect them; only
//! deleting a request turns its tabs back into drafts.
//!
//! [`RequestState::id`]: crate::models::RequestState::id

use crate::models::{CollectionItem, Tab};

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

pub fn item_at_mut<'a>(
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
    clear_ids(&mut copy);
    let mut taken = std::collections::HashSet::new();
    collect_ids(siblings, &mut taken);
    fresh_ids(&mut copy, &mut taken);
    match &mut copy {
        CollectionItem::Folder { name, path, .. } => {
            *name = unique_copy_name(siblings, name, true);
            // The copy lives in the data file, not in the original's folder.
            *path = None;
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

/// Appends `item` to the folder at `folder_path` (empty = top level). Its
/// requests keep their ids unless another request already has the id.
pub fn append_to_folder(
    items: &mut Vec<CollectionItem>,
    folder_path: &[usize],
    item: CollectionItem,
) -> Option<Vec<usize>> {
    insert_into_folder(items, folder_path, usize::MAX, item)
}

/// Like [`append_to_folder`], but puts `item` at `index` among the folder's
/// items (or last, if `index` is past the end).
fn insert_into_folder(
    items: &mut Vec<CollectionItem>,
    folder_path: &[usize],
    index: usize,
    item: CollectionItem,
) -> Option<Vec<usize>> {
    let mut item = item;
    let mut taken = std::collections::HashSet::new();
    collect_ids(items, &mut taken);
    fresh_ids(&mut item, &mut taken);
    let children = folder_items_mut(items, folder_path)?;
    let index = index.min(children.len());
    children.insert(index, item);
    let mut new_path = folder_path.to_vec();
    new_path.push(index);
    Some(new_path)
}

/// Replaces the saved request at `index_path`, keeping its name.
pub fn replace_request(
    items: &mut [CollectionItem],
    index_path: &[usize],
    request: crate::models::RequestState,
) -> bool {
    match item_at_mut(items, index_path) {
        Some(CollectionItem::Request(name, saved)) => {
            let mut request = request;
            request.name = name.clone();
            request.id = saved.id.clone();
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
    let mut item = remove_item(items, from).ok_or(MoveError::InvalidPath)?;
    if let CollectionItem::Folder { path, .. } = &mut item {
        // Only a top-level collection can be kept in its own folder; one
        // moved inside another is stored with it.
        if !to_folder.is_empty() {
            *path = None;
        }
    }
    let to_folder = path_after_removal(to_folder, from);
    append_to_folder(items, &to_folder, item).ok_or(MoveError::InvalidPath)
}

/// A folder a page is showing, remembered so the page can keep showing it
/// when the collections change around it.
///
/// Folders have no id of their own and pages address them by index path,
/// which a delete, a duplicate, a move or a change from velvet-cli silently
/// points at another folder. A mark holds the folder as it last was and
/// how many items each list along its path had; [`FolderMark::follow`]
/// finds it again from that.
#[derive(Debug, Clone, PartialEq)]
pub struct FolderMark {
    path: Vec<usize>,
    folder: CollectionItem,
    /// Length of the list each index of `path` is in, outermost first.
    sizes: Vec<usize>,
    /// How many folders identical to it the collections held, itself
    /// included.
    copies: usize,
    /// How many folders beside it had its name, itself included.
    namesakes: usize,
}

impl FolderMark {
    /// Marks the folder at `path`, if there is one.
    pub fn at(items: &[CollectionItem], path: &[usize]) -> Option<Self> {
        let folder = item_at(items, path)?;
        let (_, parent) = path.split_last()?;
        matches!(folder, CollectionItem::Folder { .. }).then(|| {
            let mut copies = Vec::new();
            paths_of(items, folder, &mut Vec::new(), &mut copies);
            Self {
                path: path.to_vec(),
                folder: folder.clone(),
                sizes: list_sizes(items, path),
                copies: copies.len(),
                namesakes: namesakes(items, parent, item_name(folder)).len(),
            }
        })
    }

    /// Where the folder is.
    pub fn path(&self) -> &[usize] {
        &self.path
    }

    /// Finds the folder in the collections as they are now and remembers
    /// it there. `false` when it is gone (deleted, or replaced by
    /// something that can't be told to be it), which leaves the mark as it
    /// was.
    pub fn follow(&mut self, items: &[CollectionItem]) -> bool {
        match self.find(items) {
            Some(path) => {
                *self = Self::at(items, &path).expect("find returns a folder's path");
                true
            }
            None => false,
        }
    }

    fn find(&self, items: &[CollectionItem]) -> Option<Vec<usize>> {
        let here =
            item_at(items, &self.path).filter(|item| matches!(item, CollectionItem::Folder { .. }));
        // Nothing was added or removed beside it or above it, so what is
        // at its path is the folder itself: untouched, edited (by the page
        // showing it, most often) or renamed.
        let name = item_name(&self.folder);
        let in_place = list_sizes(items, &self.path) == self.sizes;
        if let Some(here) = here {
            if in_place && (item_name(here) == name || same_but_name(here, &self.folder)) {
                return Some(self.path.clone());
            }
        }
        // Unchanged, somewhere else: items around it were deleted, added
        // or moved. Of identical folders, the one nearest to where it was;
        // but when one of them is gone it may be this one, and which can't
        // be told, so the page closes rather than write into the other.
        let mut same = Vec::new();
        paths_of(items, &self.folder, &mut Vec::new(), &mut same);
        if !same.is_empty() {
            if same.len() < self.copies {
                return None;
            }
            return same.into_iter().min_by_key(|p| distance(p, &self.path));
        }
        // Changed and shifted at once (a change from velvet-cli, a folder
        // read again from disk): the one folder beside it with its name,
        // if it was the only one with that name before too. Otherwise a
        // namesake would take the place of a folder that was deleted.
        // And only inside the same parent: when a list above it changed
        // size, its parent's index may now be another folder's.
        let (_, parent) = self.path.split_last()?;
        let above = parent.len();
        if list_sizes(items, &self.path).get(..above) != self.sizes.get(..above) {
            return None;
        }
        let named = namesakes(items, parent, name);
        if self.namesakes != 1 || named.len() != 1 {
            return None;
        }
        let mut path = parent.to_vec();
        path.push(named[0]);
        Some(path)
    }
}

/// Indexes of the folders named `name` in the folder at `parent`.
fn namesakes(items: &[CollectionItem], parent: &[usize], name: &str) -> Vec<usize> {
    folder_items(items, parent)
        .unwrap_or_default()
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            matches!(item, CollectionItem::Folder { .. }) && item_name(item) == name
        })
        .map(|(index, _)| index)
        .collect()
}

/// How many items the list holding each index of `path` has.
fn list_sizes(items: &[CollectionItem], path: &[usize]) -> Vec<usize> {
    (0..path.len())
        .map_while(|depth| folder_items(items, &path[..depth]).map(<[_]>::len))
        .collect()
}

fn same_but_name(a: &CollectionItem, b: &CollectionItem) -> bool {
    let mut renamed = b.clone();
    if let (CollectionItem::Folder { name, .. }, CollectionItem::Folder { name: to, .. }) =
        (&mut renamed, a)
    {
        name.clone_from(to);
    }
    renamed == *a
}

fn paths_of(
    items: &[CollectionItem],
    wanted: &CollectionItem,
    prefix: &mut Vec<usize>,
    found: &mut Vec<Vec<usize>>,
) {
    for (index, item) in items.iter().enumerate() {
        let CollectionItem::Folder { items: inner, .. } = item else {
            continue;
        };
        prefix.push(index);
        if item == wanted {
            found.push(prefix.clone());
        } else {
            paths_of(inner, wanted, prefix, found);
        }
        prefix.pop();
    }
}

/// How far apart two index paths are: in another folder is further than
/// any distance within one.
fn distance(a: &[usize], b: &[usize]) -> (bool, usize) {
    match (a.split_last(), b.split_last()) {
        (Some((x, pa)), Some((y, pb))) if pa == pb => (false, x.abs_diff(*y)),
        _ => (true, 0),
    }
}

/// Where the item at index path `path` is after the item at `from` moved
/// to `to` (what [`move_item_to`] returned), so a page showing a folder
/// keeps showing it.
pub fn path_after_move(path: &[usize], from: &[usize], to: &[usize]) -> Vec<usize> {
    if path.starts_with(from) {
        let mut moved = to.to_vec();
        moved.extend_from_slice(&path[from.len()..]);
        return moved;
    }
    let mut path = path.to_vec();
    // Taken out of its folder: later siblings (and what's in them) move up.
    if let Some((&gone, parent)) = from.split_last() {
        if path.len() > parent.len() && path.starts_with(parent) && path[parent.len()] > gone {
            path[parent.len()] -= 1;
        }
    }
    // Put in its new place: what was there and after it moves down.
    if let Some((&at, parent)) = to.split_last() {
        if path.len() > parent.len() && path.starts_with(parent) && path[parent.len()] >= at {
            path[parent.len()] += 1;
        }
    }
    path
}

/// Moves the item at `from` into the folder at `to_folder` (empty = top
/// level), at `index` among that folder's items as they are before the
/// move: what dragging an item to a place in the sidebar does. Returns the
/// item's new index path.
pub fn move_item_to(
    items: &mut Vec<CollectionItem>,
    from: &[usize],
    to_folder: &[usize],
    index: usize,
) -> Result<Vec<usize>, MoveError> {
    check_move(items, from, to_folder)?;
    let same_folder = to_folder == &from[..from.len() - 1];
    let from_index = from[from.len() - 1];
    // Dropped right before or after itself: nothing moves.
    if same_folder && (index == from_index || index == from_index + 1) {
        return Ok(from.to_vec());
    }
    let mut item = remove_item(items, from).ok_or(MoveError::InvalidPath)?;
    if let CollectionItem::Folder { path, .. } = &mut item {
        if !to_folder.is_empty() {
            *path = None;
        }
    }
    let index = if same_folder && index > from_index {
        index - 1
    } else {
        index
    };
    let to_folder = path_after_removal(to_folder, from);
    insert_into_folder(items, &to_folder, index, item).ok_or(MoveError::InvalidPath)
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

/// A new id for a saved request: 16 random hex digits.
pub fn new_id() -> String {
    format!("{:016x}", fastrand::u64(..))
}

/// Index path of the saved request with this id.
pub fn find_request(items: &[CollectionItem], id: &str) -> Option<Vec<usize>> {
    for (i, item) in items.iter().enumerate() {
        match item {
            CollectionItem::Request(_, request) if request.id == id => return Some(vec![i]),
            CollectionItem::Folder { items, .. } => {
                if let Some(mut rest) = find_request(items, id) {
                    rest.insert(0, i);
                    return Some(rest);
                }
            }
            CollectionItem::Request(..) => {}
        }
    }
    None
}

/// Where the saved request with this id lives, for showing it: its folder
/// names from the collection down, and its own name.
pub fn request_location(items: &[CollectionItem], id: &str) -> Option<(Vec<String>, String)> {
    let path = find_request(items, id)?;
    let mut folders = Vec::with_capacity(path.len() - 1);
    for depth in 1..path.len() {
        folders.push(item_name(item_at(items, &path[..depth])?).to_string());
    }
    let name = item_name(item_at(items, &path)?).to_string();
    Some((folders, name))
}

/// Gives every saved request an id: one with none, or with an id an
/// earlier request already has (a copy, or an import of the same file),
/// gets a new one.
pub fn ensure_ids(items: &mut [CollectionItem]) {
    fn walk(items: &mut [CollectionItem], seen: &mut std::collections::HashSet<String>) {
        for item in items {
            match item {
                CollectionItem::Request(_, request) => {
                    if request.id.is_empty() || !seen.insert(request.id.clone()) {
                        request.id = new_id();
                        seen.insert(request.id.clone());
                    }
                }
                CollectionItem::Folder { items, .. } => walk(items, seen),
            }
        }
    }
    walk(items, &mut std::collections::HashSet::new());
}

fn collect_ids(items: &[CollectionItem], ids: &mut std::collections::HashSet<String>) {
    for item in items {
        match item {
            CollectionItem::Request(_, request) => {
                ids.insert(request.id.clone());
            }
            CollectionItem::Folder { items, .. } => collect_ids(items, ids),
        }
    }
}

/// Gives requests in `item` a new id where theirs is empty or `taken`.
fn fresh_ids(item: &mut CollectionItem, taken: &mut std::collections::HashSet<String>) {
    match item {
        CollectionItem::Request(_, request) => {
            if request.id.is_empty() || taken.contains(&request.id) {
                request.id = new_id();
            }
            taken.insert(request.id.clone());
        }
        CollectionItem::Folder { items, .. } => items.iter_mut().for_each(|i| fresh_ids(i, taken)),
    }
}

/// Adds an imported collection, giving its requests ids of their own.
pub fn add_collection(items: &mut Vec<CollectionItem>, mut collection: CollectionItem) {
    let mut taken = std::collections::HashSet::new();
    collect_ids(items, &mut taken);
    fresh_ids(&mut collection, &mut taken);
    items.push(collection);
}

/// Replaces the collection at `index` with a newer import of it (a spec
/// fetched again). A request that is still at the same place under the same
/// name keeps its id, so tabs open on it stay attached; tabs on requests
/// that are gone become drafts.
pub fn replace_collection(
    items: &mut [CollectionItem],
    tabs: &mut [Tab],
    index: usize,
    mut collection: CollectionItem,
) {
    /// What the user set on a folder: a spec has no folder settings, so
    /// these are kept. The spec's variables and auth count only where the
    /// user has none.
    fn keep_settings(
        previous: &CollectionItem,
        variables: &mut Vec<crate::models::EnvVariable>,
        auth: &mut crate::models::AuthConfig,
        scripts: &mut crate::models::RequestScripts,
        headers: &mut Vec<crate::models::KeyValue>,
        description: &mut String,
    ) {
        let CollectionItem::Folder {
            variables: old_vars,
            auth: old_auth,
            scripts: old_scripts,
            headers: old_headers,
            description: old_description,
            ..
        } = previous
        else {
            return;
        };
        let mut merged = old_vars.clone();
        for var in variables.drain(..) {
            if !merged.iter().any(|v| v.key == var.key) {
                merged.push(var);
            }
        }
        *variables = merged;
        if old_auth.auth_type != crate::models::AuthType::None {
            auth.clone_from(old_auth);
        }
        scripts.clone_from(old_scripts);
        headers.clone_from(old_headers);
        if description.is_empty() {
            description.clone_from(old_description);
        }
    }
    fn carry(old: &[CollectionItem], new: &mut [CollectionItem]) {
        for item in new {
            match item {
                CollectionItem::Request(name, request) => {
                    if let Some(CollectionItem::Request(_, previous)) = old
                        .iter()
                        .find(|o| matches!(o, CollectionItem::Request(n, _) if n == name))
                    {
                        request.id = previous.id.clone();
                    }
                }
                CollectionItem::Folder {
                    name,
                    items,
                    variables,
                    auth,
                    scripts,
                    headers,
                    description,
                    ..
                } => {
                    if let Some(previous) = old
                        .iter()
                        .find(|o| matches!(o, CollectionItem::Folder { name: n, .. } if n == name))
                    {
                        keep_settings(previous, variables, auth, scripts, headers, description);
                        if let CollectionItem::Folder {
                            items: previous, ..
                        } = previous
                        {
                            carry(previous, items);
                        }
                    }
                }
            }
        }
    }
    let Some(slot) = items.get_mut(index) else {
        return;
    };
    // Matched from the collection's contents down, so a renamed spec still
    // keeps its ids.
    if let (
        CollectionItem::Folder {
            items: previous,
            path: linked,
            ..
        },
        CollectionItem::Folder {
            items: next,
            path,
            variables,
            auth,
            scripts,
            headers,
            description,
            ..
        },
    ) = (&*slot, &mut collection)
    {
        keep_settings(slot, variables, auth, scripts, headers, description);
        carry(previous, next);
        // A collection kept in a folder stays there.
        path.clone_from(linked);
    }
    *slot = collection;
    // New requests (and any the spec repeats) get ids here.
    ensure_ids(items);
    detach_missing_tabs(items, tabs);
}

/// Clears the ids of every request in `item`, so the copy gets its own.
fn clear_ids(item: &mut CollectionItem) {
    match item {
        CollectionItem::Request(_, request) => request.id.clear(),
        CollectionItem::Folder { items, .. } => items.iter_mut().for_each(clear_ids),
    }
}

/// `request` as a collection keeps it: without what only a tab has (the
/// response, a connection's messages, what the last send reported).
pub fn saved_form(request: &crate::models::RequestState) -> crate::models::RequestState {
    let mut saved = request.clone();
    saved.response = None;
    saved.ws_log = Default::default();
    saved.capture_results = Vec::new();
    saved.script_report = Default::default();
    saved.is_loading = false;
    saved.sent_at = None;
    saved
}

/// The saved request as a tab remembers it ([`Tab::baseline`]): without
/// its name and id, which the collection owns. Renaming a request in the
/// sidebar is not a change made elsewhere.
pub fn baseline_of(request: &crate::models::RequestState) -> Box<crate::models::RequestState> {
    let mut saved = saved_form(request);
    saved.id = String::new();
    saved.name = String::new();
    Box::new(saved)
}

/// `request` in the form two versions are compared in: as a tab opens it,
/// and without its name and id, which the collection owns (renaming a
/// request in the sidebar is not an edit of its tabs).
fn comparable(request: &crate::models::RequestState) -> crate::models::RequestState {
    let mut request = crate::models::normalize_request_url_params(saved_form(request));
    request.id = String::new();
    request.name = String::new();
    request
}

/// What [`refresh_tabs`] does to one tab.
enum TabRefresh {
    /// The tab and its saved request agree (again): remember that version.
    InStep,
    /// The saved request changed elsewhere and the tab has no edits of its
    /// own: show the new version.
    Take,
}

fn saved_request<'a>(
    items: &'a [CollectionItem],
    tab: &Tab,
) -> Option<&'a crate::models::RequestState> {
    let path = find_request(items, tab.saved_id.as_deref()?)?;
    match item_at(items, &path)? {
        CollectionItem::Request(_, request) => Some(request),
        CollectionItem::Folder { .. } => None,
    }
}

fn tab_refresh(items: &[CollectionItem], tab: &Tab) -> Option<TabRefresh> {
    let saved = saved_request(items, tab)?;
    if tab.baseline == Some(baseline_of(saved)) {
        // Nothing changed elsewhere; the tab may hold edits.
        return None;
    }
    let shown = comparable(&tab.request);
    if shown == comparable(saved) {
        return Some(TabRefresh::InStep);
    }
    match &tab.baseline {
        // A tab from before baselines were kept: what it holds counts as
        // its own edits on top of the saved request as it is now.
        None => Some(TabRefresh::InStep),
        Some(baseline) if shown == comparable(baseline) => Some(TabRefresh::Take),
        // Edited here and changed elsewhere: the person decides (see
        // `changed_elsewhere`).
        Some(_) => None,
    }
}

fn take_saved(tab: &mut Tab, saved: &crate::models::RequestState) {
    let mut request = crate::models::normalize_request_url_params(saved_form(saved));
    // What the tab shows of its last send stays.
    request.response = tab.request.response.take();
    request.ws_log = std::mem::take(&mut tab.request.ws_log);
    request.capture_results = std::mem::take(&mut tab.request.capture_results);
    request.script_report = std::mem::take(&mut tab.request.script_report);
    request.is_loading = tab.request.is_loading;
    tab.request = request;
    tab.baseline = Some(baseline_of(saved));
    tab.revision += 1;
}

/// Whether [`refresh_tabs`] would change any of `tabs`.
pub fn tabs_need_refresh(items: &[CollectionItem], tabs: &[Tab]) -> bool {
    tabs.iter().any(|tab| tab_refresh(items, tab).is_some())
}

/// Brings open tabs up to date with their saved requests after the
/// collections changed under them (a change from velvet-cli, a collection
/// folder read again after `git pull`, another data folder's file).
///
/// A tab with no edits of its own takes the new version. A tab that was
/// edited keeps its text, and [`changed_elsewhere`] is true for it until
/// the person picks a version, so Save does not overwrite the newer one
/// unasked.
pub fn refresh_tabs(items: &[CollectionItem], tabs: &mut [Tab]) {
    for tab in tabs {
        let Some(refresh) = tab_refresh(items, tab) else {
            continue;
        };
        let Some(saved) = saved_request(items, tab) else {
            continue;
        };
        match refresh {
            TabRefresh::InStep => tab.baseline = Some(baseline_of(saved)),
            TabRefresh::Take => take_saved(tab, saved),
        }
    }
}

/// Whether the tab's saved request was changed elsewhere since the tab
/// last had it in hand, while the tab holds edits of its own.
pub fn changed_elsewhere(items: &[CollectionItem], tab: &Tab) -> bool {
    match (saved_request(items, tab), &tab.baseline) {
        (Some(saved), Some(baseline)) => {
            *baseline != baseline_of(saved) && tab_refresh(items, tab).is_none()
        }
        _ => false,
    }
}

/// Settles a tab that [`changed_elsewhere`]: `reload` drops the tab's
/// edits for the saved version; otherwise the tab's version stays, to be
/// saved over the other one.
pub fn settle_tab(items: &[CollectionItem], tab: &mut Tab, reload: bool) {
    let Some(saved) = saved_request(items, tab) else {
        return;
    };
    if reload {
        take_saved(tab, saved);
    } else {
        tab.baseline = Some(baseline_of(saved));
    }
}

/// Detaches tabs whose saved request no longer exists: they stay open as
/// drafts.
pub fn detach_missing_tabs(items: &[CollectionItem], tabs: &mut [Tab]) {
    for tab in tabs {
        if tab
            .saved_id
            .as_deref()
            .is_some_and(|id| find_request(items, id).is_none())
        {
            tab.saved_id = None;
        }
    }
}

/// [`rename_item`], renaming open tabs of a renamed request too.
pub fn rename_item_and_tabs(
    items: &mut Vec<CollectionItem>,
    tabs: &mut [Tab],
    index_path: &[usize],
    new_name: &str,
) -> bool {
    if !rename_item(items, index_path, new_name) {
        return false;
    }
    if let Some(CollectionItem::Request(_, request)) = item_at(items, index_path) {
        for tab in tabs.iter_mut() {
            if tab.saved_id.as_deref() == Some(request.id.as_str()) {
                tab.request.name = new_name.to_string();
            }
        }
    }
    true
}

/// [`remove_item`]; tabs that were open on it become unsaved drafts.
pub fn remove_item_and_tabs(
    items: &mut Vec<CollectionItem>,
    tabs: &mut [Tab],
    index_path: &[usize],
) -> Option<CollectionItem> {
    let removed = remove_item(items, index_path)?;
    detach_missing_tabs(items, tabs);
    Some(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{HttpMethod, RequestState};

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
            path: None,
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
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

    fn tab(id: usize, items: &[CollectionItem], path: &[usize]) -> Tab {
        match item_at(items, path) {
            Some(CollectionItem::Request(_, request)) => {
                Tab::new(id, request.clone(), Some(request.id.clone()))
            }
            _ => panic!("no request at {:?}", path),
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
    fn move_to_reorders_within_a_folder() {
        let mut items = tree();
        let names = |items: &[CollectionItem], at: &[usize]| -> Vec<String> {
            folder_items(items, at)
                .unwrap()
                .iter()
                .map(|i| item_name(i).to_string())
                .collect()
        };
        // Login after Users (index 2, past Users).
        assert_eq!(move_item_to(&mut items, &[0, 0], &[0], 2), Ok(vec![0, 1]));
        assert_eq!(names(&items, &[0]), vec!["Users", "Login"]);
        // Dropping next to itself changes nothing.
        assert_eq!(move_item_to(&mut items, &[0, 1], &[0], 2), Ok(vec![0, 1]));
        assert_eq!(names(&items, &[0]), vec!["Users", "Login"]);
        // Back to the top.
        assert_eq!(move_item_to(&mut items, &[0, 1], &[0], 0), Ok(vec![0, 0]));
        assert_eq!(names(&items, &[0]), vec!["Login", "Users"]);
        // Collections reorder at the top level.
        assert_eq!(move_item_to(&mut items, &[1], &[], 0), Ok(vec![0]));
        assert_eq!(item_name(&items[0]), "Orders");
    }

    #[test]
    fn move_to_puts_an_item_into_another_folder_at_a_place() {
        let mut items = tree();
        assert_eq!(
            move_item_to(&mut items, &[1, 0], &[0, 1], 1),
            Ok(vec![0, 1, 1])
        );
        let names: Vec<&str> = folder_items(&items, &[0, 1])
            .unwrap()
            .iter()
            .map(item_name)
            .collect();
        assert_eq!(names, vec!["Get", "List", "Delete"]);
        // A folder moved out of an earlier collection into a later one.
        assert_eq!(move_item_to(&mut items, &[0, 1], &[1], 0), Ok(vec![1, 0]));
        assert_eq!(
            move_item_to(&mut items, &[0, 0], &[], 0),
            Err(MoveError::RequestAtTopLevel)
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
    fn ensure_ids_fills_in_missing_and_repeated_ids() {
        let mut items = tree();
        ensure_ids(&mut items);
        let id_at = |items: &[CollectionItem], path: &[usize]| match item_at(items, path) {
            Some(CollectionItem::Request(_, r)) => r.id.clone(),
            _ => panic!(),
        };
        let login = id_at(&items, &[0, 0]);
        assert_eq!(login.len(), 16);
        assert_ne!(login, id_at(&items, &[0, 1, 0]));
        // Ids that are already unique stay.
        ensure_ids(&mut items);
        assert_eq!(id_at(&items, &[0, 0]), login);
        // A copy with the same id gets a new one; the original keeps its.
        let copy = items[0].clone();
        items.push(copy);
        ensure_ids(&mut items);
        assert_eq!(id_at(&items, &[0, 0]), login);
        assert_ne!(id_at(&items, &[2, 0]), login);
        assert_eq!(find_request(&items, &login), Some(vec![0, 0]));
    }

    #[test]
    fn duplicates_and_appended_items_get_their_own_ids() {
        let mut items = tree();
        ensure_ids(&mut items);
        let copy_path = duplicate_item(&mut items, &[0, 1]).unwrap();
        let ids = |items: &[CollectionItem]| {
            let mut out = Vec::new();
            fn walk(items: &[CollectionItem], out: &mut Vec<String>) {
                for item in items {
                    match item {
                        CollectionItem::Request(_, r) => out.push(r.id.clone()),
                        CollectionItem::Folder { items, .. } => walk(items, out),
                    }
                }
            }
            walk(items, &mut out);
            out
        };
        let all = ids(&items);
        let unique: std::collections::HashSet<_> = all.iter().collect();
        assert_eq!(all.len(), unique.len());
        assert!(all.iter().all(|id| !id.is_empty()));
        assert_eq!(copy_path, vec![0, 2]);

        let mut request = RequestState::new(HttpMethod::GET);
        request.id = ids(&items)[0].clone();
        let path = append_to_folder(
            &mut items,
            &[1],
            CollectionItem::Request("New".into(), request),
        )
        .unwrap();
        match item_at(&items, &path) {
            Some(CollectionItem::Request(_, r)) => assert!(!ids(&items)[..1].contains(&r.id)),
            _ => panic!(),
        }
    }

    #[test]
    fn tabs_follow_their_request_through_rename_move_and_remove() {
        let mut items = tree();
        ensure_ids(&mut items);
        let mut tabs = vec![tab(1, &items, &[0, 1, 0]), tab(2, &items, &[0, 0])];
        let get_id = tabs[0].saved_id.clone().unwrap();
        let login_id = tabs[1].saved_id.clone().unwrap();

        // Renaming a folder or moving a request leaves tabs pointing at it.
        assert!(rename_item_and_tabs(
            &mut items,
            &mut tabs,
            &[0],
            "Identity/v2"
        ));
        move_item(&mut items, &[0, 0], &[1]).unwrap();
        assert_eq!(
            request_location(&items, &get_id),
            Some((vec!["Identity/v2".into(), "Users".into()], "Get".into()))
        );
        assert_eq!(
            request_location(&items, &login_id),
            Some((vec!["Orders".into()], "Login".into()))
        );

        // Renaming the request renames its tab.
        let login_path = find_request(&items, &login_id).unwrap();
        assert!(rename_item_and_tabs(
            &mut items,
            &mut tabs,
            &login_path,
            "Sign in"
        ));
        assert_eq!(tabs[1].request.name, "Sign in");

        // Removing the folder turns its tabs into drafts.
        remove_item_and_tabs(&mut items, &mut tabs, &[0]);
        assert_eq!(tabs[0].saved_id, None);
        assert_eq!(tabs[1].saved_id, Some(login_id));
    }

    #[test]
    fn imported_collections_get_their_own_ids() {
        let mut items = tree();
        ensure_ids(&mut items);
        // The same file imported twice: the copy must not share ids.
        let again = items[1].clone();
        add_collection(&mut items, again);
        let original = match item_at(&items, &[1, 0]) {
            Some(CollectionItem::Request(_, r)) => r.id.clone(),
            _ => unreachable!(),
        };
        assert_eq!(find_request(&items, &original), Some(vec![1, 0]));
        match item_at(&items, &[2, 0]) {
            Some(CollectionItem::Request(_, r)) => {
                assert!(!r.id.is_empty());
                assert_ne!(r.id, original);
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn refetched_spec_keeps_ids_of_requests_still_there() {
        let mut items = tree();
        ensure_ids(&mut items);
        let mut tabs = vec![tab(1, &items, &[0, 1, 0]), tab(2, &items, &[0, 1, 1])];
        let get_id = tabs[0].saved_id.clone().unwrap();

        // The spec was renamed, dropped "Delete" and added "Create".
        let next = folder(
            "Auth API",
            vec![
                req("Login"),
                folder("Users", vec![req("Get"), req("Create")]),
            ],
        );
        replace_collection(&mut items, &mut tabs, 0, next);
        assert_eq!(find_request(&items, &get_id), Some(vec![0, 1, 0]));
        assert_eq!(tabs[0].saved_id, Some(get_id));
        assert_eq!(tabs[1].saved_id, None);
        match item_at(&items, &[0, 1, 1]) {
            Some(CollectionItem::Request(_, r)) => assert!(!r.id.is_empty()),
            _ => unreachable!(),
        }
    }

    #[test]
    fn refetched_spec_keeps_folder_settings() {
        use crate::models::{AuthType, EnvVariable, KeyValue};
        let mut items = vec![folder("API", vec![folder("Users", vec![req("Get")])])];
        if let CollectionItem::Folder {
            headers,
            items: inner,
            ..
        } = &mut items[0]
        {
            headers.push(KeyValue::new("X-Team", "core"));
            if let CollectionItem::Folder {
                auth, variables, ..
            } = &mut inner[0]
            {
                auth.auth_type = AuthType::Bearer;
                variables.push(EnvVariable::new("id", "7"));
            }
        }
        let next = folder("API", vec![folder("Users", vec![req("Get")])]);
        replace_collection(&mut items, &mut [], 0, next);
        match &items[0] {
            CollectionItem::Folder { headers, .. } => assert_eq!(headers[0].key, "X-Team"),
            _ => unreachable!(),
        }
        match item_at(&items, &[0, 0]) {
            Some(CollectionItem::Folder {
                auth, variables, ..
            }) => {
                assert_eq!(auth.auth_type, AuthType::Bearer);
                assert_eq!(variables[0].key, "id");
            }
            _ => unreachable!(),
        }
    }

    fn mark_name(mark: &FolderMark, items: &[CollectionItem]) -> String {
        item_name(item_at(items, mark.path()).unwrap()).to_string()
    }

    fn set_bearer(items: &mut [CollectionItem], path: &[usize]) {
        if let Some(CollectionItem::Folder { auth, .. }) = item_at_mut(items, path) {
            auth.auth_type = crate::models::AuthType::Bearer;
        }
    }

    #[test]
    fn a_marked_folder_is_followed_through_delete_duplicate_and_move() {
        let mut items = vec![
            folder("A", vec![req("a")]),
            folder("B", vec![req("b"), folder("Inner", vec![])]),
            folder("C", vec![req("c")]),
        ];
        // As loaded: every saved request has its id.
        ensure_ids(&mut items);
        let mut mark = FolderMark::at(&items, &[1]).unwrap();
        let mut inner = FolderMark::at(&items, &[1, 1]).unwrap();

        // Duplicate A: the copy takes B's index.
        duplicate_item(&mut items, &[0]).unwrap();
        assert!(mark.follow(&items) && inner.follow(&items));
        assert_eq!(mark.path(), [2]);
        assert_eq!(inner.path(), [2, 1]);

        // Delete A and its copy.
        remove_item(&mut items, &[0]).unwrap();
        remove_item(&mut items, &[0]).unwrap();
        assert!(mark.follow(&items) && inner.follow(&items));
        assert_eq!(mark_name(&mark, &items), "B");
        assert_eq!(mark_name(&inner, &items), "Inner");

        // The page's own edit, then a rename from the sidebar.
        set_bearer(&mut items, &[0]);
        assert!(mark.follow(&items));
        assert_eq!(mark.path(), [0]);
        assert!(inner.follow(&items));
        if let CollectionItem::Folder { name, .. } = &mut items[0] {
            *name = "Renamed".into();
        }
        assert!(mark.follow(&items));
        assert_eq!(mark_name(&mark, &items), "Renamed");

        // Moved into C by the Move dialog.
        move_item(&mut items, &[0], &[1]).unwrap();
        assert!(mark.follow(&items) && inner.follow(&items));
        assert_eq!(mark_name(&mark, &items), "Renamed");
        assert_eq!(mark_name(&inner, &items), "Inner");

        // Deleted: the page has nothing to show, and must not show C.
        let path = mark.path().to_vec();
        remove_item(&mut items, &path).unwrap();
        assert!(!mark.follow(&items));
        assert!(!inner.follow(&items));
    }

    #[test]
    fn deleting_a_marked_folder_does_not_move_the_mark_to_its_neighbour() {
        let mut items = vec![
            folder("A", vec![]),
            folder("B", vec![]),
            folder("C", vec![]),
        ];
        let mut mark = FolderMark::at(&items, &[1]).unwrap();
        remove_item(&mut items, &[1]).unwrap();
        assert!(!mark.follow(&items));
    }

    #[test]
    fn an_edit_does_not_move_the_mark_to_an_identical_folder() {
        let mut items = vec![folder("New Folder", vec![]), folder("New Folder", vec![])];
        let mut mark = FolderMark::at(&items, &[0]).unwrap();
        set_bearer(&mut items, &[0]);
        assert!(mark.follow(&items));
        assert_eq!(mark.path(), [0]);
        // Of two identical folders, the nearer one after a delete.
        let mut items = vec![
            folder("X", vec![]),
            folder("T", vec![]),
            folder("T", vec![]),
        ];
        let mut mark = FolderMark::at(&items, &[2]).unwrap();
        remove_item(&mut items, &[0]).unwrap();
        assert!(mark.follow(&items));
        assert_eq!(mark.path(), [1]);
    }

    #[test]
    fn deleting_the_collection_does_not_move_the_mark_into_the_next_one() {
        let mut items = vec![
            folder("A", vec![]),
            folder("B", vec![folder("Users", vec![req("b")])]),
            folder("C", vec![folder("Users", vec![req("c")])]),
        ];
        let mut mark = FolderMark::at(&items, &[1, 0]).unwrap();
        remove_item(&mut items, &[1]).unwrap();
        assert!(!mark.follow(&items), "C's Users is another folder");
    }

    #[test]
    fn deleting_a_marked_folder_does_not_move_the_mark_to_a_namesake() {
        // New folders all start as "New Folder".
        let y = folder("New Folder", vec![req("kept")]);
        let mut items = vec![folder("A", vec![]), folder("New Folder", vec![]), y];
        let mut mark = FolderMark::at(&items, &[1]).unwrap();
        remove_item(&mut items, &[1]).unwrap();
        assert!(
            !mark.follow(&items),
            "the page must not move to the namesake"
        );

        // The same when the two are identical: which one went can't be told.
        let y = folder("New Folder", vec![]);
        let mut items = vec![folder("A", vec![]), y.clone(), y];
        let mut mark = FolderMark::at(&items, &[1]).unwrap();
        remove_item(&mut items, &[1]).unwrap();
        assert!(!mark.follow(&items));
    }

    #[test]
    fn a_folder_changed_and_shifted_at_once_is_found_by_name() {
        // What a velvet-cli change applied live can do in one step.
        let mut items = vec![folder("A", vec![]), folder("B", vec![req("b")])];
        let mut mark = FolderMark::at(&items, &[1]).unwrap();
        remove_item(&mut items, &[0]).unwrap();
        set_bearer(&mut items, &[0]);
        assert!(mark.follow(&items));
        assert_eq!(mark.path(), [0]);
    }

    fn set_saved_url(items: &mut [CollectionItem], path: &[usize], url: &str) {
        if let Some(CollectionItem::Request(_, request)) = item_at_mut(items, path) {
            request.url = url.into();
        }
    }

    fn saved_url(items: &[CollectionItem], path: &[usize]) -> String {
        match item_at(items, path) {
            Some(CollectionItem::Request(_, request)) => request.url.clone(),
            _ => unreachable!(),
        }
    }

    /// A workspace with the request at `path` open in a tab.
    fn opened(items: &[CollectionItem], path: &[usize]) -> crate::models::Workspace {
        let Some(CollectionItem::Request(_, request)) = item_at(items, path) else {
            unreachable!()
        };
        let mut workspace = crate::models::Workspace {
            tabs: vec![],
            active_tab_id: 0,
            next_tab_id: 1,
            active_view: Default::default(),
            selected_env_index: None,
            sidebar_width: 0.0,
            response_height: 0.0,
            save_requests: 0,
            send_requests: 0,
            selected_folder: None,
            focus_variable: None,
        };
        workspace.add_tab(request.clone(), Some(request.id.clone()));
        workspace
    }

    #[test]
    fn an_unedited_tab_takes_a_request_changed_elsewhere() {
        let mut items = tree();
        ensure_ids(&mut items);
        set_saved_url(&mut items, &[0, 0], "https://old/login?q=a%20b");
        let mut ws = opened(&items, &[0, 0]);
        assert!(!tabs_need_refresh(&items, &ws.tabs));
        ws.tabs[0].request.response = Some(Default::default());

        // velvet-cli, or a `git pull` of the collection's folder.
        set_saved_url(&mut items, &[0, 0], "https://new/login");
        assert!(tabs_need_refresh(&items, &ws.tabs));
        refresh_tabs(&items, &mut ws.tabs);
        assert_eq!(ws.tabs[0].request.url, "https://new/login");
        assert_eq!(ws.tabs[0].revision, 1, "editors are told to show it");
        assert!(ws.tabs[0].request.response.is_some(), "the response stays");
        assert!(!changed_elsewhere(&items, &ws.tabs[0]));
        assert!(!tabs_need_refresh(&items, &ws.tabs));

        // A rename in the sidebar is not a change to the tab.
        if let Some(CollectionItem::Request(name, _)) = item_at_mut(&mut items, &[0, 0]) {
            *name = "Sign in".into();
        }
        refresh_tabs(&items, &mut ws.tabs);
        assert!(!changed_elsewhere(&items, &ws.tabs[0]));
    }

    #[test]
    fn an_edited_tab_keeps_its_text_and_is_marked_changed_elsewhere() {
        let mut items = tree();
        ensure_ids(&mut items);
        set_saved_url(&mut items, &[0, 0], "https://old/login");
        let mut ws = opened(&items, &[0, 0]);
        ws.tabs[0].request.url = "https://mine/login".into();
        refresh_tabs(&items, &mut ws.tabs);
        assert!(!changed_elsewhere(&items, &ws.tabs[0]), "only local edits");

        // Nor is a rename from the sidebar, which also renames the tab.
        if let Some(CollectionItem::Request(name, request)) = item_at_mut(&mut items, &[0, 0]) {
            *name = "Sign in".into();
            request.name = "Sign in".into();
        }
        ws.tabs[0].request.name = "Sign in".into();
        refresh_tabs(&items, &mut ws.tabs);
        assert!(!changed_elsewhere(&items, &ws.tabs[0]), "a rename");

        set_saved_url(&mut items, &[0, 0], "https://new/login");
        refresh_tabs(&items, &mut ws.tabs);
        assert_eq!(ws.tabs[0].request.url, "https://mine/login");
        assert!(changed_elsewhere(&items, &ws.tabs[0]));

        // Reload takes the other version.
        let mut reloaded = ws.tabs[0].clone();
        settle_tab(&items, &mut reloaded, true);
        assert_eq!(reloaded.request.url, "https://new/login");
        assert_eq!(reloaded.revision, ws.tabs[0].revision + 1);
        assert!(!changed_elsewhere(&items, &reloaded));

        // Keeping this tab's version lets Save replace the other one.
        settle_tab(&items, &mut ws.tabs[0], false);
        assert!(!changed_elsewhere(&items, &ws.tabs[0]));
        assert_eq!(ws.tabs[0].request.url, "https://mine/login");
        replace_request(&mut items, &[0, 0], ws.tabs[0].request.clone());
        refresh_tabs(&items, &mut ws.tabs);
        assert_eq!(saved_url(&items, &[0, 0]), "https://mine/login");
        assert!(!changed_elsewhere(&items, &ws.tabs[0]));
    }

    #[test]
    fn a_tab_saved_before_baselines_keeps_its_text() {
        let mut items = tree();
        ensure_ids(&mut items);
        let mut ws = opened(&items, &[0, 0]);
        ws.tabs[0].baseline = None;
        ws.tabs[0].request.url = "https://mine/login".into();
        refresh_tabs(&items, &mut ws.tabs);
        assert_eq!(ws.tabs[0].request.url, "https://mine/login");
        assert!(!changed_elsewhere(&items, &ws.tabs[0]));
        // From here on a change elsewhere is noticed.
        set_saved_url(&mut items, &[0, 0], "https://new/login");
        refresh_tabs(&items, &mut ws.tabs);
        assert!(changed_elsewhere(&items, &ws.tabs[0]));
    }

    #[test]
    fn paths_follow_a_move() {
        // Collection 1 moved above collection 0.
        assert_eq!(path_after_move(&[0], &[1], &[0]), vec![1]);
        assert_eq!(path_after_move(&[1, 2], &[1], &[0]), vec![0, 2]);
        // A folder moved from collection 0 into collection 1.
        assert_eq!(path_after_move(&[0, 3], &[0, 1], &[1, 0]), vec![0, 2]);
        assert_eq!(path_after_move(&[1, 0], &[0, 1], &[1, 0]), vec![1, 1]);
        assert_eq!(path_after_move(&[0, 1, 4], &[0, 1], &[1, 0]), vec![1, 0, 4]);
        assert_eq!(path_after_move(&[2], &[0, 1], &[1, 0]), vec![2]);
    }

    #[test]
    fn path_after_move_matches_move_item_to() {
        let mut items = vec![
            folder(
                "A",
                vec![req("a1"), folder("F", vec![req("f1")]), req("a2")],
            ),
            folder("B", vec![req("b1")]),
        ];
        let name_at = |items: &[CollectionItem], path: &[usize]| match item_at(items, path) {
            Some(CollectionItem::Folder { name, .. }) => name.clone(),
            Some(CollectionItem::Request(name, _)) => name.clone(),
            None => String::new(),
        };
        let watched = [
            vec![0],
            vec![0, 1],
            vec![0, 1, 0],
            vec![0, 2],
            vec![1],
            vec![1, 0],
        ];
        let names: Vec<String> = watched.iter().map(|p| name_at(&items, p)).collect();
        let to = move_item_to(&mut items, &[0, 1], &[1], 0).unwrap();
        for (path, name) in watched.iter().zip(names) {
            assert_eq!(name_at(&items, &path_after_move(path, &[0, 1], &to)), name);
        }
    }
}
