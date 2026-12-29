//! conforms: web-each-contract-the-board-names-is-carried-or-said-not-carried
//!
//! **The contracts the board names** (Spec 6.3, the board as the agent's
//! business process; the brief of 2026-12-08): each fixture and connector
//! of the platform carries the WeaverAgent contracts that govern it, and
//! its one Contract card says each one's document ID, status,
//! version, what crosses it and where Weaver Web read it.
//!
//! **Read from copies Weaver Web carries**, taken byte for byte from
//! WeaverAgent's main at [`PINNED_AT`], the organ channel's at
//! [`RENAMED_AT`], each pinned below by its SHA-256 so a drifted copy fails
//! a test. The loop contract is the copy section 2.16
//! already carries (identical at its commit and at [`PINNED_AT`]). **One
//! document is not
//! carried**: `weaver-gate-world-contract` names a box's own accounts and
//! groups, which this repository does not hold (its hard boundaries), so its card cites it by ID and WeaverAgent's digest
//! and says why. Nothing here is read at run time from WeaverAgent: Weaver
//! Web never reaches the agent's source.

use crate::claude::fixtures;

/// The WeaverAgent commit the copies and digests below are taken from.
pub const PINNED_AT: &str = "286315685d0954bda9848a4d9d0b18a2b5c47091";

/// The WeaverAgent commit that renamed the harness crate to the
/// coordinator, where a copy that differs only by that rename is read.
pub const RENAMED_AT: &str = "982f5264bc1bcbb4f77d9d2b562c8d9804bcf37f";

/// **One contract as the board says it**.
#[derive(Debug)]
pub struct Contract {
    /// Its document ID, as the document's own `Document ID` line names it.
    pub id: &'static str,
    /// Where WeaverAgent keeps it.
    pub path: &'static str,
    /// `merged` or `draft`, as its own `Status` line says.
    pub status: &'static str,
    /// Its version where the document states one, else none.
    pub version: Option<&'static str>,
    /// What crosses it, in words drawn from the document.
    pub crosses: &'static str,
    /// The copy Weaver Web carries, else none.
    pub copy: Option<&'static [u8]>,
    /// The WeaverAgent commit the copy and digest are taken from.
    pub commit: &'static str,
    /// The document's SHA-256 at [`Contract::commit`].
    pub sha256: &'static str,
    /// Why no copy is carried, where none is.
    pub not_carried: Option<&'static str>,
}

/// Why `weaver-gate-world-contract` is not carried.
pub const GATE_WORLD_NOT_CARRIED: &str =
    "not carried: it names a box's own accounts and groups, which this repository does not hold";

/// **Every contract the board names**, the platform's order.
pub const CONTRACTS: [Contract; 11] = [
    Contract {
        id: "weaver-gate-world-contract",
        path: "docs/crates/contracts/weaver-gate-world-contract.md",
        status: "merged",
        version: None,
        crosses: "one request line in and one close line out per turn, the gate relaying them opaquely between the world and the harness",
        copy: None,
        commit: PINNED_AT,
        sha256: "3b444ecda16f4f3c91ad2f697e9a005e6a9b8548528c8969fffa5c14e306341e",
        not_carried: Some(GATE_WORLD_NOT_CARRIED),
    },
    Contract {
        id: "weaver-harness-gate-contract",
        path: "docs/crates/contracts/weaver-harness-gate-contract.md",
        status: "merged",
        version: None,
        crosses: "six exchanges: raise, quiesce, lower and tool execution, opened by the harness; the turn and a fault report, opened by the gate",
        copy: Some(include_bytes!(
            "../../tests/fixtures/contracts/weaver-harness-gate-contract.md"
        )),
        commit: PINNED_AT,
        sha256: "b6929d5ce1fe05bdb01e72adeec564cf0457184fb351115a3cf6fe21e5189fb5",
        not_carried: None,
    },
    Contract {
        id: "weaver-harness-loop-contract",
        path: "docs/crates/contracts/weaver-harness-loop-contract.md",
        status: "draft",
        version: Some("weaver-loop/3"),
        crosses: "the frames hello, pass, ask, return and refuse over one socket pair; the loop asks from a closed list of eleven and the harness answers",
        copy: Some(fixtures::CONTRACT),
        commit: PINNED_AT,
        sha256: "10ded9256f867a3d003daefa40317cf1d96798f0b26317e40cd6f5979c8cc6c3",
        not_carried: None,
    },
    Contract {
        id: "weaver-organ-channel",
        path: "docs/crates/contracts/weaver-organ-channel.md",
        status: "merged",
        version: None,
        crosses: "not a contract between two parties: the organ channel's mechanics (two initiators, the exchange as the unit, its ordering), stated once and drawn by the residency, gate and admin seams",
        copy: Some(include_bytes!(
            "../../tests/fixtures/contracts/weaver-organ-channel.md"
        )),
        commit: RENAMED_AT,
        sha256: "006eb4fede663733fe094e94cda72bb81d23aeb11af0beaa7ce1c4f65ff923e1",
        not_carried: None,
    },
    Contract {
        id: "weaver-harness-spu-contract",
        path: "docs/crates/contracts/weaver-harness-spu-contract.md",
        status: "merged",
        version: None,
        crosses: "the residency seam: Admit the model and Release the model",
        copy: Some(include_bytes!(
            "../../tests/fixtures/contracts/weaver-harness-spu-contract.md"
        )),
        commit: PINNED_AT,
        sha256: "ff3927f0f6a714377cb293247b295c798be7b7bb670b5f25baec56b8afa99c3d",
        not_carried: None,
    },
    Contract {
        id: "weaver-harness-spu-decode-contract",
        path: "docs/crates/contracts/weaver-harness-spu-decode-contract.md",
        status: "merged",
        version: None,
        crosses: "the token seam: open a session, append and generate, re-feed, cancel, flush and elide; the SPU's faults",
        copy: Some(include_bytes!(
            "../../tests/fixtures/contracts/weaver-harness-spu-decode-contract.md"
        )),
        commit: PINNED_AT,
        sha256: "3d65047c617fd6bfced5d3dd56086358650ee62e9d4d34b2c6bdaa53c62f3cda",
        not_carried: None,
    },
    Contract {
        id: "weaver-harness-spu-classify-contract",
        path: "docs/crates/contracts/weaver-harness-spu-classify-contract.md",
        status: "merged",
        version: None,
        crosses: "the label seam: readiness once, then Classify, content in and every scored label out; faults",
        copy: Some(include_bytes!(
            "../../tests/fixtures/contracts/weaver-harness-spu-classify-contract.md"
        )),
        commit: PINNED_AT,
        sha256: "4a66ee1feb594169b7e4468beaf271e2706ab36d921ba57626d9876ed6e462b5",
        not_carried: None,
    },
    Contract {
        id: "weaver-harness-spu-ste100-contract",
        path: "docs/crates/state-management/weaver-harness-spu-ste100-contract.md",
        status: "merged",
        version: Some("0.7"),
        crosses: "admission and readiness, then content checked against the declared STE100 verbs and grammar, a classification result back; it binds only where the declaration elects the classifier",
        copy: Some(include_bytes!(
            "../../tests/fixtures/contracts/weaver-harness-spu-ste100-contract.md"
        )),
        commit: PINNED_AT,
        sha256: "daeaf539591d3a28389ed1c5851a27f7aa5adab09eff2494520af64b1a9b3968",
        not_carried: None,
    },
    Contract {
        id: "weaver-harness-state-contract",
        path: "docs/crates/contracts/weaver-harness-state-contract.md",
        status: "merged",
        version: None,
        crosses: "the election, then distillates, then the asks recall, shape and read, and save points",
        copy: Some(include_bytes!(
            "../../tests/fixtures/contracts/weaver-harness-state-contract.md"
        )),
        commit: PINNED_AT,
        sha256: "9e952cf8fa342d0bae6a6389c3c96fefa30fd32ed79fb4763cf5c9e6fdcc98bd",
        not_carried: None,
    },
    Contract {
        id: "weaver-harness-trace-contract",
        path: "docs/crates/contracts/weaver-harness-trace-contract.md",
        status: "merged",
        version: None,
        crosses: "one exchange, Emit: each event the harness authors, in order",
        copy: Some(include_bytes!(
            "../../tests/fixtures/contracts/weaver-harness-trace-contract.md"
        )),
        commit: PINNED_AT,
        sha256: "c63756516d97a62a2ba355fbb6804c85b816e50122ea851f37a38dbcdca17a35",
        not_carried: None,
    },
    Contract {
        id: "weaver-admin-harness-contract",
        path: "docs/crates/contracts/weaver-admin-harness-contract.md",
        status: "merged",
        version: None,
        crosses: "the coordination seam: enter the run, with the state election the tee applies, and the lifecycle's other exchanges",
        copy: Some(include_bytes!(
            "../../tests/fixtures/contracts/weaver-admin-harness-contract.md"
        )),
        commit: PINNED_AT,
        sha256: "428dbf3c167a95fd3414d3c4fb57942d2990401f6dde3986ad61d7862d7ef052",
        not_carried: None,
    },
];

/// **What the tee's Contract card quotes** (child 8 of the board as the
/// agent's business process): each passage the card cites, its document,
/// its section and its words, quoted only as the carried copy says them
/// (a test finds each in its copy, its line breaks read as spaces).
pub const TEE_CITES: [(&str, &str, &str); 3] = [
    (
        "weaver-harness-loop-contract",
        "section 2.2",
        "the state tee carries that event whole under every election",
    ),
    (
        "weaver-harness-loop-contract",
        "section 2.2",
        "Nothing enters state except off the tee",
    ),
    (
        "weaver-admin-harness-contract",
        "section 5",
        "the state election the tee applies, resolved to the ruled default where the declaration is silent",
    ),
];

/// **The contract by its document ID**.
pub fn contract(id: &str) -> Option<&'static Contract> {
    CONTRACTS.iter().find(|c| c.id == id)
}

/// **The contracts governing a fixture or connector of the platform**, by
/// the word its link's `part` member carries, in the order the card says
/// them.
pub fn of_part(part: &str) -> Vec<&'static Contract> {
    let ids: &[&str] = match part {
        "gate" => &["weaver-gate-world-contract", "weaver-harness-gate-contract"],
        "harness" => &[
            "weaver-harness-loop-contract",
            "weaver-organ-channel",
            "weaver-harness-trace-contract",
        ],
        "spu" => &[
            "weaver-harness-spu-contract",
            "weaver-harness-spu-decode-contract",
            "weaver-harness-spu-classify-contract",
            "weaver-harness-spu-ste100-contract",
        ],
        "residency" => &["weaver-harness-spu-contract", "weaver-organ-channel"],
        "decoder" => &["weaver-harness-spu-decode-contract"],
        "adapter" => &[
            "weaver-harness-loop-contract",
            "weaver-harness-spu-decode-contract",
        ],
        "classify" => &["weaver-harness-spu-classify-contract"],
        "ste100" => &["weaver-harness-spu-ste100-contract"],
        "state" => &["weaver-harness-state-contract"],
        "tee" => &[
            "weaver-harness-loop-contract",
            "weaver-admin-harness-contract",
        ],
        _ => &[],
    };
    ids.iter().filter_map(|id| contract(id)).collect()
}

/// **One contract's card in words**: each line the card shows, what and
/// its value.
pub fn card_lines(c: &Contract) -> Vec<(&'static str, String)> {
    let short = &c.sha256[..12];
    vec![
        ("document", c.id.to_owned()),
        ("status", c.status.to_owned()),
        (
            "version",
            c.version.unwrap_or("no version stated").to_owned(),
        ),
        ("what crosses it", c.crosses.to_owned()),
        (
            "read from",
            match c.not_carried {
                None => format!(
                    "the copy Weaver Web carries, WeaverAgent {} at {}, sha256 {short}",
                    c.path,
                    &c.commit[..8]
                ),
                Some(why) => format!(
                    "{why}; WeaverAgent {} at {}, sha256 {short}",
                    c.path,
                    &c.commit[..8]
                ),
            },
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value of the document's own bold header line `**<key>:**`, to
    /// its line's end, its backticks dropped.
    fn header(text: &str, key: &str) -> Option<String> {
        let mark = format!("**{key}:**");
        let at = text.find(&mark)? + mark.len();
        let rest = &text[at..];
        let line = rest.split("**").next().unwrap_or(rest);
        let line = line.split("\n\n").next().unwrap_or(line);
        Some(
            line.replace('`', "")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
        )
    }

    /// **Every carried copy is the document at its pin, and the list says
    /// what the document says** (the brief of 2026-12-08, answer 7): each
    /// copy's SHA-256 is its pin; its own `Document ID` line names the ID;
    /// its `Status` line opens with the status; a version is listed exactly
    /// where the document states one; and the one copy not carried says
    /// why.
    ///
    /// Perturbation: change one byte of a carried copy, and it fails.
    #[test]
    fn every_carried_copy_is_the_document_at_its_pin() {
        let mut carried = 0;
        for c in &CONTRACTS {
            let Some(copy) = c.copy else {
                assert_eq!(c.id, "weaver-gate-world-contract");
                assert!(c.not_carried.is_some_and(|w| w.contains("does not hold")));
                continue;
            };
            carried += 1;
            assert!(c.not_carried.is_none(), "{}", c.id);
            assert_eq!(fixtures::sha256(copy), c.sha256, "{} drifted", c.id);
            let text = std::str::from_utf8(copy).expect("a copy is text");
            assert!(text.is_ascii(), "{}", c.id);
            let id = header(text, "Document ID").expect("a Document ID line");
            assert_eq!(id.split_whitespace().next(), Some(c.id), "{id}");
            let status = header(text, "Status").expect("a Status line");
            assert!(
                status.to_lowercase().starts_with(c.status),
                "{}: {status}",
                c.id
            );
            match (c.version, header(text, "Version")) {
                (Some(v), Some(said)) => assert!(said.starts_with(v), "{}: {said}", c.id),
                (Some(v), None) => assert!(status.contains(v), "{}: {status}", c.id),
                (None, said) => assert_eq!(said, None, "{}", c.id),
            }
        }
        assert_eq!(carried, 10);
        let organ = contract("weaver-organ-channel").expect("listed");
        assert!(
            card_lines(organ)
                .iter()
                .any(|(_, v)| v.contains(" at 982f5264, "))
        );
        assert_eq!(
            contract("weaver-harness-loop-contract").map(|c| c.sha256),
            Some(fixtures::CONTRACT_SHA256)
        );
    }

    /// **Each fixture and connector names its contracts, and only the
    /// listed ones**: STE100's is the one outside WeaverAgent's
    /// `contracts/`, classify's and the decoder's are their own seams, and
    /// nothing joins the gate and the SPU.
    ///
    /// Perturbation: give the gate the decoder's contract, and it fails.
    #[test]
    fn each_part_names_its_contracts() {
        let ids = |p: &str| of_part(p).iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(
            ids("gate"),
            ["weaver-gate-world-contract", "weaver-harness-gate-contract"]
        );
        for part in ["gate", "state", "tee", "harness"] {
            assert!(
                ids(part).iter().all(|id| !id.contains("spu")),
                "{part}: no contract joins it to the SPU"
            );
        }
        assert_eq!(ids("ste100"), ["weaver-harness-spu-ste100-contract"]);
        assert!(
            contract("weaver-harness-spu-ste100-contract")
                .is_some_and(|c| c.path.contains("state-management"))
        );
        assert_eq!(ids("decoder"), ["weaver-harness-spu-decode-contract"]);
        assert_eq!(ids("spu").len(), 4);
        for part in crate::surfaces::loop_parts::SELECTABLE {
            assert!(!of_part(part).is_empty(), "{part} names a contract");
        }
        // **The tee's card names the loop contract and admin's seam**, and
        // the harness's names the trace's, since every event goes on the
        // trace (child 8).
        assert_eq!(
            ids("tee"),
            [
                "weaver-harness-loop-contract",
                "weaver-admin-harness-contract"
            ]
        );
        assert!(ids("harness").contains(&"weaver-harness-trace-contract"));
    }

    /// **Every passage the tee's card quotes is in its carried copy**, its
    /// line breaks read as spaces, under the section the card names (child
    /// 8 of the board as the agent's business process).
    ///
    /// Perturbation: cite a passage the copy does not hold, and it fails.
    #[test]
    fn the_tees_card_quotes_its_copies() {
        let flat = |b: &[u8]| {
            std::str::from_utf8(b)
                .expect("a copy is text")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        for (id, section, words) in TEE_CITES {
            let c = contract(id).expect("a cited contract is listed");
            let copy = flat(c.copy.expect("a cited contract is carried"));
            let at = copy
                .find(words)
                .unwrap_or_else(|| panic!("{id} does not say: {words}"));
            let number = section.trim_start_matches("section ");
            let heading = copy[..at]
                .rfind("## ")
                .map(|h| &copy[h + 3..])
                .and_then(|h| h.split_whitespace().next())
                .unwrap_or_default();
            assert!(
                heading.trim_end_matches('.') == number,
                "{id}: {words} stands under {heading}, not {section}"
            );
            assert!(of_part("tee").iter().any(|c| c.id == id), "{id}");
        }
    }
}
