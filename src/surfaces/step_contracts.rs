//! conforms: web-a-steps-contract-card-names-each-ask-and-its-contract
//!
//! **Where a step's asks land** (Spec 6.3): each ask of the loop contract's
//! closed list with what answers it and the contracts behind it, as the
//! loop contract Weaver Web carries says
//! (`tests/fixtures/weaver-harness-loop-contract.md`, section 2.2, its
//! closed list of asks, and section 2.3, what the seam does not carry).
//! Claude Code's facts say each object's and drawn card's asks by this, each
//! contract by its document ID.

/// **The loop contract's closed list**, in its table's order: rows 1 to 10
/// are asks, row 11 the frame `refuse`, which ends a pass and is no ask
/// (`weaver-harness-loop-contract` section 2.2). A test holds it to the
/// carried copy's table.
pub const CLOSED_LIST: [&str; 11] = [
    "seated",
    "first_turn",
    "fullness",
    "flush",
    "recall",
    "shape",
    "decode",
    "write",
    "read",
    "end",
    "refuse",
];

/// **What the seam does not carry, of the harness's own**: an ask naming
/// one is a break (`weaver-harness-loop-contract` section 2.3).
pub const HARNESS_OWN: [&str; 2] = ["classify", "score"];

/// The flag on an ask outside the closed list.
pub const NOT_IN_LIST: &str = "not in the loop contract's closed list: the harness answers no such ask, and an ask outside the list is a break (weaver-harness-loop-contract section 2.2)";

/// The flag on `classify` or `score`.
pub const HARNESS_OWN_SAID: &str = "the harness's own, never askable: the seat does not offer it, and an ask naming it is a break (weaver-harness-loop-contract section 2.3)";

/// **Where an ask lands**: what answers it, the contracts behind it by
/// their document IDs, and the words of the carried copy that say it (whitespace aside), which a test finds in
/// the copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Landing {
    pub answered_by: &'static str,
    pub contracts: &'static [&'static str],
    pub evidence: &'static str,
}

/// **Where each ask of the closed list lands**, as the carried loop
/// contract says: none for a word outside the list.
pub fn landing(ask: &str) -> Option<Landing> {
    Some(match ask {
        "seated" | "first_turn" | "fullness" => Landing {
            answered_by: "the harness itself, by its own Ports call",
            contracts: &["weaver-harness-loop-contract"],
            evidence: "| 3 | `fullness` | none | `fullness()` |",
        },
        "flush" | "decode" => Landing {
            answered_by: "the SPU's decoder, its token seam",
            contracts: &["weaver-harness-spu-decode-contract"],
            evidence: "`weaver-harness-spu-decode-contract`: flush and elision valid between generations",
        },
        "recall" | "shape" => Landing {
            answered_by: "the state member",
            contracts: &["weaver-harness-state-contract"],
            evidence: "as `recall` and `shape` answer `null`",
        },
        "read" => Landing {
            answered_by: "the state member",
            contracts: &["weaver-harness-state-contract"],
            evidence: "by the `read` ask of `weaver-harness-state-contract` section 2",
        },
        "write" => Landing {
            answered_by: "the trace record, then the state member through the tee",
            contracts: &[
                "weaver-harness-trace-contract",
                "weaver-harness-state-contract",
            ],
            evidence: "`weaver-harness-trace-contract` section 3: the two kinds the loop's asks author.",
        },
        "end" | "refuse" => Landing {
            answered_by: "nothing: the harness closes the turn, which the gate opened",
            contracts: &[
                "weaver-harness-loop-contract",
                "weaver-harness-gate-contract",
            ],
            evidence: "Row 10, `end`, and the frame `refuse` end the pass and are answered by nothing.",
        },
        _ => return None,
    })
}

/// **The flag on an ask the closed list holds not**, none where it does.
pub fn flag(ask: &str) -> Option<&'static str> {
    if landing(ask).is_some() {
        None
    } else if HARNESS_OWN.contains(&ask) {
        Some(HARNESS_OWN_SAID)
    } else {
        Some(NOT_IN_LIST)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy() -> String {
        let text = std::str::from_utf8(crate::claude::fixtures::CONTRACT).unwrap();
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// **The closed list is the carried copy's table** (Spec 6.3): rows 1
    /// to 10 name the asks in order, row 11 the frame `refuse`; and the
    /// list an object's card is checked against is the same ten asks.
    ///
    /// Perturbation: write `decode` in `shape`'s place, and the copy's row 6 is
    /// not found in it.
    #[test]
    fn the_closed_list_is_the_carried_copys_table() {
        let text = std::str::from_utf8(crate::claude::fixtures::CONTRACT).unwrap();
        let mut rows: Vec<String> = Vec::new();
        for n in 1..=10 {
            let row = text
                .lines()
                .find(|l| l.starts_with(&format!("| {n} | `")))
                .unwrap_or_else(|| panic!("row {n} of section 2.2"));
            let ask = row.split('`').nth(1).unwrap();
            rows.push(ask.to_owned());
        }
        assert!(
            text.lines()
                .any(|l| l.starts_with("| 11 | the frame `refuse`, not an ask |"))
        );
        rows.push("refuse".to_owned());
        assert_eq!(rows, CLOSED_LIST);
        assert_eq!(&CLOSED_LIST[..10], crate::store::loop_object::ASKS);
    }

    /// **Each ask lands where the carried loop contract says** (Spec 6.3):
    /// every ask of the closed list has a landing, the words it cites are
    /// in the copy, and each contract those words name is one the landing
    /// names. The copy names each of them but the gate's, whose part of a
    /// pass the loop never sees.
    ///
    /// Perturbation: land `decode` on the state member's contract, and its
    /// words name the decode contract, which the landing does not.
    #[test]
    fn each_ask_lands_where_the_carried_loop_contract_says() {
        let copy = copy();
        for ask in CLOSED_LIST {
            let l = landing(ask).unwrap_or_else(|| panic!("{ask} lands"));
            let evidence = l.evidence.split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(copy.contains(&evidence), "{ask}: {evidence}");
            for id in l.contracts {
                assert!(
                    copy.contains(&format!("`{id}`")) || *id == "weaver-harness-gate-contract",
                    "{ask}: {id}"
                );
            }
            // Where the copy's words name a contract, the landing names it.
            for said in l.evidence.split('`').filter(|w| w.ends_with("-contract")) {
                assert!(l.contracts.contains(&said), "{ask}: {said}");
            }
        }
        assert_eq!(
            landing("decode").unwrap().contracts,
            ["weaver-harness-spu-decode-contract"]
        );
        assert_eq!(
            landing("read").unwrap().contracts,
            ["weaver-harness-state-contract"]
        );
        assert!(landing("classify").is_none() && landing("turn").is_none());
    }

    /// **An ask outside the closed list is flagged** (Spec 6.3): a word of
    /// version 1's list is flagged as outside it, `classify` and `score`
    /// as the harness's own.
    ///
    /// Perturbation: give every ask a landing, and `turn` is not flagged.
    #[test]
    fn an_ask_outside_the_closed_list_is_flagged() {
        assert_eq!(flag("turn"), Some(NOT_IN_LIST));
        assert_eq!(flag("classify"), Some(HARNESS_OWN_SAID));
        assert_eq!(flag("score"), Some(HARNESS_OWN_SAID));
        assert_eq!(flag("decode"), None);
    }
}
