//! **The two fixtures a wire's test runs beside** (Spec 2.16 and 8.4),
//! carried in the binary so no install path names them, each pinned by its
//! SHA-256. `weaver-wire-test` refuses to start where either differs from
//! its pin, and a test compares each file with its constant.
//!
//! - [`BOARD`]: WeaverAgent's `loop-runner/weaver_board.py`, the loop's end
//!   of the loop seam, carried byte for byte from WeaverAgent's `main`. Its
//!   pin is the brief's, measured on WeaverAgent's `main` and its loop act's
//!   branch on 2026-11-30; the Planner measures it again against
//!   WeaverAgent's tree at each push word.
//! - [`HARNESS`]: the fake harness end, this repository's own, a
//!   standard-library script answering the board's asks with fixed frames
//!   over a socket pair it makes itself, so a test reaches no agent.

use sha2::{Digest, Sha256};

/// WeaverAgent's `loop-runner/weaver_board.py`, byte for byte.
pub const BOARD: &[u8] = include_bytes!("../../tests/fixtures/weaver_board.py");
/// Its name beside a draft: the module a wire file imports.
pub const BOARD_NAME: &str = "weaver_board.py";
/// Its pin.
pub const BOARD_SHA256: &str = "9cf95f62b54a3d8ec4028b429653ffb63c750760962b61827874bbd36814b3c7";

/// The fake harness end.
pub const HARNESS: &[u8] = include_bytes!("../../tests/fixtures/fake_harness.py");
/// Its name beside a draft: the module a wire's test imports.
pub const HARNESS_NAME: &str = "fake_harness.py";
/// Its pin.
pub const HARNESS_SHA256: &str = "cc25c151c61089aa3f36c7821ef6ef91e1ed1ffd4503e1059836912c763f08f5";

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
