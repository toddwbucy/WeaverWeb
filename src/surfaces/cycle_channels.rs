//! conforms: web-a-channels-conversation-is-shown-from-the-trace-and-set-by-person
//!
//! **A channel's conversation on the Loop lane** (Spec 6.5, act d; the
//! operator contract's section 8.19; the operator's approval of s115 on
//! 2026-12-18 with its answers Q1 and Q2). A channel is a `routes` row,
//! named by its `position`, and the left column (`open=channels`) draws one
//! row per position the agent's stored `routes` rows hold, and nothing
//! else. Each row says:
//!
//! - **the conversation the record shows**, from the window's latest
//!   serving run (`cycle::channels`): its opening's `conversation.set`
//!   records, each change after, and each `turn.started`; or that the run's
//!   opening has left the window, or that the window holds no serving run;
//! - **a kept setting the record does not show yet**: the channel's last
//!   set answered `ok` (`Store::kept_conversations_at`) where it differs from
//!   what the run records, which the agent takes at the channel's next turn
//!   or at the next load;
//! - **emptied**, where an `install-state`, `install-tables` or `restore`
//!   answered `ok` after the channel's last kept set
//!   (`Store::latest_emptying`), each of which empties every setting.
//!
//! Drawing the column asks nothing. Its forms post person's held asks:
//! `POST /agents/{agent}/cycle/channels/set` (`channel`, `conversation`,
//! empty to clear; the position must be one the routes hold) and `POST
//! /agents/{agent}/cycle/channels/set-again`, the button the operator
//! presses after an emptying (Q1), which sets each emptied channel again to
//! its last kept conversation, read from the audit's records (Q2), one ask
//! at a time, a refusal of one not stopping the next. Both are drawn where
//! `set-conversation` is granted. The steps are the Loop tab's
//! (`surfaces::loop_install`): identity and form (400, no record), session,
//! admission, grant, then the asks in a task the request cannot cut,
//! answered at the silence bound.

use std::collections::{BTreeMap, BTreeSet};

use askama::Template;
use axum::Router;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::post;
use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::cycle::{Reader, Recorded};
use crate::link::frames::VerbOutcome;
use crate::link::listener::{Act, ConversationSet};
use crate::store::identity::is_agent_id;
use crate::store::{AgentId, Store};
use crate::surfaces::loop_install::{
    Admitted, admitted, in_its_words, refused_answer, unconfirmed,
};
use crate::surfaces::reading::{Seams, fault, refusal_status, session_of};

/// A set's refusal records' action.
pub const SET_ACTION: &str = "conversation set";
/// Setting again's.
pub const SET_AGAIN_ACTION: &str = "conversations set again";

/// **What a set changes**, said beside the forms and on every answer.
pub const CHANNELS_NOTE: &str = "A channel's conversation holds from its next turn where the agent serves and takes the change, and from the next load otherwise. An install of state or of the tables, or a restore, empties every channel.";
/// A channel the run's opening and records name no conversation for.
pub const NO_CONVERSATION: &str = "no conversation";
/// The run's opening has left the window.
pub const CANNOT_TELL: &str =
    "cannot tell: the serving run's opening has left the window this server holds";
/// No serving run in the window.
pub const NO_RUN: &str = "the window holds no serving run of this agent";
/// No routes stored.
pub const NO_ROUTES: &str = "The agent's state holds no routes row, so it has no channel to set.";
/// A position the routes do not hold.
pub const NOT_A_CHANNEL: &str = "no routes row of this agent holds that position";
/// A form not of its shape.
pub const NOT_THE_FORM: &str = "the form is not a set's: a channel's position, and a conversation of 1 to 64 bytes of ASCII letters, digits, ., _ and -, or empty to clear it";
/// An emptying no channel needs setting again after.
pub const NOTHING_TO_SET_AGAIN: &str = "No channel was emptied with a conversation kept before it.";
/// A set not asked since an earlier ask's task ended abnormally.
pub const NOT_ASKED_ENDED: &str =
    "not asked: an earlier ask of these ended abnormally, and its place went with it";
/// **Setting the emptied channels again carries no field**: a body is a
/// form of another shape.
pub const AGAIN_NOT_THE_FORM: &str =
    "the form is not this ask's: setting the emptied channels again carries no field";
/// The heading of a channel's form refused before any ask.
pub const FORM_REFUSED: &str = "A channel's form refused";
/// **A conversation, as the browser is told it** beside the input's
/// pattern, the contract's grammar (section 8.19).
pub const CONVERSATION_RULE: &str =
    "1 to 64 of ASCII letters, digits, ., _ and -, or empty to clear the channel's";
/// A channel, as the browser is told it.
pub const CHANNEL_RULE: &str = "a route's position, a whole number";

/// The contract's words for a set refused while an install has not
/// concluded (section 8.19).
pub const INSTALL_NOT_CONCLUDED: &str =
    "an install's Seeding run has not concluded; unload or load the agent first";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetForm {
    channel: u64,
    conversation: String,
}

/// **One channel's row.**
pub(crate) struct ChannelRow {
    pub(crate) channel: u64,
    pub(crate) recorded: String,
    pub(crate) kept: Option<String>,
    pub(crate) emptied: Option<String>,
}

/// **The left column on the channels** (`open=channels`).
pub(crate) struct ChannelsColumn {
    pub(crate) note: &'static str,
    pub(crate) rows: Vec<ChannelRow>,
    pub(crate) none: Option<&'static str>,
    /// `set-conversation`: the set form.
    pub(crate) set: bool,
    /// The set-again button: granted, and a channel emptied.
    pub(crate) set_again: bool,
    pub(crate) channel_rule: &'static str,
    pub(crate) conversation_rule: &'static str,
}

/// **The positions the agent's stored `routes` rows hold**, in order.
pub(crate) async fn positions(store: &Store, id: &AgentId) -> anyhow::Result<BTreeSet<u64>> {
    Ok(store
        .state_rows(id, "routes")
        .await?
        .iter()
        .filter_map(|r| r.value.as_deref())
        .filter_map(|v| serde_json::from_str::<serde_json::Value>(v).ok())
        .filter_map(|v| v.get("position").and_then(serde_json::Value::as_u64))
        .collect())
}

/// **Each channel's row**, from the routes' positions, the window's
/// record, the kept sets and the latest emptying.
pub(crate) fn rows(
    positions: &BTreeSet<u64>,
    recorded: &Recorded,
    kept: &BTreeMap<u64, (Option<String>, DateTime<Utc>)>,
    emptying: Option<&(String, DateTime<Utc>)>,
) -> Vec<ChannelRow> {
    positions
        .iter()
        .map(|&p| {
            let on_record = match recorded {
                Recorded::Run { channels, .. } => Some(channels.get(&p).cloned().flatten()),
                Recorded::Gone | Recorded::NoRun => None,
            };
            let said = |c: &Option<String>| c.clone().unwrap_or_else(|| NO_CONVERSATION.to_owned());
            let recorded_said = match (recorded, &on_record) {
                (_, Some(c)) => said(c),
                (Recorded::Gone, _) => CANNOT_TELL.to_owned(),
                _ => NO_RUN.to_owned(),
            };
            let last = kept.get(&p);
            let emptied = match (last, emptying) {
                (Some((Some(c), at)), Some((line, emptied_at))) if emptied_at > at => Some(format!(
                    "emptied by {line} at {}; its last kept conversation was {c}",
                    emptied_at.format("%Y-%m-%d %H:%M:%S UTC")
                )),
                _ => None,
            };
            let kept = match (last, &emptied, &on_record) {
                (Some((c, at)), None, Some(shown)) if c != shown => Some(format!(
                    "kept {} at {}, not yet on the record: the agent takes it at the channel's next turn or at the next load",
                    said(c),
                    at.format("%Y-%m-%d %H:%M:%S UTC")
                )),
                _ => None,
            };
            ChannelRow {
                channel: p,
                recorded: recorded_said,
                kept,
                emptied,
            }
        })
        .collect()
}

/// The kept sets by channel.
fn kept_by_channel(
    kept: Vec<(crate::store::faces::KeptConversation, DateTime<Utc>)>,
) -> BTreeMap<u64, (Option<String>, DateTime<Utc>)> {
    kept.into_iter()
        .map(|(k, at)| (k.channel, (k.conversation, at)))
        .collect()
}

/// **The column**, read for the page.
pub(crate) async fn column(
    store: &Store,
    reader: &Reader,
    id: &AgentId,
    granted: &BTreeSet<String>,
) -> anyhow::Result<ChannelsColumn> {
    let positions = positions(store, id).await?;
    let kept = kept_by_channel(store.kept_conversations_at(id).await?);
    let emptying = store.latest_emptying(id).await?;
    let rows = rows(
        &positions,
        &reader.channels(id.as_str()),
        &kept,
        emptying.as_ref(),
    );
    let set = granted.contains("set-conversation") && !positions.is_empty();
    Ok(ChannelsColumn {
        note: CHANNELS_NOTE,
        set_again: set && rows.iter().any(|r| r.emptied.is_some()),
        none: positions.is_empty().then_some(NO_ROUTES),
        set,
        rows,
        channel_rule: CHANNEL_RULE,
        conversation_rule: CONVERSATION_RULE,
    })
}

/// The cycle's channels' routes, taking the reading surface's seams.
pub fn routes(seams: Seams) -> Router<Store> {
    let (set_seams, again_seams) = (seams.clone(), seams);
    Router::new()
        .route(
            "/agents/{agent}/cycle/channels/set",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      form: Result<Form<SetForm>, FormRejection>| {
                    let seams = set_seams.clone();
                    async move {
                        let set = match form {
                            Ok(Form(f)) => {
                                let conversation =
                                    Some(f.conversation.as_str()).filter(|c| !c.is_empty());
                                ConversationSet::new(f.channel, conversation)
                                    .map(|_| (f.channel, conversation.map(str::to_owned)))
                            }
                            Err(_) => Err(NOT_THE_FORM.to_owned()),
                        };
                        set_one(store, &seams, headers, agent, set).await
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/cycle/channels/set-again",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: axum::body::Bytes| {
                    let seams = again_seams.clone();
                    async move { set_again(store, &seams, headers, agent, body.is_empty()).await }
                },
            ),
        )
}

#[derive(Template)]
#[template(path = "cycle_channels.html")]
struct ChannelsPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    what: &'static str,
    pending: bool,
    said: Vec<(u64, String)>,
    lede: Option<String>,
    /// **A form refused before any ask**: the lede is its reason.
    refused: bool,
    note: &'static str,
}

/// **admin's answer to one set, said** (the contract's section 8.19).
pub(crate) fn set_said(outcome: &VerbOutcome, conversation: Option<&str>) -> String {
    let answer = outcome.answer.as_ref();
    let value = conversation.unwrap_or(NO_CONVERSATION);
    if outcome.exit_code == Some(0) {
        return match answer.and_then(|a| a.get("at")).and_then(|a| a.as_str()) {
            Some("next_turn") => format!("kept {value}: it holds from the channel's next turn"),
            Some("next_load") => format!("kept {value}: it holds from the next load"),
            _ => format!("kept {value}"),
        };
    }
    let kind = answer.and_then(|a| a.get("kind")).and_then(|k| k.as_str());
    if kind == Some("invocation_in_flight") {
        format!(
            "not kept: {INSTALL_NOT_CONCLUDED} (admin's refusal, in its words: {})",
            in_its_words(outcome)
        )
    } else {
        format!(
            "not kept: admin's refusal, in its words: {}",
            in_its_words(outcome)
        )
    }
}

fn bad(why: impl Into<String>) -> Response {
    (StatusCode::BAD_REQUEST, why.into()).into_response()
}

/// **A form refused, drawn on the framed page** with the way back, 400,
/// no frame and no record (Spec 6.5, act d).
async fn refused_form(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: String,
    why: &str,
) -> Response {
    let session = match session_of(store, &seams.policy, headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let (admin, chrome) = match (
        store.is_admin(&session.person_id).await,
        super::Chrome::for_agent(store, &session.person_id, &agent).await,
    ) {
        (Ok(admin), Ok(chrome)) => (admin, chrome),
        (Err(e), _) | (_, Err(e)) => return fault(e),
    };
    let page = ChannelsPage {
        here: "agents",
        who: session.name,
        admin,
        chrome,
        agent_id: agent,
        what: FORM_REFUSED,
        pending: false,
        said: Vec::new(),
        lede: Some(why.to_owned()),
        refused: true,
        note: CHANNELS_NOTE,
    };
    match page.render() {
        Ok(html) => (
            StatusCode::BAD_REQUEST,
            [(header::CACHE_CONTROL, "no-store")],
            Html(html),
        )
            .into_response(),
        Err(e) => fault(e),
    }
}

/// **One set** (Spec 6.5, act d).
async fn set_one(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    set: Result<(u64, Option<String>), String>,
) -> Response {
    if !is_agent_id(&agent) {
        return bad("the agent asked for is not of its identity's shape");
    }
    let (channel, conversation) = match set {
        Ok(set) => set,
        Err(_) => return refused_form(&store, seams, &headers, agent, NOT_THE_FORM).await,
    };
    let a = match admitted(&store, seams, &headers, &agent, SET_ACTION).await {
        Ok(a) => a,
        Err(answer) => return answer,
    };
    match positions(&store, &a.id).await {
        Ok(p) if p.contains(&channel) => {}
        Ok(_) => return refused_form(&store, seams, &headers, agent, NOT_A_CHANNEL).await,
        Err(e) => return fault(e),
    }
    asked(
        store,
        seams,
        agent,
        a,
        vec![(channel, conversation)],
        "A channel's conversation set",
    )
    .await
}

/// **Every emptied channel set again** to its last kept conversation (the
/// operator's answers Q1 and Q2 of 2026-12-18).
async fn set_again(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    empty: bool,
) -> Response {
    if !is_agent_id(&agent) {
        return bad("the agent asked for is not of its identity's shape");
    }
    if !empty {
        return refused_form(&store, seams, &headers, agent, AGAIN_NOT_THE_FORM).await;
    }
    let a = match admitted(&store, seams, &headers, &agent, SET_AGAIN_ACTION).await {
        Ok(a) => a,
        Err(answer) => return answer,
    };
    let read = async {
        let positions = positions(&store, &a.id).await?;
        let kept = kept_by_channel(store.kept_conversations_at(&a.id).await?);
        let emptying = store.latest_emptying(&a.id).await?;
        Ok::<_, anyhow::Error>((positions, kept, emptying))
    };
    let (positions, kept, emptying) = match read.await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let Some((_, emptied_at)) = emptying else {
        return refused_form(&store, seams, &headers, agent, NOTHING_TO_SET_AGAIN).await;
    };
    let sets: Vec<(u64, Option<String>)> = positions
        .iter()
        .filter_map(|p| match kept.get(p) {
            Some((Some(c), at)) if *at < emptied_at => Some((*p, Some(c.clone()))),
            _ => None,
        })
        .collect();
    if sets.is_empty() {
        return refused_form(&store, seams, &headers, agent, NOTHING_TO_SET_AGAIN).await;
    }
    asked(store, seams, agent, a, sets, "The channels set again").await
}

/// **The sets asked one at a time**, under one admission, a refusal of one
/// not stopping the next, in a task the request cannot cut.
async fn asked(
    store: Store,
    seams: &Seams,
    agent: String,
    a: Admitted,
    sets: Vec<(u64, Option<String>)>,
    what: &'static str,
) -> Response {
    let Admitted {
        id,
        asker,
        name,
        admission,
    } = a;
    let person = asker.person_id.clone();
    let (listener, task_agent) = (seams.asker.clone(), id.clone());
    let task = tokio::spawn(async move {
        let mut admission = Some(admission);
        let mut said = Vec::new();
        for (channel, conversation) in sets {
            // **An ask whose task ended abnormally** takes the admission with
            // it: no later set is asked under a place no longer held.
            let Some(held) = admission.take() else {
                said.push((channel, NOT_ASKED_ENDED.to_owned()));
                continue;
            };
            let set = match ConversationSet::new(channel, conversation.as_deref()) {
                Ok(set) => set,
                Err(why) => {
                    admission = Some(held);
                    said.push((channel, format!("not asked: {why}")));
                    continue;
                }
            };
            let (back, enqueued) = listener
                .ask_under(held, &asker, &task_agent, Act::SetConversation(set))
                .await;
            admission = back;
            let line = match enqueued {
                Ok(enqueued) => match enqueued.answer().await {
                    Ok(outcome) => Ok(set_said(&outcome, conversation.as_deref())),
                    Err(refused) if unconfirmed(&refused) => {
                        Ok(format!("sent and not confirmed: {refused}"))
                    }
                    Err(refused) => Err(refused),
                },
                Err(refused) => Err(refused),
            };
            match line {
                Ok(line) => said.push((channel, line)),
                // **A refusal before anything was asked** answers the page
                // where it is the first: a grant or a server's refusal.
                Err(refused) if said.is_empty() => return Err(refused),
                Err(refused) => said.push((channel, format!("not asked: {refused}"))),
            }
        }
        Ok(said)
    });
    let (status, pending, said) = match tokio::time::timeout(seams.asker.silence(), task).await {
        Ok(Ok(Ok(said))) => (StatusCode::OK, false, said),
        Ok(Ok(Err(refused))) => {
            if let Some(answer) = refused_answer(&refused) {
                return answer;
            }
            (
                refusal_status(&refused),
                false,
                vec![(u64::MAX, format!("not asked: {refused}"))],
            )
        }
        Ok(Err(e)) => return fault(anyhow::anyhow!("the sets' task ended: {e}")),
        Err(_) => (StatusCode::ACCEPTED, true, Vec::new()),
    };
    let read = async {
        let admin = store.is_admin(&person).await?;
        let chrome = super::Chrome::for_agent(&store, &person, &agent).await?;
        Ok::<_, anyhow::Error>((admin, chrome))
    };
    let (admin, chrome) = match read.await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let (lede, said) = match said.first() {
        Some((u64::MAX, line)) => (Some(line.clone()), Vec::new()),
        _ => (None, said),
    };
    let page = ChannelsPage {
        here: "agents",
        who: name,
        admin,
        chrome,
        agent_id: agent,
        what,
        pending,
        said,
        lede,
        refused: false,
        note: CHANNELS_NOTE,
    };
    match page.render() {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}
