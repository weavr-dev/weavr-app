//! The icon in a Windows program, read from the file itself: only its headers and resources, for
//! such a program can have hundreds of megabytes.
use std::io::{Read, Seek, SeekFrom};

/// Resources larger than this are not looked at.
const MOST: u32 = 16 << 20;
const ICON: u32 = 3;
const GROUP: u32 = 14;
const VERSION: u32 = 16;
/// The icon is drawn small; the next larger one is still sharp with larger text in Windows.
const WANTED: u32 = 32;

/// As the content of an `.ico` file. `None` as well when what the program says about itself does
/// not have `name` in it: then its icon is somebody else's, as that of the runtime it is made with.
pub fn of(program: &mut (impl Read + Seek), name: &str) -> Option<Vec<u8>> {
    let (data, starts) = resources(program)?;
    let r = Resources { data: &data, starts };
    let wide: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    if wide.is_empty() || !r.find(VERSION, None)?.windows(wide.len()).any(|w| w == wide) {
        return None;
    }
    let group = r.find(GROUP, None)?;
    let count = usize::from(short(group, 4)?);
    let size = |e: &&[u8]| if e[0] == 0 { 256 } else { u32::from(e[0]) };
    let entries: Vec<&[u8]> = (0..count).filter_map(|i| group.get(6 + i * 14..20 + i * 14)).collect();
    let fits =
        entries.iter().copied().filter(|e| size(e) >= WANTED).min_by_key(|e| (size(e), u16::MAX - short(e, 6).unwrap_or(0)));
    let entry = fits.or_else(|| entries.iter().copied().max_by_key(size))?;
    let picture = r.find(ICON, Some(u32::from(short(entry, 12)?)))?;
    // One picture: the head, its entry, and where it begins.
    let mut ico = vec![0, 0, 1, 0, 1, 0];
    ico.extend_from_slice(&entry[..8]);
    ico.extend_from_slice(&u32::try_from(picture.len()).ok()?.to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(picture);
    Some(ico)
}

/// The resources of a program, and the address at which they are when it runs.
fn resources(program: &mut (impl Read + Seek)) -> Option<(Vec<u8>, u32)> {
    let mut read = |at: u64, length: usize| {
        let mut part = vec![0; length];
        program.seek(SeekFrom::Start(at)).ok()?;
        program.read_exact(&mut part).ok()?;
        Some(part)
    };
    let head = read(0, 64)?;
    let at = u64::from(long(&head, 0x3C)?);
    let coff = read(at, 24)?;
    if !head.starts_with(b"MZ") || !coff.starts_with(b"PE\0\0") {
        return None;
    }
    let (sections, options) = (short(&coff, 6)?, short(&coff, 20)?);
    let optional = read(at + 24, usize::from(options))?;
    let directory = if short(&optional, 0)? == 0x20B { 112 } else { 96 } + 2 * 8;
    let starts = long(&optional, directory)?;
    let table = read(at + 24 + u64::from(options), usize::from(sections) * 40)?;
    let section = table.as_chunks::<40>().0.iter().map(<[u8; 40]>::as_slice).find(|s| {
        let (address, length) = (long(s, 12).unwrap_or(0), long(s, 16).unwrap_or(0));
        starts > 0 && (address..address.saturating_add(length)).contains(&starts)
    })?;
    let skipped = starts - long(section, 12)?;
    let length = long(section, 16)? - skipped;
    let data = (length <= MOST).then(|| read(u64::from(long(section, 20)?) + u64::from(skipped), length as usize))??;
    Some((data, starts))
}

struct Resources<'a> {
    data: &'a [u8],
    starts: u32,
}

impl<'a> Resources<'a> {
    /// A resource of this kind, by its number or the first; in the first of its languages.
    fn find(&self, kind: u32, number: Option<u32>) -> Option<&'a [u8]> {
        let of_kind = self.below(0, Some(kind))?;
        let one = self.below(of_kind, number)?;
        let leaf = self.below(one, None)?;
        let from = long(self.data, leaf)?.checked_sub(self.starts)? as usize;
        self.data.get(from..from.checked_add(long(self.data, leaf + 4)? as usize)?)
    }

    /// Where an entry of the directory at `at` leads to: the one with this number, or the first.
    fn below(&self, at: usize, number: Option<u32>) -> Option<usize> {
        let count = usize::from(short(self.data, at + 12)?) + usize::from(short(self.data, at + 14)?);
        let mut entries = (0..count).map(|i| at + 16 + i * 8);
        let entry = entries.find(|e| number.is_none_or(|n| long(self.data, *e) == Some(n)))?;
        Some((long(self.data, entry + 4)? & 0x7FFF_FFFF) as usize)
    }
}

fn short(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn long(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}
