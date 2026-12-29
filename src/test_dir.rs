//! **The suite's temporary directories** are `weaver_link::test_dir`'s, one
//! shape and one sweep for the three packages. What reads the sources of all
//! three stands here: [`rust_sources`] and the guards that every test makes its
//! directories and names its sockets through that module.

use std::path::{Path, PathBuf};
pub(crate) use weaver_link::test_dir::{SOCKET, socket_dir, tempdir};

/// Every Rust source of the three packages, with its text, for the suite's
/// guards, each path relative to the repository's root.
pub(crate) fn rust_sources() -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, found: &mut Vec<(PathBuf, String)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .expect("read a source directory")
            .flatten()
            .collect();
        entries.sort_by_key(|e| e.path());
        for entry in entries {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                walk(&path, found);
            } else if meta.is_file() && path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).expect("read a source");
                found.push((path, text));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    for package in [
        "src",
        "crates/weaver-link/src",
        "crates/weaver-connectors/src",
    ] {
        walk(&root.join(package), &mut found);
    }
    found
        .into_iter()
        .map(|(path, text)| (path.strip_prefix(root).unwrap_or(&path).to_owned(), text))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A test names a socket only through [`SOCKET`]** (#170), so no path
    /// passes the 107 bytes Linux holds one in.
    #[test]
    fn a_socket_is_named_only_through_this_module() {
        let named: Vec<String> = rust_sources()
            .into_iter()
            .filter(|(path, _)| !path.ends_with("src/test_dir.rs"))
            .flat_map(|(path, text)| {
                text.lines()
                    .enumerate()
                    .filter(|(_, line)| {
                        line.contains(".sock\")")
                            && (line.contains("join(") || line.contains("with_file_name("))
                    })
                    .map(|(at, _)| format!("{}:{}", path.display(), at + 1))
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(named.is_empty(), "a socket named past the bound: {named:?}");
    }

    /// **A test makes a temporary directory only through [`tempdir`]**, so
    /// no directory a killed run leaves goes unswept.
    ///
    /// Perturbation: make one with `tempfile` directly in any test file,
    /// and this names it.
    #[test]
    fn a_temporary_directory_is_made_only_through_this_module() {
        let calls = ["tempfile::tempdir", "TempDir::new", "tempfile::Builder"];
        let found: Vec<String> = rust_sources()
            .into_iter()
            .filter(|(path, _)| !path.ends_with("src/test_dir.rs"))
            .flat_map(|(path, text)| {
                text.lines()
                    .enumerate()
                    .filter(|(_, line)| calls.iter().any(|call| line.contains(call)))
                    .map(|(at, _)| format!("{}:{}", path.display(), at + 1))
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(
            found.is_empty(),
            "made through `test_dir::tempdir`: {found:?}"
        );
    }
}
