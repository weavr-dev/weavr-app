//! The icon in a Windows program, read from the file itself: only its headers and resources, for
//! such a program can have hundreds of megabytes.
use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

/// A resource larger than this is not read: none that an icon needs is.
const MOST: u32 = 4 << 20;
const ICON: u32 = 3;
const GROUP: u32 = 14;
const VERSION: u32 = 16;
/// The icon is drawn small; the next larger one is still sharp with larger text in Windows.
const WANTED: u32 = 32;

/// As the content of an `.ico` file. `None` as well when what the program says about itself does
/// not have `name` in it: then its icon is somebody else's, as that of the runtime it is made with.
pub fn of(program: &mut (impl Read + Seek), name: &str) -> Option<Vec<u8>> {
    let mut r = resources(program)?;
    let wide: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    if wide.is_empty() || !r.find(VERSION, None)?.windows(wide.len()).any(|w| w == wide) {
        return None;
    }
    let group = r.find(GROUP, None)?;
    let count = usize::from(short(&group, 4)?);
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
    ico.extend_from_slice(&picture);
    Some(ico)
}

/// The icon of the Windows program called `program` in the first folder of `path` that has one, for
/// an agent that the service names. What starts something else through the command shell has the
/// icon of another program, so only an `.exe` counts.
pub fn on(path: &OsStr, program: &str, name: &str) -> Option<Vec<u8>> {
    let is_name = !program.is_empty() && !program.contains(['/', '\\', ':']) && program != "..";
    let folders = std::env::split_paths(path).filter(|folder| is_name && folder.is_absolute());
    let mut files = folders.map(|folder| folder.join(format!("{program}.exe")));
    of(&mut File::open(files.find(|file| file.is_file())?).ok()?, name)
}

/// Where the resources of a program are.
fn resources<P: Read + Seek>(program: &mut P) -> Option<Resources<'_, P>> {
    let head = read(program, 0, 64)?;
    let at = u64::from(long(&head, 0x3C)?);
    let coff = read(program, at, 24)?;
    if !head.starts_with(b"MZ") || !coff.starts_with(b"PE\0\0") {
        return None;
    }
    let (sections, options) = (short(&coff, 6)?, short(&coff, 20)?);
    let optional = read(program, at + 24, usize::from(options))?;
    let directory = if short(&optional, 0)? == 0x20B { 112 } else { 96 } + 2 * 8;
    let starts = long(&optional, directory)?;
    let table = read(program, at + 24 + u64::from(options), usize::from(sections) * 40)?;
    let section = table.as_chunks::<40>().0.iter().map(<[u8; 40]>::as_slice).find(|s| {
        let (address, length) = (long(s, 12).unwrap_or(0), long(s, 16).unwrap_or(0));
        starts > 0 && (address..address.saturating_add(length)).contains(&starts)
    })?;
    let skipped = starts - long(section, 12)?;
    let (length, from) = (long(section, 16)? - skipped, u64::from(long(section, 20)?) + u64::from(skipped));
    Some(Resources { program, from, length, starts })
}

fn read(program: &mut (impl Read + Seek), at: u64, length: usize) -> Option<Vec<u8>> {
    let mut part = vec![0; length];
    program.seek(SeekFrom::Start(at)).ok()?;
    program.read_exact(&mut part).ok()?;
    Some(part)
}

/// Read piece by piece: a program may carry a whole installation beside its icon.
struct Resources<'a, P> {
    program: &'a mut P,
    /// Where they begin in the file, and how long they are.
    from: u64,
    length: u32,
    /// The address at which they are when it runs.
    starts: u32,
}

impl<P: Read + Seek> Resources<'_, P> {
    fn part(&mut self, at: u32, length: u32) -> Option<Vec<u8>> {
        let is_in = length <= MOST && at.checked_add(length)? <= self.length;
        is_in.then(|| read(self.program, self.from + u64::from(at), length as usize))?
    }

    /// A resource of this kind, by its number or the first; in the first of its languages.
    fn find(&mut self, kind: u32, number: Option<u32>) -> Option<Vec<u8>> {
        let of_kind = self.below(0, Some(kind))?;
        let one = self.below(of_kind, number)?;
        let leaf = self.below(one, None)?;
        let leaf = self.part(leaf, 8)?;
        self.part(long(&leaf, 0)?.checked_sub(self.starts)?, long(&leaf, 4)?)
    }

    /// Where an entry of the directory at `at` leads to: the one with this number, or the first.
    fn below(&mut self, at: u32, number: Option<u32>) -> Option<u32> {
        let head = self.part(at, 16)?;
        let count = u32::from(short(&head, 12)?) + u32::from(short(&head, 14)?);
        let entries = self.part(at.checked_add(16)?, count * 8)?;
        let mut entries = entries.as_chunks::<8>().0.iter().map(<[u8; 8]>::as_slice);
        let entry = entries.find(|e| number.is_none_or(|n| long(e, 0) == Some(n)))?;
        Some(long(entry, 4)? & 0x7FFF_FFFF)
    }
}

fn short(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn long(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}
