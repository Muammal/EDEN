//! PowerPoint presentations: a slide for each heading.

use crate::text::{plain, Block, Line, Run};
use crate::{content_types, core, from_right, pack, relations, safe};
use anyhow::Result;

const MAIN: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
/// Without these, PowerPoint draws them black.
const NO_LINES: &str =
    "<a:lnL><a:noFill/></a:lnL><a:lnR><a:noFill/></a:lnR><a:lnT><a:noFill/></a:lnT>";
/// PowerPoint measures in 914,400ths of an inch.
const WIDE: usize = 12_192_000;
const HIGH: usize = 6_858_000;
const LEFT: usize = 760_000;
const ROOM: usize = WIDE - 2 * LEFT;
const TOP: usize = 1_750_000;
const BELOW: usize = 4_350_000;
/// So much fits on a slide before the letters get too small to read.
const LINES: usize = 12;
const ROWS: usize = 9;
const ROW: usize = 430_000;

#[derive(Default)]
struct Slide {
    title: Line,
    /// What lies under the title of the whole presentation.
    begins: bool,
    body: Vec<Block>,
    table: Option<Vec<Vec<Line>>>,
}

pub fn make(title: &str, blocks: &[Block]) -> Result<Vec<u8>> {
    let slides = slides(title, blocks);
    let mut parts = Vec::new();
    let mut kinds = vec![
        (
            "ppt/presentation.xml".to_owned(),
            "presentationml.presentation.main",
        ),
        (
            "ppt/slideMasters/slideMaster1.xml".to_owned(),
            "presentationml.slideMaster",
        ),
        ("ppt/theme/theme1.xml".to_owned(), "theme"),
    ];
    for n in 1..=3 {
        kinds.push((
            format!("ppt/slideLayouts/slideLayout{n}.xml"),
            "presentationml.slideLayout",
        ));
    }
    let mut list = String::new();
    let mut targets = Vec::new();
    for (n, slide) in slides.iter().enumerate() {
        let file = format!("slides/slide{}.xml", n + 1);
        let mut links = Vec::new();
        let layout = match slide {
            Slide { begins: true, .. } => 1,
            Slide { body, .. } if body.is_empty() => 3,
            _ => 2,
        };
        parts.push((format!("ppt/{file}"), slide.xml(&mut links)));
        let layout = format!("../slideLayouts/slideLayout{layout}.xml");
        let mut related = vec![("slideLayout", layout.as_str())];
        related.extend(links.iter().map(|url| ("hyperlink", url.as_str())));
        parts.push((
            format!("ppt/slides/_rels/slide{}.xml.rels", n + 1),
            relations(&related),
        ));
        kinds.push((format!("ppt/{file}"), "presentationml.slide"));
        list += &format!("<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 256 + n, n + 3);
        targets.push(file);
    }
    let mut related = vec![
        ("slideMaster", "slideMasters/slideMaster1.xml"),
        ("theme", "theme/theme1.xml"),
    ];
    related.extend(targets.iter().map(|t| ("slide", t.as_str())));
    let presentation = format!(
        "<p:presentation {MAIN}><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>\
<p:sldIdLst>{list}</p:sldIdLst><p:sldSz cx=\"{WIDE}\" cy=\"{HIGH}\"/><p:notesSz cx=\"{HIGH}\" cy=\"{WIDE}\"/></p:presentation>"
    );
    let name = slides
        .first()
        .map(|s| plain(&s.title))
        .filter(|t| !t.is_empty());
    let part = |name: &str, xml: String| (name.to_owned(), xml);
    parts.insert(0, part("[Content_Types].xml", content_types(&kinds)));
    parts.extend([
        part(
            "_rels/.rels",
            relations(&[
                ("officeDocument", "ppt/presentation.xml"),
                ("core", "docProps/core.xml"),
            ]),
        ),
        part("docProps/core.xml", core(name.as_deref().unwrap_or(title))),
        part("ppt/presentation.xml", presentation),
        part("ppt/_rels/presentation.xml.rels", relations(&related)),
        part("ppt/slideMasters/slideMaster1.xml", master()),
        part(
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            relations(&[
                ("slideLayout", "../slideLayouts/slideLayout1.xml"),
                ("slideLayout", "../slideLayouts/slideLayout2.xml"),
                ("slideLayout", "../slideLayouts/slideLayout3.xml"),
                ("theme", "../theme/theme1.xml"),
            ]),
        ),
        part("ppt/theme/theme1.xml", theme()),
    ]);
    for n in 1..=3 {
        parts.push((format!("ppt/slideLayouts/slideLayout{n}.xml"), layout(n)));
        parts.push((
            format!("ppt/slideLayouts/_rels/slideLayout{n}.xml.rels"),
            relations(&[("slideMaster", "../slideMasters/slideMaster1.xml")]),
        ));
    }
    pack(&parts)
}

fn slides(title: &str, blocks: &[Block]) -> Vec<Slide> {
    let mut all: Vec<Slide> = Vec::new();
    let mut ended = false;
    for (n, block) in blocks.iter().enumerate() {
        match block {
            // Smaller headings stay on their slide.
            Block::Heading(level, line) if *level <= 2 || all.is_empty() => {
                ended = false;
                all.push(Slide {
                    title: line.clone(),
                    begins: n == 0,
                    ..Slide::default()
                });
                continue;
            }
            Block::Rule => {
                ended = true;
                continue;
            }
            _ => {}
        }
        if all.is_empty() || ended {
            let title = match all.is_empty() {
                true => crate::text::inline(title),
                false => Line::new(),
            };
            all.push(Slide {
                title,
                ..Slide::default()
            });
            ended = false;
        }
        let slide = all.last_mut().expect("one was just added");
        match block {
            Block::Table(rows) => {
                for (n, part) in rows[1..].chunks(ROWS).enumerate() {
                    let table = [&rows[..1], part].concat();
                    let now = all.last_mut().expect("one was just added");
                    if n == 0 && now.table.is_none() {
                        now.table = Some(table);
                    } else {
                        let title = now.title.clone();
                        all.push(Slide {
                            title,
                            table: Some(table),
                            ..Slide::default()
                        });
                    }
                }
            }
            block => slide.body.push(block.clone()),
        }
    }
    // Only a few words belong under the title of the whole. The rest gets a slide.
    if let Some(first) = all.first_mut().filter(|s| s.begins) {
        let short = first.table.is_none()
            && lines(&first.body) <= 3
            && first
                .body
                .iter()
                .all(|b| matches!(b, Block::Text(_) | Block::Heading(..)));
        if !short || (blocks.len() > 1 && all.len() == 1) {
            all[0].begins = false;
        }
    }
    all.into_iter().flat_map(Slide::split).collect()
}

/// About how many lines this takes.
fn lines(blocks: &[Block]) -> usize {
    let count = |text: &str, wide: usize| -> usize {
        text.split('\n')
            .map(|row| row.chars().count().div_ceil(wide).max(1))
            .sum()
    };
    blocks
        .iter()
        .map(|b| match b {
            Block::Item(depth, _, line) => count(&plain(line), 82 - 4 * depth),
            Block::Heading(_, line) | Block::Text(line) | Block::Quote(line) => {
                count(&plain(line), 86)
            }
            Block::Code(text) => count(text, 76),
            _ => 0,
        })
        .sum()
}

impl Slide {
    /// Puts what does not fit on slides of its own.
    fn split(mut self) -> Vec<Slide> {
        let room = match &self.table {
            Some(table) => LINES.saturating_sub(table.len() * 5 / 4).max(2),
            None => LINES,
        };
        if lines(&self.body) <= room {
            return vec![self];
        }
        let table = self.table.take();
        let mut pages: Vec<Vec<Block>> = vec![Vec::new()];
        for block in self.body {
            let now = pages.last().expect("there is always one");
            if !now.is_empty() && lines(now) + lines(std::slice::from_ref(&block)) > LINES {
                pages.push(Vec::new());
            }
            pages.last_mut().expect("there is always one").push(block);
        }
        let begins = self.begins;
        let mut all: Vec<_> = pages
            .into_iter()
            .map(|body| Slide {
                title: self.title.clone(),
                begins,
                body,
                table: None,
            })
            .collect();
        if table.is_some() {
            all.push(Slide {
                title: self.title,
                table,
                ..Slide::default()
            });
        }
        all
    }

    fn xml(&self, links: &mut Vec<String>) -> String {
        let mut shapes = format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"{}\"/></p:nvPr></p:nvSpPr>\
<p:spPr/><p:txBody><a:bodyPr><a:normAutofit/></a:bodyPr><a:lstStyle/>{}</p:txBody></p:sp>",
            if self.begins { "ctrTitle" } else { "title" },
            paragraph("", &self.title, "", links)
        );
        let count = lines(&self.body);
        let mut top = TOP;
        if !self.body.is_empty() {
            let size = match count {
                _ if self.begins => 2200,
                0..=6 => 2400,
                7..=9 => 2200,
                _ => 2000,
            };
            let place = match &self.table {
                Some(_) => {
                    // Each line is as high as its letters, and a little more.
                    let high = (count * size * 127 * 3 / 2 + 120_000).min(BELOW);
                    top += high;
                    format!("<a:xfrm><a:off x=\"{LEFT}\" y=\"{TOP}\"/><a:ext cx=\"{ROOM}\" cy=\"{high}\"/></a:xfrm>")
                }
                None => String::new(),
            };
            let text: String = self
                .body
                .iter()
                .map(|b| block(b, size, self.begins, links))
                .collect();
            let kind = if self.begins {
                "type=\"subTitle\" idx=\"1\""
            } else {
                "idx=\"1\""
            };
            shapes += &format!(
                "<p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Text\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph {kind}/></p:nvPr></p:nvSpPr>\
<p:spPr>{place}</p:spPr><p:txBody><a:bodyPr><a:normAutofit/></a:bodyPr><a:lstStyle/>{text}</p:txBody></p:sp>"
            );
        }
        if let Some(rows) = &self.table {
            shapes += &table(rows, top, links);
        }
        if !self.begins {
            shapes += "<p:sp><p:nvSpPr><p:cNvPr id=\"5\" name=\"Number\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldNum\" sz=\"quarter\" idx=\"12\"/></p:nvPr></p:nvSpPr>\
<p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:fld id=\"{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}\" type=\"slidenum\"><a:rPr/><a:t>1</a:t></a:fld></a:p></p:txBody></p:sp>";
        }
        format!("<p:sld {MAIN}><p:cSld>{}</p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>", tree(&shapes))
    }
}

fn tree(shapes: &str) -> String {
    format!(
        "<p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{shapes}</p:spTree>"
    )
}

fn block(block: &Block, size: usize, begins: bool, links: &mut Vec<String>) -> String {
    let none = "<a:buNone/>";
    let sized = format!("sz=\"{size}\"");
    match block {
        Block::Item(depth, number, line) => {
            let sign = match number {
                // Written out, so that the numbers stay when a slide is split.
                Some(number) => format!("<a:buFont typeface=\"+mj-lt\"/><a:buAutoNum type=\"arabicPeriod\" startAt=\"{}\"/>", (*number).max(1)),
                None => String::new(),
            };
            let size = size.saturating_sub(200 * depth).max(1600);
            paragraph(
                &format!("lvl=\"{depth}\"|{sign}"),
                line,
                &format!("sz=\"{size}\""),
                links,
            )
        }
        Block::Heading(_, line) => paragraph(
            &format!("marL=\"0\" indent=\"0\"|{none}"),
            line,
            &format!("{sized} b=\"1\""),
            links,
        ),
        Block::Quote(line) => paragraph(
            &format!("marL=\"0\" indent=\"0\"|{none}"),
            line,
            &format!("{sized} i=\"1\""),
            links,
        ),
        Block::Code(text) => {
            let rows = text.lines().map(|row| {
                let run = Run {
                    text: row.into(),
                    code: true,
                    ..Run::default()
                };
                paragraph(
                    &format!(
                        "marL=\"0\" indent=\"0\"|<a:spcBef><a:spcPts val=\"0\"/></a:spcBef>{none}"
                    ),
                    &[run],
                    "sz=\"1600\"",
                    links,
                )
            });
            rows.collect()
        }
        Block::Text(line) if begins => {
            // A link would be dark blue on the dark slide.
            let mut line = line.clone();
            line.iter_mut().for_each(|run| run.link = None);
            paragraph("", &line, &sized, links)
        }
        Block::Text(line) => paragraph(
            &format!("marL=\"0\" indent=\"0\"|{none}"),
            line,
            &sized,
            links,
        ),
        Block::Table(_) | Block::Rule => String::new(),
    }
}

/// `how` has attributes, a bar, and what belongs inside.
fn paragraph(how: &str, line: &[Run], run: &str, links: &mut Vec<String>) -> String {
    let (attributes, inside) = how.split_once('|').unwrap_or((how, ""));
    let right = match from_right(&plain(line)) {
        true => " algn=\"r\" rtl=\"1\"",
        false => "",
    };
    let mut xml = format!("<a:p><a:pPr {attributes}{right}>{inside}</a:pPr>");
    for r in line {
        let mut how = run.to_owned();
        if r.bold && !run.contains("b=") {
            how += " b=\"1\"";
        }
        if r.italic && !run.contains("i=") {
            how += " i=\"1\"";
        }
        let mut inside = String::new();
        if r.code {
            inside += "<a:latin typeface=\"Consolas\"/><a:cs typeface=\"Consolas\"/>";
        }
        if let Some(url) = &r.link {
            links.push(url.clone());
            inside += &format!("<a:hlinkClick r:id=\"rId{}\"/>", links.len() + 1);
        }
        for (n, row) in r.text.split('\n').enumerate() {
            if n > 0 {
                xml += "<a:br/>";
            }
            xml += &format!(
                "<a:r><a:rPr {how}>{inside}</a:rPr><a:t>{}</a:t></a:r>",
                safe(row)
            );
        }
    }
    xml + "</a:p>"
}

fn table(rows: &[Vec<Line>], top: usize, links: &mut Vec<String>) -> String {
    let count = rows[0].len().max(1);
    let longest: Vec<usize> = (0..count)
        .map(|c| {
            rows.iter()
                .map(|row| plain(&row[c]).chars().count())
                .max()
                .unwrap_or(0)
                .clamp(6, 40)
        })
        .collect();
    let all: usize = longest.iter().sum();
    let columns: String = longest
        .iter()
        .map(|l| format!("<a:gridCol w=\"{}\"/>", l * ROOM / all))
        .collect();
    let right = match from_right(&rows.iter().flatten().map(|c| plain(c)).collect::<String>()) {
        true => " rtl=\"1\"",
        false => "",
    };
    let mut xml = String::new();
    for (n, row) in rows.iter().enumerate() {
        xml += &format!("<a:tr h=\"{ROW}\">");
        for cell in row {
            let (how, line) = match n {
                0 => ("sz=\"1600\" b=\"1\"", "<a:lnB w=\"28575\"><a:solidFill><a:schemeClr val=\"accent1\"/></a:solidFill></a:lnB>"),
                _ => ("sz=\"1600\"", "<a:lnB w=\"9525\"><a:solidFill><a:srgbClr val=\"D9D9D9\"/></a:solidFill></a:lnB>"),
            };
            xml += &format!(
                "<a:tc><a:txBody><a:bodyPr/><a:lstStyle/>{}</a:txBody><a:tcPr anchor=\"ctr\">{NO_LINES}{line}<a:noFill/></a:tcPr></a:tc>",
                paragraph("", cell, how, links)
            );
        }
        xml += "</a:tr>";
    }
    format!(
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"4\" name=\"Table\"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>\
<p:xfrm><a:off x=\"{LEFT}\" y=\"{top}\"/><a:ext cx=\"{ROOM}\" cy=\"{}\"/></p:xfrm>\
<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><a:tbl><a:tblPr firstRow=\"1\"{right}/><a:tblGrid>{columns}</a:tblGrid>{xml}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
        rows.len() * ROW
    )
}

/// A place that the slides fill.
fn place(id: usize, kind: &str, at: [usize; 4], body: &str, style: &str) -> String {
    let [x, y, w, h] = at;
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Place {id}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph {kind}/></p:nvPr></p:nvSpPr>\
<p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>\
<p:txBody><a:bodyPr {body}><a:normAutofit/></a:bodyPr><a:lstStyle>{style}</a:lstStyle><a:p><a:endParaRPr/></a:p></p:txBody></p:sp>"
    )
}

fn shape(id: usize, form: &str, at: [usize; 4]) -> String {
    let [x, y, w, h] = at;
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Shape {id}\"/><p:cNvSpPr/><p:nvPr userDrawn=\"1\"/></p:nvSpPr>\
<p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"{form}\"><a:avLst/></a:prstGeom>\
<a:solidFill><a:schemeClr val=\"accent1\"/></a:solidFill><a:ln><a:noFill/></a:ln></p:spPr>\
<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr/></a:p></p:txBody></p:sp>"
    )
}

const TITLE: [usize; 4] = [LEFT, 420_000, ROOM, 950_000];
const TEXT: [usize; 4] = [LEFT, TOP, ROOM, BELOW];
const NUMBER: [usize; 4] = [WIDE - LEFT - 1_200_000, 6_300_000, 1_200_000, 340_000];

fn master() -> String {
    let small = "<a:lvl1pPr algn=\"r\"><a:defRPr sz=\"1200\"><a:solidFill><a:srgbClr val=\"7F7F7F\"/></a:solidFill></a:defRPr></a:lvl1pPr>";
    let shapes = place(2, "type=\"title\"", TITLE, "lIns=\"0\" anchor=\"b\"", "")
        + &place(3, "type=\"body\" idx=\"1\"", TEXT, "lIns=\"0\"", "")
        + &place(
            4,
            "type=\"sldNum\" sz=\"quarter\" idx=\"12\"",
            NUMBER,
            "rIns=\"0\"",
            small,
        );
    let levels: String = (0..5)
        .map(|n| {
            format!(
                "<a:lvl{0}pPr marL=\"{1}\" indent=\"-300000\"><a:lnSpc><a:spcPct val=\"105000\"/></a:lnSpc><a:spcBef><a:spcPts val=\"900\"/></a:spcBef>\
<a:buClr><a:schemeClr val=\"accent1\"/></a:buClr><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/>\
<a:defRPr sz=\"{2}\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr></a:lvl{0}pPr>",
                n + 1,
                300_000 + n * 380_000,
                2200 - n * 200
            )
        })
        .collect();
    format!(
        "<p:sldMaster {MAIN}><p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>{}</p:cSld>\
<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>\
<p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/><p:sldLayoutId id=\"2147483650\" r:id=\"rId2\"/><p:sldLayoutId id=\"2147483651\" r:id=\"rId3\"/></p:sldLayoutIdLst>\
<p:txStyles><p:titleStyle><a:lvl1pPr><a:lnSpc><a:spcPct val=\"95000\"/></a:lnSpc><a:defRPr sz=\"3200\" b=\"1\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mj-lt\"/><a:cs typeface=\"+mj-cs\"/></a:defRPr></a:lvl1pPr></p:titleStyle>\
<p:bodyStyle>{levels}</p:bodyStyle><p:otherStyle/></p:txStyles></p:sldMaster>",
        tree(&shapes)
    )
}

/// 1 begins the presentation, 2 has text, and 3 only a title.
fn layout(n: usize) -> String {
    let number = place(
        4,
        "type=\"sldNum\" sz=\"quarter\" idx=\"12\"",
        NUMBER,
        "rIns=\"0\"",
        "",
    );
    let title = place(2, "type=\"title\"", TITLE, "lIns=\"0\" anchor=\"b\"", "")
        + &shape(9, "rect", [LEFT, 1_450_000, ROOM, 28_575]);
    let white = |more: &str| {
        format!("<a:lvl1pPr marL=\"0\" indent=\"0\"><a:buNone/><a:defRPr {more}><a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill></a:defRPr></a:lvl1pPr>")
    };
    let (name, kind, back, shapes) = match n {
        1 => (
            "Title",
            "title",
            "<p:bg><p:bgPr><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>",
            // A sun that rises from the corner.
            shape(9, "ellipse", [9_350_000, 4_350_000, 3_900_000, 3_900_000])
                + &place(2, "type=\"ctrTitle\"", [LEFT, 1_500_000, 9_200_000, 1_900_000], "lIns=\"0\" anchor=\"b\"", &white("sz=\"4800\" b=\"1\""))
                + &place(3, "type=\"subTitle\" idx=\"1\"", [LEFT, 3_620_000, 8_200_000, 1_400_000], "lIns=\"0\"", &white("sz=\"2200\"")),
        ),
        2 => ("Title and text", "obj", "", title + &place(3, "idx=\"1\"", TEXT, "lIns=\"0\"", "") + &number),
        _ => ("Only a title", "titleOnly", "", title + &number),
    };
    format!(
        "<p:sldLayout {MAIN} type=\"{kind}\" preserve=\"1\"><p:cSld name=\"{name}\">{back}{}</p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>",
        tree(&shapes)
    )
}

fn theme() -> String {
    let colors = [
        ("dk1", "12110A"),
        ("lt1", "FFFFFF"),
        ("dk2", "2F2B1C"),
        ("lt2", "FFF7C4"),
        ("accent1", "F9C106"),
        ("accent2", "8D6900"),
        ("accent3", "FFE04A"),
        ("accent4", "5B7F95"),
        ("accent5", "4E8A5E"),
        ("accent6", "B4532A"),
        ("hlink", "0563C1"),
        ("folHlink", "954F72"),
    ];
    let colors: String = colors
        .iter()
        .map(|(n, c)| format!("<a:{n}><a:srgbClr val=\"{c}\"/></a:{n}>"))
        .collect();
    let font = |name: &str| {
        format!("<a:{name}><a:latin typeface=\"Segoe UI\"/><a:ea typeface=\"\"/><a:cs typeface=\"Segoe UI\"/></a:{name}>")
    };
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let line = format!("<a:ln w=\"9525\">{fill}</a:ln>");
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    format!(
        "<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Eden\"><a:themeElements>\
<a:clrScheme name=\"Eden\">{colors}</a:clrScheme><a:fontScheme name=\"Eden\">{}{}</a:fontScheme>\
<a:fmtScheme name=\"Eden\"><a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst><a:lnStyleLst>{line}{line}{line}</a:lnStyleLst>\
<a:effectStyleLst>{effect}{effect}{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>",
        font("majorFont"),
        font("minorFont")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_heading_begins_a_slide() {
        let text = "# Cells\n\nAn introduction\n\n## Parts\n\n- A\n- B\n\n### More\n\n| A |\n|---|\n| 1 |\n\n---\n\nAlone";
        let all = slides("File", &crate::text::read(text));
        let shown: Vec<_> = all
            .iter()
            .map(|s| (plain(&s.title), s.begins, s.body.len(), s.table.is_some()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Cells".into(), true, 1, false),
                ("Parts".into(), false, 3, true),
                (String::new(), false, 1, false),
            ]
        );
    }

    #[test]
    fn what_does_not_fit_goes_on() {
        let many: String = (0..30).map(|n| format!("- Point {n}\n")).collect();
        let rows: String = (0..20).map(|n| format!("| {n} |\n")).collect();
        let all = slides(
            "File",
            &crate::text::read(&format!("# A\n\n{many}\n# B\n\n| N |\n|---|\n{rows}")),
        );
        assert_eq!(all.len(), 3 + 3);
        assert!(all.iter().all(|s| lines(&s.body) <= LINES && !s.begins));
        assert_eq!(
            all[3..]
                .iter()
                .map(|s| s.table.as_ref().unwrap().len())
                .sum::<usize>(),
            20 + 3
        );
    }
}
