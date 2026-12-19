//! Collections kept as folders of YAML files, so a team can commit a
//! collection next to its code and review changes to it in pull requests.
//!
//! A linked collection is a top-level [`CollectionItem::Folder`] whose
//! `path` names its folder. The folder holds `collection.yaml` (name,
//! variables, auth and the order of its items), one `<request name>.yaml`
//! per request, and a subfolder with a `folder.yaml` for each folder:
//!
//! ```text
//! my-api/
//!   collection.yaml
//!   Get user.yaml
//!   users/
//!     folder.yaml
//!     List users.yaml
//! ```
//!
//! Responses are never written, and neither are the current values of
//! collection variables, which are local: those stay in the data file's
//! stub for the collection. Secrets go through the keychain like the rest
//! of the data (see [`crate::secrets`]), so the files hold references,
//! never secret values.
//!
//! Velvet remembers what it last read or wrote in each folder. A save only
//! writes a folder that hasn't changed since, so a `git pull` or an editor
//! is never overwritten: [`refresh`] picks those changes up instead, and if
//! both sides changed the folder is left alone until the user picks one
//! (see [`keep_app_version`], or [`open`] for the folder's version).

use crate::models::{
    AuthConfig, BodyType, CollectionItem, EnvVariable, HttpMethod, KeyValue, MultipartField,
    RequestBody, RequestKind, RequestScripts, RequestSettings, RequestState, ResponseCapture,
    WebSocketMessages,
};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const COLLECTION_FILE: &str = "collection.yaml";
/// Why a collection with secret values isn't written to its folder.
pub const SECRETS_WITHOUT_KEYCHAIN: &str = "This collection has secret values and there is no keychain to keep them out of its files. Velvet keeps it in its own data until there is one; or use {{variables}} from an environment for secrets.";
pub const FOLDER_FILE: &str = "folder.yaml";
const EXTENSION: &str = "yaml";

/// The YAML files of one collection folder, by path relative to it.
type Files = BTreeMap<PathBuf, Vec<u8>>;

/// How a linked collection's folder stands, for the sidebar.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LinkStatus {
    /// The folder and the app agree.
    #[default]
    Synced,
    /// The folder or its `collection.yaml` isn't there, e.g. on a drive
    /// that isn't plugged in. Nothing is written until it is back.
    Missing,
    /// The folder changed on disk while the app had changes of its own.
    /// Neither is overwritten until the user picks one.
    Conflict,
    /// The files couldn't be read or written.
    Error(String),
}

#[derive(Default)]
struct Link {
    /// The files as Velvet last read or wrote them; `None` until then.
    synced: Option<Files>,
    status: LinkStatus,
    /// The app holds only the data file's stub, because the folder couldn't
    /// be read at launch: the folder's version wins once it can be.
    placeholder: bool,
}

static LINKS: Lazy<Mutex<HashMap<PathBuf, Link>>> = Lazy::new(Mutex::default);

fn links() -> std::sync::MutexGuard<'static, HashMap<PathBuf, Link>> {
    LINKS.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn status(dir: &Path) -> LinkStatus {
    links()
        .get(dir)
        .map(|link| link.status.clone())
        .unwrap_or_default()
}

/// Whether the app holds only the data file's stub for the collection in
/// `dir`, because the folder couldn't be read: stopping its sync then
/// would leave an empty collection.
pub fn is_placeholder(dir: &Path) -> bool {
    links().get(dir).is_some_and(|link| link.placeholder)
}

fn set_status(dir: &Path, status: LinkStatus) {
    let mut links = links();
    let link = links.entry(dir.to_path_buf()).or_default();
    // Logged when a folder starts failing (or fails differently), not on
    // every 2-second re-read of a folder that keeps failing.
    if let LinkStatus::Error(e) = &status {
        if link.status != status {
            crate::diagnostics::record("A collection folder couldn't be read or written", e);
        }
    }
    link.status = status;
}

fn record(dir: &Path, files: Files) {
    let mut links = links();
    let link = links.entry(dir.to_path_buf()).or_default();
    link.synced = Some(files);
    link.status = LinkStatus::Synced;
    link.placeholder = false;
}

// ---------------------------------------------------------------- reading

/// Reads the collection in `dir`, as it is on disk.
pub fn load(dir: &Path) -> anyhow::Result<CollectionItem> {
    let (item, files) = read(dir)?;
    record(dir, files);
    Ok(item)
}

/// A collection read again from its folder. Velvet counts the folder as
/// synced only once the app takes it ([`Reread::accept`]): until then a
/// save still sees the folder as changed on disk.
pub struct Reread {
    pub dir: PathBuf,
    pub collection: CollectionItem,
    files: Files,
}

impl Reread {
    /// The collection, now that the app has it in place of its own.
    pub fn accept(self) -> CollectionItem {
        record(&self.dir, self.files);
        self.collection
    }
}

/// Reads the collection in `dir` without counting it as synced.
fn read(dir: &Path) -> anyhow::Result<(CollectionItem, Files)> {
    let result = scan(dir).and_then(|files| Ok((parse(&files, dir)?, files)));
    match result {
        Ok(read) => Ok(read),
        Err(e) => {
            let status = if dir.join(COLLECTION_FILE).is_file() {
                LinkStatus::Error(e.to_string())
            } else {
                LinkStatus::Missing
            };
            set_status(dir, status);
            Err(e)
        }
    }
}

/// The folder's collection if it changed on disk since Velvet last read or
/// wrote it, and the app has no changes of its own waiting there.
pub fn refresh(dir: &Path) -> Option<Reread> {
    let (synced, status, placeholder) = {
        let links = links();
        let link = links.get(dir)?;
        (link.synced.clone(), link.status.clone(), link.placeholder)
    };
    // Never read or written: unless the app holds just a placeholder, it
    // has a version of its own, which the next save compares instead.
    if status == LinkStatus::Conflict || synced.is_none() && !placeholder {
        return None;
    }
    let files = scan(dir).ok()?;
    if synced.as_ref() == Some(&files) {
        return None;
    }
    if !dir.join(COLLECTION_FILE).is_file() {
        set_status(dir, LinkStatus::Missing);
        return None;
    }
    reread_raw(dir).ok()
}

fn reread_raw(dir: &Path) -> anyhow::Result<Reread> {
    let (collection, files) = read(dir)?;
    Ok(Reread {
        dir: dir.to_path_buf(),
        collection,
        files,
    })
}

/// Reads the collection in `dir` again, with its secrets resolved, e.g. to
/// take the folder's version in a conflict.
pub fn reread(dir: &Path) -> anyhow::Result<Reread> {
    let mut reread = reread_raw(dir)?;
    reread.collection = open_secrets(reread.collection);
    Ok(reread)
}

/// Resolves a [`LinkStatus::Conflict`] for the app's version: the next
/// save overwrites the folder.
pub fn keep_app_version(dir: &Path) {
    if let Ok(files) = scan(dir) {
        record(dir, files);
    }
}

/// The YAML files under `dir`. Hidden files and folders (such as `.git`)
/// are skipped, as is anything that isn't YAML.
fn scan(dir: &Path) -> anyhow::Result<Files> {
    fn walk(root: &Path, rel: &Path, files: &mut Files) -> std::io::Result<()> {
        for entry in std::fs::read_dir(root.join(rel))? {
            let entry = entry?;
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let rel = rel.join(&name);
            let kind = entry.file_type()?;
            if kind.is_dir() {
                walk(root, &rel, files)?;
            } else if kind.is_file() && is_yaml(&rel) {
                files.insert(rel.clone(), std::fs::read(root.join(&rel))?);
            }
        }
        Ok(())
    }
    let mut files = Files::new();
    walk(dir, Path::new(""), &mut files)
        .map_err(|e| anyhow::anyhow!("could not read {}: {e}", dir.display()))?;
    Ok(files)
}

fn is_yaml(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("yaml") || ext.eq_ignore_ascii_case("yml"))
}

/// The collection that `files` describe.
fn parse(files: &Files, dir: &Path) -> anyhow::Result<CollectionItem> {
    let read = |rel: &Path| -> anyhow::Result<&[u8]> {
        files
            .get(rel)
            .map(Vec::as_slice)
            .ok_or_else(|| anyhow::anyhow!("{} has no {}", dir.display(), rel.display()))
    };
    let collection: CollectionFile = from_yaml(read(Path::new(COLLECTION_FILE))?, COLLECTION_FILE)?;
    let items = parse_items(files, Path::new(""), &collection.order)?;
    Ok(CollectionItem::Folder {
        name: collection.name,
        items,
        source_url: collection.source_url,
        variables: collection
            .variables
            .into_iter()
            .map(VariableFile::into_variable)
            .collect(),
        auth: collection.auth,
        path: Some(dir.to_string_lossy().into_owned()),
        scripts: collection.scripts,
        headers: pair_rows(collection.headers),
        description: collection.docs,
    })
}

fn from_yaml<'a, T: Deserialize<'a>>(bytes: &'a [u8], rel: impl AsRef<Path>) -> anyhow::Result<T> {
    serde_norway::from_slice(bytes)
        .map_err(|e| anyhow::anyhow!("{} is not valid: {e}", rel.as_ref().display()))
}

/// The items of the folder at `rel`: its request files and its subfolders
/// that hold any YAML, in `order` and then by name.
fn parse_items(files: &Files, rel: &Path, order: &[String]) -> anyhow::Result<Vec<CollectionItem>> {
    let mut entries: BTreeSet<String> = BTreeSet::new();
    for path in files.keys() {
        let Ok(inner) = path.strip_prefix(rel) else {
            continue;
        };
        let mut parts = inner.components();
        let Some(first) = parts.next() else { continue };
        let first = first.as_os_str().to_string_lossy().into_owned();
        let nested = parts.next().is_some();
        let own_file = rel.as_os_str().is_empty() && first == COLLECTION_FILE
            || !rel.as_os_str().is_empty() && first == FOLDER_FILE;
        if nested || !own_file {
            entries.insert(first);
        }
    }
    let mut sorted: Vec<String> = order
        .iter()
        .filter(|name| entries.contains(*name))
        .cloned()
        .collect();
    let mut seen: BTreeSet<String> = sorted.iter().cloned().collect();
    for name in &entries {
        if seen.insert(name.clone()) {
            sorted.push(name.clone());
        }
    }
    let mut items = Vec::new();
    for entry in sorted {
        let path = rel.join(&entry);
        if let Some(bytes) = files.get(&path) {
            let request: RequestFile = from_yaml(bytes, &path)?;
            let request = request.into_request(&entry);
            items.push(CollectionItem::Request(request.name.clone(), request));
        } else {
            let folder: FolderFile = match files.get(&path.join(FOLDER_FILE)) {
                Some(bytes) => from_yaml(bytes, path.join(FOLDER_FILE))?,
                None => FolderFile::default(),
            };
            let name = if folder.name.is_empty() {
                entry.clone()
            } else {
                folder.name
            };
            items.push(CollectionItem::Folder {
                name,
                items: parse_items(files, &path, &folder.order)?,
                source_url: None,
                variables: folder
                    .variables
                    .into_iter()
                    .map(VariableFile::into_variable)
                    .collect(),
                auth: folder.auth,
                path: None,
                scripts: folder.scripts,
                headers: pair_rows(folder.headers),
                description: folder.docs,
            });
        }
    }
    Ok(items)
}

// ---------------------------------------------------------------- writing

/// Starts a folder for the collection `name` at `dir`, which must not exist
/// yet or be empty, so nothing already there is overwritten. Only
/// `collection.yaml` is written here: give the collection `path: dir` and
/// the next save writes the rest, with secrets in the keychain.
pub fn link(dir: &Path, name: &str) -> anyhow::Result<()> {
    if dir.exists() {
        let empty = std::fs::read_dir(dir)?.next().is_none();
        anyhow::ensure!(empty, "{} is not empty", dir.display());
    }
    std::fs::create_dir_all(dir)?;
    let mut files = Files::new();
    let file = CollectionFile {
        name: name.to_string(),
        ..CollectionFile::default()
    };
    files.insert(PathBuf::from(COLLECTION_FILE), to_yaml(&file));
    write_files(dir, &Files::new(), &files)?;
    record(dir, files);
    Ok(())
}

/// Where "Save as folder" puts the collection `name` inside `parent`.
pub fn folder_for(parent: &Path, name: &str) -> PathBuf {
    parent.join(file_stem(name))
}

/// Writes `collection`, as it should be stored, to its linked `dir`, unless
/// the folder is gone or changed on disk since Velvet last read or wrote
/// it. Returns the folder's status afterwards.
pub fn save(dir: &Path, collection: &CollectionItem) -> LinkStatus {
    let status = match try_save(dir, collection) {
        Ok(status) => status,
        Err(e) => LinkStatus::Error(e.to_string()),
    };
    set_status(dir, status.clone());
    status
}

fn try_save(dir: &Path, collection: &CollectionItem) -> anyhow::Result<LinkStatus> {
    if !dir.join(COLLECTION_FILE).is_file() {
        return Ok(LinkStatus::Missing);
    }
    // Its values are meant to stay on this computer.
    if dir.join(crate::dotenv::FILE_NAME).is_file() {
        let _ = crate::dotenv::ignore_in_git(dir);
    }
    if crate::secrets::holds_secret_values(collection) {
        // Without a keychain they would end up in files meant for git.
        return Ok(LinkStatus::Error(SECRETS_WITHOUT_KEYCHAIN.into()));
    }
    let (synced, in_conflict) = links()
        .get(dir)
        .map(|link| (link.synced.clone(), link.status == LinkStatus::Conflict))
        .unwrap_or_default();
    let on_disk = scan(dir)?;
    let files = render(collection);
    if on_disk == files {
        record(dir, files);
        return Ok(LinkStatus::Synced);
    }
    // Only the user ends a conflict (`keep_app_version`, or taking the
    // folder's version).
    if in_conflict {
        return Ok(LinkStatus::Conflict);
    }
    if synced.as_ref() != Some(&on_disk) {
        // Changed outside Velvet. With nothing new to write, `refresh`
        // takes the change; otherwise both sides changed.
        return Ok(if synced.as_ref() == Some(&files) {
            LinkStatus::Synced
        } else {
            LinkStatus::Conflict
        });
    }
    write_files(dir, &on_disk, &files)?;
    // Where the file system ignores case, a name changed only in letter
    // case keeps its old spelling on disk: record the names as they are,
    // or the next save would see the folder as changed.
    let written = scan(dir)
        .ok()
        .filter(|now| same_ignoring_case(now, &files))
        .unwrap_or(files);
    record(dir, written);
    Ok(LinkStatus::Synced)
}

/// Whether `a` and `b` hold the same files, names compared in any case.
fn same_ignoring_case(a: &Files, b: &Files) -> bool {
    let key = |files: &Files| -> Vec<(String, Vec<u8>)> {
        let mut list: Vec<_> = files
            .iter()
            .map(|(p, c)| (p.to_string_lossy().to_lowercase(), c.clone()))
            .collect();
        list.sort();
        list
    };
    a.len() == b.len() && key(a) == key(b)
}

/// Brings the files in `dir` from `old` (what is there) to `new`: writes
/// what changed, then deletes the YAML files `new` doesn't have, and any
/// folder that leaves empty.
fn write_files(dir: &Path, old: &Files, new: &Files) -> anyhow::Result<()> {
    for (rel, contents) in new {
        if old.get(rel) == Some(contents) {
            continue;
        }
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        crate::persistence::write_atomically(&path, contents)?;
    }
    let ignores_case = dir.join(COLLECTION_FILE.to_uppercase()).is_file();
    for rel in stale(old, new, ignores_case) {
        std::fs::remove_file(dir.join(rel))?;
        let mut parent = rel.parent();
        while let Some(folder) = parent.filter(|p| !p.as_os_str().is_empty()) {
            if std::fs::remove_dir(dir.join(folder)).is_err() {
                break;
            }
            parent = folder.parent();
        }
    }
    Ok(())
}

/// The files in `old` that `new` doesn't have. Where the file system
/// ignores case, a name `new` has in other letter case is the same file,
/// just written: renaming "get user" to "Get user" must not delete it.
fn stale<'a>(old: &'a Files, new: &Files, ignores_case: bool) -> Vec<&'a PathBuf> {
    let lower = |p: &Path| p.to_string_lossy().to_lowercase();
    let kept: BTreeSet<String> = new.keys().map(|p| lower(p)).collect();
    old.keys()
        .filter(|rel| !new.contains_key(*rel))
        .filter(|rel| !(ignores_case && kept.contains(&lower(rel))))
        .collect()
}

/// The files that store `collection`.
fn render(collection: &CollectionItem) -> Files {
    let mut files = Files::new();
    let CollectionItem::Folder {
        name,
        items,
        source_url,
        variables,
        auth,
        scripts,
        headers,
        description,
        ..
    } = collection
    else {
        return files;
    };
    let order = render_items(items, Path::new(""), &mut files);
    let file = CollectionFile {
        name: name.clone(),
        source_url: source_url.clone(),
        variables: variables.iter().map(VariableFile::from_variable).collect(),
        auth: auth.clone(),
        headers: row_pairs(headers),
        scripts: scripts.clone(),
        docs: description.clone(),
        order,
    };
    files.insert(PathBuf::from(COLLECTION_FILE), to_yaml(&file));
    files
}

/// Adds the files of `items`, in the folder at `rel`, to `files`. Returns
/// their entry names in order.
fn render_items(items: &[CollectionItem], rel: &Path, files: &mut Files) -> Vec<String> {
    let mut taken: BTreeSet<String> = BTreeSet::new();
    taken.insert(if rel.as_os_str().is_empty() {
        COLLECTION_FILE.into()
    } else {
        FOLDER_FILE.into()
    });
    let mut order = Vec::new();
    for item in items {
        match item {
            CollectionItem::Request(name, request) => {
                let entry = unique_name(&taken, &file_stem(name), Some(EXTENSION));
                taken.insert(entry.to_lowercase());
                let file = RequestFile::from_request(name, request);
                files.insert(rel.join(&entry), to_yaml(&file));
                order.push(entry);
            }
            CollectionItem::Folder {
                name,
                items,
                variables,
                auth,
                headers,
                scripts,
                description,
                ..
            } => {
                let entry = unique_name(&taken, &file_stem(name), None);
                taken.insert(entry.to_lowercase());
                let path = rel.join(&entry);
                let inner = render_items(items, &path, files);
                let folder = FolderFile {
                    name: name.clone(),
                    variables: variables.iter().map(VariableFile::from_variable).collect(),
                    auth: auth.clone(),
                    headers: row_pairs(headers),
                    scripts: scripts.clone(),
                    docs: description.clone(),
                    order: inner,
                };
                files.insert(path.join(FOLDER_FILE), to_yaml(&folder));
                order.push(entry);
            }
        }
    }
    order
}

fn to_yaml<T: Serialize>(value: &T) -> Vec<u8> {
    serde_norway::to_string(value)
        .unwrap_or_default()
        .into_bytes()
}

/// `stem` (plus `extension`), or `stem 2`, `stem 3`... if a name that
/// differs only in case is taken: some file systems ignore case.
fn unique_name(taken: &BTreeSet<String>, stem: &str, extension: Option<&str>) -> String {
    let with = |stem: String| match extension {
        Some(ext) => format!("{stem}.{ext}"),
        None => stem,
    };
    let mut name = with(stem.to_string());
    let mut n = 2;
    while taken.contains(&name.to_lowercase()) {
        name = with(format!("{stem} {n}"));
        n += 1;
    }
    name
}

/// A file or folder name for an item called `name`: characters that some
/// file systems refuse become `-`, and Windows device names get a `_`.
fn file_stem(name: &str) -> String {
    let mut stem: String = name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '-'
            } else {
                c
            }
        })
        .collect();
    stem = stem
        .trim()
        .trim_end_matches('.')
        .trim_start_matches('.')
        .trim()
        .to_string();
    if stem.chars().count() > 80 {
        stem = stem
            .chars()
            .take(80)
            .collect::<String>()
            .trim_end()
            .to_string();
    }
    if stem.is_empty() {
        stem = "untitled".into();
    }
    const RESERVED: [&str; 22] = [
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
        "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    if RESERVED.contains(&stem.to_lowercase().as_str()) {
        stem.push('_');
    }
    stem
}

// --------------------------------------------------- the data file's stub

/// What the data file keeps of a linked collection: its name and folder,
/// and the local current values of its variables and its folders'.
pub fn stub(collection: &CollectionItem) -> CollectionItem {
    match collection {
        CollectionItem::Folder { path, .. } => {
            let mut stub = local_values(collection).unwrap_or_else(|| CollectionItem::Folder {
                name: crate::collections::item_name(collection).to_string(),
                items: vec![],
                source_url: None,
                variables: vec![],
                auth: AuthConfig::default(),
                path: None,
                scripts: Default::default(),
                headers: Vec::new(),
                description: String::new(),
            });
            if let CollectionItem::Folder {
                path: stub_path, ..
            } = &mut stub
            {
                stub_path.clone_from(path);
            }
            stub
        }
        other => other.clone(),
    }
}

/// `folder` cut down to its variables' current values and its subfolders
/// that hold any; `None` for a folder without any.
fn local_values(folder: &CollectionItem) -> Option<CollectionItem> {
    let CollectionItem::Folder {
        name,
        items,
        variables,
        ..
    } = folder
    else {
        return None;
    };
    let variables: Vec<EnvVariable> = variables
        .iter()
        .filter(|v| !v.current_value.is_empty())
        .map(|v| EnvVariable {
            key: v.key.clone(),
            current_value: v.current_value.clone(),
            // So the vault resolves a sealed value here too.
            secret: v.secret,
            ..EnvVariable::default()
        })
        .collect();
    // Sibling folders that share a name are told apart by their order, so a
    // namesake without values leaves an empty stand-in when a later one has
    // some.
    let kept: Vec<(&str, Option<CollectionItem>)> = items
        .iter()
        .filter(|item| matches!(item, CollectionItem::Folder { .. }))
        .map(|item| (crate::collections::item_name(item), local_values(item)))
        .collect();
    let items: Vec<CollectionItem> = kept
        .iter()
        .enumerate()
        .filter_map(|(i, (name, values))| match values {
            Some(values) => Some(values.clone()),
            None => kept[i + 1..]
                .iter()
                .any(|(later, values)| later == name && values.is_some())
                .then(|| CollectionItem::Folder {
                    name: name.to_string(),
                    items: Vec::new(),
                    source_url: None,
                    variables: Vec::new(),
                    auth: AuthConfig::default(),
                    path: None,
                    scripts: Default::default(),
                    headers: Vec::new(),
                    description: String::new(),
                }),
        })
        .collect();
    (!variables.is_empty() || !items.is_empty()).then(|| CollectionItem::Folder {
        name: name.clone(),
        items,
        source_url: None,
        variables,
        auth: AuthConfig::default(),
        path: None,
        scripts: Default::default(),
        headers: Vec::new(),
        description: String::new(),
    })
}

/// `loaded`, read from the folder, with the local values kept in `stub`.
pub fn with_local_values(mut loaded: CollectionItem, stub: &CollectionItem) -> CollectionItem {
    keep_local_values(&mut loaded, stub);
    loaded
}

fn keep_local_values(loaded: &mut CollectionItem, stub: &CollectionItem) {
    if let (
        CollectionItem::Folder {
            variables, items, ..
        },
        CollectionItem::Folder {
            variables: local,
            items: local_items,
            ..
        },
    ) = (loaded, stub)
    {
        for var in variables {
            if let Some(value) = local.iter().find(|l| l.key == var.key) {
                var.current_value = value.current_value.clone();
            }
        }
        // The nth stub folder with a name goes to the nth loaded one.
        for (i, local_folder) in local_items.iter().enumerate() {
            let name = crate::collections::item_name(local_folder);
            let is_named = |item: &CollectionItem| {
                matches!(item, CollectionItem::Folder { .. })
                    && crate::collections::item_name(item) == name
            };
            let nth = local_items[..i]
                .iter()
                .filter(|item| is_named(item))
                .count();
            if let Some(folder) = items.iter_mut().filter(|item| is_named(item)).nth(nth) {
                keep_local_values(folder, local_folder);
            }
        }
    }
}

/// Reads every linked collection in `collections` from its folder. A
/// collection whose folder can't be read keeps its stub, and its status
/// says why.
///
/// `unsaved` lists the positions of the collections the data file holds
/// whole, because the last save couldn't write them to their folders.
/// Those keep the app's version: if the folder differs, their status is a
/// conflict.
pub fn load_linked(collections: &mut [CollectionItem], unsaved: &BTreeSet<usize>) {
    for (i, collection) in collections.iter_mut().enumerate() {
        let CollectionItem::Folder {
            path: Some(path), ..
        } = &*collection
        else {
            continue;
        };
        let dir = PathBuf::from(path);
        let app_version = unsaved.contains(&i);
        // A folder another workspace's copy is in conflict with is read
        // without counting its files as synced, which would end that
        // conflict.
        let loaded = if status(&dir) == LinkStatus::Conflict {
            read(&dir).map(|(loaded, _)| loaded)
        } else {
            load(&dir)
        };
        match loaded {
            Ok(loaded) if !app_version || render(&loaded) == render(collection) => {
                *collection = with_local_values(loaded, collection);
            }
            Ok(_) => {
                // Nothing counts as synced, so the conflict outlasts a save
                // that ends Missing or Error: the next one still finds the
                // folder changed.
                let mut links = links();
                let link = links.entry(dir).or_default();
                link.synced = None;
                link.status = LinkStatus::Conflict;
            }
            Err(_) if !app_version => {
                links().entry(dir).or_default().placeholder = true;
            }
            Err(_) => {}
        }
    }
}

/// What the data file keeps of a linked collection after a save.
pub enum Kept {
    /// The folder has the collection; the data file needs only this stub.
    Stub(Box<CollectionItem>),
    /// The folder couldn't take the collection (see [`LinkStatus`]): the
    /// data file keeps all of it, so the app's changes aren't lost.
    Whole,
}

/// The folders one save has reached so far (see [`store`]), each with what
/// counted as synced there before it.
#[derive(Default)]
pub struct Written(BTreeMap<PathBuf, Option<Files>>);

/// Saves a linked collection, as it should be stored, to its folder for
/// [`crate::persistence`]. A folder open in two workspaces takes the first
/// copy `written` reaches, which is the open workspace's. Another copy
/// becomes a stub only when it has no edits of its own, being what the
/// folder held or holds; otherwise the data file keeps it whole.
pub fn store(collection: &CollectionItem, written: &mut Written) -> Kept {
    let Some(dir) = linked_dir(collection) else {
        return Kept::Whole;
    };
    let stubbed = || Kept::Stub(Box::new(stub(collection)));
    if let Some(before) = written.0.get(dir) {
        let unedited = *collection == stub(collection) || {
            let files = render(collection);
            let now = links().get(dir).and_then(|link| link.synced.clone());
            before.as_ref() == Some(&files)
                || now.as_ref() == Some(&files)
                || scan(dir).ok().as_ref() == Some(&files)
        };
        return if unedited { stubbed() } else { Kept::Whole };
    }
    let before = links().get(dir).and_then(|link| link.synced.clone());
    written.0.insert(dir.to_path_buf(), before);
    if is_placeholder(dir) {
        if *collection == stub(collection) {
            return stubbed();
        }
        // Changed in the app since: a version of its own now.
        if let Some(link) = links().get_mut(dir) {
            link.placeholder = false;
        }
    }
    match save(dir, collection) {
        LinkStatus::Synced => stubbed(),
        _ => Kept::Whole,
    }
}

/// The folder of a linked collection, if `collection` is one.
pub fn linked_dir(collection: &CollectionItem) -> Option<&Path> {
    match collection {
        CollectionItem::Folder {
            path: Some(path), ..
        } => Some(Path::new(path)),
        _ => None,
    }
}

/// Reads again the linked collections in `dirs` that changed on disk, with
/// their secrets resolved. Blocks on the disk and the keychain.
pub fn read_changed(dirs: &[PathBuf]) -> Vec<Reread> {
    dirs.iter()
        .filter_map(|dir| {
            let mut reread = refresh(dir)?;
            reread.collection = open_secrets(reread.collection);
            Some(reread)
        })
        .collect()
}

/// Reads the collection in `dir` to add it to the app, with its secrets
/// resolved.
pub fn open(dir: &Path) -> anyhow::Result<CollectionItem> {
    Ok(open_secrets(load(dir)?))
}

fn open_secrets(collection: CollectionItem) -> CollectionItem {
    let mut data = crate::models::AppData {
        collections: vec![collection],
        ..Default::default()
    };
    crate::secrets::vault().open_part(&mut data);
    data.collections.remove(0)
}

/// Puts a collection read again from its folder in place of the one linked
/// to that folder, keeping its local values. Tabs on requests that are gone
/// become drafts.
pub fn apply_changed(
    collections: &mut [CollectionItem],
    tabs: &mut [crate::models::Tab],
    reread: Reread,
) {
    let Some(slot) = collections
        .iter_mut()
        .find(|c| linked_dir(c) == Some(&reread.dir))
    else {
        return;
    };
    *slot = with_local_values(reread.accept(), slot);
    crate::collections::ensure_ids(collections);
    crate::collections::detach_missing_tabs(collections, tabs);
}

/// The folders of the linked collections in `collections`.
pub fn linked_dirs(collections: &[CollectionItem]) -> Vec<PathBuf> {
    collections
        .iter()
        .filter_map(linked_dir)
        .map(Path::to_path_buf)
        .collect()
}

// ------------------------------------------------------------ file shapes

#[derive(Serialize, Deserialize, Default)]
struct CollectionFile {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    variables: Vec<VariableFile>,
    #[serde(default, skip_serializing_if = "is_default_auth", with = "auth_yaml")]
    auth: AuthConfig,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    headers: Vec<Pair>,
    #[serde(default, skip_serializing_if = "RequestScripts::is_empty")]
    scripts: RequestScripts,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    docs: String,
    /// Request files and folders in the order the sidebar shows them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    order: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct FolderFile {
    #[serde(default)]
    name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    variables: Vec<VariableFile>,
    #[serde(default, skip_serializing_if = "is_default_auth", with = "auth_yaml")]
    auth: AuthConfig,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    headers: Vec<Pair>,
    #[serde(default, skip_serializing_if = "RequestScripts::is_empty")]
    scripts: RequestScripts,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    docs: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    order: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct VariableFile {
    key: String,
    #[serde(default)]
    value: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    enabled: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    secret: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    description: String,
}

impl VariableFile {
    fn from_variable(var: &EnvVariable) -> Self {
        Self {
            key: var.key.clone(),
            value: var.initial_value.clone(),
            enabled: var.enabled,
            secret: var.secret,
            description: var.description.clone(),
        }
    }

    fn into_variable(self) -> EnvVariable {
        EnvVariable {
            key: self.key,
            initial_value: self.value,
            current_value: String::new(),
            enabled: self.enabled,
            secret: self.secret,
            description: self.description,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
struct Pair {
    name: String,
    #[serde(default)]
    value: String,
    /// Written only for a row that is turned off.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    enabled: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    description: String,
}

fn pairs(list: &[(String, String)]) -> Vec<Pair> {
    list.iter()
        .map(|(name, value)| Pair {
            name: name.clone(),
            value: value.clone(),
            enabled: true,
            description: String::new(),
        })
        .collect()
}

fn tuples(list: Vec<Pair>) -> Vec<(String, String)> {
    list.into_iter().map(|p| (p.name, p.value)).collect()
}

fn row_pairs(list: &[KeyValue]) -> Vec<Pair> {
    list.iter()
        .map(|row| Pair {
            name: row.key.clone(),
            value: row.value.clone(),
            enabled: row.enabled,
            description: row.description.clone(),
        })
        .collect()
}

fn pair_rows(list: Vec<Pair>) -> Vec<KeyValue> {
    list.into_iter()
        .map(|p| KeyValue {
            key: p.name,
            value: p.value,
            enabled: p.enabled,
            description: p.description,
        })
        .collect()
}

#[derive(Serialize, Deserialize)]
struct RequestFile {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    id: String,
    #[serde(default)]
    name: String,
    /// `websocket` for a WebSocket request; HTTP requests leave it out.
    #[serde(default, skip_serializing_if = "RequestKind::is_http")]
    kind: RequestKind,
    method: HttpMethod,
    #[serde(default)]
    url: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    params: Vec<Pair>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    path_params: Vec<Pair>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    headers: Vec<Pair>,
    #[serde(default, skip_serializing_if = "BodyFile::is_empty")]
    body: BodyFile,
    #[serde(default, skip_serializing_if = "is_default_auth", with = "auth_yaml")]
    auth: AuthConfig,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    captures: Vec<ResponseCapture>,
    #[serde(default, skip_serializing_if = "RequestScripts::is_empty")]
    scripts: RequestScripts,
    /// Notes in Markdown.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    docs: String,
    #[serde(default, skip_serializing_if = "RequestSettings::is_default")]
    settings: RequestSettings,
    /// A WebSocket request's message composer and saved messages.
    #[serde(default, skip_serializing_if = "WebSocketMessages::is_empty")]
    websocket: WebSocketMessages,
}

impl RequestFile {
    fn from_request(name: &str, request: &RequestState) -> Self {
        Self {
            id: request.id.clone(),
            name: name.to_string(),
            kind: request.kind,
            method: request.method.clone(),
            url: request.url.clone(),
            params: row_pairs(&request.params),
            path_params: pairs(&request.path_params),
            headers: row_pairs(&request.headers),
            body: BodyFile::from_body(&request.body),
            auth: request.auth.clone(),
            captures: request.captures.clone(),
            scripts: request.scripts.clone(),
            docs: request.description.clone(),
            settings: request.settings.clone(),
            websocket: request.websocket.clone(),
        }
    }

    /// The request, named after its file (`entry`) if the file has no name.
    fn into_request(self, entry: &str) -> RequestState {
        let name = if self.name.is_empty() {
            Path::new(entry)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            self.name
        };
        RequestState {
            id: self.id,
            name,
            kind: self.kind,
            method: self.method,
            url: self.url,
            params: pair_rows(self.params),
            path_params: tuples(self.path_params),
            headers: pair_rows(self.headers),
            body: self.body.into_body(),
            auth: self.auth,
            captures: self.captures,
            scripts: self.scripts,
            response: None,
            capture_results: vec![],
            script_report: Default::default(),
            is_loading: false,
            sent_at: None,
            description: self.docs,
            settings: self.settings,
            websocket: self.websocket,
            ws_log: Default::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
struct BodyFile {
    #[serde(rename = "type", default)]
    body_type: BodyType,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    raw: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    multipart: Vec<MultipartField>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    form: Vec<Pair>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    file: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    query: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    variables: String,
}

impl BodyFile {
    fn is_empty(&self) -> bool {
        self.body_type == BodyType::None
            && self.raw.is_empty()
            && self.multipart.is_empty()
            && self.form.is_empty()
            && self.file.is_empty()
            && self.query.is_empty()
            && self.variables.is_empty()
    }

    fn from_body(body: &RequestBody) -> Self {
        Self {
            body_type: body.body_type.clone(),
            raw: body.raw_content.clone(),
            multipart: body.multipart_fields.clone(),
            form: row_pairs(&body.url_encoded_fields),
            file: body.binary_file_path.clone(),
            query: body.graphql_query.clone(),
            variables: body.graphql_variables.clone(),
        }
    }

    fn into_body(self) -> RequestBody {
        RequestBody {
            body_type: self.body_type,
            raw_content: self.raw,
            multipart_fields: self.multipart,
            url_encoded_fields: pair_rows(self.form),
            binary_file_path: self.file,
            graphql_query: self.query,
            graphql_variables: self.variables,
        }
    }
}

fn is_default_auth(auth: &AuthConfig) -> bool {
    *auth == AuthConfig::default()
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Auth with its default fields left out, so a Bearer request's file shows
/// just its type and token.
mod auth_yaml {
    use crate::models::AuthConfig;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(auth: &AuthConfig, serializer: S) -> Result<S::Ok, S::Error> {
        let mut value = serde_norway::to_value(auth).map_err(serde::ser::Error::custom)?;
        let default =
            serde_norway::to_value(AuthConfig::default()).map_err(serde::ser::Error::custom)?;
        if let serde_norway::Value::Mapping(fields) = &mut value {
            fields.retain(|k, v| default.get(k) != Some(v));
        }
        value.serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<AuthConfig, D::Error> {
        AuthConfig::deserialize(deserializer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AuthType;

    fn request(name: &str, url: &str) -> CollectionItem {
        let mut request = RequestState::new(HttpMethod::POST);
        request.id = format!("id-{name}");
        request.name = name.into();
        request.url = url.into();
        request.headers = vec![("Accept", "application/json").into()];
        request.body.body_type = BodyType::Raw;
        request.body.raw_content = "{\n  \"name\": \"Ada\"\n}".into();
        request.auth = AuthConfig {
            auth_type: AuthType::Bearer,
            bearer_token: "{{token}}".into(),
            ..AuthConfig::default()
        };
        CollectionItem::Request(name.into(), request)
    }

    fn collection(dir: &Path) -> CollectionItem {
        CollectionItem::Folder {
            name: "My API".into(),
            items: vec![
                request("Get user", "{{base}}/users/1"),
                CollectionItem::Folder {
                    name: "Users / admin".into(),
                    items: vec![request("List: all?", "{{base}}/users")],
                    source_url: None,
                    variables: vec![],
                    auth: AuthConfig::default(),
                    path: None,
                    scripts: Default::default(),
                    headers: Vec::new(),
                    description: String::new(),
                },
                request("A", "{{base}}/a"),
                request("a", "{{base}}/b"),
            ],
            source_url: None,
            variables: vec![EnvVariable {
                key: "base".into(),
                initial_value: "https://example.com".into(),
                current_value: "http://localhost:8080".into(),
                ..EnvVariable::default()
            }],
            auth: AuthConfig::default(),
            path: Some(dir.to_string_lossy().into_owned()),
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
        }
    }

    /// The collection as it comes back from its files: no local values.
    fn without_local_values(mut item: CollectionItem) -> CollectionItem {
        if let CollectionItem::Folder { variables, .. } = &mut item {
            for var in variables {
                var.current_value.clear();
            }
        }
        item
    }

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "velvet-collection-test-{}",
            crate::collections::new_id()
        ));
        dir.join("My API")
    }

    #[test]
    fn a_collection_survives_its_files() {
        let dir = temp_dir();
        let original = collection(&dir);
        let files = render(&original);
        let names: Vec<_> = files
            .keys()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            [
                "A.yaml",
                "Get user.yaml",
                "Users - admin/List- all-.yaml",
                "Users - admin/folder.yaml",
                "a 2.yaml",
                "collection.yaml",
            ]
        );
        assert_eq!(parse(&files, &dir).unwrap(), without_local_values(original));
    }

    #[test]
    fn request_files_are_readable() {
        let files = render(&collection(Path::new("/x")));
        let text = String::from_utf8(files[Path::new("Get user.yaml")].clone()).unwrap();
        assert_eq!(
            text,
            "id: id-Get user
name: Get user
method: POST
url: '{{base}}/users/1'
headers:
- name: Accept
  value: application/json
body:
  type: Raw
  raw: |-
    {
      \"name\": \"Ada\"
    }
auth:
  auth_type: Bearer
  bearer_token: '{{token}}'
"
        );
        let collection = String::from_utf8(files[Path::new(COLLECTION_FILE)].clone()).unwrap();
        assert!(!collection.contains("localhost"), "{collection}");
    }

    #[test]
    fn rows_that_are_off_keep_their_state_and_description() {
        let dir = temp_dir();
        let mut original = collection(&dir);
        if let CollectionItem::Folder { items, .. } = &mut original {
            if let CollectionItem::Request(_, request) = &mut items[0] {
                request.headers.push(KeyValue {
                    key: "X-Debug".into(),
                    value: "1".into(),
                    enabled: false,
                    description: "Only while testing".into(),
                });
                request.params.push(KeyValue {
                    key: "page".into(),
                    value: "2".into(),
                    enabled: true,
                    description: "Starts at 1".into(),
                });
            }
        }
        let files = render(&original);
        let text = String::from_utf8(files[Path::new("Get user.yaml")].clone()).unwrap();
        assert!(
            text.contains(
                "- name: X-Debug\n  value: '1'\n  enabled: false\n  description: Only while testing"
            ),
            "{text}"
        );
        assert!(!text.contains("enabled: true"), "{text}");
        assert_eq!(parse(&files, &dir).unwrap(), without_local_values(original));
    }

    #[test]
    fn scripts_are_kept_as_readable_blocks() {
        let dir = temp_dir();
        let mut original = collection(&dir);
        let scripts = RequestScripts {
            pre_request: "req.set_header(\"X-Time\", unix_time());\n".into(),
            post_response: "test(\"ok\", res.status == 200);\nenv.set(\"id\", res.json().id);"
                .into(),
        };
        if let CollectionItem::Folder {
            items,
            scripts: collection_scripts,
            ..
        } = &mut original
        {
            *collection_scripts = RequestScripts {
                pre_request: "print(\"collection\")".into(),
                ..RequestScripts::default()
            };
            if let CollectionItem::Request(_, request) = &mut items[0] {
                request.scripts = scripts;
            }
        }
        let files = render(&original);
        let text = String::from_utf8(files[Path::new("Get user.yaml")].clone()).unwrap();
        assert!(
            text.ends_with(
                "scripts:
  pre_request: |
    req.set_header(\"X-Time\", unix_time());
  post_response: |-
    test(\"ok\", res.status == 200);
    env.set(\"id\", res.json().id);
"
            ),
            "{text}"
        );
        let collection = String::from_utf8(files[Path::new(COLLECTION_FILE)].clone()).unwrap();
        assert!(
            collection.contains("scripts:\n  pre_request: print(\"collection\")\n"),
            "{collection}"
        );
        assert_eq!(parse(&files, &dir).unwrap(), without_local_values(original));
    }

    #[test]
    fn websocket_requests_survive_their_files() {
        let dir = temp_dir();
        let mut original = collection(&dir);
        if let CollectionItem::Folder { items, .. } = &mut original {
            let mut socket = RequestState::websocket();
            socket.id = "ws-1".into();
            socket.name = "Chat".into();
            socket.url = "wss://chat.example.com/{{room}}".into();
            socket.websocket = WebSocketMessages {
                message: "{\"type\": \"ping\"}".into(),
                saved: vec![crate::models::SavedMessage {
                    name: "Join".into(),
                    text: "{\"type\": \"join\"}".into(),
                }],
            };
            items.push(CollectionItem::Request("Chat".into(), socket));
        }
        let files = render(&original);
        let text = String::from_utf8(files[Path::new("Chat.yaml")].clone()).unwrap();
        assert!(text.contains("kind: websocket\n"), "{text}");
        assert!(text.contains("websocket:\n  message: "), "{text}");
        assert_eq!(parse(&files, &dir).unwrap(), without_local_values(original));
    }

    #[test]
    fn hand_written_files_load_in_name_order() {
        let mut files = Files::new();
        files.insert(COLLECTION_FILE.into(), b"name: Hand made\n".to_vec());
        files.insert("b.yaml".into(), b"method: GET\nurl: https://b\n".to_vec());
        files.insert("a.yml".into(), b"method: GET\nurl: https://a\n".to_vec());
        files.insert("sub/c.yaml".into(), b"method: DELETE\n".to_vec());
        let CollectionItem::Folder { name, items, .. } = parse(&files, Path::new("/x")).unwrap()
        else {
            panic!()
        };
        assert_eq!(name, "Hand made");
        let names: Vec<_> = items
            .iter()
            .map(|item| match item {
                CollectionItem::Request(name, _) => name.clone(),
                CollectionItem::Folder { name, items, .. } => format!("{name}/{}", items.len()),
            })
            .collect();
        assert_eq!(names, ["a", "b", "sub/1"]);
    }

    #[test]
    fn saving_follows_the_collection_and_never_overwrites_changes_on_disk() {
        let dir = temp_dir();
        let mut original = collection(&dir);
        link(&dir, "My API").unwrap();
        assert!(link(&dir, "My API").is_err(), "linking to a used folder");
        assert_eq!(save(&dir, &original), LinkStatus::Synced);
        assert!(dir.join("Users - admin/folder.yaml").is_file());

        // Renaming and removing requests renames and removes their files.
        if let CollectionItem::Folder { items, .. } = &mut original {
            items.retain(|item| !matches!(item, CollectionItem::Folder { .. }));
            if let CollectionItem::Request(name, request) = &mut items[0] {
                *name = "Renamed".into();
                request.name = "Renamed".into();
            }
        }
        assert_eq!(save(&dir, &original), LinkStatus::Synced);
        assert!(dir.join("Renamed.yaml").is_file());
        assert!(!dir.join("Get user.yaml").exists());
        assert!(!dir.join("Users - admin").exists());
        assert_eq!(load(&dir).unwrap(), without_local_values(original.clone()));
        assert!(refresh(&dir).is_none());

        // A teammate's change comes in with a pull.
        std::fs::write(dir.join("New.yaml"), "method: GET\nurl: https://new\n").unwrap();
        // A save with nothing new leaves it for refresh.
        assert_eq!(save(&dir, &original), LinkStatus::Synced);
        assert!(dir.join("New.yaml").is_file());
        let pulled = refresh(&dir).expect("the change on disk");
        // Read but not taken yet: a save still sees the change on disk.
        assert_eq!(save(&dir, &original), LinkStatus::Synced);
        assert!(dir.join("New.yaml").is_file());
        let pulled = pulled.accept();
        let CollectionItem::Folder { items, .. } = &pulled else {
            panic!()
        };
        assert_eq!(items.len(), 4);

        // Both sides change: nothing is written until the user picks one.
        std::fs::write(dir.join("Other.yaml"), "method: GET\n").unwrap();
        assert_eq!(save(&dir, &original), LinkStatus::Conflict);
        assert!(dir.join("Other.yaml").is_file());
        assert!(refresh(&dir).is_none());
        keep_app_version(&dir);
        assert_eq!(save(&dir, &original), LinkStatus::Synced);
        assert!(!dir.join("Other.yaml").exists());
        assert!(!dir.join("New.yaml").exists());

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn secret_values_never_reach_the_folder() {
        let dir = temp_dir();
        let mut original = collection(&dir);
        link(&dir, "My API").unwrap();
        if let CollectionItem::Folder { items, .. } = &mut original {
            if let CollectionItem::Request(_, request) = &mut items[0] {
                request.auth.bearer_token = "a-real-token".into();
            }
        }
        assert_eq!(
            save(&dir, &original),
            LinkStatus::Error(SECRETS_WITHOUT_KEYCHAIN.into())
        );
        assert!(!dir.join("Get user.yaml").exists());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn a_missing_folder_is_not_recreated() {
        let dir = temp_dir();
        let original = collection(&dir);
        assert!(load(&dir).is_err());
        assert_eq!(status(&dir), LinkStatus::Missing);
        assert_eq!(save(&dir, &original), LinkStatus::Missing);
        let mut stubs = vec![stub(&original)];
        load_linked(&mut stubs, &BTreeSet::new());
        assert!(is_placeholder(&dir));
        assert!(!dir.exists());
    }

    #[test]
    fn local_values_stay_in_the_stub() {
        let dir = temp_dir();
        let original = collection(&dir);
        let stub = stub(&original);
        let CollectionItem::Folder {
            items, variables, ..
        } = &stub
        else {
            panic!()
        };
        assert!(items.is_empty());
        assert_eq!(variables[0].current_value, "http://localhost:8080");
        assert!(!variables[0].secret);
        let mut secret = original.clone();
        if let CollectionItem::Folder { variables, .. } = &mut secret {
            variables[0].secret = true;
        }
        let CollectionItem::Folder {
            variables: kept, ..
        } = super::stub(&secret)
        else {
            panic!()
        };
        assert!(kept[0].secret, "the vault only resolves secret variables");
        assert_eq!(variables[0].initial_value, "");
        let loaded = parse(&render(&original), &dir).unwrap();
        assert_eq!(with_local_values(loaded, &stub), original);
    }

    #[test]
    fn same_named_folders_keep_their_own_local_values() {
        let dir = temp_dir();
        let folder = |value: &str| CollectionItem::Folder {
            name: "v1".into(),
            items: Vec::new(),
            source_url: None,
            variables: vec![EnvVariable {
                current_value: value.into(),
                ..EnvVariable::new("token", "")
            }],
            auth: AuthConfig::default(),
            path: None,
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
        };
        for values in [["a", "b"], ["", "b"], ["a", ""]] {
            let mut original = collection(&dir);
            if let CollectionItem::Folder { items, .. } = &mut original {
                items.push(folder(values[0]));
                items.push(folder(values[1]));
            }
            let loaded = parse(&render(&original), &dir).unwrap();
            assert_eq!(
                with_local_values(loaded, &stub(&original)),
                original,
                "{values:?}"
            );
        }
    }

    #[test]
    fn folder_settings_survive_the_files() {
        let dir = temp_dir();
        let mut original = collection(&dir);
        if let CollectionItem::Folder { items, headers, .. } = &mut original {
            headers.push(KeyValue::new("Accept", "application/json"));
            if let CollectionItem::Folder {
                variables,
                auth,
                headers,
                scripts,
                ..
            } = &mut items[1]
            {
                variables.push(EnvVariable {
                    current_value: "local".into(),
                    ..EnvVariable::new("role", "admin")
                });
                auth.auth_type = AuthType::Basic;
                auth.basic_username = "root".into();
                headers.push(KeyValue::new("X-Team", "admin"));
                scripts.pre_request = "log(\"admin\");".into();
            }
            if let CollectionItem::Folder { description, .. } = &mut items[1] {
                *description = "Admin-only **endpoints**.".into();
            }
            if let CollectionItem::Request(_, request) = &mut items[0] {
                request.description = "# Get user\n\nReturns one user.".into();
                request.settings.follow_redirects = false;
                request.settings.timeout_secs = Some(5);
            }
        }
        let files = render(&original);
        let text =
            String::from_utf8(files[Path::new("Users - admin/folder.yaml")].clone()).unwrap();
        assert!(text.contains("X-Team"), "{text}");
        assert!(text.contains("docs: Admin-only **endpoints**."), "{text}");
        let request = String::from_utf8(files[Path::new("Get user.yaml")].clone()).unwrap();
        assert!(
            request.contains("docs: |-\n  # Get user\n\n  Returns one user."),
            "{request}"
        );
        assert!(
            request.contains("settings:\n  timeout_secs: 5\n  follow_redirects: false"),
            "{request}"
        );
        assert!(!text.contains("local"), "{text}");
        let loaded = parse(&files, &dir).unwrap();
        // The folder variable's local value comes back from the stub.
        assert_eq!(with_local_values(loaded, &stub(&original)), original);
    }

    #[test]
    fn a_rename_in_other_case_keeps_its_file_where_case_is_ignored() {
        let file = |names: &[&str]| -> Files {
            names.iter().map(|n| (PathBuf::from(n), vec![])).collect()
        };
        let old = file(&["get user.yaml", "users/a.yaml", "gone.yaml"]);
        let new = file(&["Get user.yaml", "Users/a.yaml"]);
        let names = |stale: Vec<&PathBuf>| -> Vec<String> {
            stale
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(names(stale(&old, &new, true)), ["gone.yaml"]);
        assert_eq!(
            names(stale(&old, &new, false)),
            ["get user.yaml", "gone.yaml", "users/a.yaml"]
        );
        // What a save records after such a rename: the names left on disk.
        let on_disk = file(&["get user.yaml", "users/a.yaml"]);
        assert!(same_ignoring_case(&on_disk, &new));
        assert!(!same_ignoring_case(&old, &new));
    }

    #[test]
    fn file_names_are_safe_everywhere() {
        assert_eq!(file_stem("a/b\\c:d"), "a-b-c-d");
        assert_eq!(file_stem("  ..hidden. "), "hidden");
        assert_eq!(file_stem(""), "untitled");
        assert_eq!(file_stem("CON"), "CON_");
        assert_eq!(file_stem(&"x".repeat(200)).len(), 80);
    }
}
