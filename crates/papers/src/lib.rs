//! Makes Word, Excel, PowerPoint and PDF files out of Markdown, which every
//! language model writes well. Needs no other program.

mod excel;
mod pdf;
mod slides;
mod text;
mod word;

use anyhow::{bail, Result};
use std::io::{Cursor, Write};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Word,
    Excel,
    Slides,
    Pdf,
}

impl Kind {
    /// By the ending of the file's name.
    pub fn of(name: &str) -> Option<Self> {
        let (_, ending) = name.rsplit_once('.')?;
        Some(match ending.to_lowercase().as_str() {
            "docx" => Self::Word,
            "xlsx" => Self::Excel,
            "pptx" => Self::Slides,
            "pdf" => Self::Pdf,
            _ => return None,
        })
    }
}

/// What a file is made of.
pub enum Paper {
    /// The whole file.
    Ready(Vec<u8>),
    /// A web page that still has to be printed.
    Print(String),
}

/// `title` is used where the text has none of its own.
pub fn make(kind: Kind, title: &str, markdown: &str) -> Result<Paper> {
    let blocks = text::read(markdown);
    if blocks.is_empty() {
        bail!("there is no text for it");
    }
    Ok(match kind {
        Kind::Word => Paper::Ready(word::make(title, &blocks)?),
        Kind::Excel => Paper::Ready(excel::make(title, &blocks)?),
        Kind::Slides => Paper::Ready(slides::make(title, &blocks)?),
        Kind::Pdf => Paper::Print(pdf::page(title, &blocks)),
    })
}

const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// All three Office formats are ZIP files with XML inside.
fn pack(parts: &[(String, String)]) -> Result<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let how = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, xml) in parts {
        zip.start_file(name.as_str(), how)?;
        zip.write_all(XML.as_bytes())?;
        zip.write_all(xml.as_bytes())?;
    }
    Ok(zip.finish()?.into_inner())
}

/// Text that is safe inside XML and HTML.
fn safe(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\n' | '\t' => out.push(c),
            // XML does not allow these, not even escaped.
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

/// Arabic, Hebrew and the like: the first letter that has a direction decides.
fn from_right(text: &str) -> bool {
    let right = |c: char| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}');
    text.chars().find(|c| c.is_alphabetic()).is_some_and(right)
}

const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// The list of what belongs together: number, kind and target of each part.
fn relations(all: &[(&str, &str)]) -> String {
    let mut xml = String::from(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for (n, (kind, target)) in all.iter().enumerate() {
        // Links lead out of the file.
        let mode = match *kind {
            "hyperlink" => " TargetMode=\"External\"",
            _ => "",
        };
        let kind = match *kind {
            "core" => "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties".into(),
            kind => format!("{RELATIONS}/{kind}"),
        };
        xml += &format!(
            "<Relationship Id=\"rId{}\" Type=\"{kind}\" Target=\"{}\"{mode}/>",
            n + 1,
            safe(target)
        );
    }
    xml + "</Relationships>"
}

fn content_types(all: &[(String, &str)]) -> String {
    let mut xml = String::from(
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>",
    );
    for (part, kind) in all {
        xml += &format!("<Override PartName=\"/{part}\" ContentType=\"application/vnd.openxmlformats-officedocument.{kind}+xml\"/>");
    }
    xml + "</Types>"
}

/// The title that Windows and the programs show.
fn core(title: &str) -> String {
    format!(
        "<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title></cp:coreProperties>",
        safe(title)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    pub const SAMPLE: &str = "# Cells\n\nThe **smallest** unit of *life*, see [NASA](https://nasa.gov/a?b=1&c=2).\n\n\
## What they do\n\n- Grow\n  - slowly\n- Divide & <rest>\n\n1. One\n2. Two\n\n\
| Kind | Size | Share |\n|---|---|---|\n| Plant | 50 | 20% |\n| Animal | 1,250.5 | =B2/2 |\n\n\
> Quoted\n\n```\nlet a = 1;\n```\n\n## \u{627}\u{644}\u{62e}\u{644}\u{64a}\u{629}\n\n\u{647}\u{630}\u{627} \u{646}\u{635}";

    /// Every part of the file, and that its tags fit together.
    pub fn parts(bytes: &[u8]) -> Vec<(String, String)> {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        (0..zip.len())
            .map(|n| {
                let mut file = zip.by_index(n).unwrap();
                let mut xml = String::new();
                file.read_to_string(&mut xml).unwrap();
                closed(&xml);
                (file.name().unwrap().into_owned(), xml)
            })
            .collect()
    }

    fn closed(xml: &str) {
        let mut open = Vec::new();
        for tag in xml.split('<').skip(1) {
            let (tag, _) = tag.split_once('>').expect("an open bracket");
            let name = tag.split([' ', '/']).next().unwrap();
            if let Some(name) = tag.strip_prefix('/') {
                assert_eq!(open.pop(), Some(name), "in {xml}");
            } else if !tag.ends_with('/') && !tag.starts_with('?') {
                open.push(name);
            }
        }
        assert!(open.is_empty(), "{open:?}");
    }

    #[test]
    fn every_kind_is_made() {
        for name in ["a.docx", "a.xlsx", "a.pptx"] {
            let Paper::Ready(file) = make(Kind::of(name).unwrap(), "Cells", SAMPLE).unwrap() else {
                panic!("{name}");
            };
            let parts = parts(&file);
            // Whatever is named somewhere has to be there.
            let types = &parts
                .iter()
                .find(|(n, _)| n == "[Content_Types].xml")
                .unwrap()
                .1;
            for part in types.split("PartName=\"/").skip(1) {
                let (part, _) = part.split_once('"').unwrap();
                assert!(parts.iter().any(|(n, _)| n == part), "{part} in {name}");
            }
            // To look at it in the real programs.
            if let Some(folder) = std::env::var_os("EDEN_SHOW") {
                std::fs::write(std::path::Path::new(&folder).join(name), &file).unwrap();
            }
        }
        let Paper::Print(page) = make(Kind::Pdf, "Cells", SAMPLE).unwrap() else {
            panic!()
        };
        if let Some(folder) = std::env::var_os("EDEN_SHOW") {
            std::fs::write(std::path::Path::new(&folder).join("a.html"), &page).unwrap();
        }
        assert!(
            page.contains("<strong>smallest</strong>")
                && page.contains("Divide &amp; &lt;rest&gt;")
        );
        assert!(make(Kind::Word, "Nothing", " \n").is_err());
        assert!(Kind::of("a.exe").is_none() && Kind::of("docx").is_none());
    }
}
