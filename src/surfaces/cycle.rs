//! conforms: web-the-cycle-draws-four-lanes-and-a-band-that-only-reads
//!
//! **The agent page as the data cycle** (Spec 6.5, act b; the operator's
//! rulings of 2026-12-17): `GET /agents/{agent}/cycle`, a view of the Agent
//! tab, under the agent page's grant rule (`reading::readable`: an agent
//! without a grant answers 404, as an unknown one). Reads are not audited.
//!
//! **Four lanes and a band**: Loop (the loop the turn ran, and the laid
//! schema's named queries with the tables each reads), Trace (the turn's
//! events, each a card with its mark), Filter (what the agent holds today in
//! the place the filter's rules will show) and State (each table of the laid
//! schema with its rows sent at the latest install, and the entries card:
//! the entries the turn's `state.write` records say the loop wrote through
//! the tee, the operator's pick of 2026-12-17), and along their foot a
//! band from State back to Loop that only reads, lit while a query's read is
//! the event shown. **No lane writes, and the page asks nothing as it
//! draws**: its forms are the chat's, whose turn goes through the gate, and
//! act d's faces in the left column (`open=loops`, `cycle_loops`), each a
//! person's audited ask posted to its own route.
//!
//! **A turn, live**, through the one trace reader (`crate::cycle::Reader`):
//! the page draws the window's events of the turn, and
//! `GET /agents/{agent}/cycle/stream` sends each card that lands after,
//! rendered here, the browser placing what it is sent (`cycle.js`). The
//! stream is the live view's, re-checked as it is (`reading::live`).
//!
//! **What the left column opens** (`open=`): the loop, a query, an append, the
//! election, a table, the entries or an event, and, edited in place (act
//! c), the loop's text (`cycle_loop`) and the schema (`open=schema` and its
//! parts, `cycle_schema`). The caught mark, the
//! State lane's counts from the trace and the Filter lane's rules arrive
//! with WeaverAgent's filter (act f), and the page says so in its "Not in
//! this version" note.

use std::collections::BTreeMap;

use askama::Template;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, header};
use axum::response::sse::Event as SseEvent;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use serde::Deserialize;
use serde_json::Value;

use crate::cycle::{self, Card, Entry, Mark, NOT_IN_WINDOW, Reader, Reads, START_LEFT};
use crate::schema_file::SchemaFile;
use crate::store::{AgentId, Store};
use crate::surfaces::reading::{Landed, PlaneView, Seams, fault, not_found, readable};
use crate::surfaces::setup::{RailStep, agent_rail};
use crate::traceview::TraceEvent;

/// **The Filter lane's sentence** (the operator's ruling of 2026-12-17).
pub const FILTER_SAID: &str = "The filter's rules will show here.";

/// **The election's card**, the tee's, which runs on every event.
pub const ELECTION_SAID: &str = "copied into the agent's event rows, every event";
/// The election opened where the laid schema has no table for it.
pub const ELECTION_DEFAULT: &str = "The laid schema names no election";
/// What stands then.
pub const ELECTION_DEFAULT_SAID: &str =
    "The agent's default stands: the tee keeps every kind of event, by its envelope alone.";
/// The election opened where this page reads no laid schema.
pub const ELECTION_UNLAID: &str = "No laid schema to read it from";
/// What to do then.
pub const ELECTION_UNLAID_SAID: &str =
    "What the tee keeps is set by the schema laid on the agent. Lay one on the Prepare state page.";

/// **What the State lane's counts are.**
pub const STATE_SAID: &str =
    "Weaver Web holds no copy of the agent's state: a count is what its records say.";

/// **What the entries card is** (the operator's pick of 2026-12-17).
pub const ENTRIES_SAID: &str = "The loop's keyed entries, written through the tee: what the turn's write records say. Weaver Web holds no copy of them.";

/// **The entries card of a turn whose start has left the window**: the
/// writes before what the window holds are not drawn.
pub const ENTRIES_PART: &str =
    "The turn's start has left the window, so writes before what it holds are not drawn here.";

/// **A turn's loop the load event's loops do not hold.**
pub const LOOP_NOT_FOUND: &str =
    "the loop turn.started names, not found among the load event's loops";

/// **The entries card, empty.**
pub const NO_ENTRY: &str = "the loop wrote no entry this turn";

/// **The band, unlit.**
pub const BAND_UNLIT: &str = "The band from State back to the loop lights when the event shown is a query's read. The loop only reads state.";

/// **What this version does not offer** (Spec 6.5).
pub const NOT_IN_THIS_VERSION: [&str; 3] = [
    "No event is marked caught yet: the caught mark, the State lane's counts from the trace and the Filter lane's rules arrive with WeaverAgent's filter.",
    "The loop's text and the schema are edited here: a table's rows, the prompt and the declared entries are edited on the Prepare state page until their faces land here, and a rule, a query or a table changed and saved is a new schema version, so a new agent.",
    "After Confirm, the appliance's setup makes the agent from the laying; until WeaverAgent's setup does it, that step is done on the appliance by hand.",
];

/// What the chat says of itself: what it holds and where a turn goes.
pub const CHAT_SAID: &str = "Each turn goes through the gate and lands on the trace. This chat holds only the turns this page placed: a turn's text is never recorded, so a reload starts the chat empty.";

/// **What the chat knows of the agent's turns** (Spec 6.5; 6.3's act 2c), read
/// as the board's Talk to the agent tab reads them: why no composer
/// stands, or the shared-conversation note and the page's wait.
/// Presentation alone: the turn's route checks everything again.
pub(crate) struct Chat {
    pub(crate) said: Option<&'static str>,
    pub(crate) shared: Option<&'static str>,
    /// The page's wait for an answer, the silence bound, in seconds.
    pub(crate) wait: u64,
}

/// Why Talk to the agent's tab holds no composer: the agent's gate-con is
/// not made yet, in the agent page's words.
pub const TALK_NO_GATE: &str = "No turn: gate-con is created at the loop's install.";
/// Why: the person's grants on the agent carry no `turn`.
pub const TALK_NOT_CARRIED: &str =
    "Talk to the agent is for a person whose roles carry turn on this agent.";
/// Why: gate-con is not connected.
pub const TALK_NOT_CONNECTED: &str =
    "No turn: gate-con is not connected, so the agent takes no turn now.";
/// Why: a replay stands, which takes no message (Spec 6.8).
pub const TALK_REPLAYS: &str = "No turn: a replay stands on this agent. It takes one again once it is loaded after the replay.";
/// **The shared-conversation note** (Spec 2.13), where more than one
/// enabled person holds `turn` on the agent, in the agent page's words.
pub const TALK_SHARED: &str = "More than one person holds turn on this agent: your turns interleave with theirs in the agent's one conversation, and each of you reads the other's.";

/// **Why Talk to the agent's tab holds no composer**, or `None` where it
/// holds one, in the agent page's order (Spec 2.13): an agent whose
/// gate-con is not made yet, then grants carrying no `turn`, then gate-con
/// not connected. Presentation alone: the turn's route checks everything
/// again.
pub(crate) fn talk_said(admin_alone: bool, carried: bool, connected: bool) -> Option<&'static str> {
    if admin_alone {
        Some(TALK_NO_GATE)
    } else if !carried {
        Some(TALK_NOT_CARRIED)
    } else if !connected {
        Some(TALK_NOT_CONNECTED)
    } else {
        None
    }
}

/// **The maintenance mark**, from the register row's load state: an agent
/// unloaded is in maintenance, where a loop may change; a loaded one is
/// live; and a state never read is said so.
pub fn mark_said(load_state: Option<&str>) -> (&'static str, String) {
    match load_state {
        Some("unloaded") => (" hold", "in maintenance: unloaded".to_owned()),
        Some(state) => (" ok", format!("live: {state}")),
        None => ("", "load state not read".to_owned()),
    }
}

/// The behaviour tables, whose rows name an append as their action.
const BEHAVIOUR_TABLES: [&str; 4] = ["gate_input", "state_output", "model_output", "supervisory"];

/// The turns the page offers, the window's latest first.
const TURNS_MOST: usize = 12;

#[derive(Debug, Default, Deserialize)]
pub struct CycleQuery {
    /// The run of `turn`, since turn names begin again in each run.
    run: Option<String>,
    turn: Option<String>,
    open: Option<String>,
    /// **The schema version the schema's column loads** (act c), read only
    /// where `open` names the schema or one of its parts.
    version: Option<String>,
}

impl CycleQuery {
    /// The page with its left column opened on `open`, following the
    /// latest turn.
    pub fn opening(open: &str) -> Self {
        Self {
            run: None,
            turn: None,
            open: Some(open.to_owned()),
            version: None,
        }
    }

    /// The page with its left column opened on `open` of the schema
    /// version `version`, following the latest turn.
    pub fn opening_version(open: &str, version: Option<&str>) -> Self {
        Self {
            run: None,
            turn: None,
            open: Some(open.to_owned()),
            version: version.map(str::to_owned),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct StreamQuery {
    run: Option<String>,
    turn: Option<String>,
    follow: Option<String>,
    after: Option<u64>,
}

/// The cycle's routes, taking the reading surface's seams.
pub fn routes(seams: Seams) -> Router<Store> {
    let page_seams = seams.clone();
    let loops_seams = seams.clone();
    let channels_seams = seams.clone();
    let tables_seams = seams.clone();
    let loop_seams = seams.clone();
    let schema_seams = seams.clone();
    Router::new()
        .merge(super::cycle_loop::routes(loop_seams))
        .merge(super::cycle_schema::routes(schema_seams))
        .merge(super::cycle_tables::routes(tables_seams))
        .merge(super::cycle_loops::routes(loops_seams))
        .merge(super::cycle_channels::routes(channels_seams))
        .route(
            "/agents/{agent}/cycle",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Query(query): Query<CycleQuery>| {
                    let seams = page_seams.clone();
                    async move { page(store, &seams, headers, agent, query).await }
                },
            ),
        )
        .route(
            "/agents/{agent}/cycle/stream",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Query(query): Query<StreamQuery>| {
                    let seams = seams.clone();
                    async move { stream(store, &seams, headers, agent, query).await }
                },
            ),
        )
}

// ---------- what the lanes read ----------

/// **The laid schema and its proof**: the file of the version laid, and
/// each named query's tables.
struct Laid {
    version: i64,
    file: SchemaFile,
    reads: Reads,
    refused: BTreeMap<String, String>,
}

async fn laid(store: &Store, id: &AgentId) -> anyhow::Result<Option<(String, Laid)>> {
    let Some(laid) = store.schema_laid(id).await? else {
        return Ok(None);
    };
    let Some(version) = store.schema_version(&laid.version_id).await? else {
        return Ok(None);
    };
    // A version laid was judged at its save; one that no longer reads under
    // today's parse is drawn as no laid schema, never guessed at.
    let Ok(file) = crate::schema_file::parse(version.text.as_bytes()) else {
        return Ok(None);
    };
    let (reads, refused) = proved(&file);
    Ok(Some((
        laid.version_id,
        Laid {
            version: version.version,
            file,
            reads,
            refused,
        },
    )))
}

/// **Each query's tables and refusal**, from the proof
/// (`schema_file::prove`).
#[cfg(feature = "schema")]
fn proved(file: &SchemaFile) -> (Reads, BTreeMap<String, String>) {
    let mut reads = Reads::new();
    let mut refused = BTreeMap::new();
    if let Ok(verdicts) = crate::schema_file::prove::prove(file) {
        for v in verdicts {
            if let Some(why) = v.refused {
                refused.insert(v.name.clone(), why);
            }
            reads.insert(v.name, v.reads);
        }
    }
    (reads, refused)
}

/// **A build without the proof** (`--no-default-features`) names no
/// query's tables: the read mark says the laid schema does not name them.
#[cfg(not(feature = "schema"))]
fn proved(_file: &SchemaFile) -> (Reads, BTreeMap<String, String>) {
    (Reads::new(), BTreeMap::new())
}

// ---------- the page's views ----------

/// **One card as the page draws it.**
pub(crate) struct CardView {
    id: String,
    seq: u64,
    at: Option<String>,
    kind: Option<String>,
    line: String,
    members: Vec<(&'static str, Option<String>)>,
    mark_word: &'static str,
    mark_label: &'static str,
    mark_said: String,
    replayed: bool,
    gap: Option<String>,
    href: String,
    here: bool,
}

fn card_view(agent: &str, turn: Option<&str>, card: &Card, open_seq: Option<u64>) -> CardView {
    let mut href = format!("/agents/{agent}/cycle?");
    if let Some(turn) = turn {
        href.push_str(&format!("{turn}&"));
    }
    href.push_str(&format!("open=event:{}", card.seq));
    CardView {
        id: format!("ev-{}", card.seq),
        seq: card.seq,
        at: card.at_ms.map(|ms| format!("+{ms} ms")),
        kind: card.kind.clone(),
        line: card.line.clone(),
        members: card
            .members
            .iter()
            .map(|(name, value)| (*name, value.as_deref().map(cycle::one_line)))
            .collect(),
        mark_word: card.mark.word(),
        mark_label: match &card.mark {
            Mark::Read { .. } => "read by the loop",
            Mark::Written { .. } | Mark::Row { .. } => "written by the loop",
            Mark::Other { kept, .. } => kept.label(),
        },
        mark_said: card.mark.said(),
        replayed: card.replayed,
        gap: card.gap.clone(),
        href,
        here: open_seq == Some(card.seq),
    }
}

/// **One card rendered alone**, as the stream sends it.
#[derive(Template)]
#[template(path = "cycle_card.html")]
struct CardFragment<'a> {
    c: &'a CardView,
}

struct QueryView {
    name: String,
    reads: Vec<String>,
    refused: Option<String>,
    href: String,
}

/// **The Loop lane.**
struct LoopLane {
    /// The loops' and the channels' columns' links, naming the turn shown
    /// as every link does.
    loops_href: String,
    channels_href: String,
    /// **The staged requests' column** (Spec 2.17), and the count of the
    /// agent's open requests its link says.
    staged_href: String,
    staged_open: usize,
    name: Option<String>,
    file: Option<String>,
    sha256: Option<String>,
    max_decodes: Option<String>,
    /// Where the loop was read from.
    from: &'static str,
    href: String,
    queries: Vec<QueryView>,
    laid: Option<String>,
    /// The agent's loops as the load event names them, at version 10:
    /// each name, file, digest and decode cap.
    loops: Vec<String>,
}

struct AppendView {
    name: String,
    table: String,
    rows: Vec<String>,
    href: String,
}

/// **The Filter lane**: what the agent holds today.
struct FilterLane {
    appends: Vec<AppendView>,
    election: Option<String>,
    election_href: String,
}

struct TableView {
    name: String,
    count: Option<i32>,
    source: &'static str,
    href: String,
}

struct StateLane {
    tables: Vec<TableView>,
    install: Option<&'static str>,
    entries: EntriesView,
    /// The tables' form's and the tables laid's links, naming the turn
    /// shown as every link does.
    tables_href: String,
    clear_href: String,
    /// The schema's column's link (act c).
    schema_href: String,
}

/// **One entry on the entries card.**
pub(crate) struct EntryView {
    key: String,
    value: Option<String>,
    href: String,
    seq: u64,
    over: String,
}

/// **The State lane's entries card** (Spec 6.5; the operator's pick of
/// 2026-12-17), drawn in the page and sent whole by the stream as a write
/// lands, by its `id`.
pub(crate) struct EntriesView {
    said: &'static str,
    none: &'static str,
    /// Where the turn's start has left the window: [`ENTRIES_PART`].
    part: Option<&'static str>,
    href: String,
    entries: Vec<EntryView>,
}

fn entries_view(agent: &str, turn: Option<&str>, held: &[Entry], whole: bool) -> EntriesView {
    EntriesView {
        said: ENTRIES_SAID,
        none: NO_ENTRY,
        part: (!whole).then_some(ENTRIES_PART),
        href: href(agent, turn, "entries"),
        entries: held
            .iter()
            .map(|e| EntryView {
                key: e.key.clone(),
                value: e.value.as_deref().map(cycle::one_line),
                href: href(agent, turn, &format!("event:{}", e.seq)),
                seq: e.seq,
                over: e
                    .over
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
            })
            .collect(),
    }
}

/// **What the left column shows.**
struct Opened {
    crumb: &'static str,
    title: String,
    facts: Vec<(String, String)>,
    list: Vec<String>,
    pre: Option<String>,
}

#[derive(Template)]
#[template(path = "cycle_page.html")]
struct CyclePage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    name: String,
    label: String,
    roles: String,
    steps: Vec<RailStep>,
    mark: String,
    mark_class: &'static str,
    planes: Vec<PlaneView>,
    turn: Option<String>,
    turns: Vec<(String, String, bool)>,
    follow_href: String,
    following: bool,
    start_left: Option<&'static str>,
    window_said: String,
    stream: String,
    cards: Vec<CardView>,
    loop_lane: LoopLane,
    filter: FilterLane,
    filter_said: &'static str,
    election_said: &'static str,
    state: StateLane,
    state_said: &'static str,
    band: Option<String>,
    band_unlit: &'static str,
    opened: Opened,
    /// The loops' forms, where `loops` is opened (act d).
    loop_forms: Option<super::cycle_loops::LoopForms>,
    /// The staged requests, where `staged` is opened (Spec 2.17).
    staged: Option<super::cycle_loops::StagedColumn>,
    /// The loop's text, edited in place, where the loop is opened (act c).
    loop_editor: Option<super::cycle_loop::LoopEditor>,
    channels: Option<super::cycle_channels::ChannelsColumn>,
    tables: Option<super::cycle_tables::TablesForm>,
    /// The schema, edited in place, where it or one of its parts is opened
    /// (act c).
    schema: Option<super::cycle_schema::SchemaColumn>,
    /// **The column's own address**, named where the page is drawn at a
    /// post's address holding what was typed, so a turn drawn in place
    /// reads the page from it (cycle.js).
    data_page: Option<String>,
    not_in_version: [&'static str; 3],
    chat: Chat,
    chat_said: &'static str,
    held: Option<super::held::HeldPanel>,
}

/// The value at a dotted path of a JSON object, said.
fn said_at(value: &Value, path: &str) -> Option<String> {
    let mut here = value;
    for part in path.split('.') {
        here = here.get(part)?;
    }
    match here {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

/// **The loop the turn ran** (Spec 6.5): at version 10 the named loop
/// `turn.started` names, read against the run's `load` event's `loops`;
/// else the `load` event's `composer`; else the register row's member.
fn loop_of(
    turn_events: &[TraceEvent],
    load: Option<&TraceEvent>,
    ran: Option<&str>,
) -> (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    &'static str,
) {
    let named = turn_events
        .iter()
        .find(|e| e.kind.as_deref() == Some("turn.started"))
        .and_then(|e| said_at(&e.raw, "payload.loop"));
    let payload = load.map(|l| l.raw.get("payload").cloned().unwrap_or(Value::Null));
    if let (Some(name), Some(payload)) = (&named, &payload)
        && let Some(found) = payload
            .get("loops")
            .and_then(Value::as_array)
            .and_then(|loops| {
                loops
                    .iter()
                    .find(|l| l.get("name").and_then(Value::as_str) == Some(name))
            })
    {
        return (
            Some(name.clone()),
            said_at(found, "file"),
            said_at(found, "sha256"),
            said_at(found, "max_decodes"),
            "the loop turn.started names, read against the load event's loops",
        );
    }
    // A loop named and not among the load's loops is said so, never drawn
    // with the composer's file and digest, which may be another loop's.
    if let (Some(name), Some(_)) = (&named, &payload) {
        return (Some(name.clone()), None, None, None, LOOP_NOT_FOUND);
    }
    if let Some(payload) = &payload
        && let Some(composer) = payload.get("composer")
    {
        let compiled = composer.get("file").is_none();
        return (
            named.or_else(|| compiled.then(|| "compiled".to_owned())),
            said_at(composer, "file"),
            said_at(composer, "sha256"),
            None,
            "the load event's composer",
        );
    }
    match ran {
        Some("compiled") => (
            named,
            None,
            None,
            None,
            "the register's record of which loop ran",
        ),
        Some(ran) => (
            named,
            None,
            Some(ran.to_owned()),
            None,
            "the register's record of which loop ran",
        ),
        None => (named, None, None, None, "no record names the loop"),
    }
}

/// The behaviour row's words for the Filter lane: its table and key.
fn behaviour_said(table: &str, row: &serde_json::Map<String, Value>) -> String {
    let get = |k: &str| row.get(k).and_then(Value::as_str).unwrap_or("absent");
    if table == "supervisory" {
        format!("supervisory row {}", get("id"))
    } else {
        format!("{table}: {} {}", get("verb"), get("noun_kind"))
    }
}

/// A query member's value, form-encoded.
fn enc(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

/// **The members that name a turn** in an address: its run, where it has
/// one, and its name.
pub(crate) fn turn_members(run: Option<&str>, turn: &str) -> String {
    match run {
        Some(run) => format!("run={}&turn={}", enc(run), enc(turn)),
        None => format!("turn={}", enc(turn)),
    }
}

/// The page's address with `turn`, a turn's [`turn_members`], and `open`.
fn href(agent: &str, turn: Option<&str>, open: &str) -> String {
    let mut href = format!("/agents/{agent}/cycle?");
    if let Some(turn) = turn {
        href.push_str(&format!("{turn}&"));
    }
    href.push_str(&format!("open={}", enc(open)));
    href
}

/// The window's turns, latest first, each with its link. **A turn is its
/// run's**: two of one name are two, each then said with the time it began,
/// or with its run where the record gives no time. A start that states no run
/// is left out where two runs hold a turn of the name, as [`Reader::turn_of`]
/// leaves it out of both. `shown` is the run and name of the turn drawn.
fn turns_of(
    agent: &str,
    held: &[TraceEvent],
    shown: Option<(Option<&str>, &str)>,
) -> Vec<(String, String, bool)> {
    let mut seen: Vec<(Option<&str>, &str, Option<i64>)> = Vec::new();
    for e in held.iter().rev() {
        if e.kind.as_deref() == Some("turn.started")
            && let Some(t) = e.turn.as_deref()
        {
            let run = e.run.as_deref().or_else(|| cycle::latest_run(held, t));
            if e.run.is_none() && !cycle::runless_is_of(held, run, t) {
                continue;
            }
            if seen.iter().any(|(r, s, _)| *r == run && *s == t) {
                continue;
            }
            seen.push((run, t, e.raw.get("wall_ms").and_then(Value::as_i64)));
            if seen.len() == TURNS_MOST {
                break;
            }
        }
    }
    seen.iter()
        .map(|&(run, t, wall)| {
            let alike = seen.iter().filter(|(_, s, _)| *s == t).count() > 1;
            let began = wall.and_then(chrono::DateTime::from_timestamp_millis);
            let said = match (alike, began, run) {
                (true, Some(at), _) => format!("{t}, {}", at.format("%Y-%m-%d %H:%M:%S UTC")),
                (true, None, Some(run)) => format!("{t}, run {run}"),
                _ => t.to_owned(),
            };
            let link = format!("/agents/{agent}/cycle?{}", turn_members(run, t));
            (said, link, shown == Some((run, t)))
        })
        .collect()
}

async fn page(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    query: CycleQuery,
) -> Response {
    page_with(store, seams, headers, agent, query, None).await
}

/// **The page, its loop editor holding `mine`** where a save met a moved
/// head (Spec 6.5, act c): the box holds the person's text over the head
/// now standing, drawn beside it.
pub(crate) async fn page_with(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    query: CycleQuery,
    mine: Option<String>,
) -> Response {
    page_said(store, seams, headers, agent, query, mine, None).await
}

/// **The page, its schema column holding what a refused write kept**
/// (Spec 6.5, act c): the form as typed, the number it read and its
/// answer.
pub(crate) async fn page_said(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    query: CycleQuery,
    mine: Option<String>,
    schema_kept: Option<super::cycle_schema::Kept>,
) -> Response {
    let (session, id, roles) = match readable(&store, &seams.policy, &headers, &agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let row = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    };
    let read = async {
        let admin = store.is_admin(&session.person_id).await?;
        let chrome = super::Chrome::for_agent(&store, &session.person_id, &agent)
            .await?
            .with_hold(&store, &seams.asker, &session.person_id)
            .await?;
        let setup = if admin {
            store.setup_of_agent(id.as_str()).await?
        } else {
            None
        };
        let granted = store.verbs_on(&session.person_id, &id).await?;
        let shared = store.shared_turn().await?.iter().any(|a| a == id.as_str());
        let laid = laid(&store, &id).await?;
        let installed = store.cycle_installed(&id).await?;
        let (ran, _) = store.loop_ran(&id).await?;
        Ok::<_, anyhow::Error>((admin, chrome, setup, granted, shared, laid, installed, ran))
    };
    let (admin, chrome, setup, granted, shared, laid, installed, ran) = match read.await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let staged_open = match store.open_loop_requests(&id).await {
        Ok(open) => open.len(),
        Err(e) => return fault(e),
    };
    // The installed counts stand for the version laid only where the latest
    // install was judged against it.
    let installed = match (&installed, &laid) {
        (Some(i), Some((version_id, _))) if &i.laid_version_id == version_id => installed,
        _ => None,
    };
    let behaviour = match &installed {
        Some(i) => match store
            .cycle_rows_sent(&i.first_record, &BEHAVIOUR_TABLES)
            .await
        {
            Ok(rows) => rows,
            Err(e) => return fault(e),
        },
        None => Vec::new(),
    };

    let reader = Reader::new(seams.windows.clone());
    let turn = reader.turn_of(id.as_str(), query.run.as_deref(), query.turn.as_deref());
    let following = query.turn.is_none();
    let load = turn
        .events
        .iter()
        .find_map(|e| e.run.clone())
        .and_then(|run| reader.load_of(id.as_str(), &run));
    let empty_reads = Reads::new();
    let reads = laid.as_ref().map(|(_, l)| &l.reads).unwrap_or(&empty_reads);
    let start = cycle::start_ms(&turn);
    let election = load.as_ref().and_then(cycle::Election::of);
    let held = cycle::entries(&turn.events);
    let open = query.open.as_deref().unwrap_or("");
    let open_seq = open
        .strip_prefix("event:")
        .and_then(|s| s.parse::<u64>().ok());
    // **Every link names the turn shown**, so what it opens is still there
    // after the page draws a later turn.
    let at = turn
        .id
        .as_deref()
        .map(|t| turn_members(turn.run.as_deref(), t));
    let shown = at.as_deref();
    let cards: Vec<(Card, CardView)> = turn
        .events
        .iter()
        .map(|e| {
            let c = cycle::card(e, start, reads, election.as_ref());
            let v = card_view(&agent, shown, &c, open_seq);
            (c, v)
        })
        .collect();

    // The Loop lane.
    let (loop_name, loop_file, loop_sha, max_decodes, loop_from) =
        loop_of(&turn.events, load.as_ref(), ran.as_deref());
    let queries = laid
        .as_ref()
        .map(|(_, l)| {
            l.file
                .queries
                .iter()
                .map(|q| QueryView {
                    name: q.name.clone(),
                    reads: l.reads.get(&q.name).cloned().unwrap_or_default(),
                    refused: l.refused.get(&q.name).cloned(),
                    href: href(&agent, shown, &format!("query:{}", q.name)),
                })
                .collect()
        })
        .unwrap_or_default();
    let loop_lane = LoopLane {
        loops_href: href(&agent, shown, "loops"),
        channels_href: href(&agent, shown, "channels"),
        staged_href: href(&agent, shown, "staged"),
        staged_open,
        name: loop_name.clone(),
        file: loop_file.clone(),
        sha256: loop_sha.clone(),
        max_decodes: max_decodes.clone(),
        from: loop_from,
        href: href(&agent, shown, "loop"),
        queries,
        laid: laid.as_ref().map(|(_, l)| format!("version {}", l.version)),
        loops: load
            .as_ref()
            .and_then(|l| l.raw.get("payload")?.get("loops")?.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .map(|l| {
                let get = |k: &str| said_at(l, k).unwrap_or_else(|| "absent".to_owned());
                format!(
                    "{}: {}, sha256 {}, max_decodes {}",
                    get("name"),
                    get("file"),
                    get("sha256"),
                    get("max_decodes")
                )
            })
            .collect(),
    };

    // The Filter lane: each named append with the behaviour rows sent that
    // name it, and the election.
    let mut naming: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (table, value) in &behaviour {
        if let Ok(Value::Object(row)) = serde_json::from_str::<Value>(value)
            && row.get("action_kind").and_then(Value::as_str) == Some("append")
            && let Some(action) = row.get("action").and_then(Value::as_str)
        {
            naming
                .entry(action.to_owned())
                .or_default()
                .push(behaviour_said(table, &row));
        }
    }
    let filter = FilterLane {
        appends: laid
            .as_ref()
            .map(|(_, l)| {
                l.file
                    .appends
                    .iter()
                    .map(|a| AppendView {
                        name: a.name.clone(),
                        table: a.table.clone(),
                        rows: naming.get(&a.name).cloned().unwrap_or_default(),
                        href: href(&agent, shown, &format!("rule:{}", a.name)),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        election: laid.as_ref().and_then(|(_, l)| {
            l.file.election.as_ref().map(|e| {
                if e.all_kinds {
                    "every kind, with its envelope".to_owned()
                } else {
                    e.keys
                        .iter()
                        .map(|k| k.kind.clone())
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            })
        }),
        election_href: href(&agent, shown, "election"),
    };

    // The State lane.
    let counts: BTreeMap<&str, i32> = installed
        .as_ref()
        .map(|i| i.tables.iter().map(|(t, n)| (t.as_str(), *n)).collect())
        .unwrap_or_default();
    let state = StateLane {
        tables: laid
            .as_ref()
            .map(|(_, l)| {
                l.file
                    .tables
                    .iter()
                    .map(|t| TableView {
                        name: t.name.clone(),
                        count: counts.get(t.name.as_str()).copied(),
                        source: if l.file.ruled(&t.name) {
                            "filled by a rule from the trace, never at install"
                        } else if counts.contains_key(t.name.as_str()) {
                            "laid at install"
                        } else {
                            "no rows sent at install"
                        },
                        href: href(&agent, shown, &format!("table:{}", t.name)),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        install: installed.is_none().then_some(
            "No install of state has been answered for the version laid, so no table's rows are counted.",
        ),
        entries: entries_view(&agent, shown, &held, turn.events.is_empty() || turn.started),
        tables_href: href(&agent, shown, "tables"),
        clear_href: href(&agent, shown, "clear"),
        schema_href: href(&agent, shown, "schema"),
    };

    // The band, and what is opened.
    let band = open_seq
        .and_then(|seq| cards.iter().find(|(c, _)| c.seq == seq))
        .and_then(|(c, _)| match &c.mark {
            Mark::Read { .. } => Some(c.mark.said()),
            Mark::Written { .. } | Mark::Row { .. } | Mark::Other { .. } => None,
        });
    let opened = match opened(
        &store,
        open,
        Ctx {
            held: &held,
            cards: &cards,
            laid: laid.as_ref().map(|(_, l)| l),
            installed: installed.as_ref(),
            loop_lane: &loop_lane,
            filter: &filter,
        },
    )
    .await
    {
        Ok(opened) => opened,
        Err(e) => return fault(e),
    };

    let (loop_forms, opened) = if open == "loops" {
        let head = match store.loop_head(&id).await {
            Ok(head) => head.map(|h| super::cycle_loops::Offered {
                version: h.version,
                loop_id: h.loop_id,
            }),
            Err(e) => return fault(e),
        };
        (
            Some(super::cycle_loops::forms(&granted, head)),
            loops_opened(reader.latest_load(id.as_str()).as_ref()),
        )
    } else {
        (None, opened)
    };
    let loop_editor = if open == "loop" {
        match super::cycle_loop::editor(&store, &id, &roles, mine).await {
            Ok(editor) => Some(editor),
            Err(e) => return fault(e),
        }
    } else {
        None
    };
    let staged = if open == "staged" {
        let load = reader.latest_load(id.as_str());
        match super::cycle_loops::staged(&store, &id, &granted, &session.person_id, load.as_ref())
            .await
        {
            Ok(column) => Some(column),
            Err(e) => return fault(e),
        }
    } else {
        None
    };
    let channels = if open == "channels" {
        match super::cycle_channels::column(&store, &reader, &id, &granted).await {
            Ok(column) => Some(column),
            Err(e) => return fault(e),
        }
    } else {
        None
    };
    let tables = if open == "tables" {
        match super::cycle_tables::form(&store, seams, &id, &granted, row.load_state.as_deref())
            .await
        {
            Ok(form) => form,
            Err(e) => return fault(e),
        }
    } else {
        None
    };
    // **The schema's column** (act c), where `open` names it or one of its
    // parts; drawing it asks nothing and writes nothing.
    let schema = match super::cycle_schema::Item::of(open) {
        Some(item) => {
            let around = super::cycle_schema::Around {
                agent: &agent,
                run: query.turn.as_ref().and(turn.run.as_deref()),
                turn: query.turn.as_deref(),
                granted: &granted,
                row: &row,
            };
            match super::cycle_schema::column(
                &store,
                seams,
                &id,
                around,
                &item,
                query.version.as_deref(),
                schema_kept.unwrap_or_default(),
            )
            .await
            {
                Ok(Ok(column)) => Some(column),
                Ok(Err(answer)) => return answer,
                Err(e) => return fault(e),
            }
        }
        None => None,
    };
    let data_page = match (&loop_editor, &schema) {
        (Some(e), _) if e.standing.is_some() => Some(format!("/agents/{agent}/cycle?open=loop")),
        // A page a post drew, a refused save or staging or a lay's answer,
        // names the column's own address: the post's answers no `GET`.
        (_, Some(s)) if s.posted => Some(s.address.clone()),
        _ => None,
    };
    let opened = if let Some(s) = &schema {
        Opened {
            crumb: s.crumb,
            title: s.title.clone(),
            facts: Vec::new(),
            list: Vec::new(),
            pre: None,
        }
    } else if open == "tables" {
        Opened {
            crumb: "The tables",
            title: "Install the tables".to_owned(),
            facts: Vec::new(),
            list: if granted.contains("install-tables") {
                Vec::new()
            } else {
                vec![super::cycle_tables::NO_TABLES_GRANT.to_owned()]
            },
            pre: None,
        }
    } else if open == "clear" {
        Opened {
            crumb: "The tables laid",
            title: "The latest install of the tables".to_owned(),
            facts: Vec::new(),
            list: super::cycle_tables::cleared_lines(reader.tables_run(id.as_str()).as_ref()),
            pre: None,
        }
    } else if open == "staged" {
        Opened {
            crumb: "Staged",
            title: "The requests staged for a person".to_owned(),
            facts: Vec::new(),
            list: Vec::new(),
            pre: None,
        }
    } else if open == "channels" {
        Opened {
            crumb: "The channels",
            title: "The agent's channels".to_owned(),
            facts: Vec::new(),
            list: Vec::new(),
            pre: None,
        }
    } else {
        opened
    };
    let (mark_class, mark) = mark_said(row.load_state.as_deref());
    let chat_why = match super::analysis_replaying::holds_talk(&seams.asker, &id) {
        true => Some(TALK_REPLAYS),
        false => talk_said(
            row.admin_alone(),
            granted.contains("turn"),
            row.gate.connected,
        ),
    };
    let held = super::held::panel_of(&seams.asker, &row, &granted, chrono::Utc::now());
    let window_held = seams.windows.snapshot(id.as_str()).unwrap_or_default();
    let mut stream = format!("/agents/{agent}/cycle/stream?after={}", turn.cursor);
    if let Some(at) = shown {
        stream.push_str(&format!("&{at}"));
    }
    if following {
        stream.push_str("&follow=1");
    }
    let page = CyclePage {
        here: "agents",
        who: session.name,
        admin,
        chrome,
        name: row.name.clone(),
        label: format!("{}/{}", row.r#box, row.name),
        roles: roles.join(", "),
        steps: setup.as_ref().map(agent_rail).unwrap_or_default(),
        mark,
        mark_class,
        planes: crate::surfaces::reading::planes_of(&seams.asker, &row),
        turn: turn.id.clone(),
        turns: turns_of(
            &agent,
            &window_held,
            turn.id.as_deref().map(|t| (turn.run.as_deref(), t)),
        ),
        follow_href: format!("/agents/{agent}/cycle"),
        following,
        start_left: match (&turn.id, turn.events.is_empty(), turn.started) {
            (Some(_), true, _) => Some(NOT_IN_WINDOW),
            (Some(_), false, false) => Some(START_LEFT),
            _ => None,
        },
        window_said: format!(
            "The turn is read from the live window: what this server holds in memory of the agent's trace now, at most {} events, not a record.",
            cycle::window_bound()
        ),
        stream,
        cards: cards.into_iter().map(|(_, v)| v).collect(),
        loop_lane,
        filter,
        filter_said: FILTER_SAID,
        election_said: ELECTION_SAID,
        state,
        state_said: STATE_SAID,
        band,
        band_unlit: BAND_UNLIT,
        opened,
        loop_forms,
        staged,
        loop_editor,
        channels,
        tables,
        schema,
        data_page,
        not_in_version: NOT_IN_THIS_VERSION,
        chat: Chat {
            said: chat_why,
            shared: (chat_why.is_none() && shared).then_some(TALK_SHARED),
            wait: seams.asker.silence().as_secs(),
        },
        chat_said: CHAT_SAID,
        held,
        agent_id: agent,
    };
    match page.render() {
        Ok(html) => ([(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// **The left column on the agent's loops** (act d): the loops the latest
/// load the window holds runs, each said whole, or that it holds none.
fn loops_opened(load: Option<&TraceEvent>) -> Opened {
    let loops: Vec<String> = load
        .and_then(|l| l.raw.get("payload")?.get("loops")?.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .map(|l| {
            let get = |k: &str| said_at(l, k).unwrap_or_else(|| "absent".to_owned());
            format!(
                "{}: {}, sha256 {}, max_decodes {}",
                get("name"),
                get("file"),
                get("sha256"),
                get("max_decodes")
            )
        })
        .collect();
    Opened {
        crumb: "The loops",
        title: "The agent's laid loops".to_owned(),
        facts: Vec::new(),
        list: match load {
            None => vec![cycle::LOOP_NO_LOAD.to_owned()],
            Some(_) if loops.is_empty() => {
                vec![cycle::LOAD_NAMES_NO_LOOPS.to_owned()]
            }
            Some(_) => std::iter::once(cycle::LATEST_LOAD_RAN.to_owned())
                .chain(loops)
                .collect(),
        },
        pre: None,
    }
}

/// **What the left column reads from the page's lanes.**
struct Ctx<'a> {
    held: &'a [Entry],
    cards: &'a [(Card, CardView)],
    laid: Option<&'a Laid>,
    installed: Option<&'a crate::store::cycle::Installed>,
    loop_lane: &'a LoopLane,
    filter: &'a FilterLane,
}

/// **What the left column opens** (Spec 6.5).
async fn opened(store: &Store, open: &str, ctx: Ctx<'_>) -> anyhow::Result<Opened> {
    let Ctx {
        held,
        cards,
        laid,
        installed,
        loop_lane,
        filter,
    } = ctx;
    let nothing = Opened {
        crumb: "Opened",
        title: "Nothing opened".to_owned(),
        facts: Vec::new(),
        list: vec![
            "Open the loop, a query, a rule, a table, the entries or an event: each is a link on the lanes."
                .to_owned(),
        ],
        pre: None,
    };
    let absent = |v: &Option<String>| v.clone().unwrap_or_else(|| "absent".to_owned());
    if open == "loop" {
        return Ok(Opened {
            crumb: "The loop",
            title: absent(&loop_lane.name),
            facts: vec![
                ("file".to_owned(), absent(&loop_lane.file)),
                ("sha256".to_owned(), absent(&loop_lane.sha256)),
                ("max_decodes".to_owned(), absent(&loop_lane.max_decodes)),
                ("schema laid".to_owned(), absent(&loop_lane.laid)),
                ("read from".to_owned(), loop_lane.from.to_owned()),
            ],
            list: if loop_lane.loops.is_empty() {
                Vec::new()
            } else {
                std::iter::once("The agent's loops, as the load event names them:".to_owned())
                    .chain(loop_lane.loops.iter().cloned())
                    .collect()
            },
            pre: None,
        });
    }
    if let Some(name) = open.strip_prefix("query:") {
        let Some(q) = laid.and_then(|l| l.file.queries.iter().find(|q| q.name == name)) else {
            return Ok(nothing);
        };
        let reads = laid
            .and_then(|l| l.reads.get(name).cloned())
            .unwrap_or_default();
        let list = cards
            .iter()
            .filter(|(c, _)| matches!(&c.mark, Mark::Read { query: Some(n), .. } if n == name))
            .map(|(c, _)| format!("event {}: {}", c.seq, c.mark.said()))
            .collect::<Vec<_>>();
        return Ok(Opened {
            crumb: "A query",
            title: q.name.clone(),
            facts: vec![(
                "reads".to_owned(),
                if reads.is_empty() {
                    "no table".to_owned()
                } else {
                    reads.join(", ")
                },
            )],
            list: if list.is_empty() {
                vec!["The turn shown holds no read of it.".to_owned()]
            } else {
                list
            },
            pre: Some(q.sql.clone()),
        });
    }
    if let Some(name) = open.strip_prefix("rule:") {
        let Some(a) = laid.and_then(|l| l.file.appends.iter().find(|a| a.name == name)) else {
            return Ok(nothing);
        };
        return Ok(Opened {
            crumb: "A named append, as the agent holds it today",
            title: a.name.clone(),
            facts: std::iter::once(("table".to_owned(), a.table.clone()))
                .chain(
                    a.binding
                        .iter()
                        .map(|b| (b.column.clone(), b.input.as_str().to_owned())),
                )
                .collect(),
            list: match filter
                .appends
                .iter()
                .find(|v| v.name == name)
                .map(|v| v.rows.as_slice())
            {
                Some(rows) if !rows.is_empty() => rows
                    .iter()
                    .map(|r| format!("named by the behaviour row {r}, sent at install"))
                    .collect(),
                _ => vec!["No behaviour row sent at the latest install names it.".to_owned()],
            },
            pre: None,
        });
    }
    if open == "election" {
        // The board and the agent's page lead here, whatever is laid.
        let Some(e) = laid.and_then(|l| l.file.election.as_ref()) else {
            let (title, said) = match laid {
                Some(_) => (ELECTION_DEFAULT, ELECTION_DEFAULT_SAID),
                None => (ELECTION_UNLAID, ELECTION_UNLAID_SAID),
            };
            return Ok(Opened {
                crumb: "The tee's election",
                title: title.to_owned(),
                facts: Vec::new(),
                list: vec![said.to_owned()],
                pre: None,
            });
        };
        return Ok(Opened {
            crumb: "The tee's election",
            title: ELECTION_SAID.to_owned(),
            facts: vec![(
                "every kind".to_owned(),
                if e.all_kinds { "yes" } else { "no" }.to_owned(),
            )],
            list: e
                .keys
                .iter()
                .map(|k| {
                    if k.paths.is_empty() {
                        k.kind.clone()
                    } else {
                        format!("{}: {}", k.kind, k.paths.join(", "))
                    }
                })
                .collect(),
            pre: None,
        });
    }
    if let Some(name) = open.strip_prefix("table:") {
        let Some(t) = laid.and_then(|l| l.file.table(name)) else {
            return Ok(nothing);
        };
        let rows = match installed {
            Some(i) => store.cycle_rows_sent(&i.first_record, &[name]).await?,
            None => Vec::new(),
        };
        return Ok(Opened {
            crumb: "A table",
            title: t.name.clone(),
            facts: std::iter::once((
                "what the running agent may do".to_owned(),
                laid.map_or("", |l| l.file.access(name).said()).to_owned(),
            ))
            .chain(
                t.columns
                    .iter()
                    .map(|c| (c.name.clone(), c.column_type.as_str().to_owned())),
            )
            .collect(),
            list: if rows.is_empty() {
                vec!["No rows of it were sent at the latest install.".to_owned()]
            } else {
                rows.into_iter()
                    .map(|(_, value)| format!("laid at install: {value}"))
                    .collect()
            },
            pre: None,
        });
    }
    if open == "entries" {
        return Ok(Opened {
            crumb: "The loop's entries",
            title: format!(
                "{} entr{}",
                held.len(),
                if held.len() == 1 { "y" } else { "ies" }
            ),
            facts: vec![("what they are".to_owned(), ENTRIES_SAID.to_owned())],
            list: if held.is_empty() {
                vec![NO_ENTRY.to_owned()]
            } else {
                held.iter()
                    .map(|e| {
                        let over = if e.over.is_empty() {
                            String::new()
                        } else {
                            format!(
                                ", over the write of event {}",
                                e.over
                                    .iter()
                                    .map(|s| s.to_string())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )
                        };
                        format!(
                            "{} = {} (event {}{over})",
                            e.key,
                            e.value.as_deref().unwrap_or("absent"),
                            e.seq
                        )
                    })
                    .collect()
            },
            pre: None,
        });
    }
    if let Some(seq) = open
        .strip_prefix("event:")
        .and_then(|s| s.parse::<u64>().ok())
    {
        let Some((c, _)) = cards.iter().find(|(c, _)| c.seq == seq) else {
            return Ok(nothing);
        };
        // A discontinuity is no event: its reason, and no mark.
        if c.gap.is_some() {
            return Ok(Opened {
                crumb: "A discontinuity",
                title: format!("mark {}", c.seq),
                facts: vec![("reason".to_owned(), c.line.clone())],
                list: Vec::new(),
                pre: None,
            });
        }
        return Ok(Opened {
            crumb: "An event",
            title: format!(
                "{} {}",
                c.seq,
                c.kind.clone().unwrap_or_else(|| "discontinuity".to_owned())
            ),
            facts: vec![
                ("line".to_owned(), c.line.clone()),
                ("mark".to_owned(), c.mark.said()),
            ],
            list: Vec::new(),
            pre: Some(c.raw.clone()),
        });
    }
    Ok(nothing)
}

// ---------- the stream ----------

/// **A turn's cards as they land** (Spec 6.5): each event of the turn past
/// `after` as its rendered card; a discontinuity as its own; a write's
/// landing as the entries card again, whole, as an `entries` event; and,
/// where the page follows the latest turn, a `turn` event at the next
/// turn's start, on which the page draws it.
async fn stream(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    query: StreamQuery,
) -> Response {
    let (_, id, _) = match readable(&store, &seams.policy, &headers, &agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let reads = match laid(&store, &id).await {
        Ok(laid) => laid.map(|(_, l)| l.reads).unwrap_or_default(),
        Err(e) => return fault(e),
    };
    let reader = Reader::new(seams.windows.clone());
    // **Where the stream starts**: past the page's cursor, or past the last
    // card a reconnecting browser names.
    let last_id = headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let after = query.after.unwrap_or(0).max(last_id.unwrap_or(0));
    let follow = query.follow.is_some();
    let Some(live_rx) = reader.subscribe(id.as_str()) else {
        return fault(anyhow::anyhow!("a live window ensured is not there"));
    };
    let turn = reader.turn_of(id.as_str(), query.run.as_deref(), query.turn.as_deref());
    let mut start = cycle::start_ms(&turn);
    let shown = turn.id.clone();
    // The shown turn's run, taken from its first event to state one where
    // the window held none as the stream opened.
    let mut run = turn.run.clone();
    let mut at = shown.as_deref().map(|t| turn_members(run.as_deref(), t));
    // A run's `load` lands before its turns, so what is read as the run is
    // known stays true while the view is open.
    let mut election = reader.election_of(id.as_str(), run.as_deref());
    let mut whole = turn.events.is_empty() || turn.started;
    // The entries the page drew, from the writes at or below `after`.
    let mut held = Vec::new();
    for e in turn.events.iter().filter(|e| e.seq <= after) {
        cycle::enter(&mut held, e);
    }
    // The window's events of the turn already past `after`: sent first, and
    // the entries card after them where one of them was a write.
    let mut first = Vec::new();
    let mut wrote = false;
    for e in turn.events.iter().filter(|e| e.seq > after) {
        first.push(card_event(
            &agent,
            at.as_deref(),
            &cycle::card(e, start, &reads, election.as_ref()),
        ));
        wrote |= cycle::enter(&mut held, e);
    }
    // **A resumed stream sends the entries card again where the page drew
    // a write** (Spec 6.5): a connection lost between a write's card and
    // its entries card resumes past the card, and the entries card carries
    // no id of its own, so the browser may hold the card before it.
    if wrote || (last_id.is_some() && !held.is_empty()) {
        first.push(entries_event(&agent, at.as_deref(), &held, whole));
    }
    // **A turn begun between the page and the stream** (Spec 6.5): its
    // `turn.started` landed before the subscription, so where the page
    // follows the latest turn and the window's latest is another, the
    // stream names it at once, as after a lag, and the page draws it.
    if follow {
        let latest = reader.turn(id.as_str(), None);
        if latest.id.is_some() && (&latest.run, &latest.id) != (&run, &shown) {
            first.push(
                SseEvent::default()
                    .event("turn")
                    .data(latest.id.unwrap_or_default()),
            );
        }
    }
    let cursor = turn.cursor.max(after);
    // Whether the entries hold a write that states no run, this turn's only
    // while no other run holds a turn of the name.
    let is_loose = |e: &TraceEvent| e.run.is_none() && e.kind.as_deref() == Some("state.write");
    let mut loose = turn.events.iter().any(is_loose);
    // The highest sequence sent: what the stream reads again after a lag
    // starts past it, and an event at or below it is not sent twice.
    let mut last = cursor;
    let key = id.as_str().to_owned();
    let map = move |landed: Landed<'_>| -> Vec<SseEvent> {
        let event = match landed {
            Landed::Event(event) => event,
            // **A lag is read again from the window** (Spec 6.5): the
            // broadcast dropped events for this view, but the window holds
            // what its ring keeps, so the turn is read again and each card
            // past the last sent goes out, with the entries card whole; only
            // what the ring no longer holds is marked lost, with no count:
            // the broadcast's count takes in what the ring gave back, and
            // the window's sequence may skip, so neither counts the loss.
            Landed::Lagged(_) => {
                if follow {
                    let latest = reader.turn(&key, None);
                    if latest.id.is_some() && (&latest.run, &latest.id) != (&run, &shown) {
                        return vec![
                            SseEvent::default()
                                .event("turn")
                                .data(latest.id.unwrap_or_default()),
                        ];
                    }
                }
                let mut sent = Vec::new();
                if reader.oldest(&key).is_some_and(|oldest| oldest > last + 1) {
                    sent.push(lost_mark());
                }
                let now = reader.turn_of(&key, run.as_deref(), shown.as_deref());
                // As from a landed event: the run just read is this view's.
                if run.is_none() && now.run.is_some() {
                    run = now.run.clone();
                    at = shown.as_deref().map(|t| turn_members(run.as_deref(), t));
                    election = reader.election_of(&key, run.as_deref());
                }
                let sent_to = last;
                for e in now.events.iter().filter(|e| e.seq > sent_to) {
                    if e.kind.as_deref() == Some("turn.started") {
                        start = e.raw.get("wall_ms").and_then(Value::as_i64);
                    }
                    sent.push(card_event(
                        &agent,
                        at.as_deref(),
                        &cycle::card(e, start, &reads, election.as_ref()),
                    ));
                    last = last.max(e.seq);
                }
                held = cycle::entries(&now.events);
                loose = now.events.iter().any(is_loose);
                whole = now.events.is_empty() || now.started;
                sent.push(entries_event(&agent, at.as_deref(), &held, whole));
                return sent;
            }
        };
        if event.seq <= last {
            return Vec::new();
        }
        last = event.seq;
        if event.mark.is_some() {
            return vec![card_event(
                &agent,
                at.as_deref(),
                &cycle::card(event, start, &reads, election.as_ref()),
            )];
        }
        let ours = event.turn.is_some()
            && event.turn == shown
            && match (event.run.as_deref(), run.as_deref()) {
                (Some(stated), Some(run)) => stated == run,
                (Some(stated), None) => {
                    run = Some(stated.to_owned());
                    at = shown.as_deref().map(|t| turn_members(Some(stated), t));
                    election = reader.election_of(&key, Some(stated));
                    true
                }
                (None, _) => shown
                    .as_deref()
                    .is_some_and(|t| reader.runless_is_of(&key, run.as_deref(), t)),
            };
        if !ours {
            let mut sent = Vec::new();
            // **The first event of another run's turn of this name** takes
            // from this one every write that states no run, as a page drawn
            // now would, so the entries card goes again without them. The
            // window may hold later writes already, whose turn is to come.
            if loose && event.turn == shown && event.run.is_some() {
                let mut now = reader.turn_of(&key, run.as_deref(), shown.as_deref());
                now.events.retain(|e| e.seq <= last);
                held = cycle::entries(&now.events);
                loose = false;
                whole = now.events.is_empty() || now.started;
                sent.push(entries_event(&agent, at.as_deref(), &held, whole));
            }
            if follow && event.kind.as_deref() == Some("turn.started") && event.turn.is_some() {
                sent.push(
                    SseEvent::default()
                        .event("turn")
                        .data(event.turn.clone().unwrap_or_default()),
                );
            }
            return sent;
        }
        if event.kind.as_deref() == Some("turn.started") {
            start = event.raw.get("wall_ms").and_then(Value::as_i64);
        }
        let mut sent = vec![card_event(
            &agent,
            at.as_deref(),
            &cycle::card(event, start, &reads, election.as_ref()),
        )];
        if cycle::enter(&mut held, event) {
            loose |= is_loose(event);
            sent.push(entries_event(&agent, at.as_deref(), &held, whole));
        }
        sent
    };
    crate::surfaces::reading::live(store, seams, headers, id, first, cursor, live_rx, map)
}

/// **The entries card rendered alone**, as the stream sends it; the page
/// includes the same template, naming its card `x` too.
#[derive(Template)]
#[template(path = "cycle_entries.html")]
struct EntriesCard<'a> {
    x: &'a EntriesView,
}

/// **The cycle's mark for events the window no longer holds** (Spec 6.5),
/// after a lag the ring did not cover.
fn lost_mark() -> SseEvent {
    SseEvent::default()
        .event("mark")
        .data("the view fell behind the window: events it no longer holds are not shown")
}

/// The entries card as one SSE event, `entries`, its data the card's HTML.
fn entries_event(agent: &str, turn: Option<&str>, held: &[Entry], whole: bool) -> SseEvent {
    let view = entries_view(agent, turn, held, whole);
    let html = EntriesCard { x: &view }
        .render()
        .unwrap_or_else(|_| String::new());
    SseEvent::default()
        .event("entries")
        .data(html.replace('\n', " "))
}

/// A card as one SSE event: its id the sequence, its data the card's HTML.
fn card_event(agent: &str, turn: Option<&str>, card: &Card) -> SseEvent {
    let view = card_view(agent, turn, card, None);
    let html = CardFragment { c: &view }
        .render()
        .unwrap_or_else(|_| String::new());
    SseEvent::default()
        .event("card")
        .id(card.seq.to_string())
        .data(html.replace('\n', " "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_maintenance_mark_follows_the_load_state() {
        assert_eq!(mark_said(Some("unloaded")).0, " hold");
        assert_eq!(mark_said(Some("loaded")).1, "live: loaded");
        assert_eq!(mark_said(None).1, "load state not read");
    }

    /// **Why Talk to the agent's tab holds no composer**, in the agent page's
    /// order (Spec 2.13): gate-con not made first, then no `turn`, then
    /// gate-con not connected; with all three met, the composer.
    #[test]
    fn the_talk_tabs_reasons_take_the_agent_pages_order() {
        assert_eq!(talk_said(true, false, false), Some(TALK_NO_GATE));
        assert_eq!(talk_said(true, true, true), Some(TALK_NO_GATE));
        assert_eq!(talk_said(false, false, true), Some(TALK_NOT_CARRIED));
        assert_eq!(talk_said(false, false, false), Some(TALK_NOT_CARRIED));
        assert_eq!(talk_said(false, true, false), Some(TALK_NOT_CONNECTED));
        assert_eq!(talk_said(false, true, true), None);
    }
}
