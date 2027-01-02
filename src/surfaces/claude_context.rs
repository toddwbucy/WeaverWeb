//! conforms: web-the-note-says-what-a-step-can-call-and-whether-the-agent-has-run
//! conforms: web-the-system-prompt-is-saved-in-weaver-web
//!
//! **This agent's facts, as each turn carries them to Claude Code** (Spec
//! 2.16; the Planner's note of 2026-12-05 on the operator's ruling that Claude Code
//! be told what the application is, what the agent is and where it fits).
//! The app prompt (`src/claude/app-prompt.md`, given on the run's command
//! line) says what never changes; this note says what this agent is today, from
//! the store alone: its name, its confirmed deployment record (decoder,
//! adapter, context length), what it last reported loaded and its load
//! state, its saved loop by its version and digest, its system prompt saved
//! in Weaver Web by version and digest (the operator's word of 2026-12-08),
//! what a step can call of the SPU, whether the agent has run and, where it
//! has, the order to name what a change touches before its install, and the
//! agent's prepared state (Spec 6.4, Prepare state child 4): each live entry
//! by its key, identity, shape, head version and file under `state/`, the
//! changes held for the person, and what became of Claude Code's last state
//! file. It rides as one named text after the person's own context, within
//! the run's context bound, and never enters the command line.
//!
//! **The order of cutting** (the Planner's brief of 2026-12-07): the note is
//! written in a fixed order and cut from its tail, so when room runs short
//! the selection's line goes first, then whether the agent has run and what
//! a step can call, then the system prompt's line and the loop, the prepared
//! state, the record and the agent's name last of all. The prepared state is
//! written whole, at most 32 entries of one line each, their held changes and
//! one sentence of at most 4,096 bytes, so a cut that reaches it has already
//! taken everything after it.

use std::fmt::Write as _;

use crate::claude::asks::Context;
use crate::store::AgentId;
use crate::store::Store;
use crate::store::claude_conversation::TurnPage;

/// **The system prompt saved in Weaver Web, in the note** (Spec 2.16,
/// 6.3): the latest saved version by its number and SHA-256, or the
/// shipped default where none is saved. Never the text.
pub fn system_prompt_said(latest: Option<(i64, &str)>) -> String {
    match latest {
        Some((version, sha256)) => {
            format!("System prompt: version {version} saved in Weaver Web, sha256 {sha256}.")
        }
        None => SYSTEM_PROMPT_DEFAULT.to_owned(),
    }
}

/// The note's line where no system prompt is saved.
pub const SYSTEM_PROMPT_DEFAULT: &str =
    "System prompt: the shipped default, not saved in Weaver Web yet.";

/// **The prepared state's lead in the note** (Spec 6.4).
pub const PREPARED_SAID: &str = "Its prepared state, the values Weaver Web keeps for it to seed: each live entry below is one file under state/ in this folder, named by its identity, a line of JSON of its entry, key, sentence, shape, head version (0 for none) and head value (null for none), laid read-only before this turn. To change values, write proposed-state.json: a JSON list of at most 32 items, each exactly {\"entry\": its identity, \"read\": the head version you read, \"value\": the value}, no entry twice. A value made over the head standing lands as the next version; one made over another head is held for the person, who confirms or discards it. You never seed.";

/// The note's line where no entry is declared.
pub const NO_PREPARED: &str = "Its prepared state: no entry is declared yet, so state/ holds no file and proposed-state.json lands nothing; a person declares entries on the Prepare page.";

/// The note's name, as the run's standard input heads it.
pub const AGENT_TEXT: &str = "this agent, as Weaver Web knows it";

/// **The note's bound**, in bytes: past it the note is cut, saying so, so
/// an agent with much prepared state never crowds the person's own context
/// out.
pub const AGENT_BOUND: usize = 32 << 10;

/// What the note says where no deployment record is confirmed.
pub const NO_RECORD: &str = "No deployment record is confirmed for this agent yet, so its decoder, adapter and context length are not known here.";

/// What the note says where no loop is saved.
pub const NO_LOOP: &str = "No loop is saved for this agent.";

/// **What heads what a step can call of the SPU** (Spec 2.16).
pub const CALLS_SAID: &str =
    "What a step can call of the SPU, as WeaverAgent's contracts allow it:";

/// **Why STE100 is not callable yet**.
pub const STE100_NOT_YET: &str = "its caller is the compiled loop WeaverAgent has retired, and no ask of the loop contract reaches it (weaver-harness-spu-ste100-contract section 0)";

/// **Residency**, the harness's own act: no ask names it.
pub const RESIDENCY_AT_LOAD: &str = "the harness admits the model at the load's enter and releases it at its leave, on the SPU's organ channel; never a step's call";

/// **Where the agent has run** (the Planner's answer of 2026-12-08): the
/// register's row has seen it loaded, so a change reaches a running agent's
/// loop at the first load after its install.
pub const HAS_RUN: &str = "This agent has run: the register has seen it loaded. Before a changed loop is installed, name what the change touches and what the agent keeps in state.";

/// Where the register has never seen the agent loaded.
pub const NOT_RUN: &str = "This agent has not run yet: the register has never seen it loaded.";

/// **Where a turn was asked from**, as the note says it: the page, and on
/// the Prepare state page the key of the entry selected there.
#[derive(Debug, Clone, Copy, Default)]
pub struct Asked<'a> {
    pub page: TurnPage,
    pub entry: Option<&'a str>,
}

/// **The least room the note is carried in**: where the person's own
/// context leaves less, the note is left out, and the send goes as the
/// person wrote it.
pub const AGENT_FLOOR: usize = 256;

/// **The note for the agent `id`** within `room`: the bytes the run's
/// context bound leaves beside the person's own context, as the send's
/// bound counts them (`claude_code::carried`). None where the room is under
/// [`AGENT_FLOOR`] beside the note's name. `asked` names the page the turn
/// was asked from, and on the Prepare state page the entry selected there.
pub async fn agent_context(
    store: &Store,
    id: &AgentId,
    asked: Asked<'_>,
    room: usize,
) -> anyhow::Result<Option<Context>> {
    let bound = room.saturating_sub(AGENT_TEXT.len()).min(AGENT_BOUND);
    if bound < AGENT_FLOOR {
        return Ok(None);
    }
    let Some(row) = store.agent(id).await? else {
        anyhow::bail!("the agent a turn names is not in the register");
    };
    let mut text = String::new();
    // **The page the turn was asked from opens the note** (Spec 2.16; the
    // Prepare console, 2026-12-11), with the Prepare state page's
    // selection, its entry, so the tail's cut reaches them last
    // (CodeRabbit on #431). The other page's selection line stays at the
    // tail, cut first.
    let _ = writeln!(text, "Asked from: {}.", asked.page.said());
    if asked.page == TurnPage::Prepare {
        match asked.entry {
            Some(key) => {
                let _ = writeln!(
                    text,
                    "Selected on the Prepare state page: the entry {}, among the prepared state below.",
                    serde_json::Value::String(key.to_owned())
                );
            }
            None => text.push_str("Selected on the Prepare state page: nothing.\n"),
        }
    }
    let _ = writeln!(text, "Agent: {} ({}).", row.name, id.as_str());
    match row.load_state.as_deref() {
        Some("unloaded") => text.push_str("Load state: unloaded, in maintenance.\n"),
        Some(state) => {
            let _ = writeln!(text, "Load state: {state}.");
        }
        None => text.push_str("Load state: not read yet.\n"),
    }
    text.push('\n');
    let confirmed = match store.confirmed_setup_of_agent(id.as_str()).await? {
        Some(setup) => store.deployment_tuple(&setup.setup_id).await?,
        None => None,
    };
    match confirmed {
        Some(c) => {
            let t = &c.tuple;
            let model = |m: &crate::store::tuple::Model| {
                format!(
                    "{} at {}, {}",
                    m.repository,
                    m.commit.get(..12).unwrap_or(&m.commit),
                    m.choice
                )
            };
            let _ = writeln!(text, "Decoder: {}.", model(&t.decoder));
            match &t.adapter {
                Some(a) => {
                    let _ = writeln!(text, "Adapter: {}, scale {}.", model(&a.model), a.scale);
                }
                None => text.push_str("Adapter: none; the decoder runs its base alone.\n"),
            }
            let _ = writeln!(text, "Context length: {} tokens.", t.context_length);
            let _ = writeln!(text, "Turn context: {}.", t.turn_context);
        }
        None => {
            text.push_str(NO_RECORD);
            text.push('\n');
        }
    }
    match &row.tuple {
        Some(tuple) => {
            let _ = writeln!(text, "What it last reported loaded: {tuple}.");
        }
        None => text.push_str("What it last reported loaded: nothing reported yet.\n"),
    }
    text.push('\n');
    // **The prepared state** (Spec 6.4), whole and early, so the tail's
    // cut takes it only after everything below.
    text.push_str(&prepared_said(store, id).await?);
    text.push('\n');
    match store.loop_head(id).await? {
        Some(head) => {
            let _ = writeln!(
                text,
                "Its loop: version {} saved, sha256 {}.",
                head.version,
                head.sha256.get(..12).unwrap_or(&head.sha256)
            );
        }
        None => {
            text.push_str(NO_LOOP);
            text.push('\n');
        }
    }
    // **The system prompt saved in Weaver Web** (the operator's word of
    // 2026-12-08), named by its version and digest, never its text.
    text.push_str(&system_prompt_said(
        store
            .system_prompt_latest(id)
            .await?
            .as_ref()
            .map(|s| (s.version, s.sha256.as_str())),
    ));
    text.push('\n');
    text.push('\n');
    // **What a step can call of the SPU** (Spec 2.16).
    text.push_str(&calls_said());
    text.push('\n');
    // **Where the agent has run**: the register's row has seen it loaded,
    // a load's loop or a tuple written by a load.
    let (_, loop_ran_at) = store.loop_ran(id).await?;
    text.push_str(if has_run(loop_ran_at.is_some(), row.tuple.is_some()) {
        HAS_RUN
    } else {
        NOT_RUN
    });
    text.push_str("\n\n");
    if asked.page == TurnPage::Prepare {
        return Ok(Some(Context::Text {
            name: AGENT_TEXT.to_owned(),
            text: bounded(text, bound),
        }));
    }
    // No page selects anything for a send from the Claude Code page.
    text.push_str("Selected: nothing.\n");
    Ok(Some(Context::Text {
        name: AGENT_TEXT.to_owned(),
        text: bounded(text, bound),
    }))
}

/// **The agent's prepared state in the note** (Spec 6.4): each live entry,
/// in the order first declared, by its key (quoted as JSON, so one line),
/// identity, shape, head version and file; each change held for the person
/// on a live entry; and what became of Claude Code's last state file,
/// said with no live entry left too (CodeRabbit on #416), so a file refused
/// or naming no entry is never silent. No value enters it: the values are
/// in the files.
pub async fn prepared_said(store: &Store, id: &AgentId) -> anyhow::Result<String> {
    let entries = store.state_entries(id).await?;
    if entries.is_empty() {
        let mut text = format!("{NO_PREPARED}\n");
        if let Some(said) = store.state_proposal_said(id).await? {
            let _ = writeln!(text, "{}", super::prepare::claude_said_of(&said).1);
        }
        return Ok(text);
    }
    let quoted = |key: &str| serde_json::Value::String(key.to_owned()).to_string();
    let mut text = String::new();
    let _ = writeln!(text, "{PREPARED_SAID}");
    for e in &entries {
        let head = match store.state_draft_head(&e.entry_id).await? {
            Some(head) => format!("version {}", head.version),
            None => "no value saved".to_owned(),
        };
        let _ = writeln!(
            text,
            "- {} ({}): {}, {head}, state/{}.json.",
            quoted(&e.key),
            e.entry_id,
            e.shape.word(),
            e.entry_id
        );
    }
    let version = |n: i64| match n {
        0 => "no value".to_owned(),
        n => format!("version {n}"),
    };
    for h in store.state_held_open(id).await? {
        let Some(e) = entries.iter().find(|e| e.entry_id == h.entry_id) else {
            continue;
        };
        let _ = writeln!(
            text,
            "Held for the person: your change to {} from turn {}, made over {} while {} stood; it lands only by the person's Confirm.",
            quoted(&e.key),
            h.turn_sequence,
            version(h.base),
            version(h.head_then)
        );
    }
    if let Some(said) = store.state_proposal_said(id).await? {
        let _ = writeln!(text, "{}", super::prepare::claude_said_of(&said).1);
    }
    Ok(text)
}

/// **Whether the agent has run**: the register's row has seen it loaded,
/// by the loop a load named (migration `0043`, both members none where no
/// load event landed) or a tuple a load wrote and no unload cleared.
pub fn has_run(load_landed: bool, tuple_reported: bool) -> bool {
    load_landed || tuple_reported
}

/// **What a step can call of the SPU, in words** (Spec 2.16): the
/// decoder, which the decode ask calls; STE100, not callable yet, with why;
/// and residency, which no ask names.
pub fn calls_said() -> String {
    format!(
        "{CALLS_SAID}\n\
         - the decoder: the decode ask calls it.\n\
         - STE100, not callable yet: {STE100_NOT_YET}.\n\
         - residency, no ask reaches it: {RESIDENCY_AT_LOAD}.\n"
    )
}

/// **The note within `bound`** bytes, cut at a character's boundary with a
/// line saying so.
pub fn bounded(mut text: String, bound: usize) -> String {
    const CUT: &str = "\n(The note is cut here, for room.)\n";
    if text.len() <= bound {
        return text;
    }
    let mut at = bound.saturating_sub(CUT.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    text.truncate(at);
    text.push_str(CUT);
    text
}
