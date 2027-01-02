//! Reading and changing files in the folders that the user has added. Nothing
//! outside of them can be reached, neither with ".." nor through a link.

use crate::{files, table, words, Com};
use anyhow::{bail, ensure, Context, Result};
use std::collections::VecDeque;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};
use windows::core::{IUnknown, Interface, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Storage::IndexServer::{
    IFilter, LoadIFilter, CHUNK_TEXT, IFILTER_INIT_CANON_PARAGRAPHS, IFILTER_INIT_CANON_SPACES,
    STAT_CHUNK,
};
use windows::Win32::System::Com::{
    CLSIDFromString, CoCreateInstance, IPersistStream, CLSCTX_INPROC_SERVER, STGM_READ,
    STGM_SHARE_DENY_NONE,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CLASSES_ROOT, RRF_RT_REG_SZ};
use windows::Win32::UI::Shell::PropertiesSystem::IInitializeWithStream;
use windows::Win32::UI::Shell::SHCreateStreamOnFileEx;

/// A folder the user has added, and what it is called.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub path: PathBuf,
}

/// Plain text that people write.
const NOTES: [&str; 9] = ["txt", "md", "csv", "tsv", "srt", "vtt", "tex", "bib", "ics"];
/// Plain text that programs read. A change here can change what they do.
const CODE: [&str; 38] = [
    "json", "yaml", "yml", "toml", "ini", "xml", "html", "htm", "css", "scss", "svg", "js", "mjs",
    "ts", "tsx", "jsx", "svelte", "vue", "py", "ipynb", "rs", "go", "java", "kt", "swift", "c",
    "h", "cpp", "hpp", "cs", "rb", "php", "sql", "r", "m", "lua", "dart", "log",
];
/// Documents that can be read, but not written.
const DOCUMENTS: [&str; 6] = ["pdf", "docx", "pptx", "xlsx", "xlsm", "odt"];
/// Larger ones are not searched, because reading them takes too long.
const LARGEST_SEARCHED: u64 = 12 << 20;
/// Files that hold keys or passwords.
const SECRET: [&str; 11] = [
    "pem", "key", "pfx", "p12", "ppk", "kdbx", "kdb", "jks", "keystore", "asc", "gpg",
];
const LARGEST: u64 = 40 << 20;
const LARGEST_TEXT: u64 = 2 << 20;
/// Enough for a book, and a limit for a file that never ends.
const MOST_CHARS: usize = 3_000_000;

/// Folders that are too wide, or hold more than the user's own files.
pub fn may_be_added(path: &Path) -> Result<PathBuf> {
    let path = path.canonicalize().context("the folder cannot be read")?;
    ensure!(path.is_dir(), "this is not a folder");
    let lower = |p: &Path| p.to_string_lossy().to_lowercase();
    ensure!(path.parent().is_some(), "a whole drive is too much");
    let env = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .and_then(|p| p.canonicalize().ok())
    };
    if let Some(home) = env("USERPROFILE") {
        ensure!(
            !lower(&home).starts_with(&lower(&path)),
            "this folder is too wide, please choose one inside it"
        );
    }
    let private = [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
        "APPDATA",
        "LOCALAPPDATA",
    ];
    for folder in private.into_iter().filter_map(env) {
        ensure!(
            !path.starts_with(&folder) && !folder.starts_with(&path),
            "programs keep their own files there"
        );
    }
    ensure!(
        !path.iter().any(|p| p.to_string_lossy().starts_with('.')),
        "hidden folders stay hidden"
    );
    Ok(path)
}

/// Turns "Uni/notes/a.md" into the real path, if it is inside a place. The file
/// itself may be missing.
fn find(places: &[Place], wanted: &str) -> Result<PathBuf> {
    let wanted = wanted.trim().trim_matches(['/', '\\']).replace('\\', "/");
    let place = places
        .iter()
        .filter(|p| {
            wanted == p.name
                || wanted
                    .strip_prefix(&p.name)
                    .is_some_and(|r| r.starts_with('/'))
        })
        .max_by_key(|p| p.name.len())
        .context("paths begin with the name of one of the added folders")?;
    let rest = Path::new(wanted[place.name.len()..].trim_start_matches('/'));
    for part in rest.components() {
        let Component::Normal(part) = part else {
            bail!("the path leaves the folder");
        };
        let part = part.to_string_lossy();
        ensure!(
            !part.starts_with('.') && !part.contains(':') && !part.ends_with(['.', ' ']),
            "hidden files stay hidden"
        );
    }
    let root = place
        .path
        .canonicalize()
        .context("the folder is not there any more")?;
    let path = root.join(rest);
    // A link inside the folder could lead out of it.
    let real = match path.canonicalize() {
        Ok(real) => real,
        Err(_) => {
            let above = path.parent().context("the path leaves the folder")?;
            let name = path.file_name().context("the path leaves the folder")?;
            above
                .canonicalize()
                .context("there is no such folder")?
                .join(name)
        }
    };
    ensure!(real.starts_with(&root), "the path leaves the folder");
    ensure!(
        !SECRET.contains(&ending(&real).as_str()),
        "this file holds secrets"
    );
    Ok(real)
}

fn ending(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// The names in a folder: folders first, with a slash.
pub fn list(places: &[Place], wanted: &str, limit: usize) -> Result<Vec<String>> {
    let path = find(places, wanted)?;
    ensure!(path.is_dir(), "there is no such folder");
    let mut found: Vec<(bool, String)> = std::fs::read_dir(path)?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry.file_type().ok()?;
            let hidden = name.starts_with(['.', '$', '~']) || kind.is_symlink();
            if hidden {
                return None;
            }
            let size = entry.metadata().map_or(0, |m| m.len());
            Some(match kind.is_dir() {
                true => (false, format!("{name}/")),
                false => (true, format!("{name} ({})", in_words(size))),
            })
        })
        .collect();
    found.sort_by_cached_key(|(file, name)| (*file, name.to_lowercase()));
    let more = found.len().saturating_sub(limit);
    let mut names: Vec<_> = found.into_iter().map(|(_, n)| n).take(limit).collect();
    if more > 0 {
        names.push(format!("and {more} more"));
    }
    Ok(names)
}

fn in_words(size: u64) -> String {
    match size {
        0..1_000 => format!("{size} bytes"),
        1_000..1_000_000 => format!("{} KB", size / 1_000),
        _ => format!("{} MB", size / 1_000_000),
    }
}

/// The text of a file: plain text, or a document that Windows can read, such as
/// Word and PDF.
pub fn read(places: &[Place], wanted: &str) -> Result<String> {
    let path = find(places, wanted)?;
    ensure!(path.is_file(), "there is no such file");
    text_of(&path)
}

fn text_of(path: &Path) -> Result<String> {
    let size = std::fs::metadata(path)?.len();
    ensure!(size <= LARGEST, "the file is too large");
    let known = ending(path);
    let plain = NOTES.contains(&known.as_str()) || CODE.contains(&known.as_str());
    if plain || size <= LARGEST_TEXT {
        if let Some(text) = plain_text(&std::fs::read(path)?) {
            return Ok(text);
        }
    }
    ensure!(!plain, "the file is not readable as text");
    let text = match known.as_str() {
        "docx" | "pptx" | "odt" => zipped(path)?,
        "xlsx" | "xlsm" => table::read(std::fs::File::open(path)?, MOST_CHARS)?,
        _ => document(path).unwrap_or_default(),
    };
    ensure!(
        !text.trim().is_empty(),
        "there is no text in this file that I can read"
    );
    Ok(text)
}

fn plain_text(bytes: &[u8]) -> Option<String> {
    let wide = |rest: &[u8], order: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.as_chunks().0.iter().map(|c| order(*c)).collect();
        String::from_utf16(&units).ok()
    };
    let text = match bytes {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes)?,
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes)?,
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()).ok()?,
        _ => String::from_utf8(bytes.to_vec()).ok()?,
    };
    (!text.contains('\0') && !text.starts_with("%PDF") && !text.starts_with("{\\rtf"))
        .then_some(text)
}

/// Word, PowerPoint and LibreOffice files are zipped text with marks in it.
fn zipped(path: &Path) -> Result<String> {
    let mut file = zip::ZipArchive::new(std::fs::File::open(path)?)?;
    let slide = |name: &str| -> Option<u32> {
        let name = name.strip_prefix("ppt/slides/slide")?;
        name.strip_suffix(".xml")?.parse().ok()
    };
    let mut parts: Vec<String> = file
        .file_names()
        .filter_map(|name| Some(name.ok()?.into_owned()))
        .filter(|n| {
            ["word/document.xml", "content.xml"].contains(&n.as_str()) || slide(n).is_some()
        })
        .collect();
    parts.sort_by_key(|name| slide(name));
    let mut text = String::new();
    for part in parts {
        // A small file can unpack to an enormous one.
        let mut marked = Vec::new();
        file.by_name(&part)?
            .take(LARGEST)
            .read_to_end(&mut marked)?;
        without_marks(&String::from_utf8_lossy(&marked), &mut text);
        text.push('\n');
        if text.len() > MOST_CHARS {
            break;
        }
    }
    Ok(text)
}

fn without_marks(marked: &str, text: &mut String) {
    for piece in marked.split('<').skip(1) {
        let (mark, words) = piece.split_once('>').unwrap_or((piece, ""));
        let mark = mark.trim_end_matches('/');
        let name = mark.split_whitespace().next().unwrap_or_default();
        match name {
            "/w:p" | "/a:p" | "/text:p" | "/text:h" | "w:br" | "a:br" | "text:line-break" => {
                text.push('\n');
            }
            "w:tab" | "text:tab" | "/w:tc" | "/a:tc" | "/table:table-cell" => text.push('\t'),
            "text:s" => text.push(' '),
            _ => {}
        }
        // Between marks that hold no text there are only line breaks.
        if words.contains(|c: char| c != '\n' && c != '\r') {
            let words = words.replace("&lt;", "<").replace("&gt;", ">");
            let words = words.replace("&quot;", "\"").replace("&apos;", "'");
            text.push_str(&words.replace("&amp;", "&"));
        }
    }
}

/// With the readers that Windows uses for its own search.
fn document(path: &Path) -> Result<String> {
    let path = path.to_path_buf();
    // They want a thread of their own.
    std::thread::spawn(move || {
        let _com = Com::start();
        // Windows' long form with "\\?\" confuses some of them.
        let name = path.to_string_lossy().replacen("\\\\?\\", "", 1);
        let mut text = String::new();
        // SAFETY: the reader is released before `_com`, and every buffer
        // outlives the call that fills it.
        unsafe {
            let reader = match reader_from_stream(&path, &name) {
                Ok(reader) => reader,
                Err(_) => {
                    let mut raw = std::ptr::null_mut();
                    LoadIFilter(&HSTRING::from(&name), None, &mut raw)?;
                    IFilter::from_raw(raw)
                }
            };
            let flags = IFILTER_INIT_CANON_PARAGRAPHS.0 | IFILTER_INIT_CANON_SPACES.0;
            let mut more = 0;
            let started = reader.Init(flags as u32, &[], &mut more);
            ensure!(started >= 0, "the file is not readable ({started:#x})");
            let mut chunk = STAT_CHUNK::default();
            while text.len() < MOST_CHARS && reader.GetChunk(&mut chunk) >= 0 {
                if chunk.flags.0 & CHUNK_TEXT.0 == 0 {
                    continue;
                }
                if !text.is_empty() && chunk.breakType.0 != 0 {
                    text.push('\n');
                }
                let mut buffer = [0u16; 4096];
                loop {
                    let mut length = buffer.len() as u32 - 1;
                    if reader.GetText(&mut length, PWSTR(buffer.as_mut_ptr())) < 0 {
                        break;
                    }
                    let length = (length as usize).min(buffer.len());
                    let part = String::from_utf16_lossy(&buffer[..length]);
                    text.push_str(part.trim_end_matches('\0'));
                    if length == 0 || text.len() > MOST_CHARS {
                        break;
                    }
                }
            }
        }
        Ok(text)
    })
    .join()
    .unwrap_or_else(|_| bail!("the file is not readable"))
}

/// Newer readers, such as the one for PDF, no longer open files by name.
unsafe fn reader_from_stream(path: &Path, name: &str) -> Result<IFilter> {
    let look_up = |key: String| -> Result<GUID> {
        let mut text = [0u16; 64];
        let mut size = size_of_val(&text) as u32;
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            &HSTRING::from(key),
            None,
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()?;
        Ok(CLSIDFromString(PCWSTR(text.as_ptr()))?)
    };
    let handler = look_up(format!(r".{}\PersistentHandler", ending(path)))?;
    let reader = look_up(format!(
        r"CLSID\{{{handler:?}}}\PersistentAddinsRegistered\{{{:?}}}",
        IFilter::IID
    ))?;
    let reader: IUnknown = CoCreateInstance(&reader, None, CLSCTX_INPROC_SERVER)?;
    let read_only = STGM_READ | STGM_SHARE_DENY_NONE;
    let stream = SHCreateStreamOnFileEx(&HSTRING::from(name), read_only.0, 0, false, None)?;
    if let Ok(open) = reader.cast::<IInitializeWithStream>() {
        open.Initialize(&stream, STGM_READ.0)?;
    } else {
        reader.cast::<IPersistStream>()?.Load(&stream)?;
    }
    Ok(reader.cast()?)
}

/// Lines in files that contain all the words, and files named like that. Text
/// files come first, because documents take longer to read.
pub fn search(places: &[Place], wanted: &str, limit: usize, time: Duration) -> Vec<String> {
    let wanted = words(wanted);
    if wanted.is_empty() {
        return Vec::new();
    }
    let started = Instant::now();
    let (mut names, mut lines, mut documents) = (Vec::new(), Vec::new(), Vec::new());
    let mut queue: VecDeque<(String, PathBuf)> = places
        .iter()
        .map(|p| (p.name.clone(), p.path.clone()))
        .collect();
    while let Some((shown, folder)) = queue.pop_front() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            if started.elapsed() > time || lines.len() >= limit {
                break;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() || name.starts_with(['.', '$', '~']) {
                continue;
            }
            let shown = format!("{shown}/{name}");
            let lower = name.to_lowercase();
            if names.len() < limit && wanted.iter().all(|w| lower.contains(w.as_str())) {
                names.push(shown.clone());
            }
            if kind.is_dir() {
                if !files::is_generated(&lower) {
                    queue.push_back((shown, entry.path()));
                }
                continue;
            }
            let path = entry.path();
            let known = ending(&path);
            let plain = NOTES.contains(&known.as_str()) || CODE.contains(&known.as_str());
            let small = entry.metadata().is_ok_and(|m| m.len() <= LARGEST_TEXT);
            if DOCUMENTS.contains(&known.as_str())
                && entry.metadata().is_ok_and(|m| m.len() <= LARGEST_SEARCHED)
            {
                documents.push((shown, path));
                continue;
            }
            if !plain || !small {
                continue;
            }
            let text = std::fs::read(&path).ok().and_then(|b| plain_text(&b));
            for (i, line) in text.unwrap_or_default().lines().enumerate() {
                let lower = line.to_lowercase();
                if wanted.iter().all(|w| lower.contains(w.as_str())) {
                    let line: String = line.trim().chars().take(160).collect();
                    lines.push(format!("{shown}, line {}: {line}", i + 1));
                    if lines.len() >= limit {
                        break;
                    }
                }
            }
        }
    }
    for (shown, path) in documents {
        if started.elapsed() > time || lines.len() >= limit {
            break;
        }
        // One broken document must not end the search.
        let text = text_of(&path).unwrap_or_default();
        let fits = |line: &&str| {
            let lower = line.to_lowercase();
            wanted.iter().all(|w| lower.contains(w.as_str()))
        };
        for line in text.lines().filter(fits).take(3) {
            lines.push(format!("{shown}: {}", around(line, &wanted[0])));
        }
    }
    lines.truncate(limit);
    names.extend(lines);
    names.truncate(limit);
    names
}

/// A paragraph can be long, so this keeps only what is around the word.
fn around(line: &str, word: &str) -> String {
    let line = line.trim();
    let at = line.to_lowercase().find(word).unwrap_or_default();
    // Capitals can have another length, so this is only about there.
    let skip = line.char_indices().take_while(|(i, _)| *i < at).count();
    line.chars()
        .skip(skip.saturating_sub(60))
        .take(160)
        .collect()
}

/// A change that has been checked and only waits for the user's approval.
#[derive(Debug)]
pub struct Change {
    pub path: PathBuf,
    /// What is in the file now, if that is plain text, and what will be.
    pub before: String,
    pub text: String,
    pub replaces: bool,
    /// Programs read this kind of file.
    pub code: bool,
}

impl Change {
    /// Writes the file. What it replaces is kept in `old`, and the path of that
    /// copy is returned.
    pub fn make(&self, old: &Path) -> Result<Option<PathBuf>> {
        replace(&self.path, self.text.as_bytes(), old)
    }
}

/// Writes a file. What it replaces is kept in `old`, and the path of that copy is
/// returned.
pub fn replace(path: &Path, bytes: &[u8], old: &Path) -> Result<Option<PathBuf>> {
    let kept = match path.exists() {
        true => Some(keep(path, old)?),
        false => None,
    };
    put(path, bytes)?;
    Ok(kept)
}

/// The real path of a file in one of the places. The file itself may be missing.
pub fn at(places: &[Place], wanted: &str) -> Result<PathBuf> {
    let path = find(places, wanted)?;
    ensure!(!path.is_dir(), "this is a folder");
    Ok(path)
}

fn keep(path: &Path, old: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(old)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.as_millis());
    // Two changes can happen in the same moment.
    let mut names = (now..).map(|n| old.join(format!("{n} {name}")));
    let kept = names.find(|p| !p.exists()).context("no name is free")?;
    std::fs::copy(path, &kept).context("the old version could not be kept")?;
    Ok(kept)
}

fn put(path: &Path, bytes: &[u8]) -> Result<()> {
    // A full disk must not leave half a file behind.
    let unfinished = path.with_extension("eden-unfinished");
    std::fs::write(&unfinished, bytes)
        .and_then(|()| std::fs::rename(&unfinished, path))
        .inspect_err(|_| drop(std::fs::remove_file(&unfinished)))
        .context("the file could not be written")
}

/// Tells whether a file is still as Eden has left it.
pub fn mark(bytes: &[u8]) -> String {
    let mix = |hash: u64, byte: &u8| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325, mix);
    format!("{}-{hash:016x}", bytes.len())
}

/// Brings back what was in a file before Eden changed it. `before` is the copy
/// from then, or `None` if the file was new. What is there now is kept in `old`.
pub fn undo(
    places: &[Place],
    path: &Path,
    before: Option<&Path>,
    marked: &str,
    old: &Path,
) -> Result<()> {
    let real = path
        .canonicalize()
        .context("the file is not there any more")?;
    let mut roots = places.iter().filter_map(|p| p.path.canonicalize().ok());
    ensure!(
        roots.any(|root| real.starts_with(root)),
        "its folder is no longer added"
    );
    ensure!(
        mark(&std::fs::read(&real)?) == marked,
        "the file was changed again since then"
    );
    let bytes = match before {
        Some(before) => Some(std::fs::read(before).context("the old version is gone")?),
        None => None,
    };
    keep(&real, old)?;
    match bytes {
        Some(bytes) => put(&real, &bytes),
        None => std::fs::remove_file(&real).context("the file could not be removed"),
    }
}

/// Files that Eden can read whose path contains all the words, nearest first.
pub fn names(places: &[Place], wanted: &str, limit: usize, time: Duration) -> Vec<String> {
    let wanted = words(wanted);
    let started = Instant::now();
    let mut found = Vec::new();
    let mut queue: VecDeque<(String, PathBuf)> = places
        .iter()
        .map(|p| (p.name.clone(), p.path.clone()))
        .collect();
    while let Some((shown, folder)) = queue.pop_front() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            if started.elapsed() > time || found.len() >= limit {
                return found;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() || name.starts_with(['.', '$', '~']) {
                continue;
            }
            let shown = format!("{shown}/{name}");
            let lower = shown.to_lowercase();
            if kind.is_dir() {
                if !files::is_generated(&name.to_lowercase()) {
                    queue.push_back((shown, entry.path()));
                }
                continue;
            }
            let known = ending(&entry.path());
            let readable = NOTES.contains(&known.as_str())
                || CODE.contains(&known.as_str())
                || DOCUMENTS.contains(&known.as_str());
            if readable && wanted.iter().all(|w| lower.contains(w.as_str())) {
                found.push(shown);
            }
        }
    }
    found
}

/// A new file, or a new text for an old one.
pub fn write(places: &[Place], wanted: &str, text: &str) -> Result<Change> {
    let path = find(places, wanted)?;
    ensure!(!path.is_dir(), "this is a folder");
    let known = ending(&path);
    let code = CODE.contains(&known.as_str());
    ensure!(
        code || NOTES.contains(&known.as_str()),
        "I can only write plain text files, such as .txt, .md or .csv"
    );
    let now = std::fs::read(&path).ok().and_then(|b| plain_text(&b));
    Ok(Change {
        replaces: path.exists(),
        before: now.unwrap_or_default(),
        path,
        text: text.to_owned(),
        code,
    })
}

/// Replaces one passage that is in the file exactly once.
pub fn edit(places: &[Place], wanted: &str, before: &str, after: &str) -> Result<Change> {
    let path = find(places, wanted)?;
    ensure!(path.is_file(), "there is no such file");
    let old = plain_text(&std::fs::read(&path)?).context("the file is not plain text")?;
    let windows = old.contains("\r\n");
    let same = |text: &str| {
        let text = text.replace("\r\n", "\n");
        if windows {
            text.replace('\n', "\r\n")
        } else {
            text
        }
    };
    let (before, after) = (same(before), same(after));
    ensure!(!before.is_empty(), "the text to replace is missing");
    match old.matches(&before).count() {
        0 => bail!("the text to replace is not in the file exactly like that"),
        1 => {}
        n => bail!("the text to replace is there {n} times, so give more of it"),
    }
    write(places, wanted, &old.replacen(&before, &after, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> (Self, Vec<Place>) {
            let root = std::env::temp_dir().join(format!("eden-{name}-{}", std::process::id()));
            std::fs::create_dir_all(root.join("Uni/notes")).unwrap();
            std::fs::write(root.join("outside.txt"), "secret").unwrap();
            std::fs::write(root.join("Uni/notes/a.md"), "One\r\nTwo cats\r\n").unwrap();
            let place = Place {
                name: "Uni".into(),
                path: root.join("Uni"),
            };
            (Self(root), vec![place])
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reads_the_text_of_a_word_file() {
        let mut text = String::new();
        let marked = "<?xml version=\"1.0\"?>\n<w:p><w:pPr/><w:r><w:t>One &amp;amp; </w:t></w:r>\
            <w:r><w:t xml:space=\"preserve\">two</w:t><w:tab/><w:t>3 &lt; 4</w:t></w:r></w:p>\
            <w:p><w:t>Next</w:t></w:p>";
        without_marks(marked, &mut text);
        assert_eq!(text, "One &amp; two\t3 < 4\nNext\n");
    }

    #[test]
    fn stays_inside_the_folder() {
        let (root, places) = Folder::new("inside");
        assert!(read(&places, "Uni/notes/a.md").unwrap().contains("cats"));
        assert!(read(&places, "Uni\\notes\\a.md").is_ok());
        std::fs::write(root.0.join("Uni/.env"), "KEY=1").unwrap();
        std::fs::write(root.0.join("Uni/server.pem"), "KEY").unwrap();
        let whole = root.0.join("outside.txt").to_string_lossy().into_owned();
        for bad in [
            "Uni/../outside.txt",
            "Uni/notes/../../outside.txt",
            "../outside.txt",
            "outside.txt",
            "Unimportant/a.md",
            "Uni/.env",
            "Uni/server.pem",
            "Uni/notes/a.md:stream",
            whole.as_str(),
        ] {
            assert!(read(&places, bad).is_err(), "{bad}");
            assert!(write(&places, bad, "x").is_err(), "{bad}");
        }
        // Windows lets everybody make this kind of link.
        let link = root.0.join("Uni").join("link");
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&link, &root.0])
            .output()
            .unwrap();
        assert!(made.status.success());
        assert!(read(&places, "Uni/link/outside.txt").is_err());
        std::fs::remove_dir(link).unwrap();
    }

    #[test]
    fn a_change_can_be_undone_while_nobody_else_has_touched_the_file() {
        let (root, places) = Folder::new("undo");
        let old = root.0.join("old");
        let change = edit(&places, "Uni/notes/a.md", "Two cats", "Two dogs").unwrap();
        let before = change.make(&old).unwrap();
        let marked = mark(change.text.as_bytes());
        let back = |marked: &str| undo(&places, &change.path, before.as_deref(), marked, &old);
        assert!(back("other").is_err());
        assert!(undo(&[], &change.path, before.as_deref(), &marked, &old).is_err());
        back(&marked).unwrap();
        let now = || std::fs::read_to_string(&change.path).unwrap();
        assert_eq!(now(), "One\r\nTwo cats\r\n");
        // A new file goes away again, but a copy of it stays.
        let new = write(&places, "Uni/new.md", "Hi").unwrap();
        assert_eq!(new.make(&old).unwrap(), None);
        undo(&places, &new.path, None, &mark(b"Hi"), &old).unwrap();
        assert!(!new.path.exists());
        assert_eq!(std::fs::read_dir(&old).unwrap().count(), 3);
    }

    #[test]
    fn finds_files_by_their_names() {
        let (root, places) = Folder::new("names");
        std::fs::write(root.0.join("Uni/photo.jpg"), "x").unwrap();
        std::fs::write(root.0.join("Uni/.hidden.md"), "x").unwrap();
        std::fs::write(root.0.join("Uni/b.md"), "x").unwrap();
        let find = |words: &str| names(&places, words, 9, Duration::from_secs(5));
        assert_eq!(find(""), ["Uni/b.md", "Uni/notes/a.md"]);
        assert_eq!(find("NOTES a"), ["Uni/notes/a.md"]);
        assert!(find("photo").is_empty() && find("hidden").is_empty());
    }

    #[test]
    fn changes_keep_the_old_version() {
        let (root, places) = Folder::new("change");
        let old = root.0.join("old");
        let change = edit(&places, "Uni/notes/a.md", "One\nTwo", "Three").unwrap();
        assert!(change.replaces && !change.code);
        change.make(&old).unwrap();
        assert_eq!(read(&places, "Uni/notes/a.md").unwrap(), "Three cats\r\n");
        let kept = std::fs::read_dir(&old).unwrap().next().unwrap().unwrap();
        assert_eq!(std::fs::read(kept.path()).unwrap(), b"One\r\nTwo cats\r\n");
        assert!(edit(&places, "Uni/notes/a.md", "dog", "x").is_err());

        let change = write(&places, "Uni/new.py", "print(1)").unwrap();
        assert!(!change.replaces && change.code);
        change.make(&old).unwrap();
        assert_eq!(read(&places, "Uni/new.py").unwrap(), "print(1)");
        for bad in ["Uni/a.exe", "Uni/a.bat", "Uni/a.ps1", "Uni/a.docx", "Uni/a"] {
            assert!(write(&places, bad, "x").is_err(), "{bad}");
        }
    }

    #[test]
    fn lists_and_searches() {
        let (_root, places) = Folder::new("list");
        assert_eq!(list(&places, "Uni", 9).unwrap(), ["notes/"]);
        assert_eq!(list(&places, "Uni/notes", 9).unwrap(), ["a.md (15 bytes)"]);
        let time = Duration::from_secs(5);
        let found = search(&places, "cats", 9, time);
        assert_eq!(found, ["Uni/notes/a.md, line 2: Two cats"]);
        assert_eq!(search(&places, "notes", 9, time), ["Uni/notes"]);
        let long = format!("{}a lonely Whale{}", "x ".repeat(200), " y".repeat(200));
        let shown = around(&long, "whale");
        assert!(shown.contains("lonely Whale") && shown.chars().count() == 160);
    }

    #[test]
    fn wide_folders_are_refused() {
        let home = std::env::var("USERPROFILE").unwrap();
        for bad in ["C:\\", "C:\\Windows", "C:\\Program Files", home.as_str()] {
            assert!(may_be_added(Path::new(bad)).is_err(), "{bad}");
        }
        for own in files::own_folders().iter().filter(|f| f.is_dir()) {
            assert!(may_be_added(own).is_ok(), "{}", own.display());
        }
    }

    /// `EDEN_DOCUMENT` names a Word or PDF file.
    #[test]
    #[ignore]
    fn reads_a_document() {
        let path = PathBuf::from(std::env::var("EDEN_DOCUMENT").unwrap());
        let text = text_of(&path).unwrap();
        println!(
            "{} chars: {}",
            text.len(),
            text.chars().take(300).collect::<String>()
        );
        assert!(text.contains("Eden reads this"));
    }
}
