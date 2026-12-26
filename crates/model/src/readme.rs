//! The README of an entry of the public list, as the app shows it. A stranger wrote it: weavr.dev
//! made blocks of it, and here every value is looked at again. Nothing of it is more than text,
//! or the name of a picture that weavr.dev keeps a copy of.
use std::collections::HashMap;

use serde_json::Value;

use crate::gallery::Entry;
use crate::mods::{on_top, shown, web_address};
use crate::text::Lang;

/// Where the file of an entry and the pictures are, and nothing else is asked for them.
pub const SITE: &str = "https://weavr.dev/";
/// The largest file, and the largest of a picture.
pub const BYTES: usize = 200_000;
pub const PICTURE: usize = 1 << 20;
/// What ends a README where it is more: blocks, those in others with them, and how deep they stand;
/// the bytes of some code; the letters of one text; and a table, and all cells together.
pub const BLOCKS: usize = 400;
const DEEPEST: usize = 4;
pub const CODE: usize = 8 << 10;
pub const WORDS: usize = 8000;
const COLUMNS: usize = 12;
const ROWS: usize = 100;
const CELLS: usize = 2400;
/// Each link is a stop for the keyboard. More of them are words, and so is a longer address:
/// people see all of it before they open it.
const LINKS: usize = 200;
const ADDRESS: usize = 300;
/// The app holds all pictures at once.
const PICTURES: usize = 12;
pub const SIDE: u32 = 4000;
const PIXELS: u64 = 40_000_000;
/// The first part has about so many letters, and its first picture if that comes before so many.
const FIRST: usize = 1200;
const SOON: usize = 2400;
/// What a picture and a line count for in this.
const LIKE_A_PICTURE: usize = 600;
const LIKE_A_LINE: usize = 40;

#[derive(Debug, Clone, PartialEq)]
pub struct Readme {
    pub blocks: Vec<Block>,
    pub pictures: Vec<Picture>,
    /// There is more of it than the app has.
    pub cut: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// From 2 to 4.
    Heading(u8, Vec<Part>),
    Paragraph(Vec<Part>),
    Quote(Vec<Block>),
    Rule,
    /// With the number of the first one, if they are counted.
    List(Option<u32>, Vec<Vec<Block>>),
    Code(String),
    /// Which one of `pictures`, and what it shows.
    Picture(usize, String),
    Table(Vec<Vec<Part>>, Vec<Vec<Vec<Part>>>),
}

/// Words that look alike.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    pub words: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub to: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// Below `SITE`.
    pub file: String,
    pub width: u32,
    pub height: u32,
}

pub fn plain(text: &[Part]) -> String {
    text.iter().map(|part| part.words.as_str()).collect()
}

impl Entry {
    /// The name of the file with its README, below `SITE`. Only what stands at the root of a
    /// repository, at a commit, has one.
    pub fn readme(&self) -> Option<String> {
        let (owner, repository) = self.whole_repository()?;
        Some(format!("mods/{owner}/{repository}/readme.json").to_ascii_lowercase())
    }
}

/// `from` is that of the entry: a file of another commit does not say what would be installed.
/// `None` if nothing of it can be shown.
pub fn read(text: &str, from: &str, lang: Lang) -> Option<Readme> {
    let file: Value = Some(text).filter(|text| text.len() <= BYTES).and_then(|text| serde_json::from_str(text).ok())?;
    if file["format"] != 1 || !file["entry"]["from"].as_str()?.eq_ignore_ascii_case(from) {
        return None;
    }
    let turkish = (lang == Lang::Tr).then(|| &file["readme"]["tr"]);
    turkish.into_iter().chain([&file["readme"]["en"]]).find_map(|blocks| {
        let mut reader = Reader { named: &file["pictures"], ..Reader::default() };
        let mut readme = Readme { blocks: Vec::new(), pictures: Vec::new(), cut: file["cut"] == true };
        for one in blocks.as_array()? {
            let Ok(block) = reader.block(one, 1) else {
                readme.cut = true;
                break;
            };
            readme.blocks.extend(block);
        }
        // Not those of a block that was too much.
        reader.pictures.truncate(pictures_in(&readme.blocks));
        readme.pictures = reader.pictures;
        (!readme.blocks.is_empty()).then_some(readme)
    })
}

/// How many of the pictures stand in these: they are numbered as they come.
pub fn pictures_in(blocks: &[Block]) -> usize {
    blocks.iter().filter_map(last_picture).max().map_or(0, |last| last + 1)
}

fn last_picture(block: &Block) -> Option<usize> {
    match block {
        Block::Picture(at, _) => Some(*at),
        Block::Quote(blocks) => blocks.iter().filter_map(last_picture).max(),
        Block::List(_, items) => items.iter().flatten().filter_map(last_picture).max(),
        _ => None,
    }
}

/// It ends here.
struct TooMuch;

const NOTHING: &Value = &Value::Null;

struct Reader<'a> {
    named: &'a Value,
    pictures: Vec<Picture>,
    places: HashMap<&'a str, usize>,
    pixels: u64,
    blocks: usize,
    cells: usize,
    links: usize,
}

impl Default for Reader<'_> {
    fn default() -> Self {
        let (pictures, places) = (Vec::new(), HashMap::new());
        Reader { named: NOTHING, pictures, places, pixels: 0, blocks: 0, cells: 0, links: 0 }
    }
}

impl<'a> Reader<'a> {
    /// `None`: nothing to see, or a kind that only a later app knows.
    fn block(&mut self, one: &'a Value, deep: usize) -> Result<Option<Block>, TooMuch> {
        self.blocks += 1;
        if self.blocks > BLOCKS || deep > DEEPEST {
            return Err(TooMuch);
        }
        let text = |of: &mut Self| of.text(&one["text"]).map(|text| Some(text).filter(|text| !text.is_empty()));
        Ok(match one["t"].as_str().unwrap_or_default() {
            "h" => text(self)?.map(|text| Block::Heading(one["level"].as_u64().unwrap_or(2).clamp(2, 4) as u8, text)),
            "p" => text(self)?.map(Block::Paragraph),
            "quote" => Some(self.inside(&one["blocks"], deep)?).filter(|inside| !inside.is_empty()).map(Block::Quote),
            "rule" => Some(Block::Rule),
            "list" => {
                let items = one["items"].as_array().into_iter().flatten().map(|item| self.inside(item, deep));
                let mut items = items.collect::<Result<Vec<_>, _>>()?;
                items.retain(|item| !item.is_empty());
                let start = one["start"].as_u64().map(|start| start.min(999_999) as u32);
                (!items.is_empty()).then_some(Block::List(start, items))
            }
            "code" => {
                let code = one["code"].as_str().unwrap_or_default();
                if code.len() > CODE {
                    return Err(TooMuch);
                }
                let code = shown(code).replace('\t', "    ");
                (!code.trim().is_empty()).then(|| Block::Code(code.trim_end().to_owned()))
            }
            "picture" => {
                let alt = one_line(one["alt"].as_str().unwrap_or_default());
                if alt.chars().count() > WORDS {
                    return Err(TooMuch);
                }
                match self.picture(one["name"].as_str().unwrap_or_default()) {
                    Some(at) => Some(Block::Picture(at, alt)),
                    None if alt.trim().is_empty() => None,
                    None => Some(Block::Paragraph(vec![Part { words: alt, ..Part::default() }])),
                }
            }
            "table" => {
                let head = self.row(&one["head"])?;
                let rows = one["rows"].as_array().map(Vec::as_slice).unwrap_or_default();
                if rows.len() > ROWS {
                    return Err(TooMuch);
                }
                let rows = rows.iter().map(|row| self.row(row)).collect::<Result<Vec<_>, _>>()?;
                (!head.is_empty()).then_some(Block::Table(head, rows))
            }
            _ => None,
        })
    }

    fn inside(&mut self, blocks: &'a Value, deep: usize) -> Result<Vec<Block>, TooMuch> {
        let blocks = blocks.as_array().into_iter().flatten();
        blocks.filter_map(|one| self.block(one, deep + 1).transpose()).collect()
    }

    fn row(&mut self, cells: &Value) -> Result<Vec<Vec<Part>>, TooMuch> {
        let cells = cells.as_array().map(Vec::as_slice).unwrap_or_default();
        self.cells += cells.len();
        if cells.len() > COLUMNS || self.cells > CELLS {
            return Err(TooMuch);
        }
        cells.iter().map(|cell| self.text(cell)).collect()
    }

    /// Empty if nobody would see any of it.
    fn text(&mut self, parts: &Value) -> Result<Vec<Part>, TooMuch> {
        let mut text: Vec<Part> = Vec::new();
        for one in parts.as_array().into_iter().flatten() {
            // Marks on top of a letter are counted there, so none stands at the beginning of a part.
            let words = one_line(one["s"].as_str().unwrap_or_default()).trim_start_matches(on_top).to_owned();
            if words.is_empty() {
                continue;
            }
            let to = one["to"].as_str().filter(|to| self.links < LINKS && can_be_opened(to)).map(str::to_owned);
            self.links += usize::from(to.is_some());
            let is = |look: &str| one[look] == true;
            text.push(Part { words, bold: is("b"), italic: is("i"), code: is("c"), to });
        }
        let words = plain(&text);
        if words.chars().count() > WORDS {
            return Err(TooMuch);
        }
        Ok(if words.trim().is_empty() { Vec::new() } else { text })
    }

    /// Its place among the pictures. One that is not ours, or too much, has none.
    fn picture(&mut self, name: &'a str) -> Option<usize> {
        if let Some(at) = self.places.get(name) {
            return Some(*at);
        }
        let one = self.named.get(name)?;
        let file = one["large"].as_str().filter(|file| is_ours(file))?.to_owned();
        let side = |field: &str| one[field].as_u64().filter(|side| (1..=SIDE.into()).contains(side));
        let (width, height) = (side("width")?, side("height")?);
        if self.pictures.len() >= PICTURES || self.pixels + width * height > PIXELS {
            return None;
        }
        self.pixels += width * height;
        self.pictures.push(Picture { file, width: width as u32, height: height as u32 });
        self.places.insert(name, self.pictures.len() - 1);
        self.places.get(name).copied()
    }
}

fn one_line(text: &str) -> String {
    shown(&text.replace(['\n', '\r', '\t'], " "))
}

/// The name of a copy that weavr.dev made: by what is in it, and in no other folder.
fn is_ours(file: &str) -> bool {
    let name = file.strip_prefix("picture-").and_then(|rest| rest.strip_suffix(".png"));
    name.is_some_and(|name| name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// Whether this is the address of a page that can be read in one way only.
fn can_be_opened(to: &str) -> bool {
    to.is_ascii() && to.len() <= ADDRESS && web_address(to).is_some()
}

impl Readme {
    /// How many blocks are shown before somebody asks for all.
    pub fn first(&self) -> usize {
        let is_picture = |block: &Block| matches!(block, Block::Picture(..));
        let picture = self.blocks.iter().position(is_picture);
        let before = |end: usize| self.blocks[..end].iter().map(weight).sum::<usize>();
        let soon = picture.filter(|at| before(*at) <= SOON);
        let (mut end, mut sum) = (0, 0);
        while end < self.blocks.len() && sum < FIRST {
            sum += if Some(end) == picture { 0 } else { weight(&self.blocks[end]) };
            end += 1;
        }
        end = end.max(soon.map_or(0, |at| at + 1));
        let is_heading = |block: &Block| matches!(block, Block::Heading(..));
        while end > 1 && end < self.blocks.len() && is_heading(&self.blocks[end - 1]) {
            end -= 1;
        }
        // The rest would take less room than the button that shows it.
        let rest: usize = self.blocks[end..].iter().map(weight).sum();
        if rest < 200 { self.blocks.len() } else { end }
    }
}

/// About how much room it takes, in letters.
fn weight(block: &Block) -> usize {
    let inside = |blocks: &[Block]| blocks.iter().map(weight).sum::<usize>();
    match block {
        Block::Heading(_, text) | Block::Paragraph(text) => plain(text).chars().count().max(LIKE_A_LINE),
        Block::Quote(blocks) => inside(blocks),
        Block::Rule => LIKE_A_LINE,
        Block::List(_, items) => items.iter().map(|item| inside(item)).sum(),
        Block::Code(code) => code.lines().count() * LIKE_A_LINE,
        Block::Picture(..) => LIKE_A_PICTURE,
        Block::Table(_, rows) => (rows.len() + 1) * LIKE_A_LINE,
    }
}

impl Picture {
    /// Whether these bytes are a PNG of the size that was said, with only what weavr.dev leaves in
    /// one. What is not is never given to the decoder: it makes room for as much as the head says.
    pub fn is(&self, bytes: &[u8]) -> bool {
        let Some(mut rest) = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n").filter(|_| bytes.len() <= PICTURE) else { return false };
        let mut first = true;
        while let Some((long, after)) = rest.split_first_chunk::<4>() {
            let Some((kind, after)) = after.split_first_chunk::<4>() else { return false };
            // With the sum at its end.
            let Some((body, after)) = after.split_at_checked(u32::from_be_bytes(*long) as usize + 4) else { return false };
            rest = after;
            let size = [self.width.to_be_bytes(), self.height.to_be_bytes()].concat();
            match kind {
                b"IHDR" if first && body.len() == 17 && body.starts_with(&size) => first = false,
                b"PLTE" | b"tRNS" | b"IDAT" if !first => {}
                b"IEND" if !first => return rest.is_empty(),
                _ => return false,
            }
        }
        false
    }
}
