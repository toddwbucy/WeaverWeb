//! conforms: web-the-workbench-loads-only-what-validated
//!
//! **Validate and load** (Spec 6.6): one press for the person's `validate`
//! and then their `load`, asked **only where `validate` exits 0**, as two of
//! the person's own asks under one admission. A load can outlast a request,
//! so the two run in a task whose place the builds hold, and the step draws
//! each answer once it has come.

use std::time::Duration;

use askama::Template;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use super::Go;
use super::build::{Builds, Part, Place};
use crate::last_words;
use crate::link::listener::{Act, Admission, Asker, Listener, VerbError};
use crate::store::{AgentId, Store};
use crate::surfaces::ask::{asked_already, runs_already};
use crate::surfaces::reading::{Asking, Seams as Reading, asked};
use crate::surfaces::talk::{ForcedFragment, drawn_html};

/// **How long a load that ended waits for the agent's row to say so**: the
/// answer lands nothing on the row, which the trace's own event moves.
const LOADED_WAIT: Duration = Duration::from_secs(60);
/// How often the row is read meanwhile; a test's reads sooner.
const LOOK: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 1000 });
/// What to do after a refusal.
const AGAIN: &str = "Put right what it names, then press Validate and load again.";

/// What to do where an ask never ran.
const RETRY: &str = "Press Validate and load again once the reason is gone.";

/// The step's button.
pub(super) const LOAD: &str = "Validate and load";
/// The answer to a press while the agent's load runs.
const RUNS: &str = "This agent's load runs already: each answer is drawn here as it comes.";

/// Why the button is held, or the button: the grants, the connection, the
/// ceiling. Presentation alone: each ask checks everything again.
pub(super) fn go(
    granted: &std::collections::BTreeSet<String>,
    row: &crate::link::register::Agent,
) -> Go {
    let ceiling = crate::surfaces::reading::live_ceiling(row);
    let both = |has: &dyn Fn(&str) -> bool| has("validate") && has("load");
    let why = if !both(&|v| granted.contains(v)) {
        Some("Your grants on this agent do not carry both validate and load.")
    } else if !row.admin.connected {
        Some("The appliance is not connected to Weaver Web.")
    } else if !both(&|v| ceiling.iter().any(|c| c == v)) {
        Some("The appliance does not take both validate and load yet.")
    } else {
        None
    };
    match why {
        Some(why) => Go::Held {
            words: LOAD,
            why: why.to_owned(),
        },
        None => Go::Submit(LOAD),
    }
}

/// **The press**: the session, one admission over both asks (shed: 503, no
/// record), the setup's place taken (409 where one runs), and the task.
/// `None` once it runs.
pub(super) async fn press(
    store: &Store,
    seams: &Reading,
    builds: &std::sync::Arc<Builds>,
    headers: &HeaderMap,
    setup_id: &str,
    agent: &AgentId,
) -> Option<Response> {
    let session = match crate::surfaces::reading::session_of(store, &seams.policy, headers).await {
        Ok(session) => session,
        Err(answer) => return Some(answer),
    };
    let Some(admission) = seams.asker.admit_ask(&session.person_id) else {
        let shed = VerbError::Shed.to_string();
        return Some((StatusCode::SERVICE_UNAVAILABLE, shed).into_response());
    };
    let Some(place) = builds.start(setup_id, Part::Validate) else {
        return Some((StatusCode::CONFLICT, RUNS).into_response());
    };
    let asker = Asker {
        session_id: session.session_id,
        person_id: session.person_id,
        hooks: None,
    };
    let (store, listener, agent) = (store.clone(), seams.asker.clone(), agent.clone());
    tokio::spawn(async move {
        match validate_then_load(&store, listener, admission, asker, &agent, &place).await {
            Ok(()) => drop(place),
            Err(why) => place.stop(why),
        }
    });
    None
}

/// **`validate`, then `load` where it exits 0** (Spec 6.6). The first answer
/// that is not that ends the two, in its words. **The place is held until
/// the agent's row reads loaded**, so the step never offers the press again
/// over a load that ended well.
async fn validate_then_load(
    store: &Store,
    listener: Listener,
    admission: Admission,
    asker: Asker,
    agent: &AgentId,
    place: &Place,
) -> Result<(), String> {
    let mut held = Some(admission);
    for (verb, part) in [("validate", Part::Validate), ("load", Part::Load)] {
        place.at(part);
        let Some(admission) = held.take() else {
            return Err(format!("The {verb} was not asked: press the button again."));
        };
        let (kept, asked) = listener
            .ask_under(admission, &asker, agent, Act::Verb(verb.into()))
            .await;
        held = kept;
        let outcome = match asked {
            Ok(enqueued) => enqueued.answer().await,
            Err(refused) => {
                return Err(match asked_already(&refused) {
                    Some(said) => format!("The {verb} was not asked again. {said}"),
                    None => format!("The {verb} was not asked. {RETRY} The reason: {refused}."),
                });
            }
        };
        match outcome {
            Ok(outcome) if outcome.exit_code == Some(0) => {}
            Ok(outcome) => {
                let what = match part {
                    Part::Load => "The appliance did not load the agent.",
                    _ => "The appliance did not pass the agent's parts as valid.",
                };
                if let Some(name) = crate::surfaces::tables_refused::unproved_query(&outcome) {
                    return Err(format!(
                        "{what} The text of its query {name} does not run on the schema laid. Correct that row of queries on the agent's Prepare state page, approve it and install the tables. Then press the button again."
                    ));
                }
                let words = crate::surfaces::ask::in_its_words(&outcome);
                let beside = last_words::beside("The appliance", &outcome);
                // A `validate` starts nothing, so no part of the agent ended.
                let last = match part {
                    Part::Load => {
                        last_words::of_load(listener.windows(), agent.as_str(), &outcome).await
                    }
                    _ => String::new(),
                };
                place.wrote(format!("{beside}{last}"));
                if part == Part::Load && runs_already(&outcome) {
                    place.runs_already();
                    return Err(format!(
                        "{what} It says that the agent runs already, or that a part of a run that broke off still stands. Press Unload first, then press Validate and load again. The appliance's words: {words}."
                    ));
                }
                return Err(format!("{what} {AGAIN} The appliance's words: {words}."));
            }
            Err(e) if crate::surfaces::ask::unconfirmed(&e) => {
                return Err(format!(
                    "The {verb} was asked, and how it ended is not known: {e}. Look at the agent's page before you press again."
                ));
            }
            Err(e) => return Err(format!("The {verb} did not run. {RETRY} The reason: {e}.")),
        }
    }
    let until = tokio::time::Instant::now() + LOADED_WAIT;
    loop {
        match store.agent(agent).await {
            Ok(Some(row)) if super::reads_loaded(&row) => return Ok(()),
            Ok(_) => {}
            Err(e) => tracing::error!("{agent}: its row was not read after a load: {e:#}"),
        }
        if tokio::time::Instant::now() >= until {
            return Err("The appliance answered that the agent is loaded, and its trace has not said so to Weaver Web. Look at the agent's page before you press again.".to_owned());
        }
        tokio::time::sleep(LOOK).await;
    }
}

/// **Whether the step offers the unload**: the person's grants on the agent
/// and the connection's ceiling both carry it. The ask checks both again.
pub(super) fn unloads(
    granted: &std::collections::BTreeSet<String>,
    row: &crate::link::register::Agent,
) -> bool {
    granted.contains("unload")
        && crate::surfaces::reading::live_ceiling(row)
            .iter()
            .any(|v| v == "unload")
}

/// **The unload a load refused `agent_running` offers** (Spec 6.6): the
/// person's own `unload`, with its record, its answer in plain words. Ended
/// well, the load's failure is said no more, which the step reads from the
/// record of it (`Store::unloaded_since`).
pub(super) async fn unload(
    store: &Store,
    seams: &Reading,
    headers: &HeaderMap,
    agent: &AgentId,
) -> Response {
    let verb = Asking::Verb("unload".to_owned());
    let shown = match asked(store, seams, headers, agent.as_str(), verb).await {
        Ok(placed) => placed.shown,
        Err(refused) => return refused,
    };
    let ok = shown.exit == Some(0);
    let look = "Open the agent's page and read how it stands before you load it.";
    let said = match &shown.outcome {
        _ if ok => "The agent is unloaded. Press Validate and load now.".to_owned(),
        _ if shown.missed.is_some() => "The unload stopped before the end, since the agent's last save point could not be taken. The agent still runs. Its page asks you what to do next.".to_owned(),
        Some(outcome) => format!(
            "The unload did not end as it should. {look} The appliance's words: {}.",
            crate::surfaces::ask::in_its_words(outcome)
        ),
        None if shown.status == StatusCode::ACCEPTED => format!(
            "The unload is asked and not answered within {} s. {look}",
            seams.asker.silence().as_secs()
        ),
        None => format!(
            "It is not known whether the agent was unloaded. {look} What was said: {}.",
            shown.kind
        ),
    };
    drawn_html(shown.status, ForcedFragment { ok, said }.render())
}
