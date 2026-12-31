//! The text of an Excel file, with one line for each row.

use anyhow::{ensure, Result};
use std::io::{Read, Seek};
use zip::ZipArchive;

/// More than this is not worth sending to a language model.
const COLUMNS: usize = 200;

/// `limit` is for each part that is unpacked, and for the text.
pub fn read(file: impl Read + Seek, limit: usize) -> Result<String> {
    let mut file = ZipArchive::new(file)?;
    let mut part = |name: &str| -> Option<String> {
        let mut bytes = Vec::new();
        let part = file.by_name(name).ok()?;
        part.take(40 << 20).read_to_end(&mut bytes).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    let book = part("xl/workbook.xml").unwrap_or_default();
    let links = part("xl/_rels/workbook.xml.rels").unwrap_or_default();
    let words: Vec<String> = part("xl/sharedStrings.xml")
        .map(|xml| between(&xml, "si").map(words).collect())
        .unwrap_or_default();
    let dates = dates(&part("xl/styles.xml").unwrap_or_default());
    let mut text = String::new();
    for sheet in marks(&book, "sheet") {
        let name = plain(value(sheet, "name").unwrap_or_default());
        let id = value(sheet, "r:id").unwrap_or_default();
        let link = marks(&links, "Relationship").find(|l| value(l, "Id") == Some(id));
        let Some(target) = link.and_then(|l| value(l, "Target")) else {
            continue;
        };
        let path = match target.strip_prefix('/') {
            Some(whole) => whole.to_owned(),
            None => format!("xl/{target}"),
        };
        let Some(xml) = part(&path) else { continue };
        text += &format!("Sheet \"{name}\"\n");
        for row in between(&xml, "row") {
            let line = cells(row, &words, &dates);
            if !line.is_empty() {
                text += &line;
                text.push('\n');
            }
            if text.len() > limit {
                return Ok(text);
            }
        }
        text.push('\n');
    }
    ensure!(!text.is_empty(), "the file has no sheets");
    Ok(text)
}

/// One row, with the cells in their columns.
fn cells(row: &str, words: &[String], dates: &[bool]) -> String {
    let mut line: Vec<String> = Vec::new();
    for (mark, inside) in elements(row, "c") {
        let column = value(mark, "r").map_or(line.len(), column);
        if column >= COLUMNS {
            break;
        }
        let number = || between(inside, "v").next().unwrap_or_default();
        let shown = match value(mark, "t").unwrap_or("n") {
            "s" => number()
                .parse::<usize>()
                .ok()
                .and_then(|n| words.get(n).cloned())
                .unwrap_or_default(),
            "inlineStr" => self::words(inside),
            "b" => if number() == "1" { "TRUE" } else { "FALSE" }.to_owned(),
            "n" => {
                let style = value(mark, "s").and_then(|s| s.parse::<usize>().ok());
                let is_date = style.and_then(|s| dates.get(s)).is_some_and(|d| *d);
                let day = number().parse::<f64>().ok().filter(|_| is_date);
                day.and_then(date).unwrap_or_else(|| short(number()))
            }
            _ => plain(number()),
        };
        if line.len() <= column {
            line.resize(column + 1, String::new());
        }
        line[column] = shown.replace(['\n', '\t'], " ");
    }
    line.join("\t").trim_end().to_owned()
}

/// "BC12" is column 54, counted from 0.
fn column(cell: &str) -> usize {
    let letters = cell.bytes().take_while(u8::is_ascii_uppercase).take(3);
    let number = letters.fold(0, |n, c| n * 26 + usize::from(c - b'A') + 1);
    number.saturating_sub(1)
}

/// Excel writes 0.1 + 0.2 as 0.30000000000000004.
fn short(number: &str) -> String {
    match number.parse::<f64>() {
        Ok(n) if number.len() > 15 => ((n * 1e9).round() / 1e9).to_string(),
        _ => number.to_owned(),
    }
}

/// Which cell styles show a number as a date.
fn dates(styles: &str) -> Vec<bool> {
    let own: Vec<&str> = marks(styles, "numFmt")
        .filter(|f| {
            let code = value(f, "formatCode").unwrap_or_default();
            let code = plain(code).to_lowercase();
            // Colours and words are in brackets and quotation marks.
            let (mut hidden, mut found) = (false, false);
            for c in code.chars() {
                match c {
                    '[' | ']' | '"' => hidden = c == '[' || (c == '"' && !hidden),
                    'y' | 'd' | 'h' => found |= !hidden,
                    _ => {}
                }
            }
            found
        })
        .filter_map(|f| value(f, "numFmtId"))
        .collect();
    let formats = between(styles, "cellXfs").next().unwrap_or_default();
    marks(formats, "xf")
        .map(|xf| {
            let id = value(xf, "numFmtId").unwrap_or_default();
            let known = id
                .parse()
                .is_ok_and(|n: u32| matches!(n, 14..=22 | 45..=47));
            known || own.contains(&id)
        })
        .collect()
}

/// Excel counts days, and 25569 is the first one of 1970.
fn date(day: f64) -> Option<String> {
    if !(1.0..2_958_466.0).contains(&day) {
        return None;
    }
    let minutes = (day * 1440.0).round() as i64;
    let (days, minute) = (minutes / 1440 - 25_569, minutes % 1440);
    // After "chrono-compatible low-level date algorithms" by Howard Hinnant.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let mut text = format!("{year}-{month:02}-{:02}", doy - (153 * mp + 2) / 5 + 1);
    if minute != 0 {
        text += &format!(" {:02}:{:02}", minute / 60, minute % 60);
    }
    Some(text)
}

/// All the words in a piece, without the marks and without reading aids.
fn words(piece: &str) -> String {
    let mut text = String::new();
    let mut aid = false;
    for (mark, inside) in piece.split('<').skip(1).filter_map(|p| p.split_once('>')) {
        match mark.split_whitespace().next().unwrap_or_default() {
            "rPh" => aid = true,
            "/rPh" => aid = false,
            "t" if !aid && !mark.ends_with('/') => text += &plain(inside),
            _ => {}
        }
    }
    text
}

/// Every element with this name: its mark, and what is inside.
fn elements<'a>(xml: &'a str, name: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
    let end = format!("</{name}>");
    let mut rest = xml;
    std::iter::from_fn(move || loop {
        let start = rest.find('<')?;
        rest = &rest[start + 1..];
        let (mark, after) = rest.split_once('>')?;
        rest = after;
        if mark.split([' ', '\n', '\r', '\t', '/']).next() != Some(name) {
            continue;
        }
        if mark.ends_with('/') {
            return Some((mark, ""));
        }
        let (inside, after) = after.split_once(end.as_str()).unwrap_or((after, ""));
        rest = after;
        return Some((mark, inside));
    })
}

fn between<'a>(xml: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
    elements(xml, name).map(|(_, inside)| inside)
}

fn marks<'a>(xml: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
    xml.split('<').skip(1).filter_map(move |piece| {
        let mark = piece.split('>').next()?;
        (mark.split([' ', '\n', '\r', '\t', '/']).next() == Some(name)).then_some(mark)
    })
}

/// The value of something like `name="…"` in a mark.
fn value<'a>(mark: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = mark;
    loop {
        let (before, after) = rest.split_once('=')?;
        let quote = after.chars().next()?;
        let (value, next) = after[1..].split_once(quote)?;
        if before.split_whitespace().last() == Some(name) {
            return Some(value);
        }
        rest = next;
    }
}

fn plain(text: &str) -> String {
    let text = text.replace("&lt;", "<").replace("&gt;", ">");
    let text = text.replace("&quot;", "\"").replace("&apos;", "'");
    text.replace("&#10;", "\n").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;

    #[test]
    fn reads_sheets_with_words_numbers_and_dates() {
        let parts = [
            (
                "xl/workbook.xml",
                r#"<workbook><sheets><sheet name="Rent &amp; food" sheetId="1" r:id="rId7"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationships><Relationship Id="rId7" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/sharedStrings.xml",
                r#"<sst><si><t>What</t></si><si><r><t xml:space="preserve">Big </t></r><r><t>flat</t></r><rPh><t>no</t></rPh></si></sst>"#,
            ),
            (
                "xl/styles.xml",
                r##"<styleSheet><numFmts><numFmt numFmtId="164" formatCode="yyyy\-mm"/><numFmt numFmtId="165" formatCode="[Red]#,##0"/></numFmts><cellXfs><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="164"/><xf numFmtId="165"/></cellXfs></styleSheet>"##,
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<worksheet><cols><col min="1"/></cols><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="inlineStr"><is><t>Cost</t></is></c></row><row r="2"/><row r="3"><c r="A3" t="s"><v>1</v></c><c r="B3" s="1"><v>46387</v></c><c r="C3" s="3"><v>0.30000000000000004</v></c><c r="D3" s="2"><v>46387.5</v></c><c r="E3" t="str"><f>A1</f><v>x</v></c><c r="F3" s="1"/></row></sheetData></worksheet>"#,
            ),
        ];
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in parts {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        let file = zip.finish().unwrap();
        assert_eq!(
            read(file, 10_000).unwrap(),
            "Sheet \"Rent & food\"\nWhat\t\tCost\nBig flat\t2026-12-31\t0.3\t2026-12-31 12:00\tx\n\n"
        );
        assert_eq!((column("A1"), column("Z9"), column("BC12")), (0, 25, 54));
    }
}
