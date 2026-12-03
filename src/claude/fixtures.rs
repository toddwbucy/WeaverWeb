//! **The two fixtures a wire's test runs beside** (Spec 2.16 and 8.4),
//! carried in the binary so no install path names them, each pinned by its
//! SHA-256. `weaver-wire-test` refuses to start where either differs from
//! its pin, and a test compares each file with its constant.
//!
//! - [`BOARD`]: WeaverAgent's `loop-runner/weaver_board.py`, the loop's end
//!   of the loop seam, version 2 (`weaver-loop/2`), carried byte for byte
//!   from WeaverAgent's `main` at `7926684e`, the merge of its pull request
//!   717. Its pin is that file's SHA-256; the Planner measures it again
//!   against WeaverAgent's tree at each push word.
//! - [`HARNESS`]: the fake harness end, this repository's own, a
//!   standard-library script answering the board's asks with fixed frames
//!   over a socket pair it makes itself, so a test reaches no agent.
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
pub const BOARD_SHA256: &str = "587438303e1c4b9f70481a8059a97bbbfb228b7d3612029b94975da720115cb4";

/// The fake harness end.
pub const HARNESS: &[u8] = include_bytes!("../../tests/fixtures/fake_harness.py");
/// Its name beside a draft: the module a wire's test imports.
pub const HARNESS_NAME: &str = "fake_harness.py";
/// Its pin.
pub const HARNESS_SHA256: &str = "16ed35291877429b0104893c1f8b9b2e574042d711069c7fe801c3da80977408";

/// The pin of `tests/fixtures/loop-frames.json`: WeaverAgent's
/// `crates/weaver-harness/tests/fixtures/loop-frames.json` at `7926684e`.
pub const LOOP_FRAMES_SHA256: &str =
    "8bacb908eb22e4dfae1803cb34ce19b8e33acc29c1b533445e8432778ab95177";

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
    for (name, bytes, pin) in FIXTURES {
        let found = sha256(bytes);
        if found != pin {
            return Err(format!(
                "the fixture {name} is not its pin: SHA-256 {found}, pinned {pin}"
            ));
        }
    }
    Ok(())
}
