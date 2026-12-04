//! conforms: web-the-loop-tab-opens-the-agents-loop-page-in-its-grid
//! conforms: web-the-loop-page-in-its-grid-saves-nothing
//! conforms: web-an-object-is-selected-by-its-query-member
//!
//! **The Loop page in its grid** (Spec 6.3, act J2; the design system's
//! `LoopPage` and `Board`): `GET /agents/{agent}/loop`, for every person
//! holding a grant on the agent, read as every reading page is
//! (`reading::readable`: the identity parsed first, no grant answered
//! exactly as an unknown agent). Reads are not audited.
//!
//! - **The head**: the agent's name, the maintenance mark from the register
//!   row's load state, the tuple's chips, Run end to end drawn disabled
//!   with its reason, and Apply and reload, today's reload route, offered or
//!   disabled with its reason as today's reload pane is.
//! - **The left column**: the deployment record as Confirm locked it, for a
//!   person holding the admin grant, as the setup pages are; the system
//!   prompt's box, read only until WeaverAgent's act 5; the pieces.
//! - **The board**, laid out by `surfaces::loop_board` and drawn by the
//!   server as SVG: the objects of the assembly that made the saved head,
//!   in calling order, each a link that selects it.
//! - **The right column**: the objects table, and the panel of the object
//!   the query member `object` names, where it is one of the board's.
//! - **The bottom strip** (act J4): two tabs, Claude Code and Talk to the
//!   agent, each a link carrying the query member `strip`, so a tab is
//!   chosen with no script. Claude Code's tab, where the switch is on and
//!   for a person holding the admin grant, holds the composer and the two
//!   rows its answers land in, each form posting to Claude Code's own
//!   routes (`claude_code_pages`) through the one ask core; for anyone
//!   else it says why it holds no form. Talk to the agent's tab (act J4,
//!   child 2) is the test prompt through the gate: where the person's
//!   grants carry `turn` and gate-con is connected, the turn's composer,
//!   posting to the reading surface's own turn route, its answer drawn in
//!   the tab's row; else why not.
//!
//! **Nothing here saves the loop**: the page's forms are Apply and reload,
//! the strip's asks and a turn, none of which writes the loop, and today's panes,
//! where the wire file, the objects, Install and Read back stand, are one
//! plain link away at `loop_page::PANES_PATH`.

use askama::Template;
use axum::http::HeaderMap;
use axum::response::{Html, IntoResponse, Response};

use crate::store::Store;
use crate::store::loop_object::LoopObject;
use crate::store::tuple::Confirmed;
use crate::surfaces::loop_board::{
    Board, Made, NONE_SAVED, Placed, SAVED_AS_TEXT, lay_out, symbol_said,
};
use crate::surfaces::loop_page::{ReloadView, reload_view, tested_said};
use crate::surfaces::reading::{Seams, fault, not_found, readable, when};
use crate::surfaces::setup::{RailStep, loop_rail};

/// Why Run end to end is drawn disabled.
pub const RUN_NOT_YET: &str = "Run end to end comes to this page in a later act.";
/// What the system prompt's box says until its act.
pub const PROMPT_NOT_YET: &str = "The system prompt arrives with WeaverAgent's act 5, installed through admin-con while the agent is unloaded. Until then this box is read only and holds nothing.";
/// Why Claude Code's tab holds no form for a person without the admin grant.
pub const STRIP_NOT_ADMIN: &str = "Claude Code's strip is for a person holding the admin grant.";
/// What Claude Code's tab says where the switch is off.
pub const STRIP_OFF: &str = "Claude Code is off on this server: its config sets claude_code off. The config is the switch, read at the server's start; no page changes it.";
/// Why Talk to the agent's tab holds no composer: the agent's gate-con is
/// not made yet, in the agent page's words.
pub const TALK_NO_GATE: &str = "No turn: gate-con is created at the loop's install.";
/// Why: the person's grants on the agent carry no `turn`.
pub const TALK_NOT_CARRIED: &str =
    "Talk to the agent is for a person whose roles carry turn on this agent.";
/// Why: gate-con is not connected.
pub const TALK_NOT_CONNECTED: &str =
    "No turn: gate-con is not connected, so the agent takes no turn now.";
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

/// What the page knows of the agent's turns, for Talk to the agent's tab.
struct Turns {
    admin_alone: bool,
    carried: bool,
    connected: bool,
    shared: bool,
    /// The page's wait for an answer, the silence bound, in seconds.
    wait: u64,
}
/// The deployment record for a person without the admin grant.
pub const RECORD_NOT_ADMIN: &str = "The deployment record is for a person holding the admin grant.";
/// The deployment record where no tuple is confirmed.
pub const RECORD_NONE: &str = "No deployment tuple is confirmed for this agent.";
/// The panel where no object is selected.
pub const PANEL_NONE: &str =
    "Select an object on the board or in the table to see its legs, hash, test and Python.";
/// The panel where the query names no object of the board.
pub const PANEL_NOT_ON_BOARD: &str = "No object on this board has that identity.";

/// One row of the objects table.
struct ObjectRow {
    name: String,
    href: String,
    symbol: &'static str,
    asks: String,
    test: &'static str,
    test_class: &'static str,
}

/// **The selected object's panel**: its legs, its hash, its test and its
/// Python, and the version 1 mark where its card is written for version 1
/// of the loop contract, as the objects pane marks it.
struct Panel {
    name: String,
    symbol: &'static str,
    object_id: String,
    version: i32,
    from: String,
    to: String,
    legs: Vec<String>,
    sha256: String,
    tested: String,
    python: String,
    version_1: Option<&'static str>,
}

#[derive(Template)]
#[template(path = "agent_board.html")]
struct GridPage {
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
    chips: Vec<String>,
    reload: ReloadView,
    run_why: &'static str,
    record: Vec<(&'static str, String)>,
    record_said: &'static str,
    prompt_said: &'static str,
    board: Board,
    board_aria: String,
    strip: Strip,
    rows: Vec<ObjectRow>,
    objects_said: String,
    panel: Option<Panel>,
    panel_said: &'static str,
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

/// The first twelve of a digest, as a chip says it.
fn short(sha256: &str) -> &str {
    sha256.get(..12).unwrap_or(sha256)
}

/// **The deployment record's rows**, as Confirm locked the tuple.
fn record_rows(confirmed: &Confirmed) -> Vec<(&'static str, String)> {
    let t = &confirmed.tuple;
    let model = |m: &crate::store::tuple::Model| {
        format!("{} at {}, {}", m.repository, short(&m.commit), m.choice)
    };
    vec![
        ("tuple", confirmed.tuple_id.clone()),
        ("decoder", model(&t.decoder)),
        (
            "adapter",
            t.adapter
                .as_ref()
                .map(|a| format!("{}, scale {}", model(&a.model), a.scale))
                .unwrap_or_else(|| "none".to_owned()),
        ),
        ("context length", format!("{} tokens", t.context_length)),
        ("turn context", t.turn_context.clone()),
        (
            "devices",
            if t.devices.is_empty() {
                "none".to_owned()
            } else {
                t.devices
                    .iter()
                    .map(|d| format!("card {d}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            },
        ),
        (
            "confirmed",
            format!(
                "{} by {}",
                when(confirmed.confirmed_at),
                confirmed.confirmed_by
            ),
        ),
    ]
}

/// **The tuple's chips**: the deployment tuple's members where the record
/// is shown, then the loop file's digest.
fn chips(confirmed: Option<&Confirmed>, head: Option<&str>) -> Vec<String> {
    let mut chips = Vec::new();
    if let Some(c) = confirmed {
        chips.push(c.tuple.decoder.choice.clone());
        chips.push(match &c.tuple.adapter {
            Some(a) => format!("adapter {}", a.model.choice),
            None => "adapter none".to_owned(),
        });
        chips.push(format!("context {}", c.tuple.context_length));
    }
    chips.push(match head {
        Some(sha256) => format!("loop file sha256 {}", short(sha256)),
        None => "no loop saved".to_owned(),
    });
    chips
}

/// **The bottom strip** (Spec 6.3, act J4): its two tabs, each a link to
/// this page with the query member `strip`, the selected object kept, and
/// what Claude Code's tab holds.
struct Strip {
    /// Talk to the agent's tab is the one shown, else Claude Code's.
    talk: bool,
    claude_href: String,
    talk_href: String,
    /// Why Claude Code's tab holds no form, where it holds none.
    said: Option<&'static str>,
    /// Why Talk to the agent's tab holds no composer, where it holds none.
    talk_said: Option<&'static str>,
    /// The shared-conversation note, beside the composer where it stands.
    shared: Option<&'static str>,
    wait: u64,
    message_bound: usize,
}

impl Strip {
    /// The strip for this page: `on` the switch, `admin` whether the person
    /// holds the admin grant, `turns` what the page knows of the agent's
    /// turns, `query` the page's own.
    fn of(page: &str, query: Option<&str>, on: bool, admin: bool, turns: &Turns) -> Strip {
        let talk_said = talk_said(turns.admin_alone, turns.carried, turns.connected);
        let object = selected_of(query);
        let claude_href = match object {
            Some(id) => format!("{page}?object={id}#strip"),
            None => format!("{page}#strip"),
        };
        let talk_href = match object {
            Some(id) => format!("{page}?strip=talk&object={id}#strip"),
            None => format!("{page}?strip=talk#strip"),
        };
        Strip {
            talk: tab_of(query) == Some("talk"),
            claude_href,
            talk_href,
            said: if !on {
                Some(STRIP_OFF)
            } else if !admin {
                Some(STRIP_NOT_ADMIN)
            } else {
                None
            },
            shared: (talk_said.is_none() && turns.shared).then_some(TALK_SHARED),
            talk_said,
            wait: turns.wait,
            message_bound: crate::claude::run::MESSAGE_BOUND,
        }
    }
}

/// The tab the query's `strip` member names, if any.
fn tab_of(query: Option<&str>) -> Option<&str> {
    query?
        .split('&')
        .find_map(|member| member.strip_prefix("strip="))
}

/// The `ob-` identity the query's `object` member names, if any.
fn selected_of(query: Option<&str>) -> Option<&str> {
    query?
        .split('&')
        .find_map(|member| member.strip_prefix("object="))
        .filter(|id| !id.is_empty())
}

/// **The Loop page in its grid** for one agent.
pub(crate) async fn page(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    query: Option<String>,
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
    let (admin, chrome, granted) = match (
        store.is_admin(&session.person_id).await,
        super::Chrome::of(&store, &session.person_id).await,
        store.verbs_on(&session.person_id, &id).await,
    ) {
        (Ok(admin), Ok(chrome), Ok(granted)) => (admin, chrome, granted),
        (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return fault(e),
    };
    // **The head and the assembly that made it**: its objects in calling
    // order, each with whether a test passed against its own files.
    let read = async {
        let head = store.loop_head(&id).await?;
        let made = match &head {
            Some(h) => store.assembled_from(&id, &h.sha256).await?,
            None => None,
        };
        let mut objects: Vec<(LoopObject, bool, String)> = Vec::new();
        for (object_id, _, _) in made.iter().flatten() {
            let Some(object) = store.object_version(&id, object_id).await? else {
                anyhow::bail!("an assembly names an object version the agent does not have");
            };
            let (last, passed) = store.object_tested(object_id).await?;
            let tested = tested_said(last.as_ref(), passed.as_ref());
            objects.push((object, passed.is_some(), tested));
        }
        let (setup, confirmed) = if admin {
            // The rail shows the setup as it stands now; the record is the
            // confirmed setup's, which an open `replace box` setup begun
            // since does not hide.
            let setup = store.setup_of_agent(id.as_str()).await?;
            let confirmed = match store.confirmed_setup_of_agent(id.as_str()).await? {
                Some(s) => store.deployment_tuple(&s.setup_id).await?,
                None => None,
            };
            (setup, confirmed)
        } else {
            (None, None)
        };
        let made = match (&head, &made) {
            (_, Some(_)) => Made::Assembled,
            (Some(_), None) => Made::Text,
            (None, None) => Made::Unsaved,
        };
        Ok::<_, anyhow::Error>((head, made, objects, setup, confirmed))
    };
    let (head, made, objects, setup, confirmed) = match read.await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let operator = roles.iter().any(|r| r == "operator");
    let reload = reload_view(operator, &granted, &row);
    let page_href = format!("/agents/{agent}/loop");
    let selected = selected_of(query.as_deref());
    let placed: Vec<Placed<'_>> = objects
        .iter()
        .map(|(o, passed, _)| Placed {
            object_id: &o.object_id,
            name: &o.name,
            symbol: o.card.symbol,
            from: &o.card.from,
            to: &o.card.to,
            sha256: &o.sha256,
            passed: *passed,
        })
        .collect();
    let decoder = confirmed
        .as_ref()
        .map(|c| c.tuple.decoder.choice.clone())
        .unwrap_or_else(|| "staged part".to_owned());
    let board = lay_out(&placed, made, &decoder, selected, &page_href);
    let rows = objects
        .iter()
        .map(|(o, passed, _)| {
            let mut asks: Vec<&str> = Vec::new();
            for leg in &o.card.legs {
                if !asks.contains(&leg.ask.as_str()) {
                    asks.push(&leg.ask);
                }
            }
            ObjectRow {
                name: o.name.clone(),
                href: format!("{page_href}?object={}#board", o.object_id),
                symbol: symbol_said(o.card.symbol),
                asks: asks.join(", "),
                test: if *passed { "passed" } else { "not passed" },
                test_class: if *passed { "ok" } else { "hold" },
            }
        })
        .collect();
    let panel = selected.and_then(|sel| {
        objects
            .iter()
            .find(|(o, _, _)| o.object_id == sel)
            .map(|(o, _, tested)| Panel {
                name: o.name.clone(),
                symbol: symbol_said(o.card.symbol),
                object_id: o.object_id.clone(),
                version: o.version,
                from: o.card.from.clone(),
                to: o.card.to.clone(),
                legs: o
                    .card
                    .legs
                    .iter()
                    .map(|l| {
                        format!(
                            "{} | {} | {} | {} | {}",
                            l.when, l.verb, l.noun, l.ask, l.keeps
                        )
                    })
                    .collect(),
                sha256: o.sha256.clone(),
                tested: tested.clone(),
                python: o.python.clone(),
                version_1: (o.card.contract_version() == 1)
                    .then_some(super::loop_page::VERSION_1_MARK),
            })
    });
    let panel_said = match (selected, &panel) {
        (Some(_), None) => PANEL_NOT_ON_BOARD,
        _ => PANEL_NONE,
    };
    let objects_said = match made {
        Made::Assembled => String::new(),
        Made::Text => SAVED_AS_TEXT.join(" "),
        Made::Unsaved => NONE_SAVED.join(" "),
    };
    let board_aria = match made {
        Made::Assembled => format!(
            "The loop of {}: the gate on its edge, the decoder, state and the trace, and {} object{} in calling order",
            row.name,
            objects.len(),
            if objects.len() == 1 { "" } else { "s" }
        ),
        Made::Text => format!(
            "The loop of {}: the gate on its edge, the decoder, state and the trace; the loop was saved as text",
            row.name
        ),
        Made::Unsaved => format!(
            "The loop of {}: the gate on its edge, the decoder, state and the trace; no loop is saved",
            row.name
        ),
    };
    let (mark_class, mark) = mark_said(row.load_state.as_deref());
    // **The turn's composer** where the person's grants carry `turn` and
    // gate-con is connected, and the shared-conversation note by the
    // grants page's own query, as the agent page reads them (Spec 2.13).
    let shared = match store.shared_turn().await {
        Ok(shared) => shared.iter().any(|a| a == id.as_str()),
        Err(e) => return fault(e),
    };
    let turns = Turns {
        admin_alone: row.admin_alone(),
        carried: granted.contains("turn"),
        connected: row.gate.connected,
        shared,
        wait: seams.asker.silence().as_secs(),
    };
    let page = GridPage {
        here: "agents",
        who: session.name,
        admin,
        chrome,
        agent_id: agent,
        name: row.name.clone(),
        label: format!("{}/{}", row.r#box, row.name),
        roles: roles.join(", "),
        steps: setup.as_ref().map(loop_rail).unwrap_or_default(),
        mark,
        mark_class,
        chips: chips(confirmed.as_ref(), head.as_ref().map(|h| h.sha256.as_str())),
        reload,
        run_why: RUN_NOT_YET,
        record: confirmed.as_ref().map(record_rows).unwrap_or_default(),
        record_said: if admin { RECORD_NONE } else { RECORD_NOT_ADMIN },
        prompt_said: PROMPT_NOT_YET,
        board,
        board_aria,
        strip: Strip::of(
            &page_href,
            query.as_deref(),
            seams.cfg.claude_code,
            admin,
            &turns,
        ),
        rows,
        objects_said,
        panel,
        panel_said,
    };
    match page.render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_names_its_object() {
        assert_eq!(selected_of(None), None);
        assert_eq!(selected_of(Some("")), None);
        assert_eq!(selected_of(Some("object=")), None);
        assert_eq!(
            selected_of(Some("x=1&object=ob-0000000000000001")),
            Some("ob-0000000000000001")
        );
    }

    #[test]
    fn the_maintenance_mark_follows_the_load_state() {
        assert_eq!(mark_said(Some("unloaded")).0, " hold");
        assert_eq!(mark_said(Some("loaded")).1, "live: loaded");
        assert_eq!(mark_said(None).1, "load state not read");
    }
}
