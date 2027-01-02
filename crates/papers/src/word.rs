//! Word documents.

use crate::text::{plain, Block, Line, Run};
use crate::{content_types, core, from_right, pack, relations, safe, RELATIONS};
use anyhow::Result;

const MAIN: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const GOLD: &str = "F9C106";

struct Body {
    xml: String,
    /// The addresses of the links.
    links: Vec<String>,
    /// How many lists with numbers there are.
    lists: usize,
}

pub fn make(title: &str, blocks: &[Block]) -> Result<Vec<u8>> {
    let mut body = Body {
        xml: String::new(),
        links: Vec::new(),
        lists: 0,
    };
    // The first heading is the title of the document.
    let mut first = true;
    let mut counting = false;
    for block in blocks {
        let goes_on = matches!(block, Block::Item(..));
        match block {
            Block::Heading(1, line) if first => body.line("Title", "", line),
            Block::Heading(level, line) => {
                body.line(&format!("Heading{}", level.clamp(&1, &3)), "", line)
            }
            Block::Text(line) => body.line("", "", line),
            Block::Quote(line) => body.line("Quote", "", line),
            Block::Item(depth, number, line) => {
                if number.is_some() && !counting {
                    body.lists += 1;
                }
                let list = if number.is_some() { body.lists + 1 } else { 1 };
                let how = format!(
                    "<w:numPr><w:ilvl w:val=\"{depth}\"/><w:numId w:val=\"{list}\"/></w:numPr>"
                );
                body.line("ListParagraph", &how, line);
            }
            Block::Code(text) => {
                for row in text.lines() {
                    let run = Run {
                        text: row.into(),
                        ..Run::default()
                    };
                    body.line("Code", "", &[run]);
                }
            }
            Block::Table(rows) => body.table(rows),
            Block::Rule => {
                body.xml += "<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"BFBFBF\"/></w:pBdr></w:pPr></w:p>";
            }
        }
        first = false;
        counting = match block {
            Block::Item(0, number, _) => number.is_some(),
            _ => goes_on && counting,
        };
    }
    let document = format!(
        "<w:document xmlns:w=\"{MAIN}\" xmlns:r=\"{RELATIONS}\"><w:body>{}<w:sectPr>\
<w:footerReference w:type=\"default\" r:id=\"rId3\"/><w:pgSz w:w=\"11906\" w:h=\"16838\"/>\
<w:pgMar w:top=\"1304\" w:right=\"1304\" w:bottom=\"1304\" w:left=\"1304\" w:header=\"680\" w:footer=\"600\" w:gutter=\"0\"/>\
</w:sectPr></w:body></w:document>",
        body.xml
    );
    let footer = format!(
        "<w:ftr xmlns:w=\"{MAIN}\"><w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr>\
<w:r><w:rPr><w:color w:val=\"7F7F7F\"/><w:sz w:val=\"18\"/></w:rPr><w:fldChar w:fldCharType=\"begin\"/></w:r>\
<w:r><w:rPr><w:color w:val=\"7F7F7F\"/><w:sz w:val=\"18\"/></w:rPr><w:instrText xml:space=\"preserve\"> PAGE </w:instrText></w:r>\
<w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:rPr><w:color w:val=\"7F7F7F\"/><w:sz w:val=\"18\"/></w:rPr><w:t>1</w:t></w:r>\
<w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p></w:ftr>"
    );
    let mut related = vec![
        ("styles", "styles.xml"),
        ("numbering", "numbering.xml"),
        ("footer", "footer1.xml"),
        ("settings", "settings.xml"),
    ];
    related.extend(body.links.iter().map(|url| ("hyperlink", url.as_str())));
    let title = blocks
        .iter()
        .find_map(|b| match b {
            Block::Heading(1, line) => Some(plain(line)),
            _ => None,
        })
        .unwrap_or(title.into());
    let part = |name: &str, xml: String| (name.to_owned(), xml);
    let kind = |name: &str, kind| (format!("word/{name}.xml"), kind);
    pack(&[
        part(
            "[Content_Types].xml",
            content_types(&[
                kind("document", "wordprocessingml.document.main"),
                kind("styles", "wordprocessingml.styles"),
                kind("numbering", "wordprocessingml.numbering"),
                kind("footer1", "wordprocessingml.footer"),
                kind("settings", "wordprocessingml.settings"),
            ]),
        ),
        part(
            "_rels/.rels",
            relations(&[
                ("officeDocument", "word/document.xml"),
                ("core", "docProps/core.xml"),
            ]),
        ),
        part("docProps/core.xml", core(&title)),
        part("word/document.xml", document),
        part("word/_rels/document.xml.rels", relations(&related)),
        part("word/styles.xml", styles()),
        part("word/numbering.xml", numbering(body.lists)),
        part("word/footer1.xml", footer),
        // Otherwise Word takes it for a file from 2007.
        part(
            "word/settings.xml",
            format!("<w:settings xmlns:w=\"{MAIN}\"><w:compat><w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat></w:settings>"),
        ),
    ])
}

impl Body {
    fn line(&mut self, style: &str, more: &str, line: &[Run]) {
        let right = from_right(&plain(line));
        let style = match style {
            "" => String::new(),
            style => format!("<w:pStyle w:val=\"{style}\"/>"),
        };
        let bidi = if right { "<w:bidi/>" } else { "" };
        self.xml += &format!("<w:p><w:pPr>{style}{more}{bidi}</w:pPr>");
        for run in line {
            self.run(run, right);
        }
        self.xml += "</w:p>";
    }

    fn run(&mut self, run: &Run, right: bool) {
        let mut how = String::new();
        if run.link.is_some() {
            how += "<w:rStyle w:val=\"Hyperlink\"/>";
        }
        if run.code {
            how += "<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/>";
        }
        if run.bold {
            how += "<w:b/><w:bCs/>";
        }
        if run.italic {
            how += "<w:i/><w:iCs/>";
        }
        if right {
            how += "<w:rtl/>";
        }
        let rows: Vec<_> = run
            .text
            .split('\n')
            .map(|row| format!("<w:t xml:space=\"preserve\">{}</w:t>", safe(row)))
            .collect();
        let xml = format!("<w:r><w:rPr>{how}</w:rPr>{}</w:r>", rows.join("<w:br/>"));
        self.xml += &match &run.link {
            Some(url) => {
                self.links.push(url.clone());
                format!(
                    "<w:hyperlink r:id=\"rId{}\">{xml}</w:hyperlink>",
                    self.links.len() + 4
                )
            }
            None => xml,
        };
    }

    fn table(&mut self, rows: &[Vec<Line>]) {
        const WIDTH: usize = 9298;
        let count = rows[0].len().max(1);
        // Columns get room by what is in them.
        let longest: Vec<usize> = (0..count)
            .map(|c| {
                let cells = rows.iter().map(|row| plain(&row[c]).chars().count());
                cells.max().unwrap_or(0).clamp(6, 45)
            })
            .collect();
        let all: usize = longest.iter().sum();
        let widths: Vec<_> = longest.iter().map(|l| l * WIDTH / all).collect();
        let right = from_right(&rows.iter().flatten().map(|c| plain(c)).collect::<String>());
        let bidi = if right { "<w:bidiVisual/>" } else { "" };
        self.xml += &format!(
            "<w:tbl><w:tblPr><w:tblStyle w:val=\"Lines\"/>{bidi}<w:tblW w:w=\"{WIDTH}\" w:type=\"dxa\"/>\
<w:tblLook w:val=\"0020\" w:firstRow=\"1\"/></w:tblPr><w:tblGrid>"
        );
        for width in &widths {
            self.xml += &format!("<w:gridCol w:w=\"{width}\"/>");
        }
        self.xml += "</w:tblGrid>";
        for (n, row) in rows.iter().enumerate() {
            // A long table shows its columns again on every page.
            self.xml += if n == 0 {
                "<w:tr><w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>"
            } else {
                "<w:tr><w:trPr><w:cantSplit/></w:trPr>"
            };
            for (cell, width) in row.iter().zip(&widths) {
                self.xml +=
                    &format!("<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/></w:tcPr>");
                self.line("Cell", "", cell);
                self.xml += "</w:tc>";
            }
            self.xml += "</w:tr>";
        }
        self.xml += "</w:tbl><w:p/>";
    }
}

fn numbering(lists: usize) -> String {
    let level = |n: usize, kind: &str, text: String| {
        let left = 400 + n * 400;
        format!(
            "<w:lvl w:ilvl=\"{n}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{kind}\"/><w:lvlText w:val=\"{text}\"/>\
<w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{left}\" w:hanging=\"320\"/></w:pPr></w:lvl>"
        )
    };
    let dots: String = (0..5)
        .map(|n| level(n, "bullet", ["•", "–"][n % 2].into()))
        .collect();
    let kinds = [
        "decimal",
        "lowerLetter",
        "lowerRoman",
        "decimal",
        "lowerLetter",
    ];
    let numbers: String = (0..5)
        .map(|n| level(n, kinds[n], format!("%{}.", n + 1)))
        .collect();
    let mut xml = format!(
        "<w:numbering xmlns:w=\"{MAIN}\"><w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"hybridMultilevel\"/>{dots}</w:abstractNum>\
<w:abstractNum w:abstractNumId=\"1\"><w:multiLevelType w:val=\"hybridMultilevel\"/>{numbers}</w:abstractNum>\
<w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>"
    );
    // Each list begins at 1 again.
    for n in 0..lists {
        xml += &format!(
            "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"1\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"1\"/></w:lvlOverride></w:num>",
            n + 2
        );
    }
    xml + "</w:numbering>"
}

fn styles() -> String {
    let style = |id: &str, name: &str, paragraph: &str, run: &str| {
        format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/>\
<w:next w:val=\"Normal\"/><w:qFormat/><w:pPr>{paragraph}</w:pPr><w:rPr>{run}</w:rPr></w:style>"
        )
    };
    let size = |half: usize| format!("<w:sz w:val=\"{half}\"/><w:szCs w:val=\"{half}\"/>");
    let bold = "<w:b/><w:bCs/>";
    let heading = |n: usize, before: usize, half: usize| {
        style(
            &format!("Heading{n}"),
            &format!("heading {n}"),
            &format!("<w:keepNext/><w:spacing w:before=\"{before}\" w:after=\"80\"/><w:outlineLvl w:val=\"{}\"/>", n - 1),
            &format!("{bold}{}", size(half)),
        )
    };
    format!(
        "<w:styles xmlns:w=\"{MAIN}\"><w:docDefaults><w:rPrDefault><w:rPr>\
<w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"Calibri\" w:cs=\"Arial\"/>{}</w:rPr></w:rPrDefault>\
<w:pPrDefault><w:pPr><w:spacing w:after=\"140\" w:line=\"276\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>\
{}{}{}{}{}{}{}{}\
<w:style w:type=\"character\" w:styleId=\"Hyperlink\"><w:name w:val=\"Hyperlink\"/><w:rPr><w:color w:val=\"0563C1\"/><w:u w:val=\"single\"/></w:rPr></w:style>\
<w:style w:type=\"table\" w:default=\"1\" w:styleId=\"TableNormal\"><w:name w:val=\"Normal Table\"/><w:tblPr><w:tblInd w:w=\"0\" w:type=\"dxa\"/>\
<w:tblCellMar><w:top w:w=\"0\" w:type=\"dxa\"/><w:left w:w=\"108\" w:type=\"dxa\"/><w:bottom w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"108\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr></w:style>\
<w:style w:type=\"table\" w:styleId=\"Lines\"><w:name w:val=\"Lines\"/><w:basedOn w:val=\"TableNormal\"/><w:tblPr><w:tblBorders>\
<w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/><w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"D9D9D9\"/></w:tblBorders></w:tblPr>\
<w:tblStylePr w:type=\"firstRow\"><w:rPr>{bold}</w:rPr><w:tcPr><w:tcBorders><w:bottom w:val=\"single\" w:sz=\"12\" w:space=\"0\" w:color=\"{GOLD}\"/></w:tcBorders></w:tcPr></w:tblStylePr></w:style>\
</w:styles>",
        size(22),
        style(
            "Title",
            "Title",
            &format!("<w:pBdr><w:bottom w:val=\"single\" w:sz=\"18\" w:space=\"6\" w:color=\"{GOLD}\"/></w:pBdr><w:spacing w:after=\"300\" w:line=\"240\" w:lineRule=\"auto\"/>"),
            &format!("{bold}{}", size(48)),
        ),
        heading(1, 360, 32),
        heading(2, 280, 27),
        heading(3, 220, 23),
        style("ListParagraph", "List Paragraph", "<w:spacing w:after=\"60\"/>", ""),
        style("Quote", "Quote", &format!("<w:pBdr><w:left w:val=\"single\" w:sz=\"24\" w:space=\"10\" w:color=\"{GOLD}\"/></w:pBdr><w:ind w:left=\"300\"/>"), "<w:i/><w:iCs/>"),
        style("Code", "Code", "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F2F2F2\"/><w:spacing w:after=\"0\" w:line=\"252\" w:lineRule=\"auto\"/>", &format!("<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/>{}", size(19))),
        style("Cell", "Cell", "<w:spacing w:before=\"60\" w:after=\"60\" w:line=\"252\" w:lineRule=\"auto\"/>", ""),
    )
}
