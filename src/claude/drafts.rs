//! **The drafts folder** (Spec 2.16): the one place Claude Code writes, and
//! the one place `read` reads. A path is taken only in its own shape,
//! relative and of plain components, and walked from the folder's own
//! descriptor one component at a time without following a link
//! (`link::dir_at`), so a link on the way or at the end is refused and no
//! path is resolved again after its check.

use std::collections::BTreeMap;
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path};

use sha2::{Digest, Sha256};

use super::asks::{Refusal, Written};
use crate::link::dir_at::{Dir, Make, NotADirectory, Standing};

/// The most entries a listing walks, and the deepest it goes.
pub const LISTING_ENTRIES: usize = 4096;
pub const LISTING_DEPTH: usize = 16;
/// The largest file a listing hashes; a larger one is reported with its
/// size and no digest.
pub const HASH_BOUND: u64 = 64 << 20;

/// The folder at `root`, opened by its own descriptor without following a
/// link.
fn root_dir(root: &Path) -> Result<Dir, Refusal> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(root)
        .map_err(|e| {
            Refusal::new(
                "unreadable",
                format!("the drafts folder could not be opened: {e}"),
            )
        })?;
    Dir::of(&file).map_err(|e| {
        Refusal::new(
            "unreadable",
            format!("the drafts folder could not be held: {e}"),
        )
    })
}

/// **A path in its shape**: relative, of plain components, at least one,
/// no NUL. Its folders and its last name.
fn shaped(rel: &str) -> Result<(&Path, &str), Refusal> {
    let outside = || {
        Refusal::new(
            "outside",
            "a draft's path is relative to the drafts folder and stays inside it",
        )
    };
    if rel.is_empty() || rel.contains('\0') || rel.len() > 4096 {
        return Err(outside());
    }
    let path = Path::new(rel);
    if !path.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(outside());
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(outside)?;
    let folders = path.parent().unwrap_or(Path::new(""));
    Ok((folders, name))
}

/// **One file of the drafts folder**, at most `bound` bytes: refused where
/// the path leaves the folder (`outside`), a link stands on the way or at
/// the end (`a_link`), nothing stands (`not_found`), what stands is not a
/// regular file (`not_regular`), or it is past the bound (`too_large`).
pub fn read(root: &Path, rel: &str, bound: u64) -> Result<Vec<u8>, Refusal> {
    let (folders, name) = shaped(rel)?;
    let root = root_dir(root)?;
    let at = match root.walk(folders, Make::No) {
        Ok(Some(at)) => at,
        Ok(None) => return Err(Refusal::new("not_found", "no file stands at that path")),
        Err(e) if e.downcast_ref::<NotADirectory>().is_some() => {
            return Err(Refusal::new(
                "a_link",
                "a folder on the way is a link or not a folder, and is not followed",
            ));
        }
        Err(e) => {
            return Err(Refusal::new(
                "unreadable",
                format!("the path could not be walked: {e}"),
            ));
        }
    };
    let size = match at.standing(name) {
        Ok(Some(Standing::File(size))) => size,
        Ok(Some(Standing::Link)) => {
            return Err(Refusal::new(
                "a_link",
                "the path names a link, which is not followed",
            ));
        }
        Ok(Some(Standing::Other)) => {
            return Err(Refusal::new(
                "not_regular",
                "the path names something other than a regular file",
            ));
        }
        Ok(None) => return Err(Refusal::new("not_found", "no file stands at that path")),
        Err(e) => {
            return Err(Refusal::new(
                "unreadable",
                format!("the file could not be read: {e}"),
            ));
        }
    };
    if size > bound {
        return Err(Refusal::new(
            "too_large",
            format!("the file is past {bound} bytes"),
        ));
    }
    let file = at
        .open(name, libc::O_RDONLY | libc::O_NONBLOCK, 0)
        .map_err(|e| match e.raw_os_error() {
            Some(libc::ELOOP) => {
                Refusal::new("a_link", "the path names a link, which is not followed")
            }
            _ => Refusal::new("unreadable", format!("the file could not be opened: {e}")),
        })?;
    // **The open's own file is checked again**, since what stood at the
    // name may have been swapped between the look and the open.
    let meta = file
        .metadata()
        .map_err(|e| Refusal::new("unreadable", format!("the file could not be read: {e}")))?;
    if !meta.is_file() {
        return Err(Refusal::new(
            "not_regular",
            "the path names something other than a regular file",
        ));
    }
    let mut bytes = Vec::new();
    file.take(bound + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Refusal::new("unreadable", format!("the file could not be read: {e}")))?;
    if bytes.len() as u64 > bound {
        return Err(Refusal::new(
            "too_large",
            format!("the file is past {bound} bytes"),
        ));
    }
    Ok(bytes)
}

/// **A file's fingerprint**: what a write changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Print {
    size: u64,
    inode: u64,
    mtime: i64,
    mtime_nsec: i64,
    ctime: i64,
    ctime_nsec: i64,
}

/// Every regular file of the folder by its relative path.
pub type Listing = BTreeMap<String, Print>;

/// **The folder's regular files and their fingerprints**, walked without
/// following a link, at most [`LISTING_ENTRIES`] entries and
/// [`LISTING_DEPTH`] folders deep. What cannot be read is left out: a
/// listing reports what a run wrote and decides nothing.
pub fn listing(root: &Path) -> Listing {
    let mut out = Listing::new();
    let mut seen = 0usize;
    let mut stack = vec![(root.to_path_buf(), String::new(), 0usize)];
    while let Some((dir, prefix, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > LISTING_ENTRIES {
                return out;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            // `symlink_metadata` reads the entry itself, never a link's
            // target.
            let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if meta.file_type().is_dir() {
                if depth + 1 < LISTING_DEPTH {
                    stack.push((entry.path(), rel, depth + 1));
                }
            } else if meta.file_type().is_file() {
                out.insert(
                    rel,
                    Print {
                        size: meta.size(),
                        inode: meta.ino(),
                        mtime: meta.mtime(),
                        mtime_nsec: meta.mtime_nsec(),
                        ctime: meta.ctime(),
                        ctime_nsec: meta.ctime_nsec(),
                    },
                );
            }
        }
    }
    out
}

/// **What a run wrote**: each regular file whose fingerprint is new or
/// changed since `before`, with its size and its SHA-256, read without
/// following a link; a file past [`HASH_BOUND`] carries no digest.
pub fn written(root: &Path, before: &Listing) -> Vec<Written> {
    let after = listing(root);
    let mut out = Vec::new();
    for (rel, print) in &after {
        if before.get(rel) == Some(print) {
            continue;
        }
        let sha256 = if print.size <= HASH_BOUND {
            hashed(&root.join(rel))
        } else {
            None
        };
        out.push(Written {
            path: rel.clone(),
            size: print.size,
            sha256,
        });
    }
    out
}

/// A regular file's SHA-256, opened without following a link.
fn hashed(path: &Path) -> Option<String> {
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 << 10];
    let mut read = 0u64;
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        read += n as u64;
        if read > HASH_BOUND {
            return None;
        }
        hasher.update(&buf[..n]);
    }
    Some(hex(&hasher.finalize()))
}

/// Lower-case hex.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
