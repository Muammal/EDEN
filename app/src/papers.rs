//! Word, Excel, PowerPoint and PDF files that Eden makes, and the text they were
//! made of, so that Eden can change them later.

use anyhow::{ensure, Context, Result};
use eden_hands::folder::{self, Place};
use eden_papers::{Kind, Paper};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// What the language model calls the folder.
pub const PLACE: &str = "Made by Eden";
/// The texts are kept this long.
const KEPT: Duration = Duration::from_secs(90 * 24 * 3600);

/// Prints a web page, and returns the PDF.
pub type Print = Arc<dyn Fn(&str) -> Result<Vec<u8>> + Send + Sync>;

#[derive(Clone)]
pub struct Papers {
    /// Where new files go, unless the user names a work folder.
    pub folder: PathBuf,
    /// Where the texts are kept, by the mark of the file.
    pub texts: PathBuf,
    pub print: Print,
}

impl Papers {
    /// `Documents\Eden`.
    pub fn own_folder() -> PathBuf {
        let documents = eden_hands::files::documents();
        documents.unwrap_or_else(std::env::temp_dir).join("Eden")
    }

    pub fn place(&self) -> Place {
        Place {
            name: PLACE.into(),
            path: self.folder.clone(),
        }
    }

    pub fn make(&self, kind: Kind, title: &str, text: &str) -> Result<Vec<u8>> {
        match eden_papers::make(kind, title, text)? {
            Paper::Ready(file) => Ok(file),
            Paper::Print(page) => {
                let file = (self.print)(&page)?;
                ensure!(file.starts_with(b"%PDF"), "the PDF is empty");
                Ok(file)
            }
        }
    }

    /// Remembers what a file was made of.
    pub fn keep_text(&self, mark: &str, text: &str) {
        let _ = std::fs::create_dir_all(&self.texts);
        let _ = std::fs::write(self.texts.join(format!("{mark}.md")), text);
    }

    /// What this file was made of, if nobody has changed it since then.
    pub fn text_of(&self, path: &Path) -> Option<String> {
        Kind::of(&path.to_string_lossy())?;
        let mark = folder::mark(&std::fs::read(path).ok()?);
        std::fs::read_to_string(self.texts.join(format!("{mark}.md"))).ok()
    }

    /// For the start of Eden. Nothing stays if the chats do not.
    pub fn tidy_up(&self, chats_are_kept: bool) {
        for file in std::fs::read_dir(&self.texts)
            .into_iter()
            .flatten()
            .flatten()
        {
            let changed = file.metadata().and_then(|m| m.modified()).ok();
            let age = changed.and_then(|c| c.elapsed().ok()).unwrap_or_default();
            if !chats_are_kept || age > KEPT {
                let _ = std::fs::remove_file(file.path());
            }
        }
    }
}

/// Opens a file that Eden has made, or shows it in its folder. `path` comes from
/// Eden's own list, never from the window.
pub fn open(path: &Path, in_folder: bool) -> Result<()> {
    let name = path.to_string_lossy();
    // Programs do not know Windows' long form.
    let name = name.strip_prefix(r"\\?\").unwrap_or(&name);
    ensure!(path.is_file(), "the file is not there any more");
    Kind::of(name).context("this is no document")?;
    match in_folder {
        true => eden_hands::show_in_folder(Path::new(name)),
        false => eden_hands::open(name),
    }
}

#[cfg(test)]
impl Papers {
    pub fn in_memory() -> Self {
        Self {
            folder: PathBuf::new(),
            texts: PathBuf::new(),
            print: Arc::new(|_| anyhow::bail!("nothing is printed in a test")),
        }
    }
}
