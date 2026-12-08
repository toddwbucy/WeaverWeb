//! conforms: web-a-fixed-piece-or-port-is-selected-by-its-query-member
//! conforms: web-the-spus-ports-are-drawn-as-the-contracts-allow
//! conforms: web-one-contract-card-holds-a-pieces-facts
//! conforms: web-the-harness-card-stands-with-nothing-selected
//!
//! **The platform's panels** (Spec 6.3; Todd's walk
//! of 2026-12-04, "when I click on the gate icon nothing is selected. I
//! should see contract information here?", and walk 2 of the look,
//! 2026-12-07, the board drawing the platform as WeaverAgent builds it):
//! the gate, the harness, the SPU and its four connectors (residency, the
//! decoder, classify and STE100), the tee and state are each a link on
//! the board (the tee replacing the trace's line, child 8 of the board as
//! the agent's business process, faithful to WeaverAgent's main at
//! 28631568: every event goes on the trace, which the harness's card says), with no script, carrying the query member `part`, and
//! the Contract column then holds the part's one card, its contracts
//! (`surfaces::contracts`) and then the facts Weaver Web has of it, each beside where it is read from. A
//! fact Weaver Web cannot know is said so, never guessed. Every read is
//! the Loop page's own, under its one grant check; nothing here writes.

use crate::declaration::Document;
use crate::declaration::state_election::StateElection;
use crate::link::register::Agent;
use crate::store::declarations::Saved;
use crate::surfaces::reading::when;

/// **The fixed pieces and ports a selection may name**, in the board's
/// order (the board as the harness): the gate, the SPU and its ports (the
/// decoder's, an adapter's and STE100's), the tee and state. A word this
/// board does not draw, the harness's or an old connector's among them,
/// selects nothing.
pub const SELECTABLE: [&str; 7] = [
    "gate", "spu", "decoder", "adapter", "ste100", "tee", "state",
];

/// **A fixed piece or port in words**, as its link and its card say it.
pub fn part_said(part: &str) -> &'static str {
    match part {
        "gate" => "the gate",
        "harness" => "the harness",
        "spu" => "the SPU",
        "residency" => "the SPU's residency",
        "decoder" => "the SPU's decoder port",
        "adapter" => "an adapter's port on the SPU",
        "classify" => "the SPU's classify",
        "ste100" => "the SPU's STE100 port",
        "state" => "the state member",
        "tee" => "the tee",
        _ => "a part",
    }
}

/// **What kind of piece a part is**: a port of the SPU, else a fixture.
pub fn part_kind(part: &str) -> &'static str {
    match part {
        "decoder" | "adapter" | "ste100" => "port",
        _ => "fixture",
    }
}

/// **The piece or port the query's `part` member names**: exactly one of
/// [`SELECTABLE`], else none.
pub fn part_of(query: Option<&str>) -> Option<&'static str> {
    let named = query?
        .split('&')
        .find_map(|member| member.strip_prefix("part="))?;
    SELECTABLE.into_iter().find(|p| *p == named)
}

/// **A part's link**: `page`, the page's own address with any member a
/// selection keeps, with the `part` member naming it and the board's
/// anchor.
pub fn part_href(page: &str, part: &str) -> String {
    let join = if page.contains('?') { '&' } else { '?' };
    format!("{page}{join}part={part}#board")
}

/// **A fixed piece's or port's link on the board**: its address, its class
/// (`staged`, and `selected` where it is the one selected) and its label.
pub struct PartLink {
    pub href: String,
    pub class: &'static str,
    pub aria: String,
}

/// **The fixed pieces' and ports' links**, in the board's order.
pub struct PartLinks {
    pub gate: PartLink,
    pub spu: PartLink,
    pub decoder: PartLink,
    pub adapter: PartLink,
    pub ste100: PartLink,
    pub tee: PartLink,
    pub state: PartLink,
}

impl PartLinks {
    /// **A port's link**, by its `part` word; the SPU's own link for a
    /// word that names no port.
    pub fn port(&self, part: &str) -> &PartLink {
        match part {
            "decoder" => &self.decoder,
            "adapter" => &self.adapter,
            "ste100" => &self.ste100,
            _ => &self.spu,
        }
    }

    pub fn of(page: &str, selected: Option<&str>) -> PartLinks {
        let link = |part: &'static str| {
            let on = selected == Some(part);
            PartLink {
                href: part_href(page, part),
                class: if on { "staged selected" } else { "staged" },
                aria: if on {
                    format!("{}, of the platform, selected", part_said(part))
                } else {
                    format!(
                        "{}, of the platform: select it for its contract and its facts",
                        part_said(part)
                    )
                },
            }
        };
        PartLinks {
            gate: link("gate"),
            spu: link("spu"),
            decoder: link("decoder"),
            adapter: link("adapter"),
            ste100: link("ste100"),
            tee: link("tee"),
            state: link("state"),
        }
    }
}

/// **One fact of a part's panel**: what it is, its value, and where Weaver
/// Web reads it from. `known` false where Weaver Web cannot know it, and the
/// value then says why.
pub struct Fact {
    pub what: &'static str,
    pub value: String,
    pub from: String,
    pub known: bool,
}

fn fact(what: &'static str, value: impl Into<String>, from: impl Into<String>) -> Fact {
    Fact {
        what,
        value: value.into(),
        from: from.into(),
        known: true,
    }
}

/// **A platform part's panel**: its name and kind, its Contract card's
/// contracts, each as the lines the card shows, its facts, and a link
/// where one stands (the trace's live view).
pub struct PartPanel {
    pub name: &'static str,
    pub kind: &'static str,
    pub contracts: Vec<Vec<(&'static str, String)>>,
    pub facts: Vec<Fact>,
    pub link: Option<(String, &'static str)>,
}

impl PartPanel {
    /// **A part's panel**: its words, kind and contracts from its `part`
    /// word, and these facts.
    pub fn of(part: &str, facts: Vec<Fact>, link: Option<(String, &'static str)>) -> PartPanel {
        PartPanel {
            name: part_said(part),
            kind: part_kind(part),
            contracts: crate::surfaces::contracts::of_part(part)
                .into_iter()
                .map(crate::surfaces::contracts::card_lines)
                .collect(),
            facts,
            link,
        }
    }
}

/// What the harness is.
pub const HARNESS_IS: &str = "the board itself: the loop is the harness's business logic, drawn as steps and wires, and the gate, the SPU, the tee and state are its fixed pieces";
/// **The trace, in the harness's one line** (child 8): no line of its own
/// on the board, since every event goes on it.
pub const HARNESS_TRACE: &str =
    "every event goes on the trace, in order: turns, asks and writes among them";
/// Where that is read from.
pub const HARNESS_IS_FROM: &str = "WeaverAgent's harness and organ documents at 28631568, in words";
/// The loop's asks.
pub const ASKS_SAID: &str = "eleven, a closed list: seated, first_turn, fullness, flush, recall, shape, decode, write, read, end, and the frame refuse; the harness answers each";
/// Where they are read from.
pub const ASKS_FROM: &str = "weaver-harness-loop-contract section 2, the copy carried";
/// What the SPU is.
pub const SPU_IS: &str = "the organ that holds the model, with four connectors: residency, the decoder, classify and STE100";
/// Where that is read from.
pub const SPU_IS_FROM: &str = "WeaverAgent's weaver-spu crate at 28631568, in words";
/// **What Weaver Web cannot know of a seam on the running agent.**
pub const SEAM_UNKNOWN: &str = "Weaver Web cannot know it: admin's show names no seams and no contract versions, and no door carries them to this server.";
/// Where that is said from.
pub const SEAM_UNKNOWN_FROM: &str = "not read: no door carries it";
/// What residency does.
pub const RESIDENCY_DOES: &str = "admits the model and releases it, on the SPU's organ channel";
/// What the decoder does.
pub const DECODER_DOES: &str =
    "generates: the loop's decode and flush asks are answered through it, by the harness";
/// Whether the loop may ask classify.
pub const CLASSIFY_ASKED: &str =
    "no: classify and score are the harness's own, and an ask naming one is a break";
/// Where that is read from.
pub const CLASSIFY_ASKED_FROM: &str = "weaver-harness-loop-contract section 2.3, the copy carried";
/// **Whether STE100 runs**: nothing launches it today.
pub const STE100_RUNS: &str = "no: nothing launches it today. WeaverAgent builds it as its own process, the SPU crate calls its entry dormant, and its contract names as its caller the compiled loop WeaverAgent has retired.";
/// Where that is read from.
pub const STE100_RUNS_FROM: &str =
    "WeaverAgent's weaver-spu crate and the STE100 contract at 28631568";
/// Whether the loop may ask STE100.
pub const STE100_ASKED: &str = "no: the loop contract's eleven asks hold none for it";

/// **The prompt at load**: seated by the harness when the agent loads.
pub const PROMPT_AT_LOAD: &str =
    "seated at load: the system prompt is read in Build's System prompt box, from the agent";
/// **Residency**, on the harness's card since the board stands for it.
pub const RESIDENCY_AT_LOAD: &str = "the harness admits the model at the load's enter and releases it at its leave, on the SPU's organ channel; never a step's call";
/// Where that is read from.
pub const RESIDENCY_FROM: &str = "weaver-harness-spu-contract section 2, the copy carried";
/// **The harness's own classifier scoring**.
pub const CLASSIFIER_SCORING: &str =
    "the harness's own: it opens classify and score for itself, and no ask of the loop names them";

/// **The harness's card**, Contract's first with nothing selected (the
/// operator's walk 3 of 2026-12-08: the board stands for the harness):
/// what it is, that every event goes on the trace (with the trace's door
/// and its live view), the loop's asks, the loop contract this build
/// writes against, the runner's version said as unknown, the prompt
/// seated at load, residency's admit and release, and its own classifier
/// scoring.
pub fn harness_panel(row: &Agent) -> PartPanel {
    PartPanel::of(
        "harness",
        vec![
            fact("what it is", HARNESS_IS, HARNESS_IS_FROM),
            fact("the trace", HARNESS_TRACE, TRACE_HOLDS_FROM),
            fact("where the trace stays", TRACE_STAYS, TRACE_STAYS_FROM),
            trace_door(row),
            fact("what the loop may ask it", ASKS_SAID, ASKS_FROM),
            fact(
                "the loop contract Weaver Web writes against",
                CONTRACT_BUILT,
                CONTRACT_FROM,
            ),
            Fact {
                what: "the version the agent's loop runner speaks",
                value: RUNNER_UNKNOWN.to_owned(),
                from: RUNNER_FROM.to_owned(),
                known: false,
            },
            fact("the prompt at load", PROMPT_AT_LOAD, PROMPT_FROM),
            fact("residency", RESIDENCY_AT_LOAD, RESIDENCY_FROM),
            fact(
                "classifier scoring",
                CLASSIFIER_SCORING,
                CLASSIFY_ASKED_FROM,
            ),
        ],
        Some((
            format!("/agents/{}/trace", row.agent_id.as_str()),
            TRACE_LIVE,
        )),
    )
}

/// **A seam's openness on the running agent**, said as unknown.
fn seam_unknown() -> Fact {
    Fact {
        what: "whether it is open on the running agent",
        value: SEAM_UNKNOWN.to_owned(),
        from: SEAM_UNKNOWN_FROM.to_owned(),
        known: false,
    }
}

/// **The SPU's panel**: what it is and the model the deployment record
/// names, where the person reads it (`record`, else `record_said` why not).
pub fn spu_panel(record: &[(&'static str, String)], record_said: &str) -> PartPanel {
    let model = match record.iter().find(|(what, _)| *what == "decoder") {
        Some((_, value)) => fact("the model", value.clone(), RECORD_FROM),
        None => Fact {
            what: "the model",
            value: record_said.to_owned(),
            from: RECORD_FROM.to_owned(),
            known: false,
        },
    };
    PartPanel::of(
        "spu",
        // **Which of its seams are open is unknown** here (Spec 6.3;
        // CodeRabbit on #370), as the two connectors' panels say.
        vec![
            fact("what it is", SPU_IS, SPU_IS_FROM),
            model,
            seam_unknown(),
        ],
        None,
    )
}

/// **The residency connector's panel.**
pub fn residency_panel() -> PartPanel {
    PartPanel::of(
        "residency",
        vec![
            fact("what it does", RESIDENCY_DOES, SPU_IS_FROM),
            seam_unknown(),
        ],
        None,
    )
}

/// **The classify connector's panel**: the harness's own.
pub fn classify_panel() -> PartPanel {
    PartPanel::of(
        "classify",
        vec![
            fact("may the loop ask it", CLASSIFY_ASKED, CLASSIFY_ASKED_FROM),
            seam_unknown(),
        ],
        None,
    )
}

/// **The STE100 connector's panel**: built, not launched.
pub fn ste100_panel() -> PartPanel {
    PartPanel::of(
        "ste100",
        vec![
            fact("does it run", STE100_RUNS, STE100_RUNS_FROM),
            fact("may the loop ask it", STE100_ASKED, ASKS_FROM),
        ],
        None,
    )
}

/// **What an adapter's port is** (the board as the harness).
pub const ADAPTER_IS: &str =
    "a LoRA adapter the declaration names on a model, drawn as a dashed port: not callable yet";
/// **Whether the loop may name an adapter for a decode**, in the loop
/// contract's words at its pin.
pub const ADAPTER_ASKED: &str = "not yet: a decode naming an adapter is refused until per-decode selection lands, so a decode runs under the load's adapter, or the base where none is declared, and no wire ends on this port";
/// Where the adapter's rule is read from.
pub const ADAPTER_ASKED_FROM: &str =
    "weaver-harness-loop-contract section 2.2, A step's adapter, the copy carried";
/// Where the adapter's port is read from.
pub const ADAPTER_IS_FROM: &str = "the declaration saved under this name, its models' adapters";

/// **An adapter's port's panel** (the board as the harness): what it is
/// and why no wire ends on it.
pub fn adapter_panel() -> PartPanel {
    PartPanel::of(
        "adapter",
        vec![
            fact("what it is", ADAPTER_IS, ADAPTER_IS_FROM),
            fact("may the loop ask it", ADAPTER_ASKED, ADAPTER_ASKED_FROM),
        ],
        None,
    )
}

/// The loop contract version this build writes against, and its pin.
pub const CONTRACT_BUILT: &str = "weaver-loop/3, at WeaverAgent cffb87ef";
/// Where it is read from.
pub const CONTRACT_FROM: &str = "this build: the version its cards and its fixtures are pinned to";
/// **What Weaver Web cannot know of the gate**: the version the agent's
/// loop runner speaks.
pub const RUNNER_UNKNOWN: &str = "Weaver Web cannot know it. The loop runner's hello passes between the runner and its relay inside the appliance, and no door carries it to this server. A runner older than the loop it is given refuses it at load.";
/// Where that is said from.
pub const RUNNER_FROM: &str = "not read: no door carries it";
/// What crosses the gate.
pub const GATE_CROSSES: &str = "the turn in and the reply out; the loop's asks never cross it";
/// Where that is read from.
pub const GATE_CROSSES_FROM: &str = "weaver-gate-world-contract, in words";
/// Where the gate's door is read from.
pub const DOOR_FROM: &str = "the register's gate plane and the listener's last frame from gate-con, as the agent page reads them";

/// Where the deployment record is read from.
pub const RECORD_FROM: &str = "the confirmed setup's deployment record, as Confirm locked it";
/// Where the loaded tuple is read from.
pub const LOADED_FROM: &str = "the register row's tuple, from the agent's last show";
/// Where the decoder's panel says the tuple came from where the trace's
/// `load` event set it.
pub const LOADED_FROM_EVENT: &str = "the register row's tuple, from the trace's load event";
/// Where the decoder's panel says the tuple came from where the row names
/// a source this build does not know.
pub const LOADED_FROM_UNNAMED: &str = "the register row's tuple, from an unnamed source";

/// **The tuple's source in words**, as the row records it (migration
/// `0012`): its `show`, its trace's `load` event, or a source unnamed.
fn loaded_from(source: Option<&str>) -> &'static str {
    use crate::declaration::reported::Source;
    match source.and_then(Source::of) {
        Some(Source::Show) => LOADED_FROM,
        Some(Source::Event) => LOADED_FROM_EVENT,
        None => LOADED_FROM_UNNAMED,
    }
}
/// What the decoder's panel says where no show has reported a tuple.
pub const LOADED_NONE: &str = "not reported: no show has answered with the agent's tuple";

/// What a write carries across the tee.
pub const TEE_WHOLE: &str = "a write's value crosses the tee whole, whatever the election";
/// Where that is read from.
pub const TEE_FROM: &str = "weaver-harness-loop-contract section 2.2, the copy carried";
/// Where the store and the election are read from.
pub const DECLARED_FROM: &str = "the declaration saved under this name";
/// What the state panel says where no declaration is saved under the name.
pub const NO_DECLARATION: &str = "No declaration is saved under this name, so Weaver Web holds no state store or election for this agent: an agent's declaration is its setup, which does not carry them.";
/// What it says where the saved head could not be read.
pub const DECLARATION_UNREAD: &str =
    "The declaration saved under this name could not be read just now.";
/// Where the system prompt's status is read from.
pub const PROMPT_FROM: &str = "admin's read-prompt, the operator contract's version 4";

/// What the trace holds.
pub const TRACE_HOLDS: &str = "every event, in order: turns, asks and writes among them";
/// Where that is read from.
pub const TRACE_HOLDS_FROM: &str = "the trace contract, in words";
/// Where the trace stays.
pub const TRACE_STAYS: &str = "on the appliance: Weaver Web reads it through admin-con's relay and keeps a window of it, never the record";
/// Where that is read from.
pub const TRACE_STAYS_FROM: &str = "Spec sections 7.3 and 8";
/// Where the trace door's state is read from.
pub const TRACE_DOOR_FROM: &str = "admin-con's hello and door frames, kept on the register row";
/// The live view's link words.
pub const TRACE_LIVE: &str = "The live view of the trace's window";

/// **The gate's panel**: what crosses it and its door as the agent page
/// reads it (`door` the gate plane's word and detail). The loop contract
/// and the runner's version are the harness's (the loop meets the harness,
/// never the gate).
pub fn gate_panel(door: (&str, &str)) -> PartPanel {
    PartPanel::of(
        "gate",
        vec![
            fact("what crosses it", GATE_CROSSES, GATE_CROSSES_FROM),
            fact("its door", format!("{}: {}", door.0, door.1), DOOR_FROM),
        ],
        None,
    )
}

/// **The decoder's panel**: the deployment record's members where the
/// person reads it (`record`, else `record_said` why not), and the tuple
/// the agent last reported loaded.
pub fn decoder_panel(
    record: &[(&'static str, String)],
    record_said: &str,
    row: &Agent,
) -> PartPanel {
    let mut facts: Vec<Fact> = record
        .iter()
        .filter(|(what, _)| {
            [
                "decoder",
                "adapter",
                "context length",
                "turn context",
                "devices",
            ]
            .contains(what)
        })
        .map(|(what, value)| fact(what, value.clone(), RECORD_FROM))
        .collect();
    if facts.is_empty() {
        facts.push(Fact {
            what: "the deployment record",
            value: record_said.to_owned(),
            from: RECORD_FROM.to_owned(),
            known: false,
        });
    }
    facts.push(match (&row.tuple, row.tuple_at) {
        (Some(tuple), at) => {
            let from = loaded_from(row.tuple_source.as_deref());
            fact(
                "what the agent last reported loaded",
                tuple.to_string(),
                match at {
                    Some(at) => format!("{from}, {}", when(at)),
                    None => from.to_owned(),
                },
            )
        }
        (None, _) => Fact {
            what: "what the agent last reported loaded",
            value: LOADED_NONE.to_owned(),
            from: LOADED_FROM.to_owned(),
            known: false,
        },
    });
    facts.insert(0, fact("what it does", DECODER_DOES, SPU_IS_FROM));
    PartPanel::of("decoder", facts, None)
}

/// **An election in words**, as the declaration's rendering spells it.
pub fn election_said(election: &StateElection) -> String {
    if election.is_default() {
        return "every kind, with its envelope (the default)".to_owned();
    }
    let kinds = election
        .keys
        .iter()
        .map(|k| {
            if k.paths.is_empty() {
                k.kind.clone()
            } else {
                format!("{} (paths {})", k.kind, k.paths.join(", "))
            }
        })
        .collect::<Vec<_>>()
        .join("; ");
    if election.all_kinds {
        format!("every kind, with its envelope; these kinds' key paths too: {kinds}")
    } else if kinds.is_empty() {
        "no kind".to_owned()
    } else {
        format!("only these kinds: {kinds}")
    }
}

/// **State's panel**: the store and the election from the declaration
/// saved under the agent's name (`named`, the agent page's own read), what a
/// write carries across the tee, and the system prompt's status.
pub fn state_panel(named: &anyhow::Result<Option<Saved>>, prompt_said: &str) -> PartPanel {
    let mut facts = match named {
        Ok(Some(saved)) => match Document::read_saved(&saved.body) {
            Ok(document) => {
                let from = format!("{DECLARED_FROM}, version {}", saved.version);
                let election = match (&document.state_election, document.store.word()) {
                    (Some(election), _) => election_said(election),
                    (None, "none") => "none: the store none takes no election".to_owned(),
                    (None, _) => "not declared: admin resolves it to the default, every kind with its envelope".to_owned(),
                };
                vec![
                    fact("the state store", document.store.word(), from.clone()),
                    fact("the state election, the kinds teed", election, from),
                ]
            }
            Err(_) => vec![Fact {
                what: "the state store and election",
                value: DECLARATION_UNREAD.to_owned(),
                from: DECLARED_FROM.to_owned(),
                known: false,
            }],
        },
        Ok(None) => vec![Fact {
            what: "the state store and election",
            value: NO_DECLARATION.to_owned(),
            from: DECLARED_FROM.to_owned(),
            known: false,
        }],
        Err(_) => vec![Fact {
            what: "the state store and election",
            value: DECLARATION_UNREAD.to_owned(),
            from: DECLARED_FROM.to_owned(),
            known: false,
        }],
    };
    facts.push(fact("what crosses the tee", TEE_WHOLE, TEE_FROM));
    facts.push(Fact {
        what: "the system prompt",
        value: prompt_said.to_owned(),
        from: PROMPT_FROM.to_owned(),
        known: false,
    });
    PartPanel::of("state", facts, None)
}

/// **The trace door as admin-con last reported it**, on the harness's
/// panel.
fn trace_door(row: &Agent) -> Fact {
    match (row.trace_door, row.trace_door_at) {
        (Some(open), at) => fact(
            "the trace door",
            format!(
                "{}{}",
                if open { "open" } else { "closed" },
                at.map(|at| format!(", as admin-con reported at {}", when(at)))
                    .unwrap_or_default()
            ),
            TRACE_DOOR_FROM,
        ),
        (None, _) => Fact {
            what: "the trace door",
            value: "not reported: admin-con has not said".to_owned(),
            from: TRACE_DOOR_FROM.to_owned(),
            known: false,
        },
    }
}

/// What the tee is.
pub const TEE_IS: &str = "the harness's split of the trace toward the state member: it applies the agent's state election, and nothing enters state except off it";
/// Where that is read from.
pub const TEE_IS_FROM: &str = "weaver-harness-loop-contract section 2.2 and weaver-admin-harness-contract section 5, the copies carried";
/// **What Weaver Web cannot know of the tee on the running agent.**
pub const TEE_UNKNOWN: &str = "Weaver Web cannot know it: whether a tee stands on the running agent, whether it was lost, and what it took. Admin's show names none of them, and no door carries them to this server.";

/// **What the tee keeps, in its line on the board and on its panel**: the
/// agent's state election as the declaration saved under its name states
/// it, the ruled default where none is declared, nothing under the store
/// `none`, and said as unread where the declaration could not be read.
pub fn tee_keeps(named: &anyhow::Result<Option<Saved>>) -> String {
    match named {
        Ok(Some(saved)) => match Document::read_saved(&saved.body) {
            Ok(document) => match (&document.state_election, document.store.word()) {
                (Some(election), _) => election_said(election),
                (None, "none") => "nothing: the store none takes no election".to_owned(),
                (None, _) => TEE_RULED_DEFAULT.to_owned(),
            },
            Err(_) => TEE_UNREAD.to_owned(),
        },
        Ok(None) => TEE_RULED_DEFAULT.to_owned(),
        Err(_) => TEE_UNREAD.to_owned(),
    }
}

/// The tee's words where no election is declared.
pub const TEE_RULED_DEFAULT: &str = "the ruled default, every kind with its envelope";
/// The tee's words where the declaration could not be read.
pub const TEE_UNREAD: &str = "not read just now";

/// **The tee's panel** (child 8): what it is, the passages its contracts
/// say of it, quoted from the copies carried, what the board checks (the
/// election as declared under the agent's name, `named`) and what it
/// cannot know.
pub fn tee_panel(named: &anyhow::Result<Option<Saved>>) -> PartPanel {
    let mut facts = vec![fact("what it is", TEE_IS, TEE_IS_FROM)];
    for (id, section, words) in crate::surfaces::contracts::TEE_CITES {
        facts.push(fact(
            "what its contract says",
            format!("\"{words}\""),
            format!("{id} {section}, the copy carried"),
        ));
    }
    let declared = matches!(named, Ok(Some(_)));
    facts.push(Fact {
        what: "what the board checks: the state election as declared",
        value: tee_keeps(named),
        from: DECLARED_FROM.to_owned(),
        known: declared,
    });
    facts.push(fact("what crosses the tee", TEE_WHOLE, TEE_FROM));
    facts.push(Fact {
        what: "what it does on the running agent",
        value: TEE_UNKNOWN.to_owned(),
        from: SEAM_UNKNOWN_FROM.to_owned(),
        known: false,
    });
    PartPanel::of("tee", facts, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The decoder's panel names the tuple's own source** (#339's review,
    /// 2026-12-05): a tuple set by `show` is said to be from the agent's
    /// last show, one set by the trace's `load` event from that event, and
    /// one of a source this build does not know from an unnamed source.
    ///
    /// Perturbation (measured 2026-12-05): say every tuple is from the last
    /// show, and the event's row is red.
    #[test]
    fn the_decoders_panel_names_the_tuples_own_source() {
        assert_eq!(loaded_from(Some("show")), LOADED_FROM);
        assert_eq!(loaded_from(Some("event")), LOADED_FROM_EVENT);
        assert_eq!(loaded_from(Some("later")), LOADED_FROM_UNNAMED);
        assert_eq!(loaded_from(None), LOADED_FROM_UNNAMED);
    }

    /// **The SPU's panel says its seams are unknown** (Spec 6.3; CodeRabbit
    /// on #370), with the model read and without it, as the residency and
    /// classify connectors' panels do.
    ///
    /// Perturbation: leave the seams out of the SPU's facts, and both
    /// readings are red.
    #[test]
    fn the_spus_panel_says_its_seams_are_unknown() {
        let record = vec![("decoder", "a model".to_owned())];
        for panel in [spu_panel(&record, "read"), spu_panel(&[], "not read")] {
            let seam = panel
                .facts
                .iter()
                .find(|f| f.value == SEAM_UNKNOWN)
                .expect("the SPU's panel says its seams are unknown");
            assert!(!seam.known);
            assert_eq!(seam.from, SEAM_UNKNOWN_FROM);
            assert!(panel.facts.iter().any(|f| f.what == "the model"));
        }
        for panel in [residency_panel(), classify_panel()] {
            assert!(panel.facts.iter().any(|f| f.value == SEAM_UNKNOWN));
        }
    }

    /// **A part is named by its query member, exactly**: one of the seven
    /// words, the four fixed pieces and the three ports, else none; a word
    /// the board as the harness no longer draws selects nothing.
    ///
    /// Perturbation: keep the nine words of the board before, and
    /// `part=harness` selects the harness.
    #[test]
    fn the_query_names_its_part_exactly() {
        assert_eq!(part_of(None), None);
        for word in [
            "gate", "spu", "decoder", "adapter", "ste100", "tee", "state",
        ] {
            assert_eq!(part_of(Some(&format!("part={word}"))), Some(word));
        }
        for retired in ["harness", "residency", "classify"] {
            assert_eq!(part_of(Some(&format!("part={retired}"))), None, "{retired}");
        }
        assert_eq!(part_of(Some("part=gate")), Some("gate"));
        assert_eq!(part_of(Some("strip=talk&part=tee")), Some("tee"));
        assert_eq!(part_of(Some("part=trace")), None);
        assert_eq!(part_of(Some("part=Gate")), None);
        assert_eq!(part_of(Some("part=gates")), None);
        assert_eq!(part_of(Some("part=")), None);
        assert_eq!(part_of(Some("object=gate")), None);
        assert_eq!(
            part_href("/agents/ag-1/loop", "state"),
            "/agents/ag-1/loop?part=state#board"
        );
        assert_eq!(
            part_href("/agents/ag-1/loop?strip=talk", "decoder"),
            "/agents/ag-1/loop?strip=talk&part=decoder#board"
        );
    }

    /// **An election in words**: the default, a list of kinds alone, and
    /// every kind with key paths.
    #[test]
    fn an_election_is_said_as_declared() {
        use crate::declaration::state_election::ElectedKind;
        assert_eq!(
            election_said(&StateElection::agents_default()),
            "every kind, with its envelope (the default)"
        );
        let only = StateElection {
            all_kinds: false,
            keys: vec![
                ElectedKind {
                    kind: "turn".to_owned(),
                    paths: vec![],
                },
                ElectedKind {
                    kind: "decode".to_owned(),
                    paths: vec!["text".to_owned()],
                },
            ],
        };
        assert_eq!(
            election_said(&only),
            "only these kinds: turn; decode (paths text)"
        );
    }
}
