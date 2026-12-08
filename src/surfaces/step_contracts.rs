//! conforms: web-a-steps-contract-card-names-each-ask-and-its-contract
//! conforms: web-a-wires-contract-card-says-where-it-crosses
//! conforms: web-the-contract-card-says-what-weaver-web-cannot-know
//! conforms: web-a-cards-asks-and-its-wires-agree
//!
//! **The Contract card for a step and a wire** (Spec 6.3, the board as the
//! agent's business process, child 6). A step's card names each of its
//! asks, a leg's `ask`, with what answers it and the contract behind it,
//! as the loop contract Weaver Web carries says
//! (`tests/fixtures/weaver-harness-loop-contract.md`, section 2.2, its
//! closed list of asks, and section 2.3, what the seam does not carry); a
//! wire's card says where it crosses: inside the loop between two steps, or
//! the gate's side at turn in and turn ends. Each contract is said by
//! `surfaces::contracts`, so a step's card and a fixture's say one contract
//! the same way.
//!
//! **What Weaver Web can check is said as checked, with its result where
//! it holds one; what it cannot know is said so, never guessed**: the
//! contract version the running agent holds, whether a seam is open on it,
//! how the real harness answered, and STE100 at run time. Admin's `show`
//! names no seams and no contract versions, and no door carries them.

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

/// **One ask on a step's card**: the ask, its flag where it is outside the
/// closed list, and where it lands with each contract's lines.
pub struct AskLine {
    pub ask: String,
    pub flag: Option<&'static str>,
    pub answered_by: &'static str,
    pub cited: &'static str,
    pub contracts: Vec<Vec<(&'static str, String)>>,
}

/// **An ask said on a card**: flagged where the closed list holds it not,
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

/// **One line of what Weaver Web checked**: what, and its result where
/// Weaver Web holds one, `ok` false where the result is a hold.
pub struct Checked {
    pub what: &'static str,
    pub result: String,
    pub ok: bool,
}

/// **One line of what Weaver Web cannot know**: what, and why it cannot.
pub type Unknown = (&'static str, &'static str);

/// What Weaver Web cannot know of the running agent, said so: never a
/// version, a seam or an answer guessed.
pub const CANNOT_KNOW: [Unknown; 4] = [
    (
        "the contract version the running agent holds",
        "Weaver Web cannot know it: admin's show names no contract versions, and no door carries them",
    ),
    (
        "whether each seam is open on the running agent",
        "Weaver Web cannot know it: admin's show names no seams",
    ),
    (
        "how the real harness answered each ask",
        "Weaver Web cannot know it until the trace shows it: each answered ask writes one loop.ask event",
    ),
    (
        "STE100 at run time",
        "nothing launches it today, and no ask of the loop's names it",
    ),
];

/// **What a step's code says against its drawing**, as the board's state
/// against code holds it (child 5): none for a step with no code yet.
pub enum CodeAgainst {
    NoCode,
    Coded,
    Otherwise(usize),
    NoStep,
}

/// **A step's Contract card**: each ask on its legs in their order, each
/// once; what Weaver Web checked; and what it cannot know.
pub struct StepCard {
    pub asks: Vec<AskLine>,
    pub checked: Vec<Checked>,
    pub unknown: &'static [Unknown],
}

/// **The laid loop against the head**: the digest of the loop Weaver Web
/// last asked to install, and the head's, where each stands.
pub struct Laid<'a> {
    pub installed: Option<&'a str>,
    pub head: Option<&'a str>,
    /// Whether the step's object is in the head's assembly.
    pub assembled: bool,
}

/// **What Weaver Web checked of a step's asks against its wires** (Spec
/// 6.3, a card's asks and its wires agree; the board as the harness, child
/// 6): each difference `loop_diagram::asks_against_wires` names, or that
/// they agree.
pub const WIRES_AGREE: &str = "its asks and its wires agree";

/// **The check of a step's asks against its wires**, as its card holds it.
pub fn wires_checked(differences: &[String]) -> Checked {
    Checked {
        what: WIRES_AGREE,
        result: if differences.is_empty() {
            "yes: each decode, write and read has its wire, and each call, write and read wire its ask".to_owned()
        } else {
            format!("no: {}", differences.join(" "))
        },
        ok: differences.is_empty(),
    }
}

/// **A step's card** from its legs' asks, its code against the drawing,
/// its test's words where it has code, and the laid loop.
pub fn step_card(
    asks: &[&str],
    code: CodeAgainst,
    tested: Option<(&str, bool)>,
    laid: Laid<'_>,
) -> StepCard {
    let mut seen: Vec<&str> = Vec::new();
    for a in asks {
        if !seen.contains(a) {
            seen.push(a);
        }
    }
    let lines: Vec<AskLine> = seen.iter().map(|a| ask_line(a)).collect();
    let outside: Vec<&str> = lines
        .iter()
        .filter(|l| l.flag.is_some())
        .map(|l| l.ask.as_str())
        .collect();
    let mut checked = vec![Checked {
        what: "each ask is in the loop contract's closed list",
        result: if lines.is_empty() {
            "its legs name no ask".to_owned()
        } else if outside.is_empty() {
            format!(
                "yes: each of its {} ask{}",
                lines.len(),
                if lines.len() == 1 { "" } else { "s" }
            )
        } else {
            format!("no: {} is not in it", outside.join(", "))
        },
        ok: outside.is_empty(),
    }];
    let (said, ok) = match code {
        CodeAgainst::NoCode => ("not yet: no code is saved for this step".to_owned(), false),
        CodeAgainst::Coded => (
            "yes: the scan of its Python finds what its drawing says".to_owned(),
            true,
        ),
        CodeAgainst::Otherwise(n) => (
            format!(
                "no: {n} difference{} from its drawing, named in its card",
                if n == 1 { "" } else { "s" }
            ),
            false,
        ),
        CodeAgainst::NoStep => (
            "no step drew this code, so there is no drawing to hold it to".to_owned(),
            false,
        ),
    };
    checked.push(Checked {
        what: "its code asks what its drawing says",
        result: said,
        ok,
    });
    checked.push(match tested {
        None => Checked {
            what: "its test passed against the stand-in harness",
            result: "not yet: no code is saved for this step".to_owned(),
            ok: false,
        },
        Some((words, passed)) => Checked {
            what: "its test passed against the stand-in harness",
            result: words.to_owned(),
            ok: passed,
        },
    });
    let short = |d: &str| d.get(..12).unwrap_or(d).to_owned();
    checked.push(match (laid.installed, laid.head) {
        (None, _) => Checked {
            what: "the loop laid on the agent is the one assembled",
            result: "No loop installed from Weaver Web".to_owned(),
            ok: false,
        },
        (Some(i), Some(h)) if i == h => Checked {
            what: "the loop laid on the agent is the one assembled",
            result: format!(
                "the loop Weaver Web last asked to install, sha256 {}, is the head assembled{}",
                short(i),
                if laid.assembled {
                    ", this step's object in it"
                } else {
                    "; this step is not in it"
                }
            ),
            ok: laid.assembled,
        },
        (Some(i), _) => Checked {
            what: "the loop laid on the agent is the one assembled",
            result: format!(
                "no: the loop Weaver Web last asked to install, sha256 {}, is not the head",
                short(i)
            ),
            ok: false,
        },
    });
    StepCard {
        asks: lines,
        checked,
        unknown: &CANNOT_KNOW,
    }
}

/// **Where a wire crosses**, in words.
pub const INSIDE_THE_LOOP: &str =
    "inside the loop: no contract between them; the loop contract governs the file";
/// A wire from turn in.
pub const FROM_TURN_IN: &str = "the gate's side: a pass starts with the turn the gate opened, which reaches the loop as its pass";
/// A wire to turn ends.
pub const TO_TURN_ENDS: &str = "the gate's side: the pass ends with end or refuse, and the harness closes the turn the gate opened";
/// A call, to the decoder's port.
pub const A_CALL: &str =
    "a call: the decoder's token seam, the decode ask of the loop contract's row 7";
/// A write, to state.
pub const A_WRITE: &str = "a write: the state member, the write ask; its value crosses the tee whole, whatever the election";
/// A read, from state.
pub const A_READ: &str = "a read: the state member, the read and recall asks";
/// The tee's wire to state.
pub const THE_TEE_KEEPS: &str =
    "what the tee keeps: the trace's split toward state, by the agent's state election";

/// **A wire's Contract card**: its number, its ends, its way out's label,
/// who drew it, the number it replaced where a changed end made it, where
/// it crosses and the contracts behind that, and on the tee's wire what it
/// keeps.
pub struct WireCard {
    pub number: i32,
    pub replaced: Option<i32>,
    pub from: String,
    pub to: String,
    pub label: String,
    pub by: String,
    pub crosses: &'static str,
    /// What the tee keeps, on the tee's wire alone, else empty.
    pub keeps: String,
    pub contracts: Vec<Vec<(&'static str, String)>>,
}

/// **A wire's card** from the wire and what the tee keeps, in words (the
/// agent's state election as declared, or the ruled default).
pub fn wire_card(w: &crate::store::loop_diagram::Wire, tee_keeps: &str) -> WireCard {
    use crate::store::loop_diagram::{TURN_ENDS, TURN_IN, WireKind, end_said, kind_of};
    let gate: &[&str] = &[
        "weaver-harness-gate-contract",
        "weaver-harness-loop-contract",
    ];
    let (crosses, ids): (&'static str, &[&str]) = match kind_of(&w.from, &w.to) {
        Ok(WireKind::Call) => (
            A_CALL,
            &[
                "weaver-harness-spu-decode-contract",
                "weaver-harness-loop-contract",
            ],
        ),
        Ok(WireKind::Write) => (
            A_WRITE,
            &[
                "weaver-harness-state-contract",
                "weaver-harness-loop-contract",
            ],
        ),
        Ok(WireKind::Read) => (
            A_READ,
            &[
                "weaver-harness-state-contract",
                "weaver-harness-loop-contract",
            ],
        ),
        Ok(WireKind::Keeps) => (THE_TEE_KEEPS, &["weaver-harness-state-contract"]),
        _ if w.from == TURN_IN => (FROM_TURN_IN, gate),
        _ if w.to == TURN_ENDS => (TO_TURN_ENDS, gate),
        _ => (INSIDE_THE_LOOP, &["weaver-harness-loop-contract"]),
    };
    WireCard {
        number: w.number,
        replaced: w.replaced,
        from: end_said(&w.from).to_owned(),
        to: end_said(&w.to).to_owned(),
        label: w.label.clone().unwrap_or_default(),
        by: w.saved_by.clone(),
        crosses,
        keeps: if crosses == THE_TEE_KEEPS {
            tee_keeps.to_owned()
        } else {
            String::new()
        },
        contracts: lines_of(ids),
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
    /// as the harness's own, and the card's check says no, naming them.
    ///
    /// Perturbation: give every ask a landing, and `turn` is not flagged.
    #[test]
    fn an_ask_outside_the_closed_list_is_flagged() {
        assert_eq!(ask_line("turn").flag, Some(NOT_IN_LIST));
        assert_eq!(ask_line("classify").flag, Some(HARNESS_OWN_SAID));
        assert_eq!(ask_line("score").flag, Some(HARNESS_OWN_SAID));
        assert_eq!(ask_line("decode").flag, None);
        let card = step_card(
            &["decode", "turn", "decode"],
            CodeAgainst::NoCode,
            None,
            Laid {
                installed: None,
                head: None,
                assembled: false,
            },
        );
        assert_eq!(card.asks.len(), 2, "each ask once");
        assert!(!card.checked[0].ok);
        assert_eq!(card.checked[0].result, "no: turn is not in it");
        let clean = step_card(
            &["recall", "decode", "end"],
            CodeAgainst::Coded,
            Some(("passed", true)),
            Laid {
                installed: None,
                head: None,
                assembled: false,
            },
        );
        assert!(clean.checked[0].ok && clean.checked[1].ok && clean.checked[2].ok);
        assert_eq!(clean.checked[3].result, "No loop installed from Weaver Web");
    }

    /// **What Weaver Web cannot know is said so** (Spec 6.3): the running
    /// agent's contract version, its seams, the real harness's answers
    /// and STE100 at run time each stand on every step's card as unknown,
    /// and no line claims a version.
    ///
    /// Perturbation: say the running version as the carried copy's, and
    /// the line claims one.
    #[test]
    fn what_weaver_web_cannot_know_is_said_so() {
        let card = step_card(
            &["decode"],
            CodeAgainst::Coded,
            Some(("passed", true)),
            Laid {
                installed: Some("abc"),
                head: Some("abc"),
                assembled: true,
            },
        );
        let whats: Vec<&str> = card.unknown.iter().map(|(w, _)| *w).collect();
        assert_eq!(
            whats,
            [
                "the contract version the running agent holds",
                "whether each seam is open on the running agent",
                "how the real harness answered each ask",
                "STE100 at run time",
            ]
        );
        let (_, version) = card.unknown[0];
        assert!(
            version.starts_with("Weaver Web cannot know it"),
            "{version}"
        );
        assert!(!version.contains("weaver-loop/"), "{version}");
        assert!(card.checked[3].ok, "{}", card.checked[3].result);
    }

    fn wire(n: i32, from: &str, to: &str, label: Option<&str>) -> crate::store::loop_diagram::Wire {
        crate::store::loop_diagram::Wire {
            wire_id: format!("bw-{n:016x}"),
            number: n,
            replaced: None,
            from: from.into(),
            to: to.into(),
            label: label.map(Into::into),
            saved_by: "pe-1".into(),
        }
    }

    /// **A wire says where it crosses** (Spec 6.3): between two steps it is
    /// inside the loop, under the loop contract alone; from turn in or to
    /// turn ends it is the gate's side, with the harness-gate contract; a
    /// call the decoder's seam, a write and a read the state member, and
    /// the tee's wire to state what it keeps (the board as the harness,
    /// child 3), each headed by its number.
    ///
    /// Perturbation: give a wire between two steps the gate's contract,
    /// and it fails.
    #[test]
    fn a_wire_says_where_it_crosses() {
        let inside = wire_card(&wire(1, "check_room", "reply", Some("yes")), "keeps: x");
        assert_eq!(inside.crosses, INSIDE_THE_LOOP);
        assert_eq!(inside.number, 1);
        assert_eq!(inside.contracts.len(), 1);
        assert_eq!(inside.contracts[0][0].1, "weaver-harness-loop-contract");
        let start = wire_card(&wire(2, "turn-in", "check_room", None), "keeps: x");
        assert_eq!(start.crosses, FROM_TURN_IN);
        assert_eq!(start.contracts[0][0].1, "weaver-harness-gate-contract");
        let close = wire_card(&wire(3, "reply", "turn-ends", None), "keeps: x");
        assert_eq!(close.crosses, TO_TURN_ENDS);
        assert_eq!(close.contracts[0][0].1, "weaver-harness-gate-contract");
        let call = wire_card(&wire(4, "check_room", "spu.decoder", None), "keeps: x");
        assert_eq!((call.crosses, call.to.as_str()), (A_CALL, "the decoder"));
        assert_eq!(call.contracts[0][0].1, "weaver-harness-spu-decode-contract");
        let write = wire_card(&wire(5, "check_room", "state", None), "keeps: x");
        assert_eq!(write.crosses, A_WRITE);
        assert!(write.crosses.contains("crosses the tee whole"));
        assert_eq!(write.contracts[0][0].1, "weaver-harness-state-contract");
        let read = wire_card(&wire(6, "state", "check_room", None), "keeps: x");
        assert_eq!(read.crosses, A_READ);
        let tee = wire_card(&wire(7, "tee", "state", None), "keeps: x");
        assert_eq!(
            (tee.crosses, tee.keeps.as_str()),
            (THE_TEE_KEEPS, "keeps: x")
        );
        assert!(write.keeps.is_empty());
    }
}
