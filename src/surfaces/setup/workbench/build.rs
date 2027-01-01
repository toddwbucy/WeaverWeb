//! conforms: web-a-build-runs-its-parts-in-order-and-stops-at-the-first-failure
//!
//! **Build it** (Spec 6.6, on the operator's answer of 2026-12-28): one
//! press for the copy and the model's check. The press starts a task the
//! request cannot cut, which runs Confirm, waits for the appliance to make
//! the agent, and asks the check, each by the older page's own handler with
//! the person's session, so each keeps its own checks and its own record.
//! It stops at its first failure and never tries it again (Spec 2.14). What
//! a build is doing is held in this server's memory alone: a restart ends
//! it, and the rows then say what is done.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use chrono::{DateTime, Utc};

use super::super::Seams;
use super::super::confirm;
use crate::link::register::CredentialState;
use crate::store::setup::Setup;
use crate::store::transfer::Transfer;
use crate::store::{AgentId, Store};

/// **How long a build waits for the appliance to make the agent.**
pub(crate) const MADE_WAIT: Duration = Duration::from_secs(3600);
/// How often a build reads what it waits for; a test's reads sooner.
const LOOK: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 2000 });
/// How long a build waits for the tuple once the copy is done.
const TUPLE_WAIT: Duration = Duration::from_secs(60);
/// The most of a handler's refusal a step keeps, in bytes.
const WORDS_MOST: usize = 4096;

/// **One part of a build**, in the order they run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Part {
    Copy,
    Made,
    Check,
    /// Load's two (Spec 6.6), whose task holds the same place.
    Validate,
    Load,
}

/// **Where a build stands**: the part it is in and, once it stopped, why
/// and when, since a row written later says more than these words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Standing {
    pub(crate) part: Part,
    pub(crate) failed: Option<(String, DateTime<Utc>)>,
    /// **What the agent's own parts wrote of a failure**, for a person who
    /// holds a grant on it alone (Spec 2.13): the setup's pages are an
    /// admin's, who reads nothing of an agent's trace without one.
    pub(crate) wrote: String,
    /// The load was refused since the agent runs, which an unload ends.
    pub(crate) runs: bool,
}

/// **The builds, by setup**, in the server's memory alone.
pub struct Builds {
    held: Mutex<HashMap<String, Standing>>,
    /// [`MADE_WAIT`], which a test shortens.
    made_wait: Mutex<Duration>,
}

impl Builds {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            held: Mutex::new(HashMap::new()),
            made_wait: Mutex::new(MADE_WAIT),
        })
    }

    #[cfg(all(test, feature = "passkeys"))]
    pub(crate) fn wait_for_the_agent(&self, most: Duration) {
        *self.made_wait.lock().unwrap() = most;
    }

    /// A test's restart: the setup's build remembered no more.
    #[cfg(all(test, feature = "passkeys"))]
    pub(crate) fn forget(&self, setup_id: &str) {
        self.held.lock().unwrap().remove(setup_id);
    }

    /// **A failure that no longer says anything**: the agent it stopped
    /// before was loaded since, so a later unload does not bring it back.
    pub(super) fn settled(&self, setup_id: &str) {
        let mut held = self.held.lock().unwrap();
        if held.get(setup_id).is_some_and(|s| s.failed.is_some()) {
            held.remove(setup_id);
        }
    }

    /// The load refused since the agent ran, with its time.
    pub(super) fn ran_already(&self, setup_id: &str) -> Option<(String, DateTime<Utc>)> {
        self.standing(setup_id).filter(|s| s.runs)?.failed
    }

    /// Where the setup's build stands, where one runs or stopped.
    pub(crate) fn standing(&self, setup_id: &str) -> Option<Standing> {
        self.held.lock().unwrap().get(setup_id).cloned()
    }

    /// **The setup's place taken**, or `None` where a build of it runs. A
    /// build that stopped gives its place to the next press.
    pub(super) fn start(self: &Arc<Self>, setup_id: &str, part: Part) -> Option<Place> {
        let mut held = self.held.lock().unwrap();
        if held.get(setup_id).is_some_and(|s| s.failed.is_none()) {
            return None;
        }
        let standing = Standing {
            part,
            failed: None,
            wrote: String::new(),
            runs: false,
        };
        held.insert(setup_id.to_owned(), standing);
        Some(Place {
            builds: self.clone(),
            setup_id: setup_id.to_owned(),
            stopped: false,
        })
    }
}

/// **A running build's place**: moved from part to part, left with its
/// failure where it stopped, and given up on every other end.
pub(super) struct Place {
    builds: Arc<Builds>,
    setup_id: String,
    stopped: bool,
}

impl Place {
    pub(super) fn at(&self, part: Part) {
        if let Some(s) = self.builds.held.lock().unwrap().get_mut(&self.setup_id) {
            s.part = part;
        }
    }

    /// What the agent's own parts wrote, kept beside the failure that follows.
    pub(super) fn wrote(&self, words: String) {
        if let Some(s) = self.builds.held.lock().unwrap().get_mut(&self.setup_id) {
            s.wrote = words;
        }
    }

    /// The load is refused since the agent runs: the step offers the unload.
    pub(super) fn runs_already(&self) {
        if let Some(s) = self.builds.held.lock().unwrap().get_mut(&self.setup_id) {
            s.runs = true;
        }
    }

    pub(super) fn stop(mut self, why: String) {
        if let Some(s) = self.builds.held.lock().unwrap().get_mut(&self.setup_id) {
            s.failed = Some((why, Utc::now()));
        }
        self.stopped = true;
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if !self.stopped {
            self.builds.held.lock().unwrap().remove(&self.setup_id);
        }
    }
}

/// **A copy that stopped, with what to do next** (Spec 6.6).
pub(super) fn copy_stopped(why: &str) -> String {
    let why = why.trim_end_matches('.');
    format!("{why}. Press Build it again once that is put right.")
}

/// **Why a copy failed** (Spec 6.6): the first file that failed with the
/// reason its row keeps, since the copy's own reason names the file alone;
/// the copy's reason where no file has one.
pub(super) fn copy_failed(t: &Transfer) -> String {
    let file = t.files.iter().find_map(|f| {
        let name = f.path.rsplit('/').next().unwrap_or(&f.path);
        f.reason.as_ref().map(|why| format!("{name}: {why}"))
    });
    let why = file
        .or_else(|| t.reason.clone())
        .unwrap_or_else(|| format!("The copy {}", t.state));
    copy_stopped(&why)
}

/// The answer to a press while the setup's build runs.
const RUNS: &str = "This agent's build runs already: each part is drawn here as it ends.";

/// **A build begun** for a paired setup: its task spawned, or why not.
pub(super) fn begin(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup: &Setup,
    version: i64,
) -> Result<(), &'static str> {
    let part = if setup.state == "open" {
        Part::Copy
    } else {
        Part::Made
    };
    let Some(place) = seams.builds.start(&setup.setup_id, part) else {
        return Err(RUNS);
    };
    let (seams, setup_id) = (seams.clone(), setup.setup_id.clone());
    tokio::spawn(async move {
        match run(&store, &seams, &headers, &setup_id, version, &place).await {
            Ok(()) => drop(place),
            Err(why) => place.stop(why),
        }
    });
    Ok(())
}

/// A store's failure, said on the step and logged whole.
fn unread(setup_id: &str) -> impl Fn(anyhow::Error) -> String + '_ {
    move |e| {
        tracing::error!("setup {setup_id}: its build could not read the store: {e:#}");
        "Weaver Web could not read its own store. Look at its log, then press the button again."
            .to_owned()
    }
}

/// The parts, in order; the first failure ends them, in its words.
async fn run(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    setup_id: &str,
    version: i64,
    place: &Place,
) -> Result<(), String> {
    let setup = read(store, setup_id).await?;
    if setup.state == "open" {
        copy(store, seams, headers, setup_id, version).await?;
    }
    let setup = read(store, setup_id).await?;
    let agent = setup
        .paired
        .as_ref()
        .and_then(|(agent, _)| agent.parse::<AgentId>().ok())
        .ok_or("The setup names no paired agent: pair the appliance again.")?;
    place.at(Part::Made);
    made(store, seams, &agent, setup_id).await?;
    place.at(Part::Check);
    check(store, seams, headers, setup_id).await
}

async fn read(store: &Store, setup_id: &str) -> Result<Setup, String> {
    store
        .setup(setup_id)
        .await
        .map_err(unread(setup_id))?
        .ok_or_else(|| "The setup is gone.".to_owned())
}

/// **The copy and the tuple**, by Confirm's own handler, then its end.
async fn copy(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    setup_id: &str,
    version: i64,
) -> Result<(), String> {
    let fields = vec![("version".to_owned(), version.to_string())];
    asked(confirm::confirm(store.clone(), seams, headers.clone(), setup_id, fields).await).await?;
    let mut done_at = None;
    loop {
        // The copy is read before the setup, so a tuple written between the
        // two reads is seen by the second.
        let transfer = store
            .transfer_of(setup_id)
            .await
            .map_err(unread(setup_id))?;
        if read(store, setup_id).await?.state != "open" {
            return Ok(());
        }
        match transfer {
            Some(t) if t.state == "running" => {}
            Some(t) if t.state == "done" => {
                if let Some(why) = t.tuple_refused {
                    return Err(copy_stopped(&why));
                }
                if done_at
                    .get_or_insert_with(tokio::time::Instant::now)
                    .elapsed()
                    > TUPLE_WAIT
                {
                    return Err(
                        "The copy ended and its result was not kept: press Build it again."
                            .to_owned(),
                    );
                }
            }
            Some(t) => return Err(copy_failed(&t)),
            None => return Err("The copy was not begun: press Build it again.".to_owned()),
        }
        tokio::time::sleep(LOOK).await;
    }
}

/// **The appliance makes the agent** (Spec 6.6): read from the connection's
/// ceiling, which carries `check-model` once the service holds the agent.
/// The empty ceiling is read again every 30 seconds while this waits. What
/// no wait can bring ends it at once: a hello that states no check, from a
/// service that did not answer or is older than it, and a registration that
/// ended.
async fn made(store: &Store, seams: &Seams, agent: &AgentId, setup_id: &str) -> Result<(), String> {
    let _soon = seams.checks.look_soon(agent);
    let most = *seams.builds.made_wait.lock().unwrap();
    let until = tokio::time::Instant::now() + most;
    while seams.checks.carries(agent) != Some(true) {
        if seams.checks.takes(agent) == Some(false) {
            return Err("The appliance does not say that it can check a model. Its service does not answer admin-con, or is older than the check. Start or update that service and restart admin-con, then press the button again.".to_owned());
        }
        let row = store.agent(agent).await.map_err(unread(setup_id))?;
        if row.is_none_or(|row| row.admin.state != CredentialState::Live) {
            return Err("This agent's registration was ended, so its appliance can no longer connect. Make another agent.".to_owned());
        }
        if tokio::time::Instant::now() >= until {
            return Err(match seams.checks.takes(agent) {
                None => "The appliance is not connected to Weaver Web. Look at its console, then press the button again.",
                Some(_) => "The appliance has not made the agent. Look at its console for what stopped it, then press the button again.",
            }
            .to_owned());
        }
        tokio::time::sleep(LOOK).await;
    }
    Ok(())
}

/// **The model's check**, by its own handler, then its outcome. One that
/// runs already is waited for and not asked twice.
async fn check(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    setup_id: &str,
) -> Result<(), String> {
    let tuple = store
        .deployment_tuple(setup_id)
        .await
        .map_err(unread(setup_id))?
        .ok_or("The setup holds no result of its copy: press Build it again.")?
        .tuple_id;
    if seams.checking.running(&tuple).is_none() {
        asked(confirm::check(store.clone(), seams, headers.clone(), setup_id).await).await?;
    }
    while seams.checking.running(&tuple).is_some() {
        tokio::time::sleep(LOOK).await;
    }
    if store.check_unkept(&tuple) {
        return Err(crate::store::model_check::NOT_KEPT.to_owned());
    }
    match store
        .latest_model_check(&tuple)
        .await
        .map_err(unread(setup_id))?
    {
        Some(check) if check.passed() => Ok(()),
        Some(check) => Err(confirm::check_said(&check)),
        None => Err(crate::store::model_check::NOT_KEPT.to_owned()),
    }
}

/// **A handler's answer**: a redirect is a success, and anything else its
/// refusal, in its words.
async fn asked(answer: Response) -> Result<(), String> {
    let status = answer.status();
    if status.is_redirection() {
        return Ok(());
    }
    if status == StatusCode::UNAUTHORIZED {
        return Err(
            "Your session ended while the build ran. Sign in, then press the button again."
                .to_owned(),
        );
    }
    let words = axum::body::to_bytes(answer.into_body(), WORDS_MOST)
        .await
        .ok()
        .and_then(|b| String::from_utf8(b.to_vec()).ok())
        .filter(|w| !w.is_empty() && !w.starts_with('<'));
    Err(words.unwrap_or_else(|| format!("It was refused with the status {status}.")))
}
