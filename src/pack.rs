//! conforms: web-a-pack-opens-whole-or-not-at-all
//!
//! **The pack file** (Spec 7.13): one plain tar file that holds `manifest.json` first and then
//! each run's file, compressed by itself, so that any machine opens it with `tar` and `gzip`.
//!
//! A run is compressed in pieces, each a whole gzip member of whole lines, so that a reader of
//! one range or one line unpacks the pieces it needs and never a run of gigabytes. In memory
//! stand at most one piece plain, one packed, and the manifest.
//!
//! The tar is written here by hand. A header is a function of an entry's name and size alone, so
//! the reader checks a header by making it again, which checks its sum too.
//!
//! An error names what is wrong and never holds a byte of a run's text.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::Path;

use flate2::{Compression, GzBuilder, bufread::GzDecoder};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const FORMAT: &str = "weaver-pack/1";
/// The most plain bytes of a piece, but where one line alone is longer.
pub const PIECE: usize = 4 * 1024 * 1024;
/// The most bytes of a manifest, written or read: room for some terabytes of runs.
const MANIFEST_MOST: u64 = 64 << 20;
const COMPRESSED_WITH: &str = "gzip";
const CHUNK: usize = 1 << 20;

/// Called after each MiB at most that is read or written, with the number of those bytes. It may
/// sleep, and an error of it stops the work with that error.
pub type Step<'a> = &'a mut dyn FnMut(u64) -> io::Result<()>;

/// What the manifest holds that the caller knows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Head {
    pub pack: String,
    pub count: u64,
    pub agent: String,
    pub made_at: String,
    pub made_by: String,
    pub seal: Seal,
    pub before: Option<Before>,
    pub feeds: Vec<Feed>,
    pub missing: Missing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Seal {
    pub sha256: String,
    pub name: String,
    /// The position it covers, where the trace names one.
    pub run: Option<String>,
    pub turn: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Before {
    pub pack: Option<String>,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Feed {
    pub feed: String,
    pub instance: Option<String>,
    pub place: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Missing {
    pub dropped: Vec<Dropped>,
    pub without_save_point: Vec<RunName>,
    pub breaks: Vec<Break>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dropped {
    pub feed: String,
    pub run_n: u64,
    pub by: String,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunName {
    pub feed: String,
    pub run_n: u64,
}

/// Lines that the trace store never held, or could not read as lines, in the
/// server's own sentence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Break {
    pub feed: String,
    pub run_n: u64,
    pub line: u64,
    pub kind: String,
    pub said: String,
}

/// What the manifest says of a run that the caller knows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct About {
    pub feed: String,
    pub run_n: u64,
    pub trace_run: Option<String>,
    pub first_line: u64,
    pub last_line: u64,
    pub ended: String,
    pub started_from: Option<String>,
    pub save_points: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub compressed_with: String,
    #[serde(flatten)]
    pub head: Head,
    pub runs: Vec<Run>,
}

/// One run as the manifest holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub file: String,
    #[serde(flatten)]
    pub about: About,
    pub length: u64,
    pub sha256: String,
    pub packed_length: u64,
    pub pieces: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    /// The number that its first line carries.
    pub first_line: Option<u64>,
    /// Where it begins, from the start of the run's entry.
    pub at: u64,
    pub length: u64,
    pub plain_length: u64,
}

/// One run to pack: what the manifest says of it, and its bytes.
pub struct Source {
    pub about: About,
    pub length: u64,
    pub bytes: Box<dyn Read + Send>,
}

fn bad(what: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.into())
}

/// A feed, an agent and a pack are letters, digits and `-` alone.
fn word(what: &str, text: &str) -> io::Result<()> {
    let fits = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
    if text.is_empty() || !text.bytes().all(fits) {
        return Err(bad(format!("{what} is not letters, digits and `-`")));
    }
    Ok(())
}

/// A run's name in the tar, which a `ustar` header holds up to 100 bytes of.
fn entry_name(feed: &str, run_n: u64) -> io::Result<String> {
    word("a feed", feed)?;
    let name = format!("runs/{feed}/run-{run_n}.ndjson.gz");
    if name.len() > 100 {
        return Err(bad("a feed's name is too long for the tar"));
    }
    Ok(name)
}

/// **What a manifest must hold to be read or written**: the format, names that are safe in a
/// path, each run once, and pieces that follow each other and add up to the run.
fn check(manifest: &Manifest) -> io::Result<()> {
    if manifest.format != FORMAT {
        return Err(bad("the pack is of another format than weaver-pack/1"));
    }
    if manifest.compressed_with != COMPRESSED_WITH {
        return Err(bad("the pack is compressed with another program than gzip"));
    }
    word("the agent", &manifest.head.agent)?;
    let digits = manifest.head.pack.strip_prefix("tp-").unwrap_or_default();
    if digits.len() != 16 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad("the pack's number is not `tp-` and 16 hex digits"));
    }
    let mut seen = HashSet::new();
    for run in &manifest.runs {
        let name = entry_name(&run.about.feed, run.about.run_n)?;
        if run.file != name || !seen.insert(name) {
            return Err(bad("a run's name in the tar is wrong or stands twice"));
        }
        let disagree = || bad(format!("the pieces of {} do not agree", run.file));
        let (mut at, mut plain) = (0u64, 0u64);
        for piece in &run.pieces {
            // Deflate makes at most 1032 bytes of one, so a larger claim is false.
            if piece.at != at
                || piece.length == 0
                || piece.plain_length == 0
                || piece.plain_length > piece.length.saturating_mul(1032)
            {
                return Err(disagree());
            }
            at = at.checked_add(piece.length).ok_or_else(disagree)?;
            plain = plain.checked_add(piece.plain_length).ok_or_else(disagree)?;
        }
        // An empty run's entry is one empty member, which is no piece.
        if (at != run.packed_length && !run.pieces.is_empty()) || plain != run.length {
            return Err(disagree());
        }
    }
    Ok(())
}

/// A `ustar` header: a plain file of mode 0600, owner and group 0, time 0. A size of 8 GiB or
/// more is in the base-256 form.
pub(crate) fn header(name: &str, size: u64) -> [u8; 512] {
    let mut h = [0; 512];
    h[..name.len()].copy_from_slice(name.as_bytes());
    h[100..124].copy_from_slice(b"0000600\x000000000\x000000000\0");
    if size < 1 << 33 {
        h[124..136].copy_from_slice(format!("{size:011o}\0").as_bytes());
    } else {
        h[124] = 0x80;
        h[128..136].copy_from_slice(&size.to_be_bytes());
    }
    h[136..148].copy_from_slice(b"00000000000\0");
    h[148..156].fill(b' ');
    h[156] = b'0';
    h[257..265].copy_from_slice(b"ustar\x0000");
    let sum: u32 = h.iter().map(|b| u32::from(*b)).sum();
    h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    h
}

fn new_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true).mode(0o600);
    options.open(path)
}

fn put(out: &mut File, bytes: &[u8], step: Step) -> io::Result<()> {
    for chunk in bytes.chunks(CHUNK) {
        out.write_all(chunk)?;
        step(chunk.len() as u64)?;
    }
    Ok(())
}

/// The zeros that fill an entry of `size` bytes to a whole block.
fn pad(out: &mut File, size: u64, step: Step) -> io::Result<()> {
    put(out, &[0; 512][..(size.wrapping_neg() % 512) as usize], step)
}

/// The number that a line carries, where it begins `{"n":<number>,`.
fn number(line: &[u8]) -> Option<u64> {
    let rest = line.strip_prefix(b"{\"n\":")?;
    let digits = &rest[..rest.iter().position(|b| *b == b',')?];
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// A whole gzip member, with no name and time 0.
fn gzip(plain: &[u8]) -> io::Result<Vec<u8>> {
    let mut packer = GzBuilder::new()
        .mtime(0)
        .write(Vec::new(), Compression::default());
    packer.write_all(plain)?;
    packer.finish()
}

/// **One run, compressed into the spool piece by piece.**
fn pack_run(mut from: Source, spool: &mut File, step: Step) -> io::Result<Run> {
    let file = entry_name(&from.about.feed, from.about.run_n)?;
    let wrong = |how| {
        bad(format!(
            "{file}: the source gave {how} bytes than its length"
        ))
    };
    let (mut hash, mut given) = (Sha256::new(), 0u64);
    // Adds at most a chunk to `held`, and says whether the source has ended.
    let mut read = |held: &mut Vec<u8>, step: Step| -> io::Result<bool> {
        let n = (&mut from.bytes).take(CHUNK as u64).read_to_end(held)?;
        given += n as u64;
        if given > from.length {
            return Err(wrong("more"));
        }
        hash.update(&held[held.len() - n..]);
        if n > 0 {
            step(n as u64)?;
        }
        Ok(n < CHUNK)
    };
    let newline = |b: &u8| *b == b'\n';
    let (mut held, mut end) = (Vec::new(), false);
    let (mut pieces, mut at) = (Vec::new(), 0u64);
    loop {
        while !end && held.len() < PIECE {
            end = read(&mut held, &mut *step)?;
        }
        if held.is_empty() {
            break;
        }
        let cut = if end && held.len() <= PIECE {
            held.len()
        } else if let Some(last) = held[..PIECE].iter().rposition(newline) {
            last + 1
        } else {
            // One line longer than a piece: it goes alone. Only new bytes are searched.
            let mut from = PIECE;
            loop {
                if let Some(next) = held[from..].iter().position(newline) {
                    break from + next + 1;
                }
                if end {
                    break held.len();
                }
                from = held.len();
                end = read(&mut held, &mut *step)?;
            }
        };
        let packed = gzip(&held[..cut])?;
        put(spool, &packed, &mut *step)?;
        pieces.push(Piece {
            first_line: number(&held[..cut]),
            at,
            length: packed.len() as u64,
            plain_length: cut as u64,
        });
        at += packed.len() as u64;
        held.drain(..cut);
    }
    if given != from.length {
        return Err(wrong("fewer"));
    }
    // An empty run has no piece, but `gzip` refuses a file of no bytes.
    if pieces.is_empty() {
        let empty = gzip(&[])?;
        put(spool, &empty, step)?;
        at = empty.len() as u64;
    }
    Ok(Run {
        file,
        about: from.about,
        length: given,
        sha256: format!("{:x}", hash.finalize()),
        packed_length: at,
        pieces,
    })
}

/// Writes the pack at `part` (made new, 0600, never over an existing file) through a spool file
/// beside it, `<part>.runs`, whose name is gone as soon as it is open. The part file and its name
/// are synced before `Ok`. A source that gives more or fewer bytes than `length` is refused. On
/// an error the part file is removed.
pub fn write(part: &Path, head: Head, runs: Vec<Source>, step: Step) -> io::Result<Manifest> {
    let manifest = Manifest {
        format: FORMAT.into(),
        compressed_with: COMPRESSED_WITH.into(),
        head,
        runs: Vec::new(),
    };
    check(&manifest)?;
    let mut out = new_file(part)?;
    let done = fill(part, &mut out, manifest, runs, step);
    if done.is_err() {
        // The first error is the one to tell.
        let _ = fs::remove_file(part);
    }
    done
}

fn fill(
    part: &Path,
    out: &mut File,
    mut manifest: Manifest,
    runs: Vec<Source>,
    step: Step,
) -> io::Result<Manifest> {
    let mut beside = part.as_os_str().to_owned();
    beside.push(".runs");
    // A spool that a dead writer left is ours, since we hold the part file's name.
    match fs::remove_file(&beside) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut spool = new_file(beside.as_ref())?;
    fs::remove_file(&beside)?;
    for source in runs {
        let run = pack_run(source, &mut spool, &mut *step)?;
        manifest.runs.push(run);
    }
    check(&manifest)?;
    let json = serde_json::to_vec(&manifest)?;
    let size = json.len() as u64;
    if size > MANIFEST_MOST {
        return Err(bad("the manifest is too large: pack fewer runs"));
    }
    put(out, &header("manifest.json", size), &mut *step)?;
    put(out, &json, &mut *step)?;
    pad(out, size, &mut *step)?;
    spool.rewind()?;
    let mut chunk = vec![0; CHUNK];
    for run in &manifest.runs {
        put(out, &header(&run.file, run.packed_length), &mut *step)?;
        let mut left = run.packed_length;
        while left > 0 {
            let part = &mut chunk[..left.min(CHUNK as u64) as usize];
            spool.read_exact(part)?;
            put(out, part, &mut *step)?;
            left -= part.len() as u64;
        }
        pad(out, run.packed_length, &mut *step)?;
    }
    // Two zero blocks, and on to a whole record.
    let at = out.stream_position()?;
    let end = (at + 1024).next_multiple_of(10240);
    put(out, &vec![0; (end - at) as usize], step)?;
    out.sync_all()?;
    let folder = part.parent().filter(|p| !p.as_os_str().is_empty());
    File::open(folder.unwrap_or(Path::new(".")))?.sync_all()?;
    Ok(manifest)
}

fn read_at(file: &File, into: &mut [u8], at: u64) -> io::Result<()> {
    file.read_exact_at(into, at).map_err(|e| match e.kind() {
        io::ErrorKind::UnexpectedEof => bad("the pack is cut short"),
        _ => e,
    })
}

fn expect_header(file: &File, at: u64, name: &str, size: u64) -> io::Result<()> {
    let mut block = [0; 512];
    read_at(file, &mut block, at)?;
    if block != header(name, size) {
        return Err(bad(format!("the header of {name} is not as written")));
    }
    Ok(())
}

/// The manifest of the pack, checked, and how many bytes it has.
fn read_manifest(file: &File) -> io::Result<(Manifest, u64)> {
    let mut field = [0; 11];
    read_at(file, &mut field, 124)?;
    let size = std::str::from_utf8(&field)
        .ok()
        .and_then(|text| u64::from_str_radix(text, 8).ok())
        .filter(|size| *size <= MANIFEST_MOST && *size <= file.metadata().map_or(0, |m| m.len()))
        .ok_or_else(|| bad("the manifest's size is not one of this pack"))?;
    expect_header(file, 0, "manifest.json", size)?;
    let mut json = vec![0; size as usize];
    read_at(file, &mut json, 512)?;
    // Not serde's own words, which can quote what it read.
    let unread =
        |e: serde_json::Error| bad(format!("the manifest is unreadable at {}", e.column()));
    // The format first, so that another one is named and not called unreadable.
    #[derive(Deserialize)]
    struct Kind {
        format: String,
    }
    if serde_json::from_slice::<Kind>(&json)
        .map_err(unread)?
        .format
        != FORMAT
    {
        return Err(bad("the pack is of another format than weaver-pack/1"));
    }
    let manifest = serde_json::from_slice(&json).map_err(unread)?;
    check(&manifest)?;
    Ok((manifest, size))
}

/// An open pack. The manifest is read and checked; no run is unpacked.
pub struct Pack {
    file: File,
    manifest: Manifest,
    /// Where each run's bytes begin in the file, in the manifest's order.
    starts: Vec<u64>,
}

impl Pack {
    pub fn open(path: &Path) -> io::Result<Pack> {
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        let (manifest, manifest_size) = read_manifest(&file)?;
        let past = || bad("the pack is cut short");
        let mut at = 512 + manifest_size.next_multiple_of(512);
        let mut starts = Vec::new();
        for run in &manifest.runs {
            expect_header(&file, at, &run.file, run.packed_length)?;
            let data = at + 512;
            at = data
                .checked_add(run.packed_length)
                .and_then(|end| end.checked_next_multiple_of(512))
                .filter(|end| *end <= size)
                .ok_or_else(past)?;
            starts.push(data);
        }
        let ends = || bad("the pack does not end as written");
        if (at + 1024).next_multiple_of(10240) != size {
            return Err(ends());
        }
        let mut end = vec![0; (size - at) as usize];
        read_at(&file, &mut end, at)?;
        if end.iter().any(|b| *b != 0) {
            return Err(ends());
        }
        Ok(Pack {
            file,
            manifest,
            starts,
        })
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The run `run_n` of the feed, or none where the pack does not hold it.
    pub fn run(&self, feed: &str, run_n: u64) -> io::Result<Option<PackedRun>> {
        let wanted = |run: &Run| run.about.feed == feed && run.about.run_n == run_n;
        let Some(i) = self.manifest.runs.iter().position(wanted) else {
            return Ok(None);
        };
        let run = self.manifest.runs[i].clone();
        let mut next = 0;
        let starts = run.pieces.iter().map(|piece| {
            let start = next;
            next += piece.plain_length;
            start
        });
        Ok(Some(PackedRun {
            file: self.file.try_clone()?,
            data: self.starts[i],
            starts: starts.collect(),
            run,
            held: None,
            place: 0,
        }))
    }
}

/// One run in a pack, read as if it were its plain file.
pub struct PackedRun {
    file: File,
    data: u64,
    run: Run,
    /// Where each piece begins in the plain run.
    starts: Vec<u64>,
    /// The last piece unpacked, and its number.
    held: Option<(usize, Vec<u8>)>,
    /// The place of [`Read`].
    place: u64,
}

impl PackedRun {
    /// The plain length.
    pub fn len(&self) -> u64 {
        self.run.length
    }

    pub fn is_empty(&self) -> bool {
        self.run.length == 0
    }

    /// Of the whole plain run, as the manifest names it.
    pub fn sha256(&self) -> &str {
        &self.run.sha256
    }

    pub fn packed_len(&self) -> u64 {
        self.run.packed_length
    }

    /// Piece `i` plain, from memory where it was the last one asked. It must unpack to exactly
    /// its `plain_length`, and no more than one byte past that is ever held.
    fn piece(&mut self, i: usize) -> io::Result<&[u8]> {
        let plain = match self.held.take() {
            Some((held, plain)) if held == i => plain,
            _ => {
                let piece = &self.run.pieces[i];
                let wrong = || bad(format!("piece {i} of {} does not unpack", self.run.file));
                let mut packed = vec![0; usize::try_from(piece.length).map_err(|_| wrong())?];
                read_at(&self.file, &mut packed, self.data + piece.at)?;
                let mut unpacker = GzDecoder::new(&packed[..]);
                let mut plain = Vec::new();
                (&mut unpacker)
                    .take(piece.plain_length.saturating_add(1))
                    .read_to_end(&mut plain)
                    .map_err(|_| wrong())?;
                if plain.len() as u64 != piece.plain_length || !unpacker.into_inner().is_empty() {
                    return Err(wrong());
                }
                plain
            }
        };
        Ok(&self.held.insert((i, plain)).1)
    }

    /// Fills `into` from `offset`; past the end is `UnexpectedEof`, whole. Unpacks only the
    /// pieces it needs and keeps the last one unpacked. Does not move the place of [`Read`].
    pub fn read_exact_at(&mut self, offset: u64, into: &mut [u8]) -> io::Result<()> {
        let end = offset.checked_add(into.len() as u64);
        if end.is_none_or(|end| end > self.len()) {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let mut done = 0;
        while done < into.len() {
            let at = offset + done as u64;
            let i = self.starts.partition_point(|start| *start <= at) - 1;
            let from = (at - self.starts[i]) as usize;
            let plain = &self.piece(i)?[from..];
            let n = plain.len().min(into.len() - done);
            into[done..done + n].copy_from_slice(&plain[..n]);
            done += n;
        }
        Ok(())
    }

    /// The line whose number is `n`, without its newline, from the one piece that can hold it,
    /// or from one of those after it whose first line carries no number.
    pub fn line(&mut self, n: u64) -> io::Result<Option<Vec<u8>>> {
        let may_hold = |piece: &Piece| piece.first_line.is_some_and(|first| first <= n);
        let pieces = &self.run.pieces;
        let from = pieces.iter().rposition(may_hold).unwrap_or(0);
        let unnumbered = |piece: &&Piece| piece.first_line.is_none();
        let more = pieces.iter().skip(from + 1).take_while(unnumbered).count();
        let head = format!("{{\"n\":{n},");
        for i in from..(from + 1 + more).min(pieces.len()) {
            let mut lines = self.piece(i)?.split_inclusive(|b| *b == b'\n');
            if let Some(line) = lines.find(|line| line.starts_with(head.as_bytes())) {
                return Ok(Some(line.strip_suffix(b"\n").unwrap_or(line).to_vec()));
            }
        }
        Ok(None)
    }
}

/// The whole run, from the start.
impl Read for PackedRun {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let n = (self.len() - self.place).min(into.len() as u64) as usize;
        self.read_exact_at(self.place, &mut into[..n])?;
        self.place += n as u64;
        Ok(n)
    }
}

/// Reads the run back and compares it with `loose`, byte for byte, and with the manifest's length
/// and SHA-256. An error names the place of the first difference, counted from 0.
pub fn compare(run: &mut PackedRun, loose: &mut dyn Read, step: Step) -> io::Result<()> {
    let (mut hash, mut at) = (Sha256::new(), 0u64);
    let (mut theirs, mut ours) = (Vec::new(), Vec::new());
    loop {
        theirs.clear();
        (&mut *loose).take(CHUNK as u64).read_to_end(&mut theirs)?;
        let n = (theirs.len() as u64).min(run.len() - at) as usize;
        ours.resize(n, 0);
        run.read_exact_at(at, &mut ours)?;
        if let Some(i) = ours.iter().zip(&theirs).position(|(a, b)| a != b) {
            let place = at + i as u64;
            return Err(bad(format!("the loose file differs at byte {place}")));
        }
        at += n as u64;
        if theirs.len() > n {
            return Err(bad(format!(
                "the loose file is longer: it goes past byte {at}"
            )));
        }
        if theirs.is_empty() {
            break;
        }
        hash.update(&ours);
        step(n as u64)?;
    }
    if at < run.len() {
        return Err(bad(format!(
            "the loose file is shorter: it ends at byte {at}"
        )));
    }
    if format!("{:x}", hash.finalize()) != run.run.sha256 {
        return Err(bad("the run's SHA-256 is not the manifest's"));
    }
    Ok(())
}

/// The SHA-256 of a whole file, in lower case hex, and its length.
pub fn digest(path: &Path, step: Step) -> io::Result<(String, u64)> {
    let mut file = File::open(path)?;
    let (mut hash, mut length) = (Sha256::new(), 0u64);
    let mut chunk = Vec::new();
    loop {
        chunk.clear();
        (&mut file).take(CHUNK as u64).read_to_end(&mut chunk)?;
        if chunk.is_empty() {
            return Ok((format!("{:x}", hash.finalize()), length));
        }
        hash.update(&chunk);
        length += chunk.len() as u64;
        step(chunk.len() as u64)?;
    }
}
