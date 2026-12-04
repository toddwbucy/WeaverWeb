//! conforms: web-the-turns-trace-template-is-the-cards-reading
//!
//! **What one turn leaves on the trace** (Spec 6.3; act J5): the Loop
//! page's right column draws, above the panel, the template of one turn's
//! record as the cards declare it, derived on the server from the cards
//! alone, with no store and no ask. With nothing selected it is the
//! assembled loop's, its objects in calling order; with an object or a
//! drawn card selected, that item's legs alone.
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

/// What the template says where no loop is assembled and nothing is
/// selected.
pub const NOT_ASSEMBLED: &str = "No loop is assembled, so the board cannot read what a turn asks: a loop saved as text, or none, leaves what its own Python asks. Select a drawn card or an object to read its legs.";

/// What the template says of itself.
pub const A_TEMPLATE: &str = "A template, not a record: each leg runs where its condition holds, a pass that halts or breaks leaves less, and the trace holds what a turn left.";

/// **One leg's row**: the object it is a leg of, where the template is a
/// loop's; its condition, its ask, the events it leaves and what it keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub object: Option<String>,
    pub when: String,
    pub ask: String,
    pub events: &'static str,
    pub keeps: String,
}

/// **One turn's template**: its heading, its legs in order between the
/// turn's opening and close, or the reason it holds none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub heading: String,
    /// Whether its rows name their object: a loop's, of many objects.
    pub whole: bool,
    pub steps: Vec<Step>,
    pub said: Option<&'static str>,
}

fn steps_of<'a>(object: Option<&'a str>, card: &'a Card) -> impl Iterator<Item = Step> + 'a {
    let object = object.map(str::to_owned);
    card.legs.iter().map(move |leg| Step {
        object: object.clone(),
        when: leg.when.clone(),
        ask: leg.ask.clone(),
        events: events_of(&leg.ask).unwrap_or(NOT_ON_THE_SEAM),
        keeps: leg.keeps.clone(),
    })
}

/// **The assembled loop's template**: each object's legs, in calling
/// order; with no assembly, none, and why.
pub fn of_loop(objects: Option<&[(&str, &Card)]>) -> Template {
    match objects {
        Some(objects) => Template {
            heading: "One turn of the assembled loop".to_owned(),
            whole: true,
            steps: objects
                .iter()
                .flat_map(|&(name, card)| steps_of(Some(name), card))
                .collect(),
            said: None,
        },
        None => Template {
            heading: "One turn".to_owned(),
            whole: true,
            steps: Vec::new(),
            said: Some(NOT_ASSEMBLED),
        },
    }
}

/// **One item's template**: the selected object's or drawn card's legs.
pub fn of_item(name: &str, card: &Card) -> Template {
    Template {
        heading: format!("What {name}'s legs leave in a turn"),
        whole: false,
        steps: steps_of(None, card).collect(),
        said: None,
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

    /// **The loop's template is its objects' legs in calling order**, each
    /// naming its object; an item's is its legs alone; with no assembly the
    /// template holds no leg and says why.
    ///
    /// Perturbation: lay the objects' legs out by name, and the order is
    /// not the calling order.
    #[test]
    fn a_loops_template_is_its_objects_legs_in_calling_order() {
        let (room, put) = (card(&["fullness", "flush"]), card(&["decode", "end"]));
        let whole = of_loop(Some(&[("put_turn", &put), ("check_room", &room)][..]));
        assert!(whole.whole && whole.said.is_none());
        let read: Vec<(Option<&str>, &str)> = whole
            .steps
            .iter()
            .map(|s| (s.object.as_deref(), s.ask.as_str()))
            .collect();
        assert_eq!(
            read,
            [
                (Some("put_turn"), "decode"),
                (Some("put_turn"), "end"),
                (Some("check_room"), "fullness"),
                (Some("check_room"), "flush"),
            ]
        );
        assert_eq!(whole.steps[3].keeps, "flush kept");
        let one = of_item("check_room", &room);
        assert!(!one.whole && one.steps.iter().all(|s| s.object.is_none()));
        assert_eq!(one.steps.len(), 2);
        let old = of_item("old", &card(&["turn"]));
        assert_eq!(old.steps[0].events, NOT_ON_THE_SEAM);
        let none = of_loop(None);
        assert!(none.steps.is_empty());
        assert_eq!(none.said, Some(NOT_ASSEMBLED));
    }
}
