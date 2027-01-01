//! conforms: web-a-ticketed-pull-is-admitted-beside-the-live-link-and-nothing-else-is
//!
//! **The transfers the listener holds** (Spec 8.3): one per agent at a
//! time, each bound to the admin connection that carried its frame (by its
//! incarnation), with its ticket's digest, its plan (each path with its
//! blob, size and SHA-256, which admin-con's `done` must cover exactly), its
//! bound and the progress admin-con last sent, and the waiting Confirm's
//! end.
//!
//! **The ticket is held only as its SHA-256** here, and the ticket itself
//! only in the frame the listener sends: never in the store, a log line or
//! the audit. A presented ticket is hashed and compared by its digest, so no
//! comparison runs on the secret.

use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tokio::sync::{oneshot, watch};

use crate::link::frames::{TransferFile, TransferProgress};
use crate::store::transfer::Plan;

/// **What Confirm asks of the transfer** (Spec 6.2, 8.3): whether the
/// agent's admin connection takes one, the ask itself, and each file's
/// progress for the page. The server's is its listener; the setup pages'
/// tests stand a fake in for it, as they stand one in for the box's
/// reports, so a Confirm a test posts reaches no connection it did not ask
/// for.
pub trait TransferAsk: Send + Sync {
    /// Whether the agent's admin connection takes a transfer.
    fn offer(&self, agent: &crate::store::AgentId) -> crate::link::listener::TransferOffer;
    /// Ask the transfer of `described`'s files, the caller's first record
    /// and the transfer's row committed before. The receiver hears its
    /// end once the end is landed.
    fn ask(
        &self,
        agent: &crate::store::AgentId,
        setup: &str,
        transfer: &str,
        described: crate::link::frames::Described,
    ) -> Result<oneshot::Receiver<TransferEnd>, crate::link::listener::TransferAskError>;
    /// The agent's running transfer and each file's progress.
    fn progress(&self, agent: &crate::store::AgentId) -> Option<(String, Vec<TransferProgress>)>;
}

impl TransferAsk for crate::link::listener::Listener {
    fn offer(&self, agent: &crate::store::AgentId) -> crate::link::listener::TransferOffer {
        self.transfer_offer(agent)
    }

    fn ask(
        &self,
        agent: &crate::store::AgentId,
        setup: &str,
        transfer: &str,
        described: crate::link::frames::Described,
    ) -> Result<oneshot::Receiver<TransferEnd>, crate::link::listener::TransferAskError> {
        self.ask_transfer(agent, setup, transfer, described)
    }

    fn progress(&self, agent: &crate::store::AgentId) -> Option<(String, Vec<TransferProgress>)> {
        self.transfer_progress(agent)
    }
}

/// **How a transfer ended**, as the waiting Confirm hears it.
#[derive(Debug)]
pub enum TransferEnd {
    /// admin-con's `transfer_done`: `done` or `failed`, its reason, and one
    /// entry per path.
    Done {
        outcome: String,
        reason: Option<String>,
        files: Vec<TransferFile>,
    },
    /// The transfer ended without admin-con's answer: its connection ended,
    /// or its bound passed. The words say which.
    Lost(String),
}

/// **A transfer's pull in flight**, closed as it is let go: at its transfer's
/// end, whatever ended it, since nobody waits for the rest of its bytes then
/// (#287), and where a later pull takes its place (#284).
struct Pull(watch::Sender<bool>);

impl Drop for Pull {
    fn drop(&mut self) {
        let _ = self.0.send(true);
    }
}

/// One transfer the listener holds.
struct Running {
    transfer: String,
    setup: String,
    incarnation: i64,
    digest: [u8; 32],
    blobs: BTreeSet<String>,
    plan: Plan,
    until: Instant,
    progress: Vec<TransferProgress>,
    pull: Option<Pull>,
    end: oneshot::Sender<TransferEnd>,
}

/// **Why a ticketed pull is refused** before it is served.
#[derive(Debug, PartialEq, Eq)]
pub enum TicketRefusal {
    /// Unknown, ended, past its bound, or another row's.
    NoTicket,
    /// A blob outside the ticket's plan.
    NotPicked,
}

/// **The transfers, by agent** (Spec 8.3).
#[derive(Default)]
pub struct Transfers {
    running: Mutex<HashMap<String, Running>>,
}

/// A ticket's digest, the only form of it the listener keeps.
fn digest(ticket: &str) -> [u8; 32] {
    Sha256::digest(ticket.as_bytes()).into()
}

/// **A fresh ticket**: 32 random bytes as 64 lower-case hexadecimal digits.
pub fn mint_ticket() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the operating system's random source answers");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `ticket` is of a ticket's shape.
pub fn is_ticket(ticket: &str) -> bool {
    ticket.len() == 64
        && ticket
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl Transfers {
    /// **The agent's running transfer**, where one runs.
    pub fn running(&self, agent: &str) -> Option<String> {
        let running = self.running.lock().unwrap();
        running.get(agent).map(|r| r.transfer.clone())
    }

    /// **A transfer begun** on the connection of `incarnation`: refused,
    /// handing the end back, where one already runs for the agent.
    #[allow(clippy::too_many_arguments)]
    pub fn begin(
        &self,
        agent: &str,
        setup: &str,
        transfer: &str,
        incarnation: i64,
        ticket: &str,
        plan: Plan,
        bound: Duration,
        end: oneshot::Sender<TransferEnd>,
    ) -> Result<(), oneshot::Sender<TransferEnd>> {
        let blobs = plan.values().map(|p| p.blob.clone()).collect();
        let mut running = self.running.lock().unwrap();
        if running.contains_key(agent) {
            return Err(end);
        }
        running.insert(
            agent.to_owned(),
            Running {
                transfer: transfer.to_owned(),
                setup: setup.to_owned(),
                incarnation,
                digest: digest(ticket),
                blobs,
                plan,
                until: Instant::now() + bound,
                progress: Vec::new(),
                pull: None,
                end,
            },
        );
        Ok(())
    }

    /// **A ticketed pull's check**: the ticket live, the agent's, and the
    /// blob of its plan. The setup it serves, where it passes.
    ///
    /// **A transfer has one pull at a time** (#284): the box takes its files
    /// one after the other, so one that is admitted closes the one before it,
    /// by the `close` that it was admitted with.
    pub fn admit(
        &self,
        agent: &str,
        ticket: &str,
        blob: &str,
        close: &watch::Sender<bool>,
    ) -> Result<String, TicketRefusal> {
        if !is_ticket(ticket) {
            return Err(TicketRefusal::NoTicket);
        }
        let mut running = self.running.lock().unwrap();
        // A ticket past its bound admits nothing, though the bound's own
        // task has not yet taken the transfer out.
        let held = running
            .get_mut(agent)
            .filter(|r| r.digest == digest(ticket) && r.until > Instant::now())
            .ok_or(TicketRefusal::NoTicket)?;
        if !held.blobs.contains(blob) {
            return Err(TicketRefusal::NotPicked);
        }
        held.pull = Some(Pull(close.clone()));
        Ok(held.setup.clone())
    }

    /// **admin-con's progress**, kept where it names the agent's running
    /// transfer on the connection that carried it; false where it names
    /// none. **Only a blob of the transfer's plan is kept** (#276's
    /// review): the page draws the blobs it holds, so a name the box made
    /// up, one of no shape among them, is never drawn.
    pub fn progress(
        &self,
        agent: &str,
        incarnation: i64,
        transfer: &str,
        mut files: Vec<TransferProgress>,
    ) -> bool {
        let mut running = self.running.lock().unwrap();
        match running.get_mut(agent) {
            Some(r) if r.transfer == transfer && r.incarnation == incarnation => {
                files.retain(|f| r.blobs.contains(&f.blob));
                r.progress = files;
                true
            }
            _ => false,
        }
    }

    /// **The progress the page draws**: the running transfer and each
    /// file's bytes written, as admin-con last sent them.
    pub fn progress_of(&self, agent: &str) -> Option<(String, Vec<TransferProgress>)> {
        let running = self.running.lock().unwrap();
        running
            .get(agent)
            .map(|r| (r.transfer.clone(), r.progress.clone()))
    }

    /// **admin-con's end taken**: the agent's transfer, where the end names
    /// it on the connection that carried it, comes out, its ticket ending,
    /// and its waiter and its plan are handed back for the caller to judge
    /// the end against and tell once it is landed; `None` where it names
    /// none.
    pub fn take(
        &self,
        agent: &str,
        incarnation: i64,
        transfer: &str,
    ) -> Option<(oneshot::Sender<TransferEnd>, Plan)> {
        let mut running = self.running.lock().unwrap();
        let ours = running
            .get(agent)
            .is_some_and(|r| r.transfer == transfer && r.incarnation == incarnation);
        if !ours {
            return None;
        }
        running.remove(agent).map(|gone| (gone.end, gone.plan))
    }

    /// **The connection of `incarnation` ended**: its transfer comes out
    /// with it, and its identity and waiter are handed back.
    pub fn lost(
        &self,
        agent: &str,
        incarnation: i64,
    ) -> Option<(String, oneshot::Sender<TransferEnd>)> {
        let mut running = self.running.lock().unwrap();
        if running
            .get(agent)
            .is_none_or(|r| r.incarnation != incarnation)
        {
            return None;
        }
        running.remove(agent).map(|gone| (gone.transfer, gone.end))
    }

    /// **A transfer ended by its bound, or given up**: it comes out where it
    /// still runs, so its ticket admits nothing more, and its waiter is
    /// handed back.
    pub fn end(&self, agent: &str, transfer: &str) -> Option<oneshot::Sender<TransferEnd>> {
        let mut running = self.running.lock().unwrap();
        if running.get(agent).is_none_or(|r| r.transfer != transfer) {
            return None;
        }
        running.remove(agent).map(|gone| gone.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn begun(t: &Transfers, ticket: &str, bound: Duration) -> oneshot::Receiver<TransferEnd> {
        let (tx, rx) = oneshot::channel();
        t.begin(
            "ag-1",
            "st-1",
            "tr-1",
            7,
            ticket,
            [(
                "p1".to_owned(),
                crate::store::transfer::Planned {
                    blob: "b1".to_owned(),
                    bytes: 1,
                    sha256: None,
                },
            )]
            .into(),
            bound,
            tx,
        )
        .unwrap();
        rx
    }

    /// **A ticket admits its own row's blob and nothing else**: another
    /// ticket, another agent and a blob outside the plan are refused, and
    /// a ticket of no shape is refused before any lookup.
    #[test]
    fn a_ticket_admits_its_own_rows_blob_and_nothing_else() {
        let t = Transfers::default();
        let close = watch::channel(false).0;
        let ticket = mint_ticket();
        assert!(is_ticket(&ticket));
        let _rx = begun(&t, &ticket, Duration::from_secs(60));
        assert_eq!(
            t.admit("ag-1", &ticket, "b1", &close),
            Ok("st-1".to_owned())
        );
        assert_eq!(
            t.admit("ag-1", &ticket, "b2", &close),
            Err(TicketRefusal::NotPicked)
        );
        assert_eq!(
            t.admit("ag-2", &ticket, "b1", &close),
            Err(TicketRefusal::NoTicket)
        );
        assert_eq!(
            t.admit("ag-1", &mint_ticket(), "b1", &close),
            Err(TicketRefusal::NoTicket)
        );
        assert_eq!(
            t.admit("ag-1", "short", "b1", &close),
            Err(TicketRefusal::NoTicket)
        );
    }

    /// **A transfer ends once**: by admin-con's end on its own connection,
    /// by that connection's end, or by its bound, each handing its waiter
    /// back once, and its ticket admits nothing after; an end on another
    /// connection or naming another transfer takes nothing.
    #[tokio::test]
    async fn a_transfer_ends_once_and_its_ticket_with_it() {
        let t = Transfers::default();
        let close = watch::channel(false).0;
        let ticket = mint_ticket();
        let _rx = begun(&t, &ticket, Duration::from_secs(60));
        let (other, _) = oneshot::channel();
        assert!(
            t.begin(
                "ag-1",
                "st-1",
                "tr-2",
                7,
                &ticket,
                Plan::new(),
                Duration::from_secs(60),
                other
            )
            .is_err(),
            "one per agent"
        );
        assert!(t.take("ag-1", 8, "tr-1").is_none(), "another connection");
        assert!(t.take("ag-1", 7, "tr-9").is_none(), "another transfer");
        assert!(t.take("ag-1", 7, "tr-1").is_some());
        assert!(t.take("ag-1", 7, "tr-1").is_none(), "once");
        assert_eq!(
            t.admit("ag-1", &ticket, "b1", &close),
            Err(TicketRefusal::NoTicket)
        );

        let _rx = begun(&t, &ticket, Duration::from_secs(60));
        assert!(t.lost("ag-1", 8).is_none(), "another connection's end");
        assert_eq!(
            t.admit("ag-1", &ticket, "b1", &close),
            Ok("st-1".to_owned())
        );
        assert_eq!(t.lost("ag-1", 7).map(|(id, _)| id).as_deref(), Some("tr-1"));
        assert_eq!(
            t.admit("ag-1", &ticket, "b1", &close),
            Err(TicketRefusal::NoTicket)
        );

        let _rx = begun(&t, &ticket, Duration::ZERO);
        assert_eq!(
            t.admit("ag-1", &ticket, "b1", &close),
            Err(TicketRefusal::NoTicket),
            "past its bound"
        );
        assert!(t.end("ag-1", "tr-1").is_some());
        assert!(t.running("ag-1").is_none());
    }

    /// **A pull in flight is closed by the next one of its transfer, and by
    /// its transfer's end**, whichever of the three ends it is (#284, #287).
    /// One of another agent goes on.
    ///
    /// Perturbations: keep the pull before beside the new one; or close none
    /// as a transfer ends.
    #[test]
    fn a_pull_is_closed_by_the_next_one_and_by_its_transfers_end() {
        let ticket = mint_ticket();
        for ends in ["end", "take", "lost"] {
            let t = Transfers::default();
            let _rx = begun(&t, &ticket, Duration::from_secs(60));
            let pull = || {
                let (close, closing) = watch::channel(false);
                assert!(t.admit("ag-1", &ticket, "b1", &close).is_ok());
                (close, closing)
            };
            let (first, second) = (pull(), pull());
            assert!(*first.1.borrow(), "the first stands beside the second");
            assert!(!*second.1.borrow(), "the second was closed at once");
            assert!(t.end("ag-1", "tr-2").is_none());
            assert!(!*second.1.borrow(), "another transfer's end closed it");
            match ends {
                "end" => assert!(t.end("ag-1", "tr-1").is_some()),
                "take" => assert!(t.take("ag-1", 7, "tr-1").is_some()),
                _ => assert!(t.lost("ag-1", 7).is_some()),
            }
            assert!(*second.1.borrow(), "{ends} left the pull in flight");
        }
    }
}
