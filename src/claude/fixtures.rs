//! **The two fixtures a wire's test runs beside** (Spec 2.16 and 8.4),
//! carried in the binary so no install path names them, each pinned by its
//! SHA-256. `weaver-wire-test` refuses to start where either differs from
//! its pin, and a test compares each file with its constant.
//!
//! - [`BOARD`]: WeaverAgent's `loop-runner/weaver_board.py`, the loop's end
//!   of the loop seam, version 3 (`weaver-loop/3`), carried byte for byte
//!   from WeaverAgent's `main` at `cffb87ef`, the merge of its pull request
//!   726. Its pin is that file's SHA-256; the Planner measures it again
//!   against WeaverAgent's tree at each push word.
//! - [`HARNESS`]: the fake harness end, this repository's own, a
//!   standard-library script answering the board's asks with fixed frames
//!   over a socket pair it makes itself, so a test reaches no agent, and
//!   keeping what a wire writes for the run, so a later pass reads it back.
//!
//! Beside them, not carried in the binary: [`LOOP_FRAMES_SHA256`], the pin
//! of `tests/fixtures/loop-frames.json`, the loop seam's frames, valid and
//! broken, which WeaverAgent's relay and board client both read, carried
//! byte for byte from the same commit.

use sha2::{Digest, Sha256};

/// WeaverAgent's `loop-runner/weaver_board.py`, byte for byte.
pub const BOARD: &[u8] = include_bytes!("../../tests/fixtures/weaver_board.py");
/// Its name beside a draft: the module a wire file imports.
pub const BOARD_NAME: &str = "weaver_board.py";
/// Its pin.
pub const BOARD_SHA256: &str = "68a6f1b394a7672fc17574bf707d69f293d2207f4d03a6f64ebaf149956ffb06";

/// The fake harness end.
pub const HARNESS: &[u8] = include_bytes!("../../tests/fixtures/fake_harness.py");
/// Its name beside a draft: the module a wire's test imports.
pub const HARNESS_NAME: &str = "fake_harness.py";
/// Its pin.
pub const HARNESS_SHA256: &str = "0c0cb6c5739f2d4aaff9af47086509bb917a18d26519f35560076ade63b5a07b";

/// The pin of `tests/fixtures/loop-frames.json`: WeaverAgent's
/// `crates/weaver-harness/tests/fixtures/loop-frames.json` at `cffb87ef`.
pub const LOOP_FRAMES_SHA256: &str =
    "8df83ed4623a512bd110ee80a25d8f1fb94f92e2827c7d447252b89474d3626f";

/// **The loop contract's text**: WeaverAgent's
/// `docs/crates/contracts/weaver-harness-loop-contract.md`, version 3
/// (`weaver-loop/3`), byte for byte at `cffb87ef` (its git blob
/// `fc73cdee`), which Claude Code reads in the reference folder. The
/// tester never lays it.
pub const CONTRACT: &[u8] = include_bytes!("../../tests/fixtures/weaver-harness-loop-contract.md");
/// Its name in the reference folder.
pub const CONTRACT_NAME: &str = "weaver-harness-loop-contract.md";
/// Its pin.
pub const CONTRACT_SHA256: &str =
    "10ded9256f867a3d003daefa40317cf1d96798f0b26317e40cd6f5979c8cc6c3";

/// **The reference folder** in a run's folder (Spec 2.16): read-only
/// copies of the board, the stand-in and the contract, for Claude Code to
/// read, laid again from these constants before every run. Each binary
/// carries the same constants, so the copies equal what the tester lays
/// beside a draft, and the tester never reads them.
pub const REFERENCE_DIR: &str = "reference";
/// The reference folder's files, by name, bytes and pin.
pub const REFERENCE: [(&str, &[u8], &str); 3] = [
    (BOARD_NAME, BOARD, BOARD_SHA256),
    (HARNESS_NAME, HARNESS, HARNESS_SHA256),
    (CONTRACT_NAME, CONTRACT, CONTRACT_SHA256),
];

/// The two, by the name each takes beside a draft, its bytes and its pin.
pub const FIXTURES: [(&str, &[u8], &str); 2] = [
    (BOARD_NAME, BOARD, BOARD_SHA256),
    (HARNESS_NAME, HARNESS, HARNESS_SHA256),
];

/// Lower-case hex SHA-256.
pub fn sha256(bytes: &[u8]) -> String {
    super::drafts::hex(&Sha256::digest(bytes))
}

/// **Each fixture against its pin**, the first that differs named.
pub fn verify() -> Result<(), String> {
    for (name, bytes, pin) in REFERENCE {
        let found = sha256(bytes);
        if found != pin {
            return Err(format!(
                "the fixture {name} is not its pin: SHA-256 {found}, pinned {pin}"
            ));
        }
    }
    Ok(())
}
