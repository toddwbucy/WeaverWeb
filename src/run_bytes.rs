//! **One run's bytes, whatever holds them** (Spec 7.13: "Every reader of a
//! run's file goes through one function"). A run stands today as a loose
//! file (Spec 7.11). Section 7.13 will let it stand in a sealed pack, and
//! only this module is to learn that: a reader asks a [`RunBytes`] and never
//! opens a run's file itself.
//!
//! The catch's start recovery, its writer and a drop work on loose files by
//! their nature (they append, cut and remove), so they keep their own use of
//! the path, which `link::catch` alone states.
//!
//! An error is an [`io::Error`]: a run with no file has the kind
//! [`io::ErrorKind::NotFound`], and every other kind is a read that failed.
//!
//! What is read here is a trace's text, which enters no log line and no error
//! of this server's (Spec 6.6).

use std::fs::File;
use std::io::{self, Read};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

use tokio::io::AsyncBufReadExt;

use crate::link::catch::run_file;

/// **One run's bytes.** Its form is private, so that a packed one can be
/// added without a change to a reader.
pub(crate) struct RunBytes(Form);

enum Form {
    Loose(PathBuf),
}

/// **A loose file at a path the caller already holds**: the catch's feed's
/// own file, which is never packed (Spec 7.13), and a test's file.
impl From<PathBuf> for RunBytes {
    fn from(path: PathBuf) -> RunBytes {
        RunBytes(Form::Loose(path))
    }
}

impl RunBytes {
    /// Run `run_n` of the feed `feed_id` of the agent `agent_id`, in the
    /// trace store at `dir`. Nothing is read until it is asked.
    pub(crate) fn of(dir: &Path, agent_id: &str, feed_id: &str, run_n: u64) -> RunBytes {
        run_file(dir, agent_id, feed_id, run_n).into()
    }

    /// **The run held open**, for its length, for ranges and for the whole
    /// from the start. It blocks, so an async caller opens and reads it on a
    /// blocking thread.
    pub(crate) fn open(&self) -> io::Result<RunReader> {
        let Form::Loose(path) = &self.0;
        File::open(path).map(RunReader)
    }

    /// **The line that holds number `n`**, without its newline; none where
    /// the run does not hold it. Read a line at a time, so what is held in
    /// memory is one line, never the run: a run can be gigabytes.
    pub(crate) async fn line(&self, n: u64) -> io::Result<Option<Vec<u8>>> {
        let Form::Loose(path) = &self.0;
        let file = tokio::fs::File::open(path).await?;
        let mut reader = tokio::io::BufReader::new(file);
        let head = format!("{{\"n\":{n},");
        let mut line = Vec::new();
        loop {
            line.clear();
            if reader.read_until(b'\n', &mut line).await? == 0 {
                return Ok(None);
            }
            if line.starts_with(head.as_bytes()) {
                if line.last() == Some(&b'\n') {
                    line.pop();
                }
                return Ok(Some(line));
            }
        }
    }
}

/// **A run held open.** Every read of it is of the same file, whatever a
/// drop removes meanwhile. [`Read`] gives the whole from the start, and
/// [`RunReader::read_exact_at`] does not move that place.
pub(crate) struct RunReader(File);

impl RunReader {
    /// The run's length in bytes, as it stands now.
    pub(crate) fn len(&self) -> io::Result<u64> {
        Ok(self.0.metadata()?.len())
    }

    /// Fill `into` with the bytes from `offset`. A range that passes the end
    /// is [`io::ErrorKind::UnexpectedEof`].
    pub(crate) fn read_exact_at(&mut self, offset: u64, into: &mut [u8]) -> io::Result<()> {
        self.0.read_exact_at(into, offset)
    }
}

impl Read for RunReader {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        self.0.read(into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::{rust_sources, tempdir};

    const LINES: &[u8] = b"{\"n\":1,\"a\":0}\n{\"n\":12,\"a\":1}\n{\"n\":13,\"a\":2}";

    /// Run 3 of one feed, holding `bytes`, at the place Spec 7.11 names.
    fn run_holding(dir: &Path, bytes: &[u8]) -> RunBytes {
        let folder = dir.join("ag-1").join("tf-1");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("run-3.ndjson"), bytes).unwrap();
        RunBytes::of(dir, "ag-1", "tf-1", 3)
    }

    fn range(run: &mut RunReader, offset: u64, length: usize) -> Result<Vec<u8>, io::ErrorKind> {
        let mut into = vec![0; length];
        match run.read_exact_at(offset, &mut into) {
            Ok(()) => Ok(into),
            Err(e) => Err(e.kind()),
        }
    }

    /// **The length, and a range at the start, in the middle and past the
    /// end**, which is refused whole.
    ///
    /// Perturbation (measured 2026-12-29): read from the file's own place
    /// and not from `offset`, and the middle range is not the one asked.
    #[test]
    fn a_range_is_read_from_its_offset_or_not_at_all() {
        let dir = tempdir().unwrap();
        let mut run = run_holding(dir.path(), b"0123456789").open().unwrap();
        assert_eq!(run.len().unwrap(), 10);
        assert_eq!(range(&mut run, 0, 3), Ok(b"012".to_vec()));
        assert_eq!(range(&mut run, 4, 3), Ok(b"456".to_vec()));
        assert_eq!(range(&mut run, 8, 3), Err(io::ErrorKind::UnexpectedEof));
        assert_eq!(range(&mut run, 20, 1), Err(io::ErrorKind::UnexpectedEof));
        // A range read leaves the whole still to be read from the start.
        let mut whole = Vec::new();
        run.read_to_end(&mut whole).unwrap();
        assert_eq!(whole, b"0123456789");
    }

    /// **A line is found by its whole number**: in the middle, at the end
    /// with no newline, and not at all.
    ///
    /// Perturbation (measured 2026-12-29): leave the comma out of the head
    /// looked for, and number 1 of a run without it answers line 12.
    #[tokio::test]
    async fn a_line_is_found_by_its_number() {
        let dir = tempdir().unwrap();
        let run = run_holding(dir.path(), LINES);
        let line = async |n| run.line(n).await.unwrap();
        assert_eq!(line(12).await, Some(b"{\"n\":12,\"a\":1}".to_vec()));
        assert_eq!(line(13).await, Some(b"{\"n\":13,\"a\":2}".to_vec()));
        assert_eq!(line(14).await, None);
        let run = run_holding(dir.path(), &LINES[14..]);
        assert_eq!(run.line(1).await.unwrap(), None);
    }

    /// **A run with no file is told from one that cannot be read**, here one
    /// whose folder is a file.
    ///
    /// Perturbation (measured 2026-12-29): answer no line for a file that
    /// does not open, and both errors are lost.
    #[tokio::test]
    async fn a_missing_run_is_told_from_one_that_cannot_be_read() {
        let dir = tempdir().unwrap();
        let missing = RunBytes::of(dir.path(), "ag-1", "tf-1", 3);
        std::fs::write(dir.path().join("ag-2"), b"").unwrap();
        let unreadable = RunBytes::of(dir.path(), "ag-2", "tf-1", 3);
        for (run, not_found) in [(missing, true), (unreadable, false)] {
            let opened = run.open().err().expect("no reader").kind();
            let asked = run.line(1).await.expect_err("no line").kind();
            assert_eq!(opened == io::ErrorKind::NotFound, not_found, "{opened:?}");
            assert_eq!(asked, opened);
        }
    }

    /// **A run larger than one step of a reader** (64 KiB) is read across the
    /// step's edge, whole, and to its last line.
    #[tokio::test]
    async fn a_run_larger_than_one_step_is_read_across_the_steps() {
        let dir = tempdir().unwrap();
        let bytes: Vec<u8> = (1..=3)
            .flat_map(|n| format!("{{\"n\":{n},\"a\":\"{}\"}}\n", "x".repeat(70_000)).into_bytes())
            .collect();
        let run = run_holding(dir.path(), &bytes);
        let mut reader = run.open().unwrap();
        assert_eq!(reader.len().unwrap(), bytes.len() as u64);
        let across = range(&mut reader, 65_000, 10_000).unwrap();
        assert_eq!(across, bytes[65_000..75_000]);
        let mut whole = Vec::new();
        reader.read_to_end(&mut whole).unwrap();
        assert!(whole == bytes, "the whole is not the file");
        let last = run.line(3).await.unwrap().expect("the last line");
        assert_eq!(last.len(), bytes.len() / 3 - 1);
    }

    /// Whether `line` holds `name` as a whole word.
    fn names(line: &str, name: &str) -> bool {
        line.split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|word| word == name)
    }

    /// **No second place builds the name of a run's file or opens one** (Spec
    /// 7.13). Outside `link/catch.rs` and this module, no line of source may
    /// hold both `run-` and `.ndjson`, or name `run_file`, the one way the
    /// catch hands a run's path out; and `path_of` stays private to the
    /// catch.
    ///
    /// What it does not see: a name put together from parts on several lines
    /// or from constants; a path found by listing a folder, or taken from
    /// elsewhere; a reader added inside `link/catch.rs`, which may open what
    /// it builds; and the crates under `tests/`. It passes over comment
    /// lines, files named `tests.rs` or `..._tests.rs`, and what follows a
    /// file's `mod tests {`.
    ///
    /// Perturbation (measured 2026-12-29): build the run's file name in
    /// `past_talk.rs`, and this names that line.
    #[test]
    fn a_runs_file_is_named_and_opened_in_one_place() {
        let sources = rust_sources();
        let catch = sources
            .iter()
            .find(|(path, _)| path.ends_with("src/link/catch.rs"))
            .expect("the catch");
        assert!(
            catch.1.contains("\nfn path_of("),
            "`path_of` is stated in the catch and private to it"
        );
        let found: Vec<String> = sources
            .iter()
            .filter(|(path, _)| {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                !(path.ends_with("src/link/catch.rs")
                    || path.ends_with("src/run_bytes.rs")
                    || name == "tests.rs"
                    || name.ends_with("_tests.rs"))
            })
            .flat_map(|(path, text)| {
                let code = text.split("#[cfg(test)]\nmod tests {").next().unwrap_or("");
                code.lines()
                    .enumerate()
                    .filter(|(_, line)| !line.trim_start().starts_with("//"))
                    .filter(|(_, line)| {
                        (line.contains("run-") && line.contains(".ndjson"))
                            || names(line, "run_file")
                    })
                    .map(|(at, _)| format!("{}:{}", path.display(), at + 1))
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(found.is_empty(), "read a run through `RunBytes`: {found:?}");
    }
}
