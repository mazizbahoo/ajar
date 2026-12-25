//! The index as one file, read in place: its pages belong to the disk cache, not to the app.
//!
//! Each folder's children are one run sorted by name, and everything beneath a folder is one range.

use super::crawl::{Listing, Root, NONE};
use super::{contains, join, query::name_mask};
use std::collections::HashMap;
use std::io::{self, Write};
use std::ops::Range;

const MAGIC: u64 = u64::from_le_bytes(*b"AJARIDX1");
const HEADER: usize = 72;

pub type Bytes = Box<dyn AsRef<[u8]> + Send + Sync>;

pub struct Snapshot {
    data: Bytes,
    pub root_count: usize,
    pub entry_count: usize,
    pub folder_count: usize,
    pub name_count: usize,
    pub fingerprint: u64,
    pub built_at: f64,
    sections: [Range<usize>; 13],
}

fn sections(entries: usize, folders: usize, blocks: usize, names: usize, bytes: usize) -> Option<[Range<usize>; 13]> {
    let words = entries.div_ceil(64);
    let sizes: [(usize, usize); 13] = [
        (4, entries),
        (4, entries),
        (1, entries),
        (8, words),
        (4, words),
        (4, folders),
        (4, folders),
        (4, folders),
        (4, blocks),
        (4, blocks),
        (4, names),
        (8, names),
        (1, bytes),
    ];
    let mut at = HEADER;
    let mut out: [Range<usize>; 13] = Default::default();
    for (section, (size, count)) in out.iter_mut().zip(sizes) {
        let end = at.checked_add(size.checked_mul(count)?)?;
        *section = at..end;
        at = end.checked_add(7)? & !7;
    }
    Some(out)
}

impl Snapshot {
    /// None for a file that isn't a whole index.
    pub fn open(data: Bytes) -> Option<Self> {
        let bytes = (*data).as_ref();
        let word = |i: usize| Some(u64::from_le_bytes(bytes.get(i * 8..i * 8 + 8)?.try_into().ok()?));
        if word(0)? != MAGIC {
            return None;
        }
        let count = |i: usize| word(i).and_then(|v| usize::try_from(v).ok()).filter(|v| *v <= u32::MAX as usize);
        let (root_count, entry_count, folder_count) = (count(1)?, count(2)?, count(3)?);
        let (blocks, name_count, names) = (count(4)?, count(5)?, count(6)?);
        let sound = root_count > 0
            && root_count <= entry_count
            && folder_count <= entry_count
            && blocks <= folder_count
            && name_count <= entry_count;
        let sections = sections(entry_count, folder_count, blocks, name_count, names)?;
        if !sound || bytes.len() != (sections[12].end + 7) & !7 {
            return None;
        }
        let (fingerprint, built_at) = (word(7)?, f64::from_bits(word(8)?));
        Some(Self { root_count, entry_count, folder_count, name_count, fingerprint, built_at, sections, data })
    }
    fn section(&self, i: usize) -> &[u8] {
        &(*self.data).as_ref()[self.sections[i].clone()]
    }
    /// Every column at once, so a scan looks the file up a single time.
    pub fn view(&self) -> View<'_> {
        let four = |i| self.section(i).as_chunks::<4>().0;
        let eight = |i| self.section(i).as_chunks::<8>().0;
        View {
            root_count: self.root_count,
            entry_count: self.entry_count,
            name_id: four(0),
            mtime: four(1),
            prior: self.section(2),
            directory_bits: eight(3),
            directory_rank: four(4),
            child_start: four(5),
            child_count: four(6),
            subtree_end: four(7),
            block_start: four(8),
            block_owner: four(9),
            name_end: four(10),
            name_mask: eight(11),
            names: self.section(12),
        }
    }
}

type U32s<'a> = &'a [[u8; 4]];
type U64s<'a> = &'a [[u8; 8]];
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub root_count: usize,
    pub entry_count: usize,
    name_id: U32s<'a>,
    mtime: U32s<'a>,
    prior: &'a [u8],
    directory_bits: U64s<'a>,
    /// Folders are numbered in entry order; this counts those before each word.
    directory_rank: U32s<'a>,
    child_start: U32s<'a>,
    child_count: U32s<'a>,
    subtree_end: U32s<'a>,
    block_start: U32s<'a>,
    block_owner: U32s<'a>,
    name_end: U32s<'a>,
    name_mask: U64s<'a>,
    names: &'a [u8],
}
#[inline(always)]
fn at(s: U32s, i: usize) -> usize {
    u32::from_le_bytes(s[i]) as usize
}
impl<'a> View<'a> {
    pub fn name_id(&self, i: usize) -> usize {
        at(self.name_id, i)
    }
    pub fn mtime(&self, i: usize) -> u32 {
        u32::from_le_bytes(self.mtime[i])
    }
    pub fn prior(&self, i: usize) -> i8 {
        self.prior[i] as i8
    }
    pub fn mask(&self, id: usize) -> u64 {
        u64::from_le_bytes(self.name_mask[id])
    }
    pub fn name_of_id(&self, id: usize) -> &'a [u8] {
        let start = if id == 0 { 0 } else { at(self.name_end, id - 1) };
        &self.names[start..at(self.name_end, id)]
    }
    pub fn name(&self, i: usize) -> &'a [u8] {
        self.name_of_id(self.name_id(i))
    }
    pub fn text(&self, i: usize) -> &'a str {
        std::str::from_utf8(self.name(i)).unwrap_or_default()
    }
    pub fn is_directory(&self, i: usize) -> bool {
        u64::from_le_bytes(self.directory_bits[i >> 6]) & (1 << (i & 63)) != 0
    }
    fn rank(&self, i: usize) -> usize {
        if i >= self.entry_count {
            return self.child_start.len();
        }
        let below = u64::from_le_bytes(self.directory_bits[i >> 6]) & ((1u64 << (i & 63)) - 1);
        at(self.directory_rank, i >> 6) + below.count_ones() as usize
    }
    fn folder(&self, i: usize) -> Option<usize> {
        self.is_directory(i).then(|| self.rank(i))
    }
    pub fn children(&self, i: usize) -> Range<usize> {
        self.folder(i).map_or(0..0, |f| self.children_of_folder(f))
    }
    pub fn children_of_folder(&self, folder: usize) -> Range<usize> {
        let start = at(self.child_start, folder);
        start..start + at(self.child_count, folder)
    }
    pub fn folders(&self, range: Range<usize>) -> Range<usize> {
        self.rank(range.start)..self.rank(range.end)
    }
    pub fn each_folder(&self, range: Range<usize>, mut f: impl FnMut(usize, usize)) {
        let mut folder = self.rank(range.start);
        for i in range {
            if self.is_directory(i) {
                f(i, folder);
                folder += 1;
            }
        }
    }
    pub fn subtree(&self, i: usize) -> Range<usize> {
        self.folder(i).map_or(0..0, |f| at(self.child_start, f)..at(self.subtree_end, f))
    }
    pub fn roots(&self) -> Vec<String> {
        (0..self.root_count).map(|i| self.text(i).to_owned()).collect()
    }
    /// Only where each run starts is stored, not a parent for every entry.
    fn parent(&self, i: usize) -> usize {
        let after = self.block_start.partition_point(|s| u32::from_le_bytes(*s) as usize <= i);
        at(self.block_owner, after - 1)
    }
    pub fn path(&self, i: usize) -> String {
        let (mut parts, mut current) = (vec![], i);
        while current >= self.root_count {
            parts.push(self.text(current));
            current = self.parent(current);
        }
        let root = self.text(current);
        if parts.is_empty() {
            return root.into();
        }
        parts.reverse();
        join(root, &parts.join("/"))
    }
    pub fn lookup(&self, path: &str) -> Option<usize> {
        let root = (0..self.root_count).find(|r| contains(self.text(*r), path))?;
        let mut current = root;
        for part in path[self.name(root).len()..].split('/').filter(|p| !p.is_empty()) {
            let range = self.children(current);
            let (mut low, mut high) = (range.start, range.end);
            loop {
                if low >= high {
                    return None;
                }
                let middle = (low + high) / 2;
                match self.name(middle).cmp(part.as_bytes()) {
                    std::cmp::Ordering::Equal => {
                        current = middle;
                        break;
                    }
                    std::cmp::Ordering::Less => low = middle + 1,
                    std::cmp::Ordering::Greater => high = middle,
                }
            }
        }
        Some(current)
    }
}

#[derive(Default)]
struct Layout {
    name_id: Vec<u32>,
    mtime: Vec<u32>,
    prior: Vec<u8>,
    directory_bits: Vec<u64>,
    child_start: Vec<u32>,
    child_count: Vec<u32>,
    subtree_end: Vec<u32>,
    block_start: Vec<u32>,
    block_owner: Vec<u32>,
    ids: HashMap<Box<[u8]>, u32>,
    name_end: Vec<u32>,
    name_mask: Vec<u64>,
    names: Vec<u8>,
}
struct Frame {
    folder: usize,
    start: usize,
    listing: Listing,
    cursor: usize,
    next_folder: usize,
}
impl Layout {
    fn append(&mut self, name: &[u8], is_directory: bool, mtime: u32, prior: i8) {
        let slot = self.name_id.len();
        let id = match self.ids.get(name) {
            Some(id) => *id,
            None => {
                let id = self.name_end.len() as u32;
                self.ids.insert(name.into(), id);
                self.names.extend_from_slice(name);
                self.name_end.push(self.names.len() as u32);
                self.name_mask.push(name_mask(name));
                id
            }
        };
        self.name_id.push(id);
        self.mtime.push(mtime);
        self.prior.push(prior as u8);
        if slot >> 6 == self.directory_bits.len() {
            self.directory_bits.push(0);
        }
        if is_directory {
            self.directory_bits[slot >> 6] |= 1 << (slot & 63);
            self.child_start.push(0);
            self.child_count.push(0);
            self.subtree_end.push(0);
        }
    }
    fn open(&mut self, listing: Listing, folder: usize, owner: usize) -> Frame {
        let (start, next_folder) = (self.name_id.len(), self.child_start.len());
        let listing = listing.sorted();
        for e in &listing.entries {
            self.append(listing.name(e), e.is_directory, e.mtime, e.prior);
        }
        self.child_start[folder] = start as u32;
        self.child_count[folder] = listing.entries.len() as u32;
        if !listing.entries.is_empty() {
            self.block_start.push(start as u32);
            self.block_owner.push(owner as u32);
        }
        Frame { folder, start, listing, cursor: 0, next_folder }
    }
    fn lay(&mut self, mut listings: Vec<Listing>, roots: &[Root]) {
        for (path, prior) in roots {
            self.append(path.as_bytes(), true, 0, *prior);
        }
        for root in 0..roots.len() {
            let mut stack = vec![self.open(std::mem::take(&mut listings[root]), root, root)];
            while let Some(top) = stack.last_mut() {
                let Some(e) = top.listing.entries.get(top.cursor).copied() else {
                    self.subtree_end[top.folder] = self.name_id.len() as u32;
                    stack.pop();
                    continue;
                };
                top.cursor += 1;
                if !e.is_directory {
                    continue;
                }
                let (folder, owner) = (top.next_folder, top.start + top.cursor - 1);
                top.next_folder += 1;
                if e.child != NONE {
                    let frame = self.open(std::mem::take(&mut listings[e.child as usize]), folder, owner);
                    stack.push(frame);
                }
            }
        }
    }
}

pub fn write(crawl: Vec<Listing>, roots: &[Root], fingerprint: u64, built_at: f64, to: &mut dyn Write) -> io::Result<()> {
    let mut l = Layout::default();
    l.lay(crawl, roots);
    if l.name_id.len() >= u32::MAX as usize || l.names.len() >= u32::MAX as usize {
        return Err(io::Error::other("too many files for one index"));
    }
    let mut rank = 0;
    let ranks: Vec<u32> = l
        .directory_bits
        .iter()
        .map(|w| {
            let before = rank;
            rank += w.count_ones();
            before
        })
        .collect();
    let counts =
        [roots.len(), l.name_id.len(), l.child_start.len(), l.block_start.len(), l.name_end.len(), l.names.len()];
    to.write_all(&MAGIC.to_le_bytes())?;
    for c in counts {
        to.write_all(&(c as u64).to_le_bytes())?;
    }
    to.write_all(&fingerprint.to_le_bytes())?;
    to.write_all(&built_at.to_bits().to_le_bytes())?;
    let mut padded = |parts: &mut dyn Iterator<Item = &[u8]>| -> io::Result<()> {
        let mut length = 0;
        for p in parts {
            to.write_all(p)?;
            length += p.len();
        }
        to.write_all(&[0; 8][..(8 - length % 8) % 8])
    };
    let four = |v: &[u32]| v.iter().map(|n| n.to_le_bytes()).collect::<Vec<_>>();
    let eight = |v: &[u64]| v.iter().map(|n| n.to_le_bytes()).collect::<Vec<_>>();
    padded(&mut four(&l.name_id).iter().map(|b| &b[..]))?;
    padded(&mut four(&l.mtime).iter().map(|b| &b[..]))?;
    padded(&mut std::iter::once(&l.prior[..]))?;
    padded(&mut eight(&l.directory_bits).iter().map(|b| &b[..]))?;
    for column in [&ranks, &l.child_start, &l.child_count, &l.subtree_end, &l.block_start, &l.block_owner, &l.name_end] {
        padded(&mut four(column).iter().map(|b| &b[..]))?;
    }
    padded(&mut eight(&l.name_mask).iter().map(|b| &b[..]))?;
    padded(&mut std::iter::once(&l.names[..]))
}
