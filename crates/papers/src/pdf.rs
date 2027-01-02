//! The page that becomes a PDF when it is printed.

use crate::safe;
use crate::text::{plain, Block, Line, Run};

pub fn page(title: &str, blocks: &[Block]) -> String {
    let mut body = String::new();
    // The lists that are open, by whether they have numbers.
    let mut open: Vec<bool> = Vec::new();
    for (n, block) in blocks.iter().enumerate() {
        let depth = match block {
            Block::Item(depth, number, _) => {
                let same = open.get(*depth).is_none_or(|n| *n == number.is_some());
                if same {
                    depth + 1
                } else {
                    *depth
                }
            }
            _ => 0,
        };
        while open.len() > depth {
            body += close(&mut open);
        }
        match block {
            Block::Heading(1, line) if n == 0 => {
                body += &format!("<h1 class=\"title\" dir=\"auto\">{}</h1>", runs(line))
            }
            Block::Heading(level, line) => {
                let level = (*level).min(4);
                body += &format!("<h{level} dir=\"auto\">{}</h{level}>", runs(line));
            }
            Block::Text(line) => body += &format!("<p dir=\"auto\">{}</p>", runs(line)),
            Block::Quote(line) => {
                body += &format!("<blockquote dir=\"auto\">{}</blockquote>", runs(line))
            }
            Block::Code(text) => body += &format!("<pre>{}</pre>", safe(text)),
            Block::Rule => body += "<hr>",
            Block::Item(depth, number, line) => {
                if open.len() == depth + 1 {
                    body += "</li>";
                }
                while open.len() <= *depth {
                    open.push(number.is_some());
                    body += &match number {
                        Some(number) => format!("<ol start=\"{number}\" dir=\"auto\">"),
                        None => "<ul dir=\"auto\">".into(),
                    };
                    // A list inside a list belongs to an item.
                    if open.len() <= *depth {
                        body += "<li>";
                    }
                }
                body += &format!("<li dir=\"auto\">{}", runs(line));
            }
            Block::Table(rows) => {
                body += "<table dir=\"auto\"><thead>";
                for (n, row) in rows.iter().enumerate() {
                    let tag = if n == 0 { "th" } else { "td" };
                    let cells: String = row
                        .iter()
                        .map(|c| format!("<{tag} dir=\"auto\">{}</{tag}>", runs(c)))
                        .collect();
                    body += &format!("<tr>{cells}</tr>");
                    if n == 0 {
                        body += "</thead><tbody>";
                    }
                }
                body += "</tbody></table>";
            }
        }
    }
    while !open.is_empty() {
        body += close(&mut open);
    }
    let title = blocks
        .iter()
        .find_map(|b| match b {
            Block::Heading(1, line) => Some(plain(line)),
            _ => None,
        })
        .unwrap_or(title.into());
    // Nothing may be loaded from anywhere, whatever the text says.
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\
<title>{}</title><style>{STYLE}</style></head><body>{body}</body></html>",
        safe(&title)
    )
}

fn close(open: &mut Vec<bool>) -> &'static str {
    match open.pop() {
        Some(true) => "</li></ol>",
        Some(false) => "</li></ul>",
        None => "",
    }
}

fn runs(line: &Line) -> String {
    line.iter().map(run).collect()
}

fn run(run: &Run) -> String {
    let mut text = safe(&run.text).replace('\n', "<br>");
    if run.code {
        text = format!("<code>{text}</code>");
    }
    if run.italic {
        text = format!("<em>{text}</em>");
    }
    if run.bold {
        text = format!("<strong>{text}</strong>");
    }
    match &run.link {
        Some(url) => format!("<a href=\"{}\">{text}</a>", safe(url)),
        None => text,
    }
}

const STYLE: &str = "
@page { size: A4; margin: 21mm 21mm 20mm; @bottom-center { content: counter(page); font: 9pt 'Segoe UI', sans-serif; color: #7f7f7f; } }
* { box-sizing: border-box; }
body { margin: 0; font: 10.5pt/1.55 'Segoe UI', sans-serif; color: #12110a; }
h1, h2, h3, h4 { line-height: 1.25; margin: 1.5em 0 .5em; break-after: avoid; }
h1 { font-size: 17pt; } h2 { font-size: 14pt; } h3 { font-size: 11.5pt; } h4 { font-size: 10.5pt; }
.title { font-size: 25pt; margin: 0 0 .7em; padding-bottom: .35em; border-bottom: 2.5pt solid #f9c106; }
p { margin: 0 0 .8em; orphans: 3; widows: 3; }
ul, ol { margin: 0 0 .8em; padding-inline-start: 1.5em; } li { margin: .2em 0; } li > :is(ul, ol) { margin: .2em 0; }
li::marker { color: #8d6900; font-weight: 600; }
table { width: 100%; border-collapse: collapse; margin: .4em 0 1.2em; }
th, td { text-align: start; vertical-align: top; padding: 5pt 8pt; border-bottom: .6pt solid #d9d9d9; }
th { border-bottom: 1.6pt solid #f9c106; } tr { break-inside: avoid; } thead { display: table-header-group; }
blockquote { margin: 0 0 .8em; padding-inline-start: 12pt; border-inline-start: 2.5pt solid #f9c106; font-style: italic; }
pre { margin: 0 0 1em; padding: 9pt 11pt; background: #f4f4f2; border-radius: 5pt; white-space: pre-wrap; break-inside: avoid; }
pre, code { font: 9pt/1.5 Consolas, monospace; } a { color: #0563c1; } hr { border: 0; border-top: .6pt solid #bfbfbf; margin: 1.4em 0; }
";

#[cfg(test)]
mod tests {
    use crate::text::read;

    #[test]
    fn lists_open_and_close() {
        let page = super::page("x", &read("- a\n  - b\n- c\n\n1. d\n2. e\n\ntext"));
        let body = page
            .split("<body>")
            .nth(1)
            .unwrap()
            .replace(" dir=\"auto\"", "");
        assert!(body.starts_with("<ul><li>a<ul><li>b</li></ul></li><li>c</li></ul><ol start=\"1\"><li>d</li><li>e</li></ol><p>text</p>"), "{body}");
        assert!(!super::page("<script>", &read("<script>x</script>")).contains("<script"));
    }
}
