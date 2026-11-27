use crate::engine::models::CollectionItem;
use crate::icons::*;
use dioxus::prelude::*;

/// Scrollable tree of every collection and folder, for choosing where to save
/// or move something. `selected` holds the chosen folder's index path (an
/// empty path is the top level, offered only when `allow_root` is set).
/// `exclude` hides a folder and everything inside it, so a folder can't be
/// moved into itself.
#[component]
pub fn FolderPicker(
    collections: Vec<CollectionItem>,
    selected: Signal<Option<Vec<usize>>>,
    #[props(default)] exclude: Option<Vec<usize>>,
    #[props(default)] allow_root: bool,
) -> Element {
    let mut rows: Vec<(Vec<usize>, String, usize)> = Vec::new();
    collect_folders(
        &collections,
        &mut Vec::new(),
        0,
        exclude.as_deref(),
        &mut rows,
    );
    let root_selected = selected.read().as_deref() == Some(&[][..]);

    rsx! {
        div { class: "max-h-64 overflow-y-auto rounded-lg border border-edge bg-canvas p-1",
            if allow_root {
                button {
                    class: row_class(root_selected),
                    onclick: move |_| selected.set(Some(Vec::new())),
                    Layers { size: 15, class: "shrink-0 text-slate-400" }
                    span { class: "flex-1 truncate", "Top level (new collection)" }
                    if root_selected { Check { size: 14, class: "text-accent" } }
                }
            }
            if rows.is_empty() {
                p { class: "px-3 py-4 text-center text-xs text-slate-500", "No collections yet" }
            }
            for (path, name, depth) in rows {
                {
                    let is_selected = selected.read().as_ref() == Some(&path);
                    let key = format!("{:?}", path);
                    rsx! {
                        button {
                            key: "{key}",
                            class: row_class(is_selected),
                            style: "padding-left: {depth * 16 + 10}px",
                            onclick: move |_| selected.set(Some(path.clone())),
                            if is_selected {
                                FolderOpen { size: 15, class: "shrink-0 text-accent" }
                            } else {
                                Folder { size: 15, class: "shrink-0 text-slate-400" }
                            }
                            span { class: "flex-1 truncate", "{name}" }
                            if is_selected { Check { size: 14, class: "text-accent" } }
                        }
                    }
                }
            }
        }
    }
}

fn row_class(selected: bool) -> &'static str {
    if selected {
        "w-full flex items-center gap-2 px-2.5 h-8 rounded-md text-left text-sm bg-accent/15 text-slate-100"
    } else {
        "w-full flex items-center gap-2 px-2.5 h-8 rounded-md text-left text-sm text-slate-300 hover:bg-hover hover:text-slate-100 transition-colors"
    }
}

fn collect_folders(
    items: &[CollectionItem],
    prefix: &mut Vec<usize>,
    depth: usize,
    exclude: Option<&[usize]>,
    out: &mut Vec<(Vec<usize>, String, usize)>,
) {
    for (i, item) in items.iter().enumerate() {
        if let CollectionItem::Folder {
            name,
            items: children,
            ..
        } = item
        {
            prefix.push(i);
            if exclude != Some(prefix.as_slice()) {
                out.push((prefix.clone(), name.clone(), depth));
                collect_folders(children, prefix, depth + 1, exclude, out);
            }
            prefix.pop();
        }
    }
}
