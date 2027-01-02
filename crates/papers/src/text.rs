//! Reads the part of Markdown that language models write.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub link: Option<String>,
}

pub type Line = Vec<Run>;

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// From 1, the largest.
    Heading(usize, Line),
    Text(Line),
    /// How deep it is, and its number if the list has numbers.
    Item(usize, Option<usize>, Line),
    Quote(Line),
    Code(String),
    /// The first row has the names of the columns.
    Table(Vec<Vec<Line>>),
    /// A line across, or the end of a slide.
    Rule,
}

pub fn plain(line: &[Run]) -> String {
    line.iter().map(|r| r.text.as_str()).collect()
}

pub fn read(markdown: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut lines = markdown.lines().peekable();
    // Lines that belong to one paragraph.
    let mut open = String::new();
    let finish = |open: &mut String, blocks: &mut Vec<Block>| {
        if !open.trim().is_empty() {
            blocks.push(Block::Text(inline(open.trim())));
        }
        open.clear();
    };
    while let Some(line) = lines.next() {
        let text = line.trim();
        if let Some(fence) = ["```", "~~~"].into_iter().find(|f| text.starts_with(f)) {
            finish(&mut open, &mut blocks);
            let inside: Vec<_> = lines
                .by_ref()
                .take_while(|l| !l.trim().starts_with(fence))
                .collect();
            blocks.push(Block::Code(inside.join("\n")));
            continue;
        }
        if text.is_empty() {
            finish(&mut open, &mut blocks);
            continue;
        }
        let hashes = text.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && text[hashes..].starts_with(' ') {
            finish(&mut open, &mut blocks);
            let title = text[hashes..].trim().trim_end_matches('#').trim();
            blocks.push(Block::Heading(hashes, inline(title)));
            continue;
        }
        if text.len() >= 3
            && ["-", "*", "_"]
                .iter()
                .any(|c| text.replace([' '], "").replace(c, "").is_empty())
        {
            finish(&mut open, &mut blocks);
            blocks.push(Block::Rule);
            continue;
        }
        if text.contains('|') && lines.peek().is_some_and(|next| is_divider(next)) {
            finish(&mut open, &mut blocks);
            lines.next();
            let mut rows = vec![cells(text)];
            while let Some(row) = lines.next_if(|l| l.contains('|')) {
                rows.push(cells(row));
            }
            let width = rows[0].len();
            rows.iter_mut()
                .for_each(|row| row.resize(width, Line::new()));
            blocks.push(Block::Table(rows));
            continue;
        }
        if let Some((number, rest)) = item(text) {
            finish(&mut open, &mut blocks);
            let spaces: usize = line
                .chars()
                .take_while(|c| c.is_whitespace())
                .map(|c| if c == '\t' { 4 } else { 1 })
                .sum();
            blocks.push(Block::Item((spaces / 2).min(4), number, inline(rest)));
            continue;
        }
        if let Some(quoted) = text.strip_prefix('>') {
            finish(&mut open, &mut blocks);
            blocks.push(Block::Quote(inline(quoted.trim())));
            continue;
        }
        // An indented line goes on with the item above it.
        if let (true, true, Some(Block::Item(_, _, item))) =
            (open.is_empty(), line.starts_with("  "), blocks.last_mut())
        {
            item.extend(inline(&format!(" {text}")));
            continue;
        }
        if !open.is_empty() {
            open.push(if open.ends_with('\n') { ' ' } else { '\n' });
        }
        open += text;
    }
    finish(&mut open, &mut blocks);
    even_out(&mut blocks);
    blocks
}

/// Some lists are indented by two spaces and some by four. Each level goes only
/// one deeper than the one before.
fn even_out(blocks: &mut [Block]) {
    let mut given: Vec<usize> = Vec::new();
    for block in blocks {
        let Block::Item(depth, _, _) = block else {
            given.clear();
            continue;
        };
        while given.last().is_some_and(|last| last > depth) {
            given.pop();
        }
        if given.last() != Some(depth) {
            given.push(*depth);
        }
        *depth = given.len() - 1;
    }
}

/// The line below the names of the columns.
fn is_divider(line: &str) -> bool {
    line.contains('-') && line.contains('|') && line.chars().all(|c| " |-:\t".contains(c))
}

fn cells(row: &str) -> Vec<Line> {
    let row = row.trim();
    let row = row.strip_prefix('|').unwrap_or(row);
    let row = row
        .strip_suffix('|')
        .filter(|r| !r.ends_with('\\'))
        .unwrap_or(row);
    let row = row.replace("\\|", "\u{1}");
    row.split('|')
        .map(|cell| {
            inline(
                cell.trim()
                    .replace('\u{1}', "|")
                    .replace("<br>", "\n")
                    .as_str(),
            )
        })
        .collect()
}

/// "- text" or "3. text".
fn item(text: &str) -> Option<(Option<usize>, &str)> {
    for sign in ["- ", "* ", "+ ", "• "] {
        if let Some(rest) = text.strip_prefix(sign) {
            return Some((None, rest.trim()));
        }
    }
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    let rest = text.get(digits..)?;
    let rest = rest
        .strip_prefix(". ")
        .or_else(|| rest.strip_prefix(") "))?;
    let number = text[..digits].parse().ok().filter(|_| digits <= 3)?;
    Some((Some(number), rest.trim()))
}

/// Bold, italic, code and links within a line.
pub fn inline(text: &str) -> Line {
    let mut runs: Line = Vec::new();
    let mut now = Run::default();
    let mut rest = text;
    let mut before = ' ';
    let end = |runs: &mut Line, now: &mut Run| {
        if !now.text.is_empty() {
            runs.push(now.clone());
            now.text.clear();
        }
    };
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        let next = after.chars().next().unwrap_or(' ');
        match c {
            '\\' if next.is_ascii_punctuation() => {
                now.text.push(next);
                rest = &after[next.len_utf8()..];
                before = next;
                continue;
            }
            '`' => {
                if let Some((code, more)) = after.split_once('`') {
                    end(&mut runs, &mut now);
                    runs.push(Run {
                        text: code.into(),
                        code: true,
                        ..now.clone()
                    });
                    rest = more;
                    before = '`';
                    continue;
                }
            }
            '[' => {
                let link = after.split_once("](").and_then(|(name, more)| {
                    let (url, more) = more.split_once(')')?;
                    let good = url.starts_with("http://")
                        || url.starts_with("https://")
                        || url.starts_with("mailto:");
                    (good && !name.contains('[')).then_some((name, url, more))
                });
                if let Some((name, url, more)) = link {
                    end(&mut runs, &mut now);
                    runs.push(Run {
                        text: name.replace("**", ""),
                        link: Some(url.into()),
                        ..now.clone()
                    });
                    rest = more;
                    before = ')';
                    continue;
                }
            }
            '*' | '_' => {
                let double = next == c;
                let sign = if double { &rest[..2] } else { &rest[..1] };
                let follows = rest[sign.len()..].chars().next().unwrap_or(' ');
                let on = if double { now.bold } else { now.italic };
                // "2 * 3" and "a_b" are not meant.
                let begins = !on
                    && !follows.is_whitespace()
                    && (c == '*' || !before.is_alphanumeric())
                    && rest[sign.len()..].contains(sign);
                let ends =
                    on && !before.is_whitespace() && (c == '*' || !follows.is_alphanumeric());
                if begins || ends {
                    end(&mut runs, &mut now);
                    if double {
                        now.bold = !on;
                    } else {
                        now.italic = !on;
                    }
                    rest = &rest[sign.len()..];
                    continue;
                }
            }
            _ => {}
        }
        now.text.push(c);
        before = c;
        rest = after;
    }
    end(&mut runs, &mut now);
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_a_model_writes() {
        let all = read(crate::tests::SAMPLE);
        assert_eq!(all[0], Block::Heading(1, inline("Cells")));
        let Block::Text(line) = &all[1] else { panic!() };
        assert!(line[1].bold && line[1].text == "smallest" && line[3].italic);
        assert_eq!(line[5].link.as_deref(), Some("https://nasa.gov/a?b=1&c=2"));
        let depths: Vec<_> = all
            .iter()
            .filter_map(|b| match b {
                Block::Item(depth, number, _) => Some((*depth, *number)),
                _ => None,
            })
            .collect();
        assert_eq!(
            depths,
            [(0, None), (1, None), (0, None), (0, Some(1)), (0, Some(2))]
        );
        let Some(Block::Table(rows)) = all.iter().find(|b| matches!(b, Block::Table(_))) else {
            panic!()
        };
        assert_eq!(
            (rows.len(), rows[0].len(), plain(&rows[2][1])),
            (3, 3, "1,250.5".into())
        );
        assert!(all.contains(&Block::Code("let a = 1;".into())));
    }

    #[test]
    fn signs_that_mean_nothing_stay() {
        for text in [
            "2 * 3 * 4",
            "a_b_c",
            "5 [x] y",
            "**open",
            "1.5 m",
            "#tag",
            "`open",
        ] {
            assert_eq!(
                read(text),
                [Block::Text(vec![Run {
                    text: text.into(),
                    ..Run::default()
                }])],
                "{text}"
            );
        }
        let both = inline("***both*** and _one_");
        assert!(both[0].bold && both[0].italic && both[2].italic && !both[1].bold);
        assert_eq!(plain(&inline(r"5 \* 3")), "5 * 3");
        assert_eq!(read("[a](javascript:x)").len(), 1);
        assert!(inline("[a](javascript:x)").iter().all(|r| r.link.is_none()));
    }
}
