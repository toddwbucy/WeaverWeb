//! conforms: web-one-path-holds-an-agent-column-or-hooks
//! conforms: web-a-hooks-turns-provenance-is-the-servers-own-listing
//!
//! **An agent's folder for the hooks** (Spec 2.17, 8.4): what `weaver-claude`
//! does in an agent's folder for the hooks' door, the server's own asks
//! alone. `list` is the listing a hooks turn's provenance is taken from;
//! `lay_reference` lays one file read only under `reference/`; `hooks_open`
//! and `hooks_close` give the operator's account its entries in the
//! folder's access lists and take them away.
//!
//! **The access lists are written as the kernel keeps them**, the
//! `system.posix_acl_access` and `system.posix_acl_default` attributes, on a
//! descriptor opened without following a link, and only on what this
//! service's account owns, which is all an owner may change. Every walk
//! starts at the agent's folder's own descriptor and never resolves a path
//! again.

use std::ffi::{CStr, CString};
use std::io::Read;
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::Path;
use std::rc::Rc;

use sha2::{Digest, Sha256};

use super::asks::{Listed, ListedFile, ListedKind, Refusal};
use super::drafts::{Held, STATE_DIR, hex, lay_read_only};
use super::fixtures::REFERENCE_DIR;
use crate::link::dir_at::{Dir, Make};

/// **The most entries a listing names** (Spec 2.17): past them the listing
/// is cut.
pub const LIST_FILES: usize = 4096;
/// **The most bytes a listing hashes** (Spec 2.17): a file past them is
/// named `unhashed`, and the listing is cut.
pub const LIST_HASHED: u64 = 256 << 20;
/// The deepest a listing walks; a folder past it is named `unreadable` and
/// the listing is cut.
pub const LIST_DEPTH: usize = 16;
/// **The most bytes one reference file holds** (Spec 2.17): `facts.md`'s
/// 32 KiB with room, and within the service's request line once JSON has
/// escaped it.
pub const REFERENCE_BOUND: usize = 256 << 10;

/// **A reference file's name**: a lower-case letter or digit first, then
/// lower-case letters, digits, `.`, `_` and `-`, at most 128 bytes. No
/// folder, no link, no hidden name, nothing a staging name could be.
pub fn reference_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 128
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(b))
        && !name.contains(".laying.")
}

/// **The agent's folder, listed** (Spec 2.17), in path order: each regular
/// file with its owner, size and SHA-256, a link named and never followed,
/// what cannot be opened or read named `unreadable`, and past
/// [`LIST_HASHED`] bytes hashed a file named `unhashed`. Past
/// [`LIST_FILES`] entries, [`LIST_HASHED`] bytes or [`LIST_DEPTH`] folders
/// the listing is cut, and says so.
pub(crate) fn list(dir: &Dir) -> Result<Listed, Refusal> {
    let top = Held::of(dir).ok_or_else(|| {
        Refusal::new(
            "unreadable",
            "the agent's folder could not be opened for its listing",
        )
    })?;
    let mut files = Vec::new();
    let mut cut = false;
    let mut hashed = 0u64;
    // **Every entry met counts against the bound** (CodeRabbit on #507),
    // folders and what is not listed among them, not the files alone.
    let mut visited = 0usize;
    let mut stack = vec![(Queued::Open(top), String::new(), 0usize)];
    'walk: while let Some((queued, prefix, depth)) = stack.pop() {
        let held = match queued {
            Queued::Open(held) => Rc::new(held),
            Queued::Named(parent, name, owner) => {
                match parent.open(&name, libc::O_RDONLY | libc::O_DIRECTORY) {
                    Some(sub) => Rc::new(Held(sub)),
                    None => {
                        files.push(unreadable(&prefix, owner));
                        continue;
                    }
                }
            }
        };
        let (mut names, more) = match held.try_names_within(LIST_FILES - visited) {
            Ok(read) => read,
            Err(_) => {
                files.push(unreadable(&prefix, None));
                continue;
            }
        };
        if more {
            cut = true;
        }
        names.sort();
        for name in names {
            visited += 1;
            let Ok(text) = name.to_str() else {
                // A name not UTF-8 is named by what can be said of it.
                files.push(unreadable(&joined(&prefix, &name.to_string_lossy()), None));
                continue;
            };
            let rel = joined(&prefix, text);
            let Some(stat) = held.stat(&name) else {
                files.push(unreadable(&rel, None));
                continue;
            };
            let owner = Some(stat.st_uid);
            let size = u64::try_from(stat.st_size).unwrap_or(0);
            match stat.st_mode & libc::S_IFMT {
                libc::S_IFDIR => {
                    if depth + 1 >= LIST_DEPTH {
                        cut = true;
                        files.push(unreadable(&rel, owner));
                        continue;
                    }
                    stack.push((Queued::Named(Rc::clone(&held), name, owner), rel, depth + 1));
                }
                libc::S_IFLNK => files.push(ListedFile {
                    path: rel,
                    owner,
                    size,
                    kind: ListedKind::Link,
                    sha256: None,
                }),
                libc::S_IFREG => {
                    if hashed.saturating_add(size) > LIST_HASHED {
                        cut = true;
                        files.push(ListedFile {
                            path: rel,
                            owner,
                            size,
                            kind: ListedKind::Unhashed,
                            sha256: None,
                        });
                        continue;
                    }
                    // **Every byte read counts against the bound**
                    // (CodeRabbit on #507), a read that failed or found
                    // the file changed among them.
                    let (digest, read) = match held.open(&name, libc::O_RDONLY | libc::O_NONBLOCK) {
                        Some(fd) => digest_within(fd, LIST_HASHED - hashed),
                        None => (None, 0),
                    };
                    hashed += read;
                    match digest {
                        Some(Digested {
                            sha256,
                            size,
                            owner,
                        }) => {
                            files.push(ListedFile {
                                path: rel,
                                owner: Some(owner),
                                size,
                                kind: ListedKind::File,
                                sha256: Some(sha256),
                            });
                        }
                        None => files.push(unreadable(&rel, owner)),
                    }
                }
                // A socket, a pipe or a device is not a file a session
                // writes, and is not listed.
                _ => {}
            }
        }
        // **Past the bound the walk stops**, the names read within it
        // listed: a folder that held more is the cut.
        if more {
            break 'walk;
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Listed { files, cut })
}

/// **A folder a walk will read**, opened only when its turn comes, so the
/// walk holds a descriptor for each folder on its way down and not one for
/// every folder it has queued (CodeRabbit on #507): the walk's top, open
/// already, or a folder by its parent and its name.
enum Queued<T> {
    Open(Held),
    Named(Rc<Held>, CString, T),
}

fn joined(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}/{name}")
    }
}

fn unreadable(path: &str, owner: Option<u32>) -> ListedFile {
    ListedFile {
        path: if path.is_empty() {
            ".".to_owned()
        } else {
            path.to_owned()
        },
        owner,
        size: 0,
        kind: ListedKind::Unreadable,
        sha256: None,
    }
}

/// An opened regular file's SHA-256 and its length, read whole within
/// `most` bytes; `None` where it is not a regular file, cannot be read or
/// passed `most` while it was read.
/// **A file read whole**: its digest, and its size and owner from the
/// descriptor that was read, never from an earlier stat by name
/// (CodeRabbit on #507).
#[derive(Debug)]
pub(crate) struct Digested {
    pub(crate) sha256: String,
    pub(crate) size: u64,
    pub(crate) owner: u32,
}

/// **A file's digest within `most` bytes**, and the bytes read whether or
/// not it was taken, so a read that failed or found the file changed still
/// counts against the listing's bound.
pub(crate) fn digest_within(fd: OwnedFd, most: u64) -> (Option<Digested>, u64) {
    use std::os::unix::fs::MetadataExt;
    let mut file = std::fs::File::from(fd);
    let Ok(before) = file.metadata() else {
        return (None, 0);
    };
    if !before.is_file() {
        return (None, 0);
    }
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 << 10];
    let mut read = 0u64;
    loop {
        let Ok(n) = file.read(&mut buf) else {
            return (None, read);
        };
        if n == 0 {
            break;
        }
        read += n as u64;
        if read > most {
            return (None, read);
        }
        hasher.update(&buf[..n]);
    }
    // **The bytes and the size are one state of the file**: one written
    // while it was read is named unreadable rather than listed with a
    // digest no state of it had.
    let Ok(after) = file.metadata() else {
        return (None, read);
    };
    let same = after.ino() == before.ino()
        && after.dev() == before.dev()
        && after.len() == before.len()
        && after.mtime() == before.mtime()
        && after.mtime_nsec() == before.mtime_nsec()
        && read == before.len();
    let digested = same.then(|| Digested {
        sha256: hex(&hasher.finalize()),
        size: before.len(),
        owner: before.uid(),
    });
    (digested, read)
}

/// **One reference file laid** (Spec 2.17): `reference/` made where
/// missing, walked without following a link, and `name` laid read only by
/// [`lay_read_only`], the staging copy and rename `lay_state` uses. Answers
/// whether it wrote, an identical copy standing being kept.
pub(crate) fn lay_reference(dir: &Dir, name: &str, bytes: &[u8]) -> Result<bool, Refusal> {
    let failed = |e: &dyn std::fmt::Display| {
        Refusal::new(
            "unreadable",
            format!("the reference file could not be laid: {e}"),
        )
    };
    let at = dir
        .walk(Path::new(REFERENCE_DIR), Make::Yes)
        .map_err(|e| failed(&e))?
        .ok_or_else(|| failed(&"its folder was not made"))?;
    lay_read_only(&at, name, bytes).map_err(|e| failed(&e))
}

// **The access lists' layout**, as the kernel keeps it in the two
// attributes: a version, then entries of a tag, a permission and an id,
// little-endian, sorted by tag and then id.
const ACL_VERSION: u32 = 2;
const USER_OBJ: u16 = 0x01;
const USER: u16 = 0x02;
const GROUP_OBJ: u16 = 0x04;
const GROUP: u16 = 0x08;
const MASK: u16 = 0x10;
const OTHER: u16 = 0x20;
const UNDEFINED: u32 = u32::MAX;
const ACCESS: &CStr = c"system.posix_acl_access";
const DEFAULT: &CStr = c"system.posix_acl_default";

const RWX: u16 = 7;
const RW: u16 = 6;
const RX: u16 = 5;
const R: u16 = 4;

/// One entry of an access list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Entry {
    tag: u16,
    id: u32,
    perm: u16,
}

impl Entry {
    fn of(tag: u16, perm: u16) -> Entry {
        Entry {
            tag,
            id: UNDEFINED,
            perm,
        }
    }
}

fn encode(entries: &[Entry]) -> Vec<u8> {
    let mut sorted = entries.to_vec();
    sorted.sort_by_key(|e| (e.tag, e.id));
    let mut out = ACL_VERSION.to_le_bytes().to_vec();
    for e in sorted {
        out.extend_from_slice(&e.tag.to_le_bytes());
        out.extend_from_slice(&e.perm.to_le_bytes());
        out.extend_from_slice(&e.id.to_le_bytes());
    }
    out
}

fn decode(bytes: &[u8]) -> std::io::Result<Vec<Entry>> {
    let bad = || std::io::Error::other("an access list is not of the kernel's layout");
    if bytes.len() < 4 || !(bytes.len() - 4).is_multiple_of(8) {
        return Err(bad());
    }
    if u32::from_le_bytes(bytes[..4].try_into().map_err(|_| bad())?) != ACL_VERSION {
        return Err(bad());
    }
    Ok(bytes[4..]
        .chunks_exact(8)
        .map(|c| Entry {
            tag: u16::from_le_bytes([c[0], c[1]]),
            perm: u16::from_le_bytes([c[2], c[3]]),
            id: u32::from_le_bytes([c[4], c[5], c[6], c[7]]),
        })
        .collect())
}

/// The access list `name` on `fd`, `None` where none is kept.
pub(crate) fn read_acl(fd: &OwnedFd, name: &CStr) -> std::io::Result<Option<Vec<Entry>>> {
    let mut buf = vec![0u8; 4 + 8 * 64];
    // SAFETY: `fgetxattr` writes at most `buf.len()` bytes into `buf` and
    // reads the NUL-terminated name.
    let n = unsafe {
        libc::fgetxattr(
            fd.as_raw_fd(),
            name.as_ptr(),
            buf.as_mut_ptr().cast(),
            buf.len(),
        )
    };
    if n < 0 {
        let e = std::io::Error::last_os_error();
        return match e.raw_os_error() {
            Some(libc::ENODATA) => Ok(None),
            _ => Err(e),
        };
    }
    buf.truncate(usize::try_from(n).map_err(std::io::Error::other)?);
    decode(&buf).map(Some)
}

fn write_acl(fd: &OwnedFd, name: &CStr, entries: &[Entry]) -> std::io::Result<()> {
    let bytes = encode(entries);
    // SAFETY: `fsetxattr` reads `bytes.len()` bytes from `bytes` and the
    // NUL-terminated name.
    let done = unsafe {
        libc::fsetxattr(
            fd.as_raw_fd(),
            name.as_ptr(),
            bytes.as_ptr().cast(),
            bytes.len(),
            0,
        )
    };
    if done == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

fn remove_acl(fd: &OwnedFd, name: &CStr) -> std::io::Result<()> {
    // SAFETY: `fremovexattr` reads the NUL-terminated name.
    let done = unsafe { libc::fremovexattr(fd.as_raw_fd(), name.as_ptr()) };
    if done == 0 {
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    match e.raw_os_error() {
        Some(libc::ENODATA) => Ok(()),
        _ => Err(e),
    }
}

/// The three entries a mode's bits are.
fn of_mode(mode: u32) -> Vec<Entry> {
    let bits = |shift: u32| u16::try_from((mode >> shift) & 7).unwrap_or(0);
    vec![
        Entry::of(USER_OBJ, bits(6)),
        Entry::of(GROUP_OBJ, bits(3)),
        Entry::of(OTHER, bits(0)),
    ]
}

/// `entries` with the mask set to what its group class holds, or with none
/// where it holds no named entry, so a list that names no one is the
/// mode's bits again.
fn masked(mut entries: Vec<Entry>) -> Vec<Entry> {
    entries.retain(|e| e.tag != MASK);
    let named = entries.iter().any(|e| e.tag == USER || e.tag == GROUP);
    if named {
        let perm = entries
            .iter()
            .filter(|e| matches!(e.tag, GROUP_OBJ | USER | GROUP))
            .fold(0, |acc, e| acc | e.perm);
        entries.push(Entry::of(MASK, perm));
    }
    entries
}

/// **Each group-class entry held to what the mask let it have** (CodeRabbit
/// on #507): a named user's, a named group's and the owning group's rights
/// as they took effect, so a mask [`masked`] sets again never gives any of
/// them more than it had. A list with no mask is as it is.
fn effective(mut entries: Vec<Entry>) -> Vec<Entry> {
    if let Some(mask) = entries.iter().find(|e| e.tag == MASK).map(|e| e.perm) {
        for e in entries
            .iter_mut()
            .filter(|e| matches!(e.tag, GROUP_OBJ | USER | GROUP))
        {
            e.perm &= mask;
        }
    }
    entries
}

fn with_user(entries: Vec<Entry>, uid: u32, perm: u16) -> Vec<Entry> {
    let mut entries: Vec<Entry> = effective(entries)
        .into_iter()
        .filter(|e| !(e.tag == USER && e.id == uid))
        .collect();
    entries.push(Entry {
        tag: USER,
        id: uid,
        perm,
    });
    masked(entries)
}

fn without_user(entries: Vec<Entry>, uid: u32) -> Vec<Entry> {
    masked(
        effective(entries)
            .into_iter()
            .filter(|e| !(e.tag == USER && e.id == uid))
            .collect(),
    )
}

/// The default list an opened folder gives what is made in it: the owner,
/// the operator's account and the drafts group read and write.
fn opened_default(uid: u32) -> Vec<Entry> {
    vec![
        Entry::of(USER_OBJ, RWX),
        Entry {
            tag: USER,
            id: uid,
            perm: RWX,
        },
        Entry::of(GROUP_OBJ, RWX),
        Entry::of(MASK, RWX),
        Entry::of(OTHER, 0),
    ]
}

/// `fd`'s access list, the mode's bits where it keeps none.
fn access_of(fd: &OwnedFd) -> std::io::Result<Vec<Entry>> {
    if let Some(entries) = read_acl(fd, ACCESS)? {
        return Ok(entries);
    }
    let meta = std::fs::File::from(fd.try_clone()?).metadata()?;
    use std::os::unix::fs::MetadataExt;
    Ok(of_mode(meta.mode()))
}

/// **Whether the operator's account holds its entry on `fd`'s access list.**
pub(crate) fn names_user(fd: &OwnedFd, uid: u32) -> std::io::Result<bool> {
    Ok(access_of(fd)?.iter().any(|e| e.tag == USER && e.id == uid))
}

/// What a walk meets: a folder or a file this service's account owns.
struct Met<'a> {
    fd: &'a OwnedFd,
    rel: &'a str,
    folder: bool,
}

/// **Every folder and file in `top` that `owner` owns**, the folder itself
/// first, walked from descriptors without following a link, at most
/// [`LIST_FILES`] entries and [`LIST_DEPTH`] deep. A link is never followed
/// and never met, since an access list is never set through one.
fn each_owned(
    top: Held,
    owner: u32,
    mut each: impl FnMut(Met<'_>) -> std::io::Result<()>,
) -> std::io::Result<()> {
    each(Met {
        fd: &top.0,
        rel: "",
        folder: true,
    })?;
    let mut seen = 0usize;
    let mut stack = vec![(Queued::Open(top), String::new(), 0usize)];
    while let Some((queued, prefix, depth)) = stack.pop() {
        let held = match queued {
            Queued::Open(held) => Rc::new(held),
            // **Opened again at its turn, and the same folder**: one
            // replaced since it was given its entry is passed over.
            Queued::Named(parent, name, stat) => {
                match parent.open(&name, libc::O_RDONLY | libc::O_DIRECTORY) {
                    Some(sub) if still(&sub, &stat) => Rc::new(Held(sub)),
                    _ => continue,
                }
            }
        };
        let (names, more) = held.try_names_within(LIST_FILES - seen)?;
        if more {
            return Err(std::io::Error::other(format!(
                "the agent's folder holds more than {LIST_FILES} entries"
            )));
        }
        for name in names {
            seen += 1;
            if seen > LIST_FILES {
                return Err(std::io::Error::other(format!(
                    "the agent's folder holds more than {LIST_FILES} entries"
                )));
            }
            let Some(stat) = held.stat(&name) else {
                continue;
            };
            if stat.st_uid != owner {
                continue;
            }
            let rel = joined(&prefix, &name.to_string_lossy());
            match stat.st_mode & libc::S_IFMT {
                libc::S_IFDIR if depth + 1 < LIST_DEPTH => {
                    let Some(sub) = held.open(&name, libc::O_RDONLY | libc::O_DIRECTORY) else {
                        continue;
                    };
                    if !still(&sub, &stat) {
                        continue;
                    }
                    each(Met {
                        fd: &sub,
                        rel: &rel,
                        folder: true,
                    })?;
                    drop(sub);
                    stack.push((Queued::Named(Rc::clone(&held), name, stat), rel, depth + 1));
                }
                libc::S_IFREG => {
                    let Some(fd) = held.open(&name, libc::O_RDONLY | libc::O_NONBLOCK) else {
                        continue;
                    };
                    if !still(&fd, &stat) {
                        continue;
                    }
                    each(Met {
                        fd: &fd,
                        rel: &rel,
                        folder: false,
                    })?;
                }
                _ => {}
            }
        }
    }
    Ok(())
}

/// **Whether what was opened is what was statted** (the Planner's round 1
/// on #507): the same device, inode, kind and owner, read from the opened
/// descriptor, so an entry replaced between the walk's stat by name and
/// its open by name is passed over and never given an entry.
fn still(fd: &OwnedFd, named: &libc::stat) -> bool {
    use std::os::fd::AsRawFd;
    let mut opened = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: `fstat` writes one `stat` into the buffer for an open
    // descriptor this walk holds.
    if unsafe { libc::fstat(fd.as_raw_fd(), opened.as_mut_ptr()) } != 0 {
        return false;
    }
    // SAFETY: `fstat` returned 0, so it filled the buffer.
    let opened = unsafe { opened.assume_init() };
    opened.st_dev == named.st_dev
        && opened.st_ino == named.st_ino
        && opened.st_uid == named.st_uid
        && opened.st_mode & libc::S_IFMT == named.st_mode & libc::S_IFMT
}

/// **Whether the agent's folder is open to `uid`** (Spec 2.17): its access
/// list names the account, as `hooks_open` leaves it and `hooks_close`
/// takes it. A folder that cannot be read answers that it could not.
pub(crate) fn opened_to(dir: &Dir, uid: u32) -> Result<bool, Refusal> {
    let top = Held::of(dir).ok_or_else(|| folder_unreadable(&"it could not be opened"))?;
    names_user(&top.0, uid).map_err(|e| folder_unreadable(&e))
}

/// Whether `rel` is under one of the two folders the server lays,
/// `reference/` and `state/`, or is one of them.
fn laid_by_the_server(rel: &str) -> bool {
    let first = rel.split('/').next().unwrap_or("");
    first == REFERENCE_DIR || first == STATE_DIR
}

/// **The entries `hooks_open` sets on what it meets** (Spec 8.4): in
/// `reference/` and `state/`, read and search alone and no default list;
/// elsewhere read, write and search, and on a folder the default list that
/// gives what is made in it to the account and the drafts group.
fn open_one(met: &Met<'_>, uid: u32) -> std::io::Result<()> {
    let laid = laid_by_the_server(met.rel);
    let perm = match (laid, met.folder) {
        (true, true) => RX,
        (true, false) => R,
        (false, true) => RWX,
        (false, false) => RW,
    };
    write_acl(met.fd, ACCESS, &with_user(access_of(met.fd)?, uid, perm))?;
    if met.folder {
        if laid {
            remove_acl(met.fd, DEFAULT)?;
        } else {
            write_acl(met.fd, DEFAULT, &opened_default(uid))?;
        }
    }
    Ok(())
}

/// **The agent's folder opened to `uid`** (Spec 8.4, `hooks_open`): every
/// folder and file in it this service's account owns given the account's
/// entry by [`open_one`]. Answers how many were set.
pub(crate) fn open_to(dir: &Dir, uid: u32) -> Result<u64, Refusal> {
    let top = Held::of(dir).ok_or_else(|| folder_unreadable(&"it could not be opened"))?;
    let owner = own_uid();
    let mut set = 0u64;
    each_owned(top, owner, |met| {
        open_one(&met, uid)?;
        set += 1;
        Ok(())
    })
    .map_err(|e| folder_unreadable(&e))?;
    Ok(set)
}

/// **The agent's folder closed to `uid`** (Spec 8.4, `hooks_close`): the
/// account's entry taken from every folder and file in it this service's
/// account owns, and every default list taken from its folders. A file the
/// operator's account owns keeps its entries, which reach nothing once the
/// folder's is gone. Answers how many were set.
pub(crate) fn close_to(dir: &Dir, uid: u32) -> Result<u64, Refusal> {
    let top = Held::of(dir).ok_or_else(|| folder_unreadable(&"it could not be opened"))?;
    let owner = own_uid();
    let mut set = 0u64;
    each_owned(top, owner, |met| {
        write_acl(met.fd, ACCESS, &without_user(access_of(met.fd)?, uid))?;
        if met.folder {
            remove_acl(met.fd, DEFAULT)?;
        }
        set += 1;
        Ok(())
    })
    .map_err(|e| folder_unreadable(&e))?;
    Ok(set)
}

/// **The agent's folder closed to `uid` at its top alone** (Spec 2.17,
/// `hooks_force_close`): the account's entry taken from the folder's own
/// access list and its default list removed, on the folder's descriptor,
/// with no walk. What is inside keeps its lists, which reach nothing once
/// the folder's entry is gone.
pub(crate) fn close_top(dir: &Dir, uid: u32) -> Result<(), Refusal> {
    let top = Held::of(dir).ok_or_else(|| folder_unreadable(&"it could not be opened"))?;
    write_acl(
        &top.0,
        ACCESS,
        &without_user(access_of(&top.0).map_err(|e| folder_unreadable(&e))?, uid),
    )
    .and_then(|()| remove_acl(&top.0, DEFAULT))
    .map_err(|e| folder_unreadable(&e))
}

/// **`reference/` and `state/` read only to `uid` again**, where the agent's
/// folder is open to it: after a laying, since a folder made in an open
/// folder takes its default list, and a file laid there is new.
pub(crate) fn settle(dir: &Dir, uid: u32) -> Result<(), Refusal> {
    let top = Held::of(dir).ok_or_else(|| folder_unreadable(&"it could not be opened"))?;
    if !names_user(&top.0, uid).map_err(|e| folder_unreadable(&e))? {
        return Ok(());
    }
    let owner = own_uid();
    for laid in [REFERENCE_DIR, STATE_DIR] {
        let Ok(Some(sub)) = dir.walk(Path::new(laid), Make::No) else {
            continue;
        };
        let Some(held) = Held::of(&sub) else {
            continue;
        };
        each_owned(held, owner, |met| {
            // The walk's paths are relative to the folder it starts at, so
            // the laid folder's name is put back in front of them.
            let rel = joined(laid, met.rel);
            open_one(
                &Met {
                    fd: met.fd,
                    rel: &rel,
                    folder: met.folder,
                },
                uid,
            )
        })
        .map_err(|e| folder_unreadable(&e))?;
    }
    Ok(())
}

fn folder_unreadable(e: &dyn std::fmt::Display) -> Refusal {
    Refusal::new(
        "unreadable",
        format!("the agent's folder's access lists could not be set: {e}"),
    )
}

fn own_uid() -> u32 {
    // SAFETY: `geteuid` reads the process's effective uid and cannot fail.
    unsafe { libc::geteuid() }
}

/// The access list a folder or file keeps, for a test that reads what was
/// set.
#[cfg(test)]
pub(crate) fn access_list(path: &Path) -> Vec<(u16, u32, u16)> {
    let fd: OwnedFd = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags_nofollow()
        .open(path)
        .expect("opened")
        .into();
    access_of(&fd)
        .expect("read")
        .into_iter()
        .map(|e| (e.tag, e.id, e.perm))
        .collect()
}

/// The default list a folder keeps, empty where none.
#[cfg(test)]
pub(crate) fn default_list(path: &Path) -> Vec<(u16, u32, u16)> {
    let fd: OwnedFd = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags_nofollow()
        .open(path)
        .expect("opened")
        .into();
    read_acl(&fd, DEFAULT)
        .expect("read")
        .unwrap_or_default()
        .into_iter()
        .map(|e| (e.tag, e.id, e.perm))
        .collect()
}

#[cfg(test)]
trait NoFollow {
    fn custom_flags_nofollow(&mut self) -> &mut Self;
}

#[cfg(test)]
impl NoFollow for std::fs::OpenOptions {
    fn custom_flags_nofollow(&mut self) -> &mut Self {
        use std::os::unix::fs::OpenOptionsExt;
        self.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
    }
}

/// **An access list set on `path`**, for a test that needs a list the
/// server did not make: each entry a tag, a uid where the tag names one,
/// and its permission.
#[cfg(test)]
pub(crate) fn set_access_list(path: &Path, entries: &[(u16, u32, u16)]) {
    let fd: OwnedFd = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags_nofollow()
        .open(path)
        .expect("opened")
        .into();
    let entries: Vec<Entry> = entries
        .iter()
        .map(|&(tag, id, perm)| {
            if tag == USER || tag == GROUP {
                Entry { tag, id, perm }
            } else {
                Entry::of(tag, perm)
            }
        })
        .collect();
    write_acl(&fd, ACCESS, &entries).expect("set");
}

/// The tags, for a test that reads a list.
#[cfg(test)]
pub(crate) mod tag {
    pub const USER_OBJ: u16 = super::USER_OBJ;
    pub const USER: u16 = super::USER;
    pub const GROUP_OBJ: u16 = super::GROUP_OBJ;
    pub const MASK: u16 = super::MASK;
    pub const OTHER: u16 = super::OTHER;
}
