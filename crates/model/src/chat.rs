//! The words of an agent in a chat (`session-16`), as far as their signs are understood: blocks of
//! code, headings, lists, bold words and code in a line. Everything else is shown as it is written.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Heading(Vec<Span>),
    Text(Vec<Span>),
    /// How deep it stands, its sign or number, and its words.
    Item(usize, String, Vec<Span>),
    Code(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Span {
    pub words: String,
    pub bold: bool,
    pub code: bool,
}

/// A block of code that is still being written has no end yet.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut all = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    let mut lines = text.lines();
    let end = |paragraph: &mut Vec<&str>, all: &mut Vec<Block>| {
        if !paragraph.is_empty() {
            all.push(Block::Text(spans(&paragraph.join("\n"))));
            paragraph.clear();
        }
    };
    while let Some(line) = lines.next() {
        let bare = line.trim_start();
        let deep = (line.len() - bare.len()) / 2;
        if let Some(fence) = fence(bare) {
            end(&mut paragraph, &mut all);
            let code: Vec<&str> = lines.by_ref().take_while(|line| line.trim() != fence).collect();
            all.push(Block::Code(code.join("\n")));
        } else if bare.is_empty() {
            end(&mut paragraph, &mut all);
        } else if let Some(words) = heading(bare) {
            end(&mut paragraph, &mut all);
            all.push(Block::Heading(spans(words)));
        } else if let Some((sign, words)) = item(bare) {
            end(&mut paragraph, &mut all);
            all.push(Block::Item(deep, sign, spans(words)));
        } else {
            paragraph.push(line.trim_end());
        }
    }
    end(&mut paragraph, &mut all);
    all
}

/// The signs that end the block of code that begins with this line.
fn fence(line: &str) -> Option<&str> {
    let signs = line.len() - line.trim_start_matches('`').len();
    // With more of them behind its words it is code in a line.
    (signs >= 3 && !line[signs..].contains('`')).then(|| &line[..signs])
}

fn heading(line: &str) -> Option<&str> {
    let words = line.trim_start_matches('#');
    let deep = line.len() - words.len();
    words.strip_prefix(' ').filter(|words| (1..=6).contains(&deep) && !words.trim().is_empty()).map(str::trim)
}

fn item(line: &str) -> Option<(String, &str)> {
    let (sign, words) = line.split_once(' ')?;
    let words = Some(words.trim()).filter(|words| !words.is_empty())?;
    if matches!(sign, "-" | "*" | "+") {
        return Some(("•".into(), words));
    }
    let number = sign.strip_suffix(['.', ')'])?;
    let counts = (1..=3).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit());
    counts.then(|| (sign.to_owned(), words))
}

/// Bold words and code. A sign without its other half is only a sign.
fn spans(text: &str) -> Vec<Span> {
    let mut all: Vec<Span> = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['`', '*']) {
        let (before, from) = rest.split_at(at);
        plain.push_str(before);
        let sign = if from.starts_with("**") { "**" } else { &from[..1] };
        let inside = from[sign.len()..].split_once(sign).map(|(inside, after)| (inside, after, sign != "*"));
        let held = |inside: &str| !inside.is_empty() && !inside.starts_with(' ') && !inside.ends_with(' ');
        match inside.filter(|(inside, _, means)| *means && held(inside)) {
            Some((inside, after, _)) => {
                if !plain.is_empty() {
                    all.push(Span { words: std::mem::take(&mut plain), ..Span::default() });
                }
                let code = sign == "`";
                all.push(Span { words: inside.to_owned(), bold: !code, code });
                rest = after;
            }
            None => {
                plain.push_str(sign);
                rest = &from[sign.len()..];
            }
        }
    }
    plain.push_str(rest);
    if !plain.is_empty() {
        all.push(Span { words: plain, ..Span::default() });
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(words: &str) -> Span {
        Span { words: words.into(), ..Span::default() }
    }

    fn code(words: &str) -> Span {
        Span { words: words.into(), code: true, bold: false }
    }

    fn bold(words: &str) -> Span {
        Span { words: words.into(), bold: true, code: false }
    }

    #[test]
    fn the_usual_signs_are_read() {
        let text = "## Bulduğum\n\nHata `>` işaretinde,\n**düzelttim**.\n\n- bir\n  - iki\n2. üç\n\n```rust\nlet ş = 1;\n\n# no heading\n```\nson";
        let wanted = vec![
            Block::Heading(vec![plain("Bulduğum")]),
            Block::Text(vec![plain("Hata "), code(">"), plain(" işaretinde,\n"), bold("düzelttim"), plain(".")]),
            Block::Item(0, "•".into(), vec![plain("bir")]),
            Block::Item(1, "•".into(), vec![plain("iki")]),
            Block::Item(0, "2.".into(), vec![plain("üç")]),
            Block::Code("let ş = 1;\n\n# no heading".into()),
            Block::Text(vec![plain("son")]),
        ];
        assert_eq!(blocks(text), wanted);
    }

    #[test]
    fn what_has_no_end_or_no_meaning_stays_as_it_is() {
        assert_eq!(blocks("a ** b"), [Block::Text(vec![plain("a ** b")])]);
        assert_eq!(blocks("`ş"), [Block::Text(vec![plain("`ş")])]);
        assert_eq!(blocks("#hash 2.5 -x"), [Block::Text(vec![plain("#hash 2.5 -x")])]);
        assert_eq!(blocks("```\nhalf"), [Block::Code("half".into())], "still being written");
        assert_eq!(blocks("```"), [Block::Code(String::new())]);
        assert_eq!(blocks(" \n\n"), []);
        // Nothing gets lost, whatever is written.
        for text in ["**`x`**", "``", "****", "* ", "1.", "- ", "`a`b`"] {
            let all: String = blocks(text).iter().map(|b| format!("{b:?}")).collect();
            assert!(!all.is_empty(), "{text}");
        }
    }
}
