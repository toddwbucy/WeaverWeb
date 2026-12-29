//! conforms: web-a-library-loop-is-the-agent-repositorys-file-unchanged
//!
//! **The loop library** (Spec 7.4): the loops Weaver Web offers in a list,
//! each a file of WeaverAgent's, copied byte for byte
//! with the commit it was read at and carried in the binary. A loop enters
//! by its file and one entry of [`LOOPS`]. It is installed as any other: a
//! person reads its text, and the press saves it as the agent's own version
//! first.

/// **One loop of the library.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LibraryLoop {
    /// Its word in a form's post and an address.
    pub key: &'static str,
    /// Its name in the list.
    pub name: &'static str,
    /// What it does, in one line.
    pub said: &'static str,
    /// The schema it needs laid first; none where it reads and writes no
    /// state.
    pub schema: Option<&'static str>,
    /// The name it is laid under, which a route names, and its cap.
    pub laid_as: &'static str,
    pub cap: u64,
    /// Its file in WeaverAgent's repository.
    pub file: &'static str,
    /// WeaverAgent's commit the file was read at.
    pub commit: &'static str,
    /// The SHA-256 of the file's bytes.
    pub sha256: &'static str,
    /// The whole file.
    pub text: &'static str,
}

/// **The list**, in the order it is offered.
pub const LOOPS: [LibraryLoop; 2] = [
    LibraryLoop {
        key: "bare",
        name: "Bare",
        said: "Answers each message by itself. It keeps nothing from one message to the next.",
        schema: None,
        laid_as: crate::link::admin_service::DEFAULT_LOOP,
        cap: 8,
        file: "loop-runner/library/bare.py",
        commit: "3d54fb6d0675735ac14ca38f3be41702b24bf8fd",
        sha256: "9e0e49f4793fb4be898edf47d2214cf9cc2867f731c7c08ef5d4fb10d4b9197f",
        text: include_str!("loop_library/bare.py"),
    },
    LibraryLoop {
        key: "chat",
        name: "Chat",
        said: "Keeps the conversation, notes and working data. Takes /remember, /find, /add, /change and /remove.",
        schema: Some(crate::template_library::TEMPLATES[0].version_id),
        laid_as: "chat",
        cap: 8,
        file: "templates/chat/1/loop.py",
        commit: crate::template_library::TEMPLATES[0].commit,
        sha256: crate::template_library::TEMPLATES[0].loop_sha256,
        text: crate::template_library::TEMPLATES[0].loop_text,
    },
];

/// The loop whose text has the digest `sha256`.
pub fn of_digest(sha256: &str) -> Option<&'static LibraryLoop> {
    LOOPS.iter().find(|l| l.sha256 == sha256)
}

/// The loop a post or an address names.
pub fn named(key: &str) -> Option<&'static LibraryLoop> {
    LOOPS.iter().find(|l| l.key == key)
}

#[cfg(test)]
mod tests {
    use super::{LOOPS, named};
    use crate::link::admin_service::sha256_hex;

    /// **A library loop is WeaverAgent's file, unchanged** (Spec 7.4): the
    /// text in the binary has the digest its entry names, its commit is a
    /// whole one, and it holds no character that does not show but the
    /// newline, so what a person reads is what is installed. Each key and
    /// name is one loop's.
    ///
    /// Perturbation (measured 2026-12-28): change one character of `bare.py`, and its digest is
    /// not the entry's.
    #[test]
    fn a_library_loop_is_the_agent_repositorys_file_unchanged() {
        for (i, l) in LOOPS.iter().enumerate() {
            assert_eq!(sha256_hex(l.text.as_bytes()), l.sha256, "{}", l.file);
            assert!(
                l.commit.len() == 40 && l.commit.bytes().all(|b| b.is_ascii_hexdigit()),
                "{}",
                l.commit
            );
            assert!(
                l.text
                    .chars()
                    .all(|c| c == '\n' || c == ' ' || c.is_ascii_graphic()),
                "{} holds a character that does not show",
                l.file
            );
            assert!(
                LOOPS[..i]
                    .iter()
                    .all(|m| m.key != l.key && m.name != l.name),
                "{} is named twice",
                l.key
            );
            assert_eq!(named(l.key), Some(l));
        }
        assert_eq!(named("paste"), None);
    }
}
