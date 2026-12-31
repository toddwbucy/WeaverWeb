//! conforms: web-the-seal-of-the-next-pack-is-marked-ahead
//!
//! **The beginning of a pack** (Spec 7.13). An agent keeps its newest save
//! points alone, and a pack ends at one that is as old as the days a person
//! set. Without more, that one would be gone when its time comes. So the server
//! marks a save point ahead, under the number that the pack will bear, and
//! begins the pack once the days are over. Where a save point that is old
//! enough stands already, the pack begins at once.
//!
//! The row stands before the agent is asked, so no mark is ever forgotten:
//! where no pack comes of it the agent is asked to let go of it until it
//! answers.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use chrono::{DateTime, TimeDelta, Utc};

use crate::link::register::CredentialState;
use crate::packing::{Keeper, Kept};
use crate::retention::{Next, Run, can_end, choose, choose_to};
use crate::run_bytes::loose_length;
use crate::store::audit::{Principal, Target};
use crate::store::keeping::KeptRow;
use crate::store::mark_ahead::AheadRow;
use crate::store::pack::{NewPack, PackRow, PackState, draw_pack_id};
use crate::store::{AgentId, Store};

/// The audit's action for the making of a pack.
const ACTION: &str = "trace_pack";
/// At most one pack is begun for an agent in this time, and a mark that the
/// agent refused is tried again after it.
pub(crate) const A_DAY: TimeDelta = TimeDelta::hours(24);

/// **The agent's runs as the choice reads them**, each loose run's file
/// measured as it stands, and the fault of the trace store, where it had one.
/// Nothing is told of a run then.
pub(crate) async fn runs(
    store: &Store,
    dir: &Path,
    id: &AgentId,
) -> anyhow::Result<(Vec<Run>, std::io::Result<()>)> {
    let mut runs = store.runs_to_pack(id).await?;
    let (dir, agent) = (dir.to_owned(), id.as_str().to_owned());
    let measured = tokio::task::spawn_blocking(move || {
        let mut read = Ok(());
        let loose = |run: &&mut Run| run.loose() && run.row.file_bytes > 0;
        for run in runs.iter_mut().filter(loose) {
            match loose_length(&dir, &agent, (&run.row.feed_id, run.row.run_n)) {
                Ok(held) => run.held = held,
                Err(e) => read = Err(e),
            }
        }
        (runs, read)
    });
    Ok(measured.await?)
}

/// **Whether the agent is retired**: neither of its connectors can come again.
pub(crate) async fn retired(store: &Store, id: &AgentId) -> anyhow::Result<bool> {
    let live = CredentialState::Live;
    let row = store.agent(id).await?;
    Ok(row.is_some_and(|row| row.gate.state != live && row.admin.state != live))
}

const LOST: &str = "the agent no longer has the save point that it kept";

/// **The free bytes that a pack of `next` needs before it begins**: twice what
/// it can hold at most.
pub(crate) fn needs(next: &Next) -> u64 {
    next.bytes.saturating_mul(2)
}

/// The free bytes of the drive that holds the trace store.
pub(crate) fn room(dir: &Path) -> std::io::Result<u64> {
    let drive = rustix::fs::statvfs(dir)?;
    Ok(drive.f_bavail.saturating_mul(drive.f_frsize))
}

/// When the agent's last pack was sealed, or ended as not made.
fn last_pack(packs: &[PackRow]) -> Option<DateTime<Utc>> {
    let at = |pack: &PackRow| pack.ended.or(pack.sealed_at).unwrap_or(pack.began_at);
    packs.iter().map(at).max()
}

/// **When the pack that is to end at a save point of `ended` may begin.**
pub(crate) fn due(ended: DateTime<Utc>, days: u32, packs: &[PackRow]) -> DateTime<Utc> {
    let old = ended + TimeDelta::days(days.into());
    last_pack(packs).map_or(old, |last| old.max(last + A_DAY))
}

/// Whether the agent's list says that it holds this save point.
fn stands(held: &Option<KeptRow>, seal: &str) -> bool {
    held.as_ref().is_some_and(|h| h.stands(seal) == Some(true))
}

/// One look at what each agent's next pack is to be.
pub(crate) struct Ahead<'a> {
    pub store: &'a Store,
    pub dir: &'a Path,
    pub keeper: &'a dyn Keeper,
    pub now: DateTime<Utc>,
    /// The free bytes of the drive.
    pub room: u64,
    /// When each agent was asked in vain for its list.
    pub vain: &'a Mutex<HashMap<String, DateTime<Utc>>>,
}

impl Ahead<'_> {
    /// **One agent's turn.** The marks that no pack comes of go first.
    pub async fn turn(&self, agent: &AgentId) -> anyhow::Result<()> {
        let retired = retired(self.store, agent).await?;
        let days = self.store.retention(agent).await?.and_then(|set| set.days);
        let days = days.filter(|_| !retired);
        let rows = self.store.marks_ahead(agent).await?;
        for row in &rows {
            if row.goes() || row.waits() && days.is_none() {
                self.lift(row, retired).await?;
            }
        }
        let Some(days) = days else { return Ok(()) };
        // A drive that is away says nothing of a run, so no mark is lifted by it.
        let (runs, read) = runs(self.store, self.dir, agent).await?;
        read?;
        let packs = self.store.packs(agent).await?;
        match rows.first() {
            Some(row) if row.waits() => self.wait(agent, row, &runs, days, &packs).await,
            // What the agent refused is not asked of it at each turn.
            Some(AheadRow {
                refused: Some((_, at)),
                ..
            }) if self.now - *at < A_DAY => Ok(()),
            _ => self.find(agent, &runs, days, &packs).await,
        }
    }

    /// **The agent is asked to let go**, at each turn until it has. One that
    /// is retired is never asked again, and its marks went with it.
    async fn lift(&self, row: &AheadRow, retired: bool) -> anyhow::Result<()> {
        if !row.over {
            self.store.mark_ahead_over(&row.pack_id).await?;
        }
        let asks = || self.keeper.let_go(&row.agent_id, &row.seal, &row.pack_id);
        if retired || self.keeper.able(&row.agent_id) && asks().await {
            self.store.mark_ahead_off(&row.pack_id).await?;
        }
        Ok(())
    }

    /// **A mark waits for its pack**: it is asked for until the agent says that
    /// it stands, and the pack begins once the save point is old enough. Where
    /// another one that stands is old enough first, a pack ends at that, and the
    /// mark waits on. One that no pack can end at any more is lifted.
    async fn wait(
        &self,
        agent: &AgentId,
        row: &AheadRow,
        runs: &[Run],
        days: u32,
        packs: &[PackRow],
    ) -> anyhow::Result<()> {
        if !can_end(runs, &row.seal) {
            tracing::info!("{agent}: no pack can end at the save point that was marked for one");
            return self.lift(row, false).await;
        }
        if row.stands.is_none() && !self.ask(agent, &row.pack_id, &row.seal).await? {
            return Ok(());
        }
        // An agent that was installed anew lost its save points with their marks.
        let mut held = self.held(agent, runs).await?;
        let lost = |held: &KeptRow| held.lost(&row.seal, row.stands);
        if held.as_ref().is_some_and(lost) {
            tracing::warn!("{agent}: {LOST}");
            let refused = self.store.mark_ahead_refused(&row.pack_id, LOST, self.now);
            return refused.await;
        }
        let marked = Some(&*row.seal);
        let next = self
            .old_enough(agent, runs, days, marked, &mut held)
            .await?;
        let Some(next) = next.filter(|next| self.may(agent, next, days, packs)) else {
            return Ok(());
        };
        let pack_id = match next.seal == row.seal {
            true => row.pack_id.clone(),
            false => draw_pack_id(),
        };
        self.begin(agent, &pack_id, &next, days).await
    }

    /// **No mark waits**: a pack begins now where a save point that is old
    /// enough stands on the agent. Else one is marked for the time when a pack
    /// may begin: the one that is old enough, or the newest that can end a pack.
    async fn find(
        &self,
        agent: &AgentId,
        runs: &[Run],
        days: u32,
        packs: &[PackRow],
    ) -> anyhow::Result<()> {
        // The runs of a pack that is being made are in none yet, so the choice
        // would find them again.
        if packs.iter().any(|pack| pack.state == PackState::Making) {
            return Ok(());
        }
        // Nothing is asked of an agent that has nothing to pack.
        if choose(runs, 0, self.now).next.is_none() || !self.keeper.able(agent) {
            return Ok(());
        }
        let mut held = None;
        let old = self.old_enough(agent, runs, days, None, &mut held).await?;
        if let Some(next) = &old
            && self.may(agent, next, days, packs)
        {
            return self.begin(agent, &draw_pack_id(), next, days).await;
        }
        let next = match old {
            Some(old) => Some(old),
            None => {
                if held.is_none() {
                    held = self.held(agent, runs).await?;
                }
                let stands = |seal: &str| stands(&held, seal);
                choose_to(runs, 0, self.now, &stands).next
            }
        };
        let Some(next) = next else { return Ok(()) };
        let pack_id = draw_pack_id();
        self.store
            .begin_mark_ahead(&pack_id, agent, &next.seal, self.now)
            .await?;
        self.ask(agent, &pack_id, &next.seal).await?;
        Ok(())
    }

    /// **The pack that could be made now**: it ends at a save point that is old
    /// enough and stands on the agent, as `marked` does.
    async fn old_enough(
        &self,
        agent: &AgentId,
        runs: &[Run],
        days: u32,
        marked: Option<&str>,
        held: &mut Option<KeptRow>,
    ) -> anyhow::Result<Option<Next>> {
        let by_age = choose(runs, days, self.now).next;
        if by_age
            .as_ref()
            .is_none_or(|next| marked == Some(&next.seal))
        {
            return Ok(by_age);
        }
        if held.is_none() {
            *held = self.held(agent, runs).await?;
        }
        let stands = |seal: &str| marked == Some(seal) || stands(held, seal);
        Ok(choose_to(runs, days, self.now, &stands).next)
    }

    /// **What stands on the agent**, by a list that is newer than its last
    /// unload and of a day at most. It is asked for one where that is not so;
    /// none where none came, and it is asked again an hour later.
    async fn held(&self, agent: &AgentId, runs: &[Run]) -> anyhow::Result<Option<KeptRow>> {
        let ended = runs.iter().filter_map(|run| run.row.facts.unload);
        let last = ended.map(|(_, at)| at).max();
        let held = self.store.kept_points(agent).await?;
        let listed = held.as_ref().and_then(|held| held.listed_at);
        if listed.is_some_and(|at| Some(at) > last && self.now - at < A_DAY) {
            return Ok(held);
        }
        let id = agent.as_str();
        let vain = self.vain.lock().unwrap().get(id).copied();
        let waits = vain.is_some_and(|at| self.now - at < TimeDelta::hours(1));
        if waits || !self.keeper.able(agent) {
            return Ok(None);
        }
        if !self.keeper.list(agent).await {
            self.vain.lock().unwrap().insert(id.to_owned(), self.now);
            return Ok(None);
        }
        self.vain.lock().unwrap().remove(id);
        self.store.kept_points(agent).await
    }

    /// Whether the agent says that the mark stands.
    async fn ask(&self, agent: &AgentId, pack_id: &str, seal: &str) -> anyhow::Result<bool> {
        if !self.keeper.able(agent) {
            return Ok(false);
        }
        match self.keeper.keep(agent, seal, pack_id).await {
            Kept::Stands => {
                self.store.mark_ahead_stands(pack_id).await?;
                Ok(true)
            }
            Kept::Refused(why) => {
                tracing::warn!("{agent}: no save point is marked for the next pack: {why}");
                self.store
                    .mark_ahead_refused(pack_id, &why, self.now)
                    .await?;
                Ok(false)
            }
            Kept::Away => Ok(false),
        }
    }

    /// **Whether this pack may begin now**: not beside another of the agent's,
    /// within a day of the last one, or where the drive has too little room. Nor
    /// while the agent cannot be asked, since a pack waits a day for it at most
    /// and its mark is taken off then.
    fn may(&self, agent: &AgentId, next: &Next, days: u32, packs: &[PackRow]) -> bool {
        let another = packs.iter().any(|pack| pack.state == PackState::Making);
        let due = self.now >= due(next.ends, days, packs);
        !another && due && self.room >= needs(next) && self.keeper.able(agent)
    }

    /// **Step 1 of a pack**, whose further steps the job goes on with. The days
    /// are read again, since a person may have changed them while the agent was
    /// asked: the next turn goes by the new ones.
    async fn begin(
        &self,
        agent: &AgentId,
        pack_id: &str,
        next: &Next,
        days: u32,
    ) -> anyhow::Result<()> {
        let store = self.store;
        let Some(under) = store.retention_record(agent, days).await? else {
            return Ok(());
        };
        let target = Target::Agent(agent.as_str());
        let record = store.audit_first(Principal::Server, target, ACTION).await?;
        let new = NewPack {
            pack_id,
            agent,
            seal: &next.seal,
            before: next.before.as_deref(),
            runs: &next.runs,
            record: &record,
            set_record: Some(&under),
        };
        match store.begin_pack(&new).await {
            Ok(Ok(count)) => tracing::info!("{agent}: pack {count} ({pack_id}) begins"),
            Ok(Err(why)) => {
                tracing::info!("{agent}: no pack begins now: {why:?}");
                store.audit_outcome(&record, false).await?;
            }
            // The commit may have landed and its answer be lost. A pack that was
            // begun is gone on with, and its record takes the pack's own outcome.
            Err(e) => {
                if store.pack_began(agent, pack_id).await? {
                    tracing::warn!("{agent}: {pack_id} begins, and its answer was lost: {e:#}");
                    return Ok(());
                }
                store.audit_outcome(&record, false).await?;
                return Err(e);
            }
        }
        Ok(())
    }
}
