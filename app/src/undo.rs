//! Takes back a change that Eden has made to a file.

use crate::papers::Papers;
use crate::shelf::Shelf;
use crate::store::Store;
use anyhow::{ensure, Context, Result};
use eden_hands::folder;
use std::path::Path;

/// Takes back change number `id`. What is in the file now is kept in `replaced`.
pub fn change(
    store: &Store,
    shelf: &Shelf,
    papers: &Papers,
    replaced: &Path,
    id: i64,
) -> Result<()> {
    let change = store.change(id)?.context("nothing is known about it")?;
    ensure!(!change.undone, "it is already undone");
    let (path, before) = (&change.path, change.before.as_deref());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut places = shelf.places();
    places.push(papers.place());
    folder::undo(&places, path, before, &change.mark, replaced)
        .with_context(|| format!("{name} was not undone"))?;
    store.set_undone(id)?;
    let _ = store.add_deed(&format!("Undo the change to {name}"), "done");
    Ok(())
}
