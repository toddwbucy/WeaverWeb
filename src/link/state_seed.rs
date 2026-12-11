//! conforms: web-the-state-is-seeded-at-version-6
//!
//! **The seed's frame, as the server sends it** (Spec 6.4, 7.5; the
//! operator contract's section 8.14, version 6, as WeaverAgent's #762 merged
//! it, main `8d4b9556`): the system prompt's latest saved version and each
//! live entry's head, in the order the entries were first declared, written
//! as one JSON object (`state_value::seed_frame_bytes`) and read back by the
//! rule admin-con checks before it sends (`admin_service::check_seed`), so
//! a frame past its bound or of another shape is refused here, before any
//! record, and said. **The bytes go into the frame alone**, never a record,
//! a log line or an error: the record keeps digests and lengths
//! (`store::state::SeedEntry`), and its `Debug` names sizes alone.

use crate::link::admin_service::{self, PromptUnfit};
use crate::state_value::{ENTRIES_MOST, SEED_FRAME_BOUND, seed_frame_bytes};
use crate::store::state::{Draft, Entry, SeedEntry};

/// **A seed ready to send**: its frame and digest, and what its record
/// keeps.
pub struct StateSeed {
    pub(super) sha256: String,
    pub(super) bytes: Vec<u8>,
    prompt_version: i64,
    prompt_sha256: String,
    prompt_bytes: i32,
    entries: Vec<SeedEntry>,
}

/// **Why a seed may not be sent**, each said on the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeedUnfit {
    /// The prompt is refused by the install's rule.
    Prompt(PromptUnfit),
    /// More entries than a seed carries.
    TooMany(usize),
    /// The frame passes the seed's bound: its length in bytes.
    PastBound(usize),
    /// The frame read back is refused, or a value's spelling is not the
    /// one stored: the rule's sentence, never a value.
    Frame(String),
}

impl StateSeed {
    /// **The seed of the prompt `prompt`, saved as `prompt_version`, and
    /// each entry with its head**, in the order given, or why it may not be
    /// sent.
    pub fn new(
        prompt_version: i64,
        prompt: &str,
        heads: &[(Entry, Draft)],
    ) -> Result<Self, SeedUnfit> {
        admin_service::check_prompt(prompt).map_err(SeedUnfit::Prompt)?;
        if heads.len() > ENTRIES_MOST {
            return Err(SeedUnfit::TooMany(heads.len()));
        }
        let bytes = seed_frame_bytes(
            prompt,
            heads
                .iter()
                .map(|(entry, draft)| (entry.key.as_str(), draft.value.as_str())),
        );
        if bytes.len() > SEED_FRAME_BOUND {
            return Err(SeedUnfit::PastBound(bytes.len()));
        }
        // **Read back as admin-con reads it**, so nothing is sent that it
        // would refuse, and each value is carried in the spelling stored,
        // whose digest the record keeps.
        let frame = admin_service::check_seed(&bytes).map_err(SeedUnfit::Frame)?;
        let mut entries = Vec::with_capacity(heads.len());
        for ((entry, draft), (key, value)) in heads.iter().zip(&frame.entries) {
            if *key != entry.key || value.spelling() != draft.value {
                return Err(SeedUnfit::Frame(format!(
                    "the value of {:?} read back is not its stored spelling",
                    entry.key
                )));
            }
            entries.push(SeedEntry {
                entry_id: entry.entry_id.clone(),
                entry_version: entry.version,
                draft_version: draft.version,
                key: entry.key.clone(),
                sha256: value.sha256(),
                bytes: i32::try_from(value.spelling().len())
                    .map_err(|_| SeedUnfit::Frame("a value's length".into()))?,
            });
        }
        let prompt_bytes = i32::try_from(prompt.len())
            .map_err(|_| SeedUnfit::Frame("the prompt's length".into()))?;
        Ok(Self {
            sha256: admin_service::sha256_hex(&bytes),
            bytes,
            prompt_version,
            prompt_sha256: admin_service::sha256_hex(prompt.as_bytes()),
            prompt_bytes,
            entries,
        })
    }

    /// The frame's digest, over the bytes sent.
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    /// The frame's length in bytes, as sent.
    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    /// The prompt's saved version, digest and length in bytes.
    pub fn prompt(&self) -> (i64, &str, i32) {
        (self.prompt_version, &self.prompt_sha256, self.prompt_bytes)
    }

    /// Each entry sent, in the order sent.
    pub fn entries(&self) -> &[SeedEntry] {
        &self.entries
    }
}

impl std::fmt::Debug for StateSeed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "StateSeed({}, {} bytes, {} entries)",
            self.sha256,
            self.bytes.len(),
            self.entries.len()
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::state_value::{Shape, WRITTEN_BOUND};
    use crate::store::state::Source;

    /// An entry and its head of `value`, spelled as stored.
    pub(crate) fn head(n: usize, key: &str, value: &str) -> (Entry, Draft) {
        let at = chrono::Utc::now();
        (
            Entry {
                entry_id: format!("se-{n:016x}"),
                version: 1,
                key: key.to_owned(),
                sentence: format!("What {key} holds."),
                shape: Shape::AnyJson,
                person_id: "pe-0123456789abcdef".to_owned(),
                saved_at: at,
            },
            Draft {
                version: 2,
                value: value.to_owned(),
                sha256: admin_service::sha256_hex(value.as_bytes()),
                bytes: value.len() as i32,
                source: Source::Typed,
                turn_id: None,
                person_id: "pe-0123456789abcdef".to_owned(),
                saved_at: at,
            },
        )
    }

    /// **The contract's example as a seed** (section 8.14): its prompt and
    /// two entries.
    pub(crate) fn example() -> StateSeed {
        StateSeed::new(
            3,
            "You are a careful assistant.",
            &[
                head(1, "approved-verbs", r#"{"verbs":["add","check"]}"#),
                head(2, "rules", r#""Answer in one sentence.""#),
            ],
        )
        .unwrap()
    }

    /// **A seed is the contract's frame and its record names each entry**:
    /// the example is 162 bytes of the digest the transcript names, its
    /// prompt's version, digest and length kept, and each entry's
    /// identity, versions, key, digest and length in the order given; its
    /// `Debug` names sizes and the digest alone.
    ///
    /// Perturbation (measured 2026-12-11): keep each entry's digest over
    /// the frame, and the entries' digests are not the transcript's.
    #[test]
    fn a_seed_is_the_contracts_frame_and_names_each_entry() {
        let seed = example();
        assert_eq!(seed.size(), 162);
        assert_eq!(
            seed.sha256(),
            "e15cdda360dbe4582c7ffe62a86cbb8faf9831a0935676fedcfa73d80440c3ab"
        );
        assert_eq!(
            seed.prompt(),
            (
                3,
                "9c5ab41ee45930a8ce4973daee1d72bc0164db48b195d20a0f21a934ba7974c1",
                28
            )
        );
        let said: Vec<(&str, i64, i64, &str, &str, i32)> = seed
            .entries()
            .iter()
            .map(|e| {
                (
                    e.entry_id.as_str(),
                    e.entry_version,
                    e.draft_version,
                    e.key.as_str(),
                    e.sha256.as_str(),
                    e.bytes,
                )
            })
            .collect();
        assert_eq!(
            said,
            [
                (
                    "se-0000000000000001",
                    1,
                    2,
                    "approved-verbs",
                    "746893adf5324bf6abc137ac11afd8754753ba0dfc8b111e5b4a32fe9b5a9af3",
                    25
                ),
                (
                    "se-0000000000000002",
                    1,
                    2,
                    "rules",
                    "1cceca80d0174a47cc75897521e5eeb23c6290ba52c71e4cd1de6ac89df50f67",
                    25
                ),
            ]
        );
        let debug = format!("{seed:?}");
        assert!(!debug.contains("careful"), "{debug}");
        assert!(debug.contains("162 bytes, 2 entries"), "{debug}");
    }

    /// **A seed that cannot be sent is refused when it is made**, before
    /// any record: five values at their own bound pass the frame's 262,144
    /// bytes and are refused naming the frame's length; 33 entries are too
    /// many; a prompt holding a control character is refused by the
    /// install's rule; a stored spelling that is not the board's is refused
    /// as read back otherwise.
    ///
    /// Perturbation (measured 2026-12-11): drop the frame's bound in
    /// `StateSeed::new`, and the five values are read back refused rather
    /// than past the bound.
    #[test]
    fn a_seed_that_cannot_be_sent_is_refused_when_it_is_made() {
        let big = format!("\"{}\"", "a".repeat(WRITTEN_BOUND - 2));
        let five: Vec<(Entry, Draft)> = (0..5).map(|n| head(n, &format!("k{n}"), &big)).collect();
        match StateSeed::new(1, "p", &five) {
            Err(SeedUnfit::PastBound(length)) => {
                assert!(length > SEED_FRAME_BOUND, "{length}")
            }
            other => panic!("{other:?}"),
        }
        let many: Vec<(Entry, Draft)> = (0..33).map(|n| head(n, &format!("k{n}"), "1")).collect();
        assert_eq!(
            StateSeed::new(1, "p", &many).unwrap_err(),
            SeedUnfit::TooMany(33)
        );
        assert_eq!(
            StateSeed::new(1, "p\u{1}", &[]).unwrap_err(),
            SeedUnfit::Prompt(PromptUnfit::ControlCharacter)
        );
        assert!(matches!(
            StateSeed::new(1, "p", &[head(1, "k", "[1, 2]")]),
            Err(SeedUnfit::Frame(_))
        ));
        assert_eq!(StateSeed::new(1, "p", &[]).unwrap().entries().len(), 0);
    }
}
