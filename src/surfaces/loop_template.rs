//! conforms: web-a-steps-turn-stands-on-its-contract-card
//!
//! **A step's turn** (Spec 6.3; act J5, moved onto the step's Contract card
//! by the operator's walk 3 of 2026-12-08, where the One turn box under the
//! board left it): what one turn leaves on the trace of the selected
//! object's or drawn card's legs, as its card declares them, derived on
//! the server from the card alone, with no store and no ask. With nothing
//! selected no turn is drawn: the harness's card stands there.
//!
//! **The events are the loop contract's** (`weaver-harness-loop-contract`
//! sections 2.2 and 3.3, at WeaverAgent `cffb87ef`), read in this
//! repository's words: every pass opens one turn, `turn.started`, and
//! closes it once, `turn.closed`, every event it authors between them;
//! each answered ask authors one `loop.ask` after its port's own events,
//! `flush` its flush or refusal, `recall` its recall, `decode` the decode's
//! messages, model events and tool rounds, `write` its `state.write`,
//! `read` nothing of its own; `end` authors no `loop.ask`, the
//! turn's close recording it. **A template, not a record**: a leg's
//! condition says when it runs, and a pass that halts or breaks leaves
//! less; the record itself is read from the trace.

use crate::store::loop_object::Card;

/// **The events one answered ask leaves**, by the contract's table, in
/// order; none for an ask version 3's seam does not carry.
pub fn events_of(ask: &str) -> Option<&'static str> {
    Some(match ask {
        "seated" | "first_turn" | "fullness" | "shape" => "loop.ask",
        "flush" => "flush, or its refusal; then loop.ask",
        "recall" => "recall; then loop.ask",
        "decode" => "the decode's messages and model events, its tool rounds; then loop.ask",
        "write" => "state.write, the key and the value written; then loop.ask",
        "read" => "loop.ask",
        "end" => "no loop.ask: the turn's close records it",
        _ => return None,
    })
}

/// What a leg whose ask version 3 does not carry leaves.
pub const NOT_ON_THE_SEAM: &str =
    "nothing on version 3's seam: an ask of version 1 of the loop contract";

/// The template's first row: the pass opens its turn.
pub const OPENS: &str = "turn.started: the pass opens its turn, before any event it authors";

/// The template's last row: the pass closes its turn.
pub const CLOSES: &str =
    "turn.closed: end or refuse closes the turn once, after every event it authors";

/// What the template says of itself.
pub const A_TEMPLATE: &str = "A template, not a record: each leg runs where its condition holds, a pass that halts or breaks leaves less, and the trace holds what a turn left.";

/// **One leg's row**: its condition, its ask, the events it leaves and
/// what it keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub when: String,
    pub ask: String,
    pub events: &'static str,
    pub keeps: String,
}

/// **A step's turn**: its heading and its legs in order between the
/// turn's opening and close.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub heading: String,
    pub steps: Vec<Step>,
}

/// **One step's turn**: the selected object's or drawn card's legs.
pub fn of_item(name: &str, card: &Card) -> Template {
    Template {
        heading: format!("A step's turn: what {name}'s legs leave"),
        steps: card
            .legs
            .iter()
            .map(|leg| Step {
                when: leg.when.clone(),
                ask: leg.ask.clone(),
                events: events_of(&leg.ask).unwrap_or(NOT_ON_THE_SEAM),
                keeps: leg.keeps.clone(),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::loop_object::{Leg, Symbol};

    fn card(asks: &[&str]) -> Card {
        Card {
            symbol: Symbol::Process,
            from: "gate".into(),
            to: "decoder".into(),
            legs: asks
                .iter()
                .map(|ask| Leg {
                    when: "always".into(),
                    verb: "put".into(),
                    noun: "turn".into(),
                    ask: (*ask).into(),
                    keeps: format!("{ask} kept"),
                })
                .collect(),
        }
    }

    /// **Each of version 3's asks leaves the contract's events**: one
    /// `loop.ask` for every answered ask, after a flush's, a recall's, a
    /// decode's or a write's own, a read's alone; `end` none, the close
    /// recording it; an ask of version 1 nothing on the seam.
    ///
    /// Perturbation: give `write` no `state.write`, and the template says a
    /// write leaves the answered ask alone.
    ///
    /// Perturbation: give `end` a `loop.ask`, and the template says the
    /// close's ask is recorded as an answered one.
    #[test]
    fn each_ask_leaves_the_contracts_events() {
        for ask in crate::store::loop_object::ASKS {
            let events = events_of(ask).unwrap_or_else(|| panic!("{ask} has its events"));
            if *ask == "end" {
                assert!(events.starts_with("no loop.ask"), "{events}");
            } else {
                assert!(events.ends_with("loop.ask"), "{ask}: {events}");
            }
        }
        assert!(events_of("flush").unwrap().starts_with("flush"));
        assert!(events_of("recall").unwrap().starts_with("recall"));
        assert!(events_of("decode").unwrap().contains("model events"));
        assert!(events_of("write").unwrap().starts_with("state.write"));
        assert_eq!(events_of("read"), Some("loop.ask"));
        for ask in crate::store::loop_object::ASKS_VERSION_1 {
            assert_eq!(events_of(ask), None, "{ask}");
        }
    }

    /// **A step's turn is its legs in their order**, each with its ask's
    /// events and what it keeps; a leg of version 1's ask leaves nothing
    /// on version 3's seam.
    #[test]
    fn a_steps_turn_is_its_legs_in_order() {
        let room = card(&["fullness", "flush"]);
        let one = of_item("check_room", &room);
        let read: Vec<&str> = one.steps.iter().map(|s| s.ask.as_str()).collect();
        assert_eq!(read, ["fullness", "flush"]);
        assert_eq!(one.steps[1].keeps, "flush kept");
        assert!(one.heading.contains("check_room"), "{}", one.heading);
        let old = of_item("old", &card(&["turn"]));
        assert_eq!(old.steps[0].events, NOT_ON_THE_SEAM);
    }
}
