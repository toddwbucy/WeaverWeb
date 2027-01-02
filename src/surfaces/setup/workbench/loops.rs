//! conforms: web-the-workbenchs-loop-step-installs-the-text-it-showed
//!
//! **Loop is picked from a list and read before it is installed** (Spec
//! 6.6, 7.4): the library's loops, the version saved last where it is none
//! of theirs, and "Paste my own". The text read stands on the page beside
//! the one button that installs it, since an install is a person's click
//! alone (Spec 2.17). The press names the text by its digest: a library
//! loop's is saved as the agent's next version, unless the head holds it
//! already, and a saved version is installed as it stands, each by the
//! older pages' own steps with their own records.

use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

use super::Go;
use crate::loop_library::{self, LOOPS};
use crate::schema_file::fixed::ROUTES;
use crate::store::loop_text::Saved;
use crate::store::{AgentId, Store};
use crate::surfaces::cycle_loop::{first_and_save, landed_answer, ready};
use crate::surfaces::reading::Seams as Reading;

/// The step's button over a text read, and over a text still to be read.
pub(super) const INSTALL: &str = "Install this loop";
pub(super) const SHOW: &str = "Show this text";
/// The cap a loop is installed at unless the person changes it.
const CAP: u64 = 8;
/// The list's entry for a text of the person's own.
const PASTE: &str = "paste";
/// The list's entry for the version saved last.
const SAVED: &str = "saved";
/// The answer to a post that is not the step's form.
const NOT_THE_FORM: &str = "Pick a loop from the list first.";
/// The answer where what is picked is not what the page showed.
#[cfg(feature = "enrollment")]
const MOVED: &str =
    "The loop changed since this page was drawn. Load the page again and read its text.";

/// The answer where the appliance's own never came, and past the wait.
#[cfg(feature = "enrollment")]
const NOT_CONFIRMED: &str = "The loop was sent, and whether the appliance kept it is not known. Load this page again: where this step still stands, press Install this loop again";
#[cfg(feature = "enrollment")]
const PAST_THE_WAIT: &str = "The appliance has not answered yet. Load this page again in a minute: the next step opens once it has.";

/// **The Loop step as it draws.**
pub(super) struct LoopStage {
    pub(super) entries: Vec<Entry>,
    /// The text to read, or none where one is to be pasted.
    pub(super) read: Option<ToRead>,
    /// The head's number as read, 0 where none is saved.
    pub(super) head: i32,
    pub(super) cap: u64,
}

pub(super) struct Entry {
    pub(super) key: &'static str,
    pub(super) name: String,
    pub(super) said: String,
    pub(super) here: bool,
}

pub(super) struct ToRead {
    /// What the press names: a library loop's key, or the version saved.
    pub(super) names: String,
    pub(super) name: String,
    pub(super) text: String,
    pub(super) sha256: String,
    pub(super) lines: usize,
    pub(super) unshown: Option<String>,
    /// The schema it needs laid that is not, by its name.
    pub(super) needs: Option<&'static str>,
}

/// **The name the agent's talk is routed to** (Spec 6.6), once its state
/// stands installed: the one loop its routes lead to. None before that,
/// when the route is still to be written, and where its routes lead to more
/// than one. **The routes are the ones its last install of them sent**, of
/// the state or of the tables alone, since one
/// changed after it reaches the agent by the next install alone. Where no
/// record names them, as of an install from before migration `0078`, they
/// are the live rows.
async fn routed(store: &Store, agent: &AgentId) -> anyhow::Result<Option<String>> {
    let Some(laid) = store.schema_laid(agent).await? else {
        return Ok(None);
    };
    if !store.state_stands(agent, &laid.version_id).await? {
        return Ok(None);
    }
    let mut routes = store.routes_installed(agent).await?;
    if routes.is_empty() {
        let live = store.state_rows(agent, ROUTES).await?;
        routes = live.into_iter().filter_map(|row| row.value).collect();
    }
    let mut names: std::collections::BTreeSet<String> = routes
        .iter()
        .filter_map(|route| {
            let route: serde_json::Value = serde_json::from_str(route).ok()?;
            route.get("loop")?.as_str().map(str::to_owned)
        })
        .collect();
    Ok(names.pop_first().filter(|_| names.is_empty()))
}

/// **The loop the agent's talk goes through**: its name, digest and cap, the
/// one laid last under the name its route leads to, or the one laid last
/// before a route stands.
pub(super) async fn talks(
    store: &Store,
    agent: &AgentId,
) -> anyhow::Result<Option<(String, String, i32)>> {
    let routed = routed(store, agent).await?;
    store.loop_installed(agent, routed.as_deref()).await
}

/// **The loop the talk goes through, as the strip says it**: its name and
/// cap. None where none landed, or its gate is not enrolled.
pub(super) async fn installed(store: &Store, agent: &AgentId) -> anyhow::Result<Option<String>> {
    let live = store
        .agent(agent)
        .await?
        .is_some_and(|row| row.gate.state == crate::link::register::CredentialState::Live);
    let Some((_, sha256, cap)) = talks(store, agent).await?.filter(|_| live) else {
        return Ok(None);
    };
    let name = loop_library::of_digest(&sha256).map_or("my own", |l| l.name);
    Ok(Some(format!("{name}, cap {cap}")))
}

/// **The step read**: `picked` is the entry the address names; with none,
/// the version saved last, or the loop made for the schema laid, or the
/// library's first.
pub(super) async fn stage(
    store: &Store,
    reading: Option<&Reading>,
    person: &str,
    agent: &AgentId,
    laid: Option<&str>,
    picked: Option<&str>,
) -> anyhow::Result<(LoopStage, Go)> {
    let head = store.loop_head(agent).await?;
    let own = head
        .as_ref()
        .filter(|h| LOOPS.iter().all(|l| l.sha256 != h.sha256));
    // The head's own entry where the library holds its text.
    let first = head
        .as_ref()
        .and_then(|h| loop_library::of_digest(&h.sha256))
        .or_else(|| {
            LOOPS
                .iter()
                .find(|l| l.schema.is_some() && l.schema == laid)
        })
        .unwrap_or(&LOOPS[0]);
    let key = match picked {
        Some(PASTE) => PASTE,
        Some(SAVED) if own.is_some() => SAVED,
        Some(key) if loop_library::named(key).is_some() => {
            loop_library::named(key).map_or(PASTE, |l| l.key)
        }
        _ if own.is_some() => SAVED,
        _ => first.key,
    };
    let mut entries: Vec<Entry> = LOOPS
        .iter()
        .map(|l| Entry {
            key: l.key,
            name: l.name.to_owned(),
            said: l.said.to_owned(),
            here: l.key == key,
        })
        .collect();
    if let Some(own) = own {
        entries.push(Entry {
            key: SAVED,
            name: format!("Saved version {}", own.version),
            said: "The text saved last for this agent.".to_owned(),
            here: key == SAVED,
        });
    }
    entries.push(Entry {
        key: PASTE,
        name: "Paste my own".to_owned(),
        said: "A loop's whole text, saved and shown back before it is installed.".to_owned(),
        here: key == PASTE,
    });
    let to_read = |names: String, name: String, text: String, sha256: String, needs| ToRead {
        lines: text.lines().count(),
        unshown: crate::surfaces::unshown::unshown(&text),
        names,
        name,
        text,
        sha256,
        needs,
    };
    let read = match (key, own) {
        (SAVED, Some(own)) => Some(to_read(
            own.loop_id.clone(),
            format!("Saved version {}", own.version),
            own.text.clone(),
            own.sha256.clone(),
            None,
        )),
        _ => loop_library::named(key).map(|l| {
            to_read(
                l.key.to_owned(),
                l.name.to_owned(),
                l.text.to_owned(),
                l.sha256.to_owned(),
                l.schema
                    .filter(|needed| laid != Some(*needed))
                    .map(|needed| super::state::choice_name(needed).unwrap_or(needed)),
            )
        }),
    };
    let words = if read.is_some() { INSTALL } else { SHOW };
    let held = match (reading, store.agent(agent).await?) {
        (None, _) => Some("This build of Weaver Web asks agents nothing.".to_owned()),
        (_, None) => Some("The agent's row could not be read.".to_owned()),
        (Some(_), Some(_)) if read.is_none() => None,
        (Some(seams), Some(row)) => {
            let (install, _) = crate::surfaces::cycle_loops::views(
                &store.verbs_on(person, agent).await?,
                true,
                seams.asker.takes_loops(agent),
                &crate::surfaces::reading::live_ceiling(&row),
            );
            (!install.offered)
                .then(|| install.reason.to_owned())
                .or_else(|| {
                    read.as_ref().and_then(|r| r.needs).map(|needed| {
                        format!("This loop needs the schema {needed}, which is not laid.")
                    })
                })
        }
    };
    let go = match held {
        Some(why) => Go::Held { words, why },
        None => Go::Submit(words),
    };
    Ok((
        LoopStage {
            entries,
            read,
            head: head.map_or(0, |h| h.version),
            cap: match key {
                SAVED | PASTE => CAP,
                key => loop_library::named(key).map_or(CAP, |l| l.cap),
            },
        },
        go,
    ))
}

/// One field of the step's form, named once.
fn one<'a>(fields: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let mut all = fields.iter().filter(|(n, _)| n == name).map(|(_, v)| v);
    all.next()
        .filter(|_| all.next().is_none())
        .map(String::as_str)
}

/// **A text saved as the agent's next version** over the head `read`, by
/// the loop editor's own save (Spec 6.5): its identity.
async fn save(
    store: &Store,
    seams: &Reading,
    headers: &HeaderMap,
    agent: &AgentId,
    text: &str,
    read: &str,
) -> Result<String, Response> {
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("text", text)
        .append_pair("version", read)
        .finish();
    let ready = ready(store, seams, headers, agent.as_str(), body.as_bytes()).await?;
    let (store, agent) = (store.clone(), agent.clone());
    crate::surfaces::admin::step_four_with(&seams.policy, async move {
        let (first, landed) = first_and_save(&store, &ready).await?;
        match landed {
            Ok(Saved::Done { .. }) => Ok(ready.loop_id),
            other => Err(landed_answer(&store, agent.as_str(), &first, other).await),
        }
    })
    .await
}

/// **The press**: `None` where the step is done; where the text pasted is
/// saved, the way back to this step, which draws it to be read; else the
/// refusal at its status.
pub(super) async fn press(
    store: &Store,
    seams: &Reading,
    headers: &HeaderMap,
    setup_id: &str,
    agent: &AgentId,
    fields: &[(String, String)],
) -> Option<Response> {
    if let Some(text) = one(fields, "text") {
        let Some(read) = one(fields, "head") else {
            return Some((StatusCode::BAD_REQUEST, NOT_THE_FORM).into_response());
        };
        return Some(match save(store, seams, headers, agent, text, read).await {
            Ok(_) => {
                let to = format!("{}/{setup_id}?step=loop", super::MAKE);
                (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response()
            }
            Err(answer) => answer,
        });
    }
    let (Some(names), Some(sha256), Some(read), Some(cap)) = (
        one(fields, "loop"),
        one(fields, "sha256"),
        one(fields, "head"),
        one(fields, "cap"),
    ) else {
        return Some((StatusCode::BAD_REQUEST, NOT_THE_FORM).into_response());
    };
    let Some(cap) = cap
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|cap| crate::link::admin_service::MAX_DECODES.contains(cap))
    else {
        return Some(
            (
                StatusCode::BAD_REQUEST,
                "The cap is a whole number from 1 to 63.",
            )
                .into_response(),
        );
    };
    let press = Press {
        names,
        sha256,
        read,
        cap,
    };
    install(store, seams, headers, agent, press).await
}

/// **What a press names**: the loop, the digest of the text read, the head
/// as read and the cap.
#[cfg_attr(not(feature = "enrollment"), allow(dead_code))]
struct Press<'a> {
    names: &'a str,
    sha256: &'a str,
    read: &'a str,
    cap: u64,
}

/// **The version a press installs** (Spec 6.6): a library loop's text saved
/// first, unless the head holds it already; a version saved as it is named.
#[cfg(feature = "enrollment")]
async fn version_of(
    store: &Store,
    seams: &Reading,
    headers: &HeaderMap,
    agent: &AgentId,
    press: &Press<'_>,
) -> Result<String, Response> {
    match loop_library::named(press.names) {
        // **The text read is the text installed**: a page drawn by another
        // version of this server showed another digest.
        Some(l) if l.sha256 != press.sha256 => Err((StatusCode::CONFLICT, MOVED).into_response()),
        Some(l) => match store.loop_head(agent).await {
            Ok(Some(head)) if head.sha256 == l.sha256 => Ok(head.loop_id),
            Ok(_) => save(store, seams, headers, agent, l.text, press.read).await,
            Err(e) => Err(crate::surfaces::reading::fault(e)),
        },
        None if crate::surfaces::cycle_loops::is_loop_id(press.names) => Ok(press.names.to_owned()),
        None => Err((StatusCode::BAD_REQUEST, NOT_THE_FORM).into_response()),
    }
}

/// **The version installed at `cap`, gate-con enrolled after it** (Spec 7.4,
/// 8.2), under the name the agent's route leads to ([`routed`]), or before
/// one stands the library's name for a text of the library's and `default`
/// for any other, in the loops' own order: the admission and the
/// grant before anything is saved or read, so a press shed or not granted
/// leaves no version, and the ask in a task the request cannot cut.
#[cfg(feature = "enrollment")]
async fn install(
    store: &Store,
    seams: &Reading,
    headers: &HeaderMap,
    agent: &AgentId,
    press: Press<'_>,
) -> Option<Response> {
    use crate::link::gate_enrollment::{Console, Gate, Installed, Step};
    use crate::link::listener::LoopInstall;
    use crate::surfaces::ask::{
        admitted, asked_already, carried, in_its_words, refused_answer, unconfirmed,
    };
    use crate::surfaces::cycle_loops::{
        INSTALL_ACTION, INSTALL_NOT_GRANTED, NO_SUCH_VERSION, gate_said,
    };
    use crate::surfaces::reading::{fault, refusal_status};
    let a = match admitted(store, seams, headers, agent.as_str(), INSTALL_ACTION).await {
        Ok(a) => a,
        Err(answer) => return Some(answer),
    };
    let line = "install-loop";
    match carried(
        store,
        &a.asker,
        &a.id,
        line,
        INSTALL_ACTION,
        INSTALL_NOT_GRANTED,
    )
    .await
    {
        Ok(None) => {}
        Ok(Some(why)) => return Some((StatusCode::FORBIDDEN, why).into_response()),
        Err(answer) => return Some(answer),
    }
    let loop_id = match version_of(store, seams, headers, agent, &press).await {
        Ok(loop_id) => loop_id,
        Err(answer) => return Some(answer),
    };
    let version = match store.loop_version(&a.id, &loop_id).await {
        Ok(Some(version)) if version.sha256 == press.sha256 => version,
        Ok(Some(_)) => return Some((StatusCode::CONFLICT, MOVED).into_response()),
        Ok(None) => return Some((StatusCode::NOT_FOUND, NO_SUCH_VERSION).into_response()),
        Err(e) => return Some(fault(e)),
    };
    // **Once a route stands the loop is laid where it leads**, so the loop
    // installed is the one that answers.
    let laid_as = match routed(store, &a.id).await {
        Ok(Some(name)) => name,
        Ok(None) => loop_library::of_digest(&version.sha256)
            .map_or(crate::link::admin_service::DEFAULT_LOOP, |l| l.laid_as)
            .to_owned(),
        Err(e) => return Some(fault(e)),
    };
    let install = LoopInstall::new(&version.loop_id, &version.sha256, version.text.into_bytes())
        .and_then(|i| i.named(&laid_as, Some(press.cap)));
    let install = match install {
        Ok(install) => install,
        Err(why) => {
            return Some(fault(anyhow::anyhow!(
                "a saved version is not installable: {why}"
            )));
        }
    };
    let (listener, task_store, authority, cfg) = (
        seams.asker.clone(),
        store.clone(),
        seams.authority.clone(),
        seams.cfg.clone(),
    );
    let task = tokio::spawn(async move {
        Console {
            listener: &listener,
            store: &task_store,
            authority: &authority,
            cfg: &cfg,
        }
        .install_loop_admitted(a.admission, &a.asker, &a.id, install)
        .await
    });
    let refused = match tokio::time::timeout(seams.asker.silence(), task).await {
        Ok(Ok(Ok(Installed { outcome, .. }))) if outcome.exit_code != Some(0) => (
            StatusCode::CONFLICT,
            format!(
                "The appliance did not take this loop. Put right what it names, then press Install this loop again. The appliance's words: {}.",
                in_its_words(&outcome)
            ),
        ),
        Ok(Ok(Ok(Installed { gate, .. }))) => match gate {
            Gate::Enrolled { .. }
            | Gate::AlreadyEnrolled(crate::link::register::CredentialState::Live) => return None,
            // A stop's own sentence says what became of the loop.
            other => (
                StatusCode::CONFLICT,
                match other {
                    // What the gate reads is not known at these three.
                    Gate::Stopped {
                        step: Step::Row | Step::Moved | Step::WriteUnknown,
                        ..
                    } => format!(
                        "It is not known whether the line that carries the talk is open. {}",
                        gate_said(&other)
                    ),
                    Gate::Stopped { .. } => format!(
                        "The line that carries the talk is not open. {}",
                        gate_said(&other)
                    ),
                    _ => format!(
                        "The loop is installed, and the line that carries the talk is not open. {}",
                        gate_said(&other)
                    ),
                },
            ),
        },
        Ok(Ok(Err(refused))) if unconfirmed(&refused) => (
            StatusCode::BAD_GATEWAY,
            format!("{NOT_CONFIRMED} ({refused})."),
        ),
        Ok(Ok(Err(refused))) => {
            if let Some(answer) = refused_answer(&refused) {
                return Some(answer);
            }
            (
                refusal_status(&refused),
                asked_already(&refused).unwrap_or_else(|| {
                    format!("Not installed: {refused}. Press Install this loop again.")
                }),
            )
        }
        Ok(Err(e)) => return Some(fault(anyhow::anyhow!("the install's task ended: {e}"))),
        Err(_) => (StatusCode::GATEWAY_TIMEOUT, PAST_THE_WAIT.to_owned()),
    };
    Some(refused.into_response())
}

/// A connector's build enrolls nothing and installs nothing.
#[cfg(not(feature = "enrollment"))]
async fn install(
    _store: &Store,
    _seams: &Reading,
    _headers: &HeaderMap,
    _agent: &AgentId,
    _press: Press<'_>,
) -> Option<Response> {
    Some((StatusCode::NOT_FOUND, "no install here").into_response())
}
