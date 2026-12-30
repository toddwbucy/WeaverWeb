//! conforms: web-a-steps-contract-card-names-each-ask-and-its-contract
//!
//! **Where a step's asks land** (Spec 6.3): each ask of the loop contract's
//! closed list with what answers it and the contracts behind it, as the
//! loop contract Weaver Web carries says
//! (`tests/fixtures/weaver-harness-loop-contract.md`, section 2.2, its
//! closed list of asks, and section 2.3, what the seam does not carry).
//! Claude Code's facts say each object's and drawn card's asks by this.
//! Each contract is said by `surfaces::contracts`.

use crate::surfaces::contracts;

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
/// their document IDs, where the loop contract says so, and the words of
/// the carried copy that say it (whitespace aside), which a test finds in
/// the copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Landing {
    pub answered_by: &'static str,
    pub contracts: &'static [&'static str],
    pub cited: &'static str,
    pub evidence: &'static str,
}

/// **Where each ask of the closed list lands**, as the carried loop
/// contract says: none for a word outside the list.
pub fn landing(ask: &str) -> Option<Landing> {
    Some(match ask {
        "seated" | "first_turn" | "fullness" => Landing {
            answered_by: "the harness itself, by its own Ports call",
            contracts: &["weaver-harness-loop-contract"],
            cited: "weaver-harness-loop-contract section 2.2, rows 1 to 3",
            evidence: "| 3 | `fullness` | none | `fullness()` |",
        },
        "flush" | "decode" => Landing {
            answered_by: "the SPU's decoder, its token seam",
            contracts: &["weaver-harness-spu-decode-contract"],
            cited: "weaver-harness-loop-contract section 2.2, rows 4 and 7, and section 10",
            evidence: "`weaver-harness-spu-decode-contract`: flush and elision valid between generations",
        },
        "recall" | "shape" => Landing {
            answered_by: "the state member",
            contracts: &["weaver-harness-state-contract"],
            cited: "weaver-harness-loop-contract section 2.2, rows 5 and 6, and a read's passage",
            evidence: "as `recall` and `shape` answer `null`",
        },
        "read" => Landing {
            answered_by: "the state member",
            contracts: &["weaver-harness-state-contract"],
            cited: "weaver-harness-loop-contract section 2.2, row 9 and a read's passage",
            evidence: "by the `read` ask of `weaver-harness-state-contract` section 2",
        },
        "write" => Landing {
            answered_by: "the trace record, then the state member through the tee",
            contracts: &[
                "weaver-harness-trace-contract",
                "weaver-harness-state-contract",
            ],
            cited: "weaver-harness-loop-contract section 2.2, row 8 and a state write's passage, and section 10",
            evidence: "`weaver-harness-trace-contract` section 3: the two kinds the loop's asks author.",
        },
        "end" | "refuse" => Landing {
            answered_by: "nothing: the harness closes the turn, which the gate opened",
            contracts: &[
                "weaver-harness-loop-contract",
                "weaver-harness-gate-contract",
            ],
            cited: "weaver-harness-loop-contract section 2.2, rows 10 and 11",
            evidence: "Row 10, `end`, and the frame `refuse` end the pass and are answered by nothing.",
        },
        _ => return None,
    })
}

/// **One ask of a step's**: the ask, its flag where it is outside the
/// closed list, and where it lands with each contract's lines.
pub struct AskLine {
    pub ask: String,
    pub flag: Option<&'static str>,
    pub answered_by: &'static str,
    pub cited: &'static str,
    pub contracts: Vec<Vec<(&'static str, String)>>,
}

/// **An ask said**: flagged where the closed list holds it not,
/// its landing and contracts where it does.
pub fn ask_line(ask: &str) -> AskLine {
    match landing(ask) {
        Some(l) => AskLine {
            ask: ask.to_owned(),
            flag: None,
            answered_by: l.answered_by,
            cited: l.cited,
            contracts: lines_of(l.contracts),
        },
        None => AskLine {
            ask: ask.to_owned(),
            flag: Some(if HARNESS_OWN.contains(&ask) {
                HARNESS_OWN_SAID
            } else {
                NOT_IN_LIST
            }),
            answered_by: "nothing: no ask of this name crosses the seam",
            cited: "weaver-harness-loop-contract sections 2.2 and 2.3",
            contracts: Vec::new(),
        },
    }
}

fn lines_of(ids: &[&str]) -> Vec<Vec<(&'static str, String)>> {
    ids.iter()
        .filter_map(|id| contracts::contract(id))
        .map(contracts::card_lines)
        .collect()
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
    /// every ask of the closed list has a landing, each contract it names
    /// is one the board carries or names, and the words it cites are in
    /// the copy.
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
                assert!(contracts::contract(id).is_some(), "{ask}: {id}");
            }
            // Where the copy's words name a contract, the landing names it.
            for c in contracts::CONTRACTS.iter() {
                if l.evidence.contains(c.id) {
                    assert!(l.contracts.contains(&c.id), "{ask}: {}", c.id);
                }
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
        assert_eq!(ask_line("turn").flag, Some(NOT_IN_LIST));
        assert_eq!(ask_line("classify").flag, Some(HARNESS_OWN_SAID));
        assert_eq!(ask_line("score").flag, Some(HARNESS_OWN_SAID));
        assert_eq!(ask_line("decode").flag, None);
    }
}
