//! Keeps the pages that show one collection or folder (its Variables, Auth
//! & headers, Scripts and Docs pages, and the Runner) on that folder.
//!
//! Those pages address their folder by index path, which a delete, a
//! duplicate or a move elsewhere in the sidebar, or a change applied live
//! from velvet-cli, would silently point at another folder: the page would
//! show it and write edits into it. Here every change to the collections
//! is followed (see [`FolderMark`]): the path is updated when the folder
//! moved, and the page closes when the folder is gone.

use crate::components::collection_runner::RunnerState;
use crate::engine::collections::FolderMark;
use crate::engine::models::{AppData, AppView, CollectionItem, Workspace};
use dioxus::prelude::*;

/// What became of a path a page holds.
#[derive(Debug, PartialEq)]
enum Followed {
    /// Still right (or nothing is shown).
    Same,
    Moved(Vec<usize>),
    Gone,
}

/// Brings `mark` up to date with the collections and with the path the
/// page holds now (`None` when it shows no folder).
fn follow(
    mark: &mut Option<FolderMark>,
    held: Option<&[usize]>,
    items: &[CollectionItem],
) -> Followed {
    let Some(held) = held else {
        *mark = None;
        return Followed::Same;
    };
    match mark {
        Some(known) if known.path() == held => {
            if !known.follow(items) {
                *mark = None;
                Followed::Gone
            } else if known.path() == held {
                Followed::Same
            } else {
                Followed::Moved(known.path().to_vec())
            }
        }
        // Another folder was opened, or the path was already corrected
        // (drag and drop does): this is the folder to follow from now on.
        _ => {
            *mark = FolderMark::at(items, held);
            Followed::Same
        }
    }
}

#[derive(Default)]
struct Marks {
    /// `Workspace::selected_folder`.
    selected: Option<FolderMark>,
    /// The folder of `AppView::Runner`.
    runner_view: Option<FolderMark>,
    /// The folder the runner's results are of.
    run: Option<FolderMark>,
}

pub fn use_folder_pages(
    app_data: Signal<AppData>,
    mut workspace: Signal<Workspace>,
    runner: RunnerState,
) {
    let marks = use_hook(|| std::rc::Rc::new(std::cell::RefCell::new(Marks::default())));
    use_effect(move || {
        let data = app_data.read();
        let items = &data.collections;
        let (selected, view) = {
            let ws = workspace.read();
            (ws.selected_folder.clone(), ws.active_view.clone())
        };
        let mut marks = marks.borrow_mut();

        match follow(&mut marks.selected, selected.as_deref(), items) {
            Followed::Same => {}
            Followed::Moved(path) => workspace.write().selected_folder = Some(path),
            Followed::Gone => {
                let mut ws = workspace.write();
                ws.selected_folder = None;
                if matches!(
                    ws.active_view,
                    AppView::CollectionVariables
                        | AppView::CollectionAuth
                        | AppView::CollectionScripts
                        | AppView::CollectionDocs
                ) {
                    ws.active_view = AppView::Collections;
                }
            }
        }

        let runner_view = match &view {
            AppView::Runner(path) => Some(path.as_slice()),
            _ => None,
        };
        match follow(&mut marks.runner_view, runner_view, items) {
            Followed::Same => {}
            Followed::Moved(path) => workspace.write().active_view = AppView::Runner(path),
            Followed::Gone => workspace.write().active_view = AppView::Collections,
        }

        let mut run_folder = runner.folder;
        let run = run_folder.read().clone();
        match follow(
            &mut marks.run,
            Some(&run).filter(|p| !p.is_empty()).map(|p| p.as_slice()),
            items,
        ) {
            Followed::Same => {}
            Followed::Moved(path) => run_folder.set(path),
            // Its results stay in the runner's state but belong to no page.
            Followed::Gone => run_folder.set(Vec::new()),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> CollectionItem {
        CollectionItem::Folder {
            name: name.into(),
            items: vec![],
            source_url: None,
            variables: vec![],
            auth: Default::default(),
            path: None,
            scripts: Default::default(),
            headers: Vec::new(),
            description: String::new(),
        }
    }

    #[test]
    fn a_page_follows_its_folder_and_closes_when_it_is_deleted() {
        let mut items = vec![folder("A"), folder("B"), folder("C")];
        let mut mark = None;
        // Opening B's page.
        assert_eq!(follow(&mut mark, Some(&[1]), &items), Followed::Same);
        // Delete A in the sidebar: the page must not show C.
        items.remove(0);
        assert_eq!(
            follow(&mut mark, Some(&[1]), &items),
            Followed::Moved(vec![0])
        );
        assert_eq!(follow(&mut mark, Some(&[0]), &items), Followed::Same);
        // Opening C's page instead follows C from then on.
        assert_eq!(follow(&mut mark, Some(&[1]), &items), Followed::Same);
        items.insert(0, folder("New"));
        assert_eq!(
            follow(&mut mark, Some(&[1]), &items),
            Followed::Moved(vec![2])
        );
        // Delete C itself.
        items.remove(2);
        assert_eq!(follow(&mut mark, Some(&[2]), &items), Followed::Gone);
        assert_eq!(follow(&mut mark, None, &items), Followed::Same);
    }
}
