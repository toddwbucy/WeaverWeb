//! **What a run knew, taken at its send** (Spec 2.16, 6.3): in development
//! mode, the digest of Claude Code's user-level memory, `CLAUDE.md` in its
//! config folder; the digest of its memory of the agent's folder, a manifest
//! of the files Claude Code keeps for that working folder under its config
//! folder's `projects/`; and each source copy's commit, read from `COMMIT`
//! at the copy's root. App mode loads no memory and reads no copy, so its
//! provenance names its mode alone.
//!
//! **Claude Code keys its memory of a working folder by the folder's path**,
//! every character not a letter or digit written `-` (measured with Claude
//! Code 2.1.337 on 2026-12-05: a memory written there loaded, in no safe
//! mode, under the user's settings alone). The path is the folder's own,
//! links resolved, as the process's working folder reads.
//!
//! Every file is opened without following a link and read only where it is
//! a regular file; a manifest lists at most [`MANIFEST_BOUND`] files.

use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::asks::{MemoryFile, Provenance, SourceCommit, is_commit};
use super::config::{Mode, Source};

/// The most files a memory folder's manifest lists; past it, no digest.
pub const MANIFEST_BOUND: usize = 1024;

/// The most bytes of a `COMMIT` file read.
const COMMIT_BOUND: u64 = 256;

/// **The run's provenance**: `config` is Claude Code's config folder and
/// `folder` the run's working folder.
pub fn taken(mode: Mode, config: &Path, folder: &Path, sources: &[Source]) -> Provenance {
    match mode {
        Mode::App => Provenance {
            mode,
            shared_memory_sha256: None,
            agent_memory_sha256: None,
            sources: Vec::new(),
        },
        Mode::Development => Provenance {
            mode,
            shared_memory_sha256: file_sha256(&config.join("CLAUDE.md")),
            agent_memory_sha256: memory_folder(config, folder)
                .and_then(|memory| manifest_sha256(&memory)),
            sources: sources
                .iter()
                .map(|s| SourceCommit {
                    name: s.name.clone(),
                    commit: commit_of(&s.path),
                })
                .collect(),
        },
    }
}

/// **Claude Code's memory folder for `folder`**: `projects/<key>/memory`
/// under `config`, the key the folder's resolved path with every character
/// not an ASCII letter or digit written `-`.
pub fn memory_folder(config: &Path, folder: &Path) -> Option<PathBuf> {
    let resolved = std::fs::canonicalize(folder).ok()?;
    Some(
        config
            .join("projects")
            .join(key(resolved.to_str()?))
            .join("memory"),
    )
}

/// The key Claude Code files a working folder's memory under.
pub fn key(path: &str) -> String {
    path.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// A regular file opened without following a link.
fn opened(path: &Path) -> Option<std::fs::File> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}

/// The SHA-256 of a regular file's bytes, or none where it does not stand
/// as one.
pub fn file_sha256(path: &Path) -> Option<String> {
    let mut file = opened(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 << 10];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buffer[..n]),
            Err(_) => return None,
        }
    }
    Some(hex(&hasher.finalize()))
}

/// **A memory folder's manifest digest**: one line per entry, sorted by
/// name, `<name>\t<sha256>\n` for a regular file and `<name>\t-\n` for any
/// other entry, hashed; none where the folder does not stand or lists more
/// than [`MANIFEST_BOUND`] entries.
pub fn manifest_sha256(memory: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(memory).ok()?;
    if !meta.is_dir() {
        return None;
    }
    let mut names = Vec::new();
    for entry in std::fs::read_dir(memory).ok()? {
        names.push(entry.ok()?.file_name());
        if names.len() > MANIFEST_BOUND {
            return None;
        }
    }
    names.sort();
    let mut manifest = String::new();
    for name in names {
        let shown = name.to_string_lossy();
        let digest = file_sha256(&memory.join(&name)).unwrap_or_else(|| "-".to_owned());
        manifest.push_str(&format!("{shown}\t{digest}\n"));
    }
    Some(hex(&Sha256::digest(manifest.as_bytes())))
}

/// **A source copy's commit**: its `COMMIT` file, a regular file of at most
/// 256 bytes, trimmed, a commit's name in lowercase hex; none otherwise.
pub fn commit_of(copy: &Path) -> Option<String> {
    let file = opened(&copy.join("COMMIT"))?;
    let mut text = String::new();
    file.take(COMMIT_BOUND + 1).read_to_string(&mut text).ok()?;
    if text.len() as u64 > COMMIT_BOUND {
        return None;
    }
    let commit = text.trim();
    is_commit(commit).then(|| commit.to_owned())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The most of one memory file's text a `memory` answer carries.
pub const MEMORY_TEXT_BOUND: usize = 64 << 10;
/// The most text a `memory` answer carries in all.
pub const MEMORY_ANSWER_TEXT: usize = 512 << 10;
/// The most files of a memory folder a `memory` answer names.
pub const MEMORY_FILES_LISTED: usize = 64;

/// **One memory file, read for a `memory` answer**: its size and digest
/// where it is a regular file, its text where it is UTF-8 with no NUL,
/// within [`MEMORY_TEXT_BOUND`] and the `room` left, which it spends.
pub fn memory_file(path: &Path, name: String, room: &mut usize) -> (MemoryFile, bool) {
    let Some(mut file) = opened(path) else {
        let bytes = std::fs::symlink_metadata(path)
            .map(|m| m.len())
            .unwrap_or(0);
        return (
            MemoryFile {
                name,
                bytes,
                sha256: None,
                text: None,
            },
            false,
        );
    };
    let mut buffer = Vec::new();
    let read = (&mut file)
        .take(MEMORY_TEXT_BOUND as u64 + 1)
        .read_to_end(&mut buffer)
        .is_ok();
    let bytes = file.metadata().map(|m| m.len()).unwrap_or(0);
    let text = (read && buffer.len() <= MEMORY_TEXT_BOUND)
        .then(|| String::from_utf8(buffer).ok())
        .flatten()
        .filter(|t| !t.contains('\0'));
    let mut cut = false;
    let text = match text {
        Some(t) if t.len() <= *room => {
            *room -= t.len();
            Some(t)
        }
        Some(_) => {
            cut = true;
            None
        }
        None => None,
    };
    (
        MemoryFile {
            name,
            bytes,
            sha256: file_sha256(path),
            text,
        },
        cut,
    )
}

/// **Claude Code's memory, as a `memory` answer carries it**: its
/// user-level memory, and where `folder` is named the files of its memory of
/// that folder, sorted by name, at most [`MEMORY_FILES_LISTED`], with the
/// two digests a run's provenance takes.
pub fn memory(config: &Path, folder: Option<&Path>) -> super::asks::Answer {
    let mut room = MEMORY_ANSWER_TEXT;
    let shared_path = config.join("CLAUDE.md");
    let (shared, mut cut) = if std::fs::symlink_metadata(&shared_path).is_ok() {
        let (file, cut) = memory_file(&shared_path, "CLAUDE.md".to_owned(), &mut room);
        (Some(file), cut)
    } else {
        (None, false)
    };
    let mut agent = Vec::new();
    let mut agent_sha256 = None;
    if let Some(memory) = folder.and_then(|folder| memory_folder(config, folder)) {
        agent_sha256 = manifest_sha256(&memory);
        if let Ok(entries) = std::fs::read_dir(&memory) {
            let mut names: Vec<_> = entries
                .filter_map(|e| e.ok().map(|e| e.file_name()))
                .collect();
            names.sort();
            if names.len() > MEMORY_FILES_LISTED {
                names.truncate(MEMORY_FILES_LISTED);
                cut = true;
            }
            for name in names {
                let shown = name.to_string_lossy().into_owned();
                let (file, cut_here) = memory_file(&memory.join(&name), shown, &mut room);
                cut |= cut_here;
                agent.push(file);
            }
        }
    }
    super::asks::Answer::Memory {
        shared,
        agent,
        shared_sha256: file_sha256(&shared_path),
        agent_sha256,
        cut,
    }
}
