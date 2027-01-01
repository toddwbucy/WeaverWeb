//! conforms: web-the-packs-are-looked-after-behind-the-catch
//!
//! **The server's own work at the packs** (Spec 7.13): one task for every
//! agent, one pack at a time, at the start and every ten minutes. It marks the
//! save point of each agent's next pack ahead and begins that pack
//! ([`crate::pack_ahead`]), goes on with a pack that is being made, takes off
//! the marks of packs that are gone, removes a pack's loose files seven days
//! after its seal, and reads one whole pack an hour against its SHA-256.
//!
//! The catch never waits for it, and it stops when the server stops. A fault
//! at one pack is a line of the log, and the others are looked at.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use futures::future::BoxFuture;
use tokio::sync::watch;

use crate::alerting::Alerts;
use crate::pack_ahead::{self, Ahead};
use crate::packing::{self, Found, Freed, Keeper, Kept, LOOSE_STAY, Made, Pace};
use crate::store::pack::{PackRow, PackState};
use crate::store::{AgentId, Store};

/// How long between two turns, and between two readings of a whole pack.
const EVERY: Duration = Duration::from_secs(600);
const CHECK_EVERY: TimeDelta = TimeDelta::hours(1);

/// **How long a pack waits for its agent's admin** before it ends as not made
/// and its runs are free again. It is counted from the first ask that this
/// server made in vain, so a server that was off itself blames nobody.
const AWAY_FOR: TimeDelta = TimeDelta::days(1);

const AWAY: &str =
    "the agent's admin did not say for a day that it keeps the save point that it was to end at";

/// What the job works on.
pub struct Job {
    pub store: Store,
    pub dir: PathBuf,
    pub keeper: Box<dyn Keeper>,
    pub alerts: Alerts,
    pub stopping: watch::Receiver<bool>,
    /// The packs whose mark was asked for in vain, and since when.
    pub silent: Mutex<HashMap<String, DateTime<Utc>>>,
    /// The agents that were asked in vain for their list, and when.
    pub vain: Mutex<HashMap<String, DateTime<Utc>>>,
    /// The packs whose loose files could not be removed, and when that was
    /// tried last.
    pub stuck: Mutex<HashMap<String, DateTime<Utc>>>,
}

/// The agent's admin, whose silence is an answer once it lasted a day.
struct WaitedFor<'a> {
    keeper: &'a dyn Keeper,
    silent: &'a Mutex<HashMap<String, DateTime<Utc>>>,
    now: DateTime<Utc>,
}

impl Keeper for WaitedFor<'_> {
    fn keep<'a>(
        &'a self,
        agent: &'a AgentId,
        digest: &'a str,
        pack_id: &'a str,
    ) -> BoxFuture<'a, Kept> {
        Box::pin(async move {
            let said = self.keeper.keep(agent, digest, pack_id).await;
            let mut silent = self.silent.lock().unwrap();
            if said != Kept::Away {
                silent.remove(pack_id);
                return said;
            }
            let since = *silent.entry(pack_id.to_owned()).or_insert(self.now);
            if self.now - since < AWAY_FOR {
                return said;
            }
            // The day stays over until the pack has ended, since another hand at
            // the agent's packs may keep this answer from being written.
            Kept::Refused(AWAY.to_owned())
        })
    }

    fn let_go<'a>(
        &'a self,
        agent: &'a AgentId,
        digest: &'a str,
        pack_id: &'a str,
    ) -> BoxFuture<'a, bool> {
        self.keeper.let_go(agent, digest, pack_id)
    }
}

/// A time that is still to come is of a clock that was set back, and holds
/// nothing up.
fn within_the_hour(at: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    at <= now && now - at < CHECK_EVERY
}

impl Job {
    /// **The server's task**, until the server stops.
    pub async fn run(self) {
        let mut stopping = self.stopping.clone();
        loop {
            self.turn(Utc::now(), packing::PACE).await;
            let stop = stopping.wait_for(|stop| *stop);
            if tokio::time::timeout(EVERY, stop).await.is_ok() {
                return;
            }
        }
    }

    /// **One turn**, as at `now`.
    pub(crate) async fn turn(&self, now: DateTime<Utc>, pace: Pace) {
        let began = std::time::Instant::now();
        self.ahead(now).await;
        let rows = match self.store.packs_to_do().await {
            Ok(rows) => rows,
            Err(e) => return tracing::error!("the packs could not be read: {e:#}"),
        };
        let read = |row: &PackRow| row.checked_at.max(row.sealed_at);
        // A time that is still to come hides no reading that was.
        let reads = rows.iter().filter_map(|row| row.checked_at);
        let last_read = reads.filter(|at| *at <= now).max();
        let due = !last_read.is_some_and(|at| within_the_hour(at, now));
        let next = rows
            .iter()
            .filter(|row| due && row.sealed_at.is_some_and(|at| now - at >= CHECK_EVERY))
            .filter(|row| matches!(row.state, PackState::Sealed | PackState::Missing))
            .min_by_key(|row| read(row))
            .map(|row| row.pack_id.clone());
        // An agent that lets go of nothing now is asked once a turn.
        let mut keeps_on = HashSet::new();
        for row in &rows {
            if *self.stopping.borrow() {
                return;
            }
            if matches!(row.state, PackState::NotMade | PackState::Deleted) {
                if !keeps_on.contains(&row.agent_id) && !self.unmarks(row).await {
                    keeps_on.insert(row.agent_id.clone());
                }
                continue;
            }
            let whole = next.as_ref() == Some(&row.pack_id);
            if let Err(e) = self.at(row, (now, began), whole, pace).await {
                let (agent, pack) = (&row.agent_id, &row.pack_id);
                tracing::error!("{agent}: the work at pack {} ({pack}): {e:#}", row.count);
            }
        }
    }

    /// **What each agent's next pack is to be**, before the packs themselves, so
    /// one that begins here is gone on with in the same turn. A fault at one
    /// agent is a line of the log.
    async fn ahead(&self, now: DateTime<Utc>) {
        let agents = match self.store.agents_to_pack().await {
            Ok(agents) => agents,
            Err(e) => return tracing::error!("the agents to pack could not be read: {e:#}"),
        };
        for agent in &agents {
            if *self.stopping.borrow() {
                return;
            }
            let dir = &self.dir;
            let room = match pack_ahead::room(dir) {
                Ok(room) => room,
                Err(e) => return tracing::error!("the trace store's free space: {e}"),
            };
            let (store, keeper) = (&self.store, &*self.keeper);
            let ahead = Ahead {
                store,
                dir,
                keeper,
                now,
                room,
                vain: &self.vain,
            };
            if let Err(e) = ahead.turn(agent).await {
                tracing::error!("{agent}: the choice of the next pack: {e:#}");
            }
        }
    }

    /// Whether the agent let go of the mark of a pack that is gone.
    async fn unmarks(&self, row: &PackRow) -> bool {
        let off = async {
            // One that is retired is never asked again.
            let agent = row.agent_id.parse::<AgentId>();
            if let Ok(agent) = agent
                && pack_ahead::retired(&self.store, &agent).await?
            {
                return self.store.pack_mark_off(&row.pack_id).await;
            }
            packing::unmark(&self.store, &*self.keeper, row).await
        };
        match off.await {
            Ok(off) => off,
            Err(e) => {
                tracing::error!("{}: the mark of {}: {e:#}", row.agent_id, row.pack_id);
                false
            }
        }
    }

    async fn at(
        &self,
        row: &PackRow,
        (now, began): (DateTime<Utc>, std::time::Instant),
        whole: bool,
        pace: Pace,
    ) -> anyhow::Result<()> {
        let (store, dir, stopping) = (&self.store, &self.dir, &self.stopping);
        match row.state {
            PackState::Making => {
                let waited = WaitedFor {
                    keeper: &*self.keeper,
                    silent: &self.silent,
                    now,
                };
                let made =
                    packing::go_on(store, dir, &row.pack_id, &waited, pace, stopping).await?;
                if !matches!(made, Some(Made::Waits | Made::Stopped)) {
                    self.silent.lock().unwrap().remove(&row.pack_id);
                }
                let (agent, count) = (&row.agent_id, row.count);
                match made {
                    Some(Made::Sealed) => tracing::info!("{agent}: pack {count} is sealed"),
                    Some(Made::NotMade(why)) => {
                        tracing::warn!("{agent}: pack {count} is not made: {why}");
                    }
                    Some(Made::Waits | Made::Stopped) | None => {}
                }
            }
            PackState::Sealed | PackState::Missing => {
                let since = |at: Option<DateTime<Utc>>, of| at.is_some_and(|at| now - at >= of);
                // Step 7, which is tried once an hour where it cannot be done.
                let tried = self.stuck.lock().unwrap().get(&row.pack_id).copied();
                let frees = row.state == PackState::Sealed
                    && row.loose_gone_at.is_none()
                    && since(row.sealed_at, LOOSE_STAY)
                    && ![row.checked_at, tried]
                        .into_iter()
                        .flatten()
                        .any(|at| within_the_hour(at, now));
                // **A look follows only where the pack itself is in doubt**, or
                // it is the hour's (#682): that a file cannot be removed says
                // nothing of the pack.
                let (mut read, mut look) = (false, whole);
                if frees {
                    let (agent, count) = (&row.agent_id, row.count);
                    let mut stuck = None;
                    match packing::free(store, dir, row, pace, stopping).await {
                        Ok(Freed::Gone) => read = true,
                        Ok(Freed::NotSealed) => look = true,
                        Ok(Freed::NotRemoved { read: whole, why }) => {
                            tracing::error!("{agent}: pack {count}: its runs' own files: {why}");
                            // The hour begins here: a turn that read whole
                            // packs before this one may have taken most of it.
                            let took = TimeDelta::from_std(began.elapsed()).unwrap_or_default();
                            (read, stuck) = (whole, Some(now + took));
                        }
                        Err(e) => {
                            tracing::error!("{agent}: pack {count}: its runs' own files: {e:#}");
                            look = true;
                        }
                    }
                    let mut all = self.stuck.lock().unwrap();
                    match stuck {
                        Some(at) => all.insert(row.pack_id.clone(), at),
                        None => all.remove(&row.pack_id),
                    };
                }
                if read {
                    store.pack_checked(&row.pack_id).await?;
                } else if look {
                    let found = packing::look(store, dir, row, true, pace, stopping).await;
                    // One that nobody could read now keeps its turn. A fault
                    // does not, so that no pack holds up the others.
                    let read = !matches!(found, Ok(Found::AsBefore));
                    packing::say(&self.alerts, row, found);
                    if read {
                        store.pack_checked(&row.pack_id).await?;
                    }
                }
            }
            PackState::NotMade | PackState::Deleted | PackState::Deleting => {}
        }
        Ok(())
    }
}
