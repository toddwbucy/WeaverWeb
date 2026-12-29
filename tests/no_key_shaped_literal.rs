//! **No provider's key shape in the tree**: no file under `src/` or
//! `tests/` holds a string shaped like an Anthropic API key, its prefix
//! followed by key characters, so a fake credential written as one cannot
//! come back and set off a secret scanner. A test that needs a fixed
//! credential builds one shaped like no key (`src/claude_code_tests.rs`'s
//! `VALUE`).
//!
//! The walk reads every file under the two directories, never following a
//! symlink. The prefix is assembled here, so this file does not spell what
//! it hunts.

use std::path::{Path, PathBuf};

/// The key prefix, assembled.
fn prefix() -> String {
    ["sk", "-", "ant", "-"].concat()
}

/// The fewest key characters after the prefix that make a finding: enough
/// to be a key's body and not a word naming the prefix.
const BODY: usize = 8;

fn is_key_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// The byte offsets in `text` where the prefix stands followed by at least
/// `BODY` key characters.
fn findings(text: &[u8]) -> Vec<usize> {
    let prefix = prefix();
    let prefix = prefix.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at + prefix.len() <= text.len() {
        if &text[at..at + prefix.len()] == prefix {
            let body = text[at + prefix.len()..]
                .iter()
                .take_while(|&&b| is_key_byte(b))
                .count();
            if body >= BODY {
                found.push(at);
            }
        }
        at += 1;
    }
    found
}

/// Every file under `dir`, no symlink followed.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            walk(&entry.path(), out);
        } else if kind.is_file() {
            out.push(entry.path());
        }
    }
}

/// **The matcher finds a planted key and passes what is not one**: the
/// prefix with a key's body is found, at its offset; the prefix alone, or
/// with fewer than `BODY` key characters, is not.
#[test]
fn the_matcher_finds_a_planted_key() {
    let planted = format!("let k = \"{}{}\";", prefix(), "AbCdEf0123456789_-xyz");
    assert_eq!(findings(planted.as_bytes()), [9]);
    let short = format!("{}{}", prefix(), "abc1234");
    assert!(findings(short.as_bytes()).is_empty());
    assert!(findings(prefix().as_bytes()).is_empty());
    assert!(findings(b"a key's prefix named in prose").is_empty());
}

/// **No file under `src/`, `tests/` or `crates/` holds a key-shaped string.**
///
/// Perturbation (measured 2026-12-10): put the canary back as the
/// key-shaped literal it was before this act, and the file is named.
#[test]
fn no_file_holds_a_key_shaped_string() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for dir in ["src", "tests", "crates"] {
        walk(&root.join(dir), &mut files);
    }
    assert!(
        files
            .iter()
            .any(|f| f.ends_with("src/claude_code_tests.rs")),
        "the walk reached the canary's file"
    );
    let named: Vec<String> = files
        .iter()
        .filter(|f| !findings(&std::fs::read(f).unwrap()).is_empty())
        .map(|f| f.strip_prefix(root).unwrap().display().to_string())
        .collect();
    assert!(named.is_empty(), "key-shaped strings in {named:?}");
}
