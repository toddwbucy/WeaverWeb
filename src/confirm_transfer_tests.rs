//! conforms: web-confirm-writes-the-tuple-only-once-every-file-stands-on-the-models-disk
//! conforms: web-the-person-who-confirms-an-agent-holds-operator-on-it
//!
//! **Confirm's transfer through the page** (Spec 6.2, steps 1 to 5): a
//! stand-in for the listener's transfer, which answers at once, holds the
//! end for the test to give, delegates to a real listener, or stands for an
//! admin link down or a transfer not offered. The tests post Confirm
//! through the router and read the store and the page. No test reaches an
//! agent or a box.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::http::StatusCode;
use tokio::sync::oneshot;

use crate::hugging_face::base_identity::BaseIdentities;
use crate::setup_models_tests::{rig_boxed, setup_of};
use crate::setup_place_tests::{Reported, post, read, to_confirm};
use crate::setup_tests::{Rig, audited};

use crate::link::frames::{Described, TransferFile, TransferProgress, transfer_result};
use crate::link::listener::{Listener, TransferAskError, TransferOffer};
use crate::link::transfers::{TransferAsk, TransferEnd};
use crate::store::transfer::{Plan, plan_of};
use crate::store::{AgentId, Store};

/// **What the stand-in does when Confirm asks.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Every file of the plan `found`, landed and answered at once.
    Instant,
    /// The end held until the test gives it with [`Stand::release`].
    Held,
    /// The real listener's transfer, for a test end to end.
    Listener,
    /// No admin connection.
    Down,
    /// Connected and taking no transfer, with the hello's word.
    NotOffered(Option<String>),
    /// Offered, and the link gone by the ask, the store refusing the next
    /// `n` ends of the transfer begun (#276's review).
    GoneAtTheAsk(u32),
}

/// A transfer held, its plan's files and its waiter.
struct Held {
    transfer: String,
    files: Vec<TransferFile>,
    plan: Plan,
    end: oneshot::Sender<TransferEnd>,
}

/// **The stand-in for the listener's transfer** in the setup pages' tests.
pub(crate) struct Stand {
    store: Store,
    listener: Option<Listener>,
    mode: Mutex<Mode>,
    held: Mutex<Option<Held>>,
    progress: Mutex<Option<(String, Vec<TransferProgress>)>>,
    asked: AtomicUsize,
}

impl Stand {
    /// A stand-in answering at once, over `listener` where a test turns it
    /// to [`Mode::Listener`].
    pub(crate) fn new(store: &Store, listener: Option<Listener>) -> Arc<Stand> {
        Arc::new(Stand {
            store: store.clone(),
            listener,
            mode: Mutex::new(Mode::Instant),
            held: Mutex::new(None),
            progress: Mutex::new(None),
            asked: AtomicUsize::new(0),
        })
    }

    pub(crate) fn set(&self, mode: Mode) {
        *self.mode.lock().unwrap() = mode;
    }

    /// How many transfers were asked of it.
    pub(crate) fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }

    /// The held transfer's progress, as admin-con would send it: `done`
    /// bytes of every file of its plan.
    pub(crate) fn report_progress(&self, done: u64) {
        let held = self.held.lock().unwrap();
        let held = held.as_ref().expect("a transfer is held");
        let files = held
            .files
            .iter()
            .map(|f| TransferProgress {
                blob: f.blob.clone(),
                bytes: f.bytes,
                done: done.min(f.bytes),
            })
            .collect();
        *self.progress.lock().unwrap() = Some((held.transfer.clone(), files));
    }

    /// **The held transfer's end**, landed as the listener lands it and
    /// then heard: `done` with every file `pulled`, or, with `failed`, the
    /// first file failed for `why`.
    pub(crate) async fn release(&self, failed: Option<&str>) {
        let held = self
            .held
            .lock()
            .unwrap()
            .take()
            .expect("a transfer is held");
        *self.progress.lock().unwrap() = None;
        let mut files = held.files;
        for f in &mut files {
            f.result = transfer_result::PULLED.to_owned();
        }
        let outcome = match failed {
            Some(why) => {
                files[0].result = transfer_result::FAILED.to_owned();
                files[0].reason = Some(why.to_owned());
                "failed"
            }
            None => "done",
        };
        self.store
            .land_transfer(&held.transfer, outcome, None, &files, &held.plan)
            .await
            .unwrap();
        let _ = held.end.send(TransferEnd::Done {
            outcome: outcome.to_owned(),
            reason: None,
            files,
        });
    }
}

/// Every file of the plan as admin-con would name it, `found`.
fn plan_files(described: &Described) -> Vec<TransferFile> {
    described
        .models
        .iter()
        .flat_map(|models| models.values())
        .flat_map(|model| {
            model.files.iter().map(|f| TransferFile {
                path: f.path.clone(),
                blob: f.blob.clone(),
                bytes: f.bytes,
                sha256: f.sha256.clone(),
                result: transfer_result::FOUND.to_owned(),
                reason: None,
            })
        })
        .collect()
}

impl TransferAsk for Stand {
    fn offer(&self, agent: &AgentId) -> TransferOffer {
        match self.mode.lock().unwrap().clone() {
            Mode::Down => TransferOffer::NotConnected,
            Mode::NotOffered(word) => TransferOffer::NotOffered(word),
            Mode::Listener => self.listener.as_ref().expect("a listener").offer(agent),
            Mode::Instant | Mode::Held | Mode::GoneAtTheAsk(_) => TransferOffer::Offered,
        }
    }

    fn ask(
        &self,
        agent: &AgentId,
        setup: &str,
        transfer: &str,
        described: Described,
    ) -> Result<oneshot::Receiver<TransferEnd>, TransferAskError> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let mode = self.mode.lock().unwrap().clone();
        match mode {
            Mode::Down => Err(TransferAskError::NotConnected),
            Mode::GoneAtTheAsk(refused) => {
                crate::store::transfer::fail_next_ends(transfer, refused);
                Err(TransferAskError::NotConnected)
            }
            Mode::NotOffered(word) => Err(TransferAskError::NotOffered(word)),
            Mode::Listener => self
                .listener
                .as_ref()
                .expect("a listener")
                .ask(agent, setup, transfer, described),
            Mode::Held => {
                let (end, heard) = oneshot::channel();
                let mut held = self.held.lock().unwrap();
                if held.is_some() {
                    return Err(TransferAskError::Running);
                }
                *held = Some(Held {
                    transfer: transfer.to_owned(),
                    files: plan_files(&described),
                    plan: plan_of(&described),
                    end,
                });
                Ok(heard)
            }
            Mode::Instant => {
                let (end, heard) = oneshot::channel();
                let (store, transfer, files, plan) = (
                    self.store.clone(),
                    transfer.to_owned(),
                    plan_files(&described),
                    plan_of(&described),
                );
                tokio::spawn(async move {
                    store
                        .land_transfer(&transfer, "done", None, &files, &plan)
                        .await
                        .unwrap();
                    let _ = end.send(TransferEnd::Done {
                        outcome: "done".to_owned(),
                        reason: None,
                        files,
                    });
                });
                Ok(heard)
            }
        }
    }

    fn progress(&self, agent: &AgentId) -> Option<(String, Vec<TransferProgress>)> {
        if *self.mode.lock().unwrap() == Mode::Listener {
            return self.listener.as_ref().expect("a listener").progress(agent);
        }
        self.progress.lock().unwrap().clone()
    }
}

/// **Confirm's tuple, once its transfer's end is landed**: the setup
/// confirmed within ten seconds of the post, which answers at once.
pub(crate) async fn tuple_written(s: &Store, setup: &str) {
    let until = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let state = s.setup(setup).await.unwrap().expect("the setup").state;
        if state == "confirmed" {
            return;
        }
        assert!(
            std::time::Instant::now() < until,
            "the setup {setup} is {state} ten seconds after Confirm"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The first record's outcome of the latest Confirm, once written: `ok`,
/// `failed` or none yet.
async fn last_outcome(s: &Store) -> Option<bool> {
    let outcome: Option<Option<String>> = sqlx::query_scalar(
        "SELECT o.outcome FROM (SELECT audit_id FROM audit WHERE action = 'setup confirm' \
         AND target_kind = 'setup' AND answers IS NULL AND outcome IS NULL AND refusal IS NULL \
         ORDER BY at DESC LIMIT 1) f LEFT JOIN audit o ON o.answers = f.audit_id",
    )
    .fetch_optional(&s.pool)
    .await
    .unwrap();
    outcome.flatten().map(|o| o == "ok")
}

/// A rig and a setup brought to Confirm, its picks verified and every
/// member read: the rig, its stand-in, the admin's session, the setup and
/// the version Confirm names.
async fn at_confirm() -> Option<(Rig, String, String, i64, Box<dyn std::any::Any>)> {
    at_confirm_on(false).await
}

/// As [`at_confirm`], over the rig's own real listener where `listened`,
/// so the reading surface can stand beside the setup pages
/// ([`with_reading`]).
async fn at_confirm_on(
    listened: bool,
) -> Option<(Rig, String, String, i64, Box<dyn std::any::Any>)> {
    let reported = Arc::new(Reported::default());
    *reported.pairing.lock().unwrap() = Some(crate::setup_place_tests::laid_pairing_report());
    let (rig, fake, cache) = if listened {
        let cache = crate::test_dir::tempdir().unwrap();
        let (fake, base) = crate::setup_models_tests::fake().await;
        let rig = crate::setup_tests::rig_full_with(
            None,
            Some(cache.path().to_path_buf()),
            &base,
            reported.clone(),
        )
        .await?;
        (rig, fake, cache)
    } else {
        let (rig, fake, _, cache) = rig_boxed(true, reported.clone()).await?;
        (rig, fake, cache)
    };
    let identities = BaseIdentities::start(
        rig.store().clone(),
        rig.puller.cache().cloned(),
        rig.puller.verified(),
    );
    let (ada, _) = setup_of(&rig, "bob").await;
    let (setup, version) = to_confirm(&rig, &reported, &ada, "karl", false, false).await;
    Some((
        rig,
        ada,
        setup,
        version,
        Box::new((fake, cache, identities, reported)),
    ))
}

/// **The pane draws a tuple refused after `done`** (the fix round of
/// 2026-11-30): the fragment, read by `session`, names the refusal, holds
/// the way back to the Confirm page, and stops its re-fetch.
async fn refusal_drawn(rig: &Rig, setup: &str, session: &str, why: &str) {
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while rig
        .store()
        .transfer_of(setup)
        .await
        .unwrap()
        .unwrap()
        .tuple_refused
        .is_none()
    {
        assert!(
            std::time::Instant::now() < until,
            "the refusal was not recorded"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (status, _, body) = crate::admin_tests::send_as(
        &rig.app,
        "GET",
        &format!("/setup/{setup}/confirm/transfer"),
        None,
        session,
    )
    .await;
    assert_eq!(status.as_u16(), 286, "the re-fetch stops: {body}");
    assert!(body.contains(">refused<") && body.contains(why), "{body}");
    assert!(
        body.contains(&format!(
            r#"<a href="/setup/{setup}/confirm">Read the setup again</a>"#
        )),
        "{body}"
    );
    let page = read(&rig.app, &format!("/setup/{setup}/confirm"), session).await;
    assert!(page.contains(why), "{page}");
    assert!(
        page.contains(r#"name="version""#),
        "the form stands: {page}"
    );
}

/// **Confirm writes the tuple only once its transfer's end is landed
/// `done`** (Spec 6.2, steps 2 to 4): with the transfer held, Confirm's post
/// answers at once and leads back to Confirm, the setup open, no tuple, the
/// first record with no outcome, the pane drawing each file's bar and
/// re-fetching it, and no form; a second post while it runs is refused
/// saying so, asking and recording nothing. Once the end is landed `done`, the tuple is
/// written, the outcome is `ok`, and the fragment leads straight to the
/// agent's Loop page (the operator's second walk of 2026-12-03).
///
/// Perturbation: write the tuple at the post, not at the end, and the
/// setup is confirmed while the transfer runs; draw a bar with no name, and
/// the bar's name is not its row's; lead to the build page, as before, and
/// the redirect names it.
#[tokio::test]
async fn confirm_writes_the_tuple_only_once_every_file_stands_on_the_models_disk() {
    let Some((rig, ada, setup, version, _kept)) = at_confirm().await else {
        return;
    };
    let s = rig.store();
    rig.transfers.set(Mode::Held);
    let version = version.to_string();
    let (status, body, location) =
        post(&rig, &ada, &setup, "confirm", &[("version", &version)]).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        location.as_deref(),
        Some(format!("/setup/{setup}/confirm").as_str())
    );
    assert_eq!(rig.transfers.asked(), 1);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(s.setup(&setup).await.unwrap().unwrap().state, "open");
    assert!(s.deployment_tuple(&setup).await.unwrap().is_none());
    assert_eq!(last_outcome(s).await, None, "the outcome waits for the end");
    assert_eq!(
        s.transfer_of(&setup).await.unwrap().unwrap().state,
        "running"
    );

    rig.transfers.report_progress(3);
    let page = read(&rig.app, &format!("/setup/{setup}/confirm"), &ada).await;
    assert!(
        page.contains(r#"hx-get="/setup/"#) && page.contains("/confirm/transfer\""),
        "{page}"
    );
    assert!(page.contains("<progress value=\"3\""), "{page}");
    // **Each bar is named by its file** (#276's review): its accessible
    // name is the name its row draws.
    let label = page
        .split("<progress value=\"3\"")
        .nth(1)
        .and_then(|bar| bar.split("aria-label=\"").nth(1))
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_else(|| panic!("the bar carries no name: {page}"));
    assert!(
        page.contains(&format!("<td class=\"mono\">{label}</td>")),
        "the bar's name {label} is not its row's: {page}"
    );
    // **A copy in flight is its hold mark breathing** (the look of
    // 2026-12-07), until the page draws its end in its place.
    // Perturbation: draw the running copy as plain hold, and it fails.
    assert!(
        page.contains(r#"<span class="status hold flight">running</span>"#),
        "{page}"
    );
    assert!(
        !page.contains(r#"name="version""#),
        "no form while it runs: {page}"
    );

    let records = audited(s, "setup confirm").await;
    let (status, body, _) = post(&rig, &ada, &setup, "confirm", &[("version", &version)]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("already being copied"), "{body}");
    assert_eq!(rig.transfers.asked(), 1, "a second post asks nothing");
    assert_eq!(
        audited(s, "setup confirm").await,
        records,
        "and records nothing"
    );

    rig.transfers.release(None).await;
    tuple_written(s, &setup).await;
    assert!(s.deployment_tuple(&setup).await.unwrap().is_some());
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while last_outcome(s).await != Some(true) {
        assert!(std::time::Instant::now() < until, "the outcome is ok");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (status, headers, _) = crate::admin_tests::send_as(
        &rig.app,
        "GET",
        &format!("/setup/{setup}/confirm/transfer"),
        None,
        &ada,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // **Confirm's own page draws Check the model next** (Spec 6.2, step 4).
    assert_eq!(
        headers.get("HX-Redirect").and_then(|v| v.to_str().ok()),
        Some(format!("/setup/{setup}/confirm").as_str())
    );
}

/// **A failed file is named and the setup stays open; Confirm again
/// resumes** (Spec 6.2, step 4): the held transfer ended with its first file
/// failed writes no tuple, its outcome `failed`, and the page names the
/// file's reason, offers "Confirm again" and stops re-fetching, its
/// fragment linking to the Confirm page; Confirm again, answered at once,
/// writes the tuple.
///
/// Perturbation: draw no link in an ended transfer's fragment, and the
/// fragment leaves no way to the form.
#[tokio::test]
async fn a_failed_file_writes_no_tuple_and_confirm_again_resumes() {
    let Some((rig, ada, setup, version, _kept)) = at_confirm().await else {
        return;
    };
    let s = rig.store();
    rig.transfers.set(Mode::Held);
    let version = version.to_string();
    let (status, body, _) = post(&rig, &ada, &setup, "confirm", &[("version", &version)]).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    rig.transfers
        .release(Some("the blob's SHA-256 did not match"))
        .await;
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while last_outcome(s).await != Some(false) {
        assert!(std::time::Instant::now() < until, "the outcome is failed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(s.setup(&setup).await.unwrap().unwrap().state, "open");
    assert!(s.deployment_tuple(&setup).await.unwrap().is_none());
    let page = read(&rig.app, &format!("/setup/{setup}/confirm"), &ada).await;
    assert!(page.contains("the blob's SHA-256 did not match"), "{page}");
    assert!(page.contains(">failed<"), "{page}");
    assert!(page.contains("Confirm again"), "{page}");
    assert!(
        !page.contains("/confirm/transfer\""),
        "no re-fetch once ended: {page}"
    );
    // **The fragment that ends the re-fetch leads back to the form**
    // (#276's review), which the running page hid.
    let (status, _, fragment) = crate::admin_tests::send_as(
        &rig.app,
        "GET",
        &format!("/setup/{setup}/confirm/transfer"),
        None,
        &ada,
    )
    .await;
    assert_eq!(status.as_u16(), 286, "the re-fetch ends: {fragment}");
    assert!(
        fragment.contains(&format!(
            r#"<a href="/setup/{setup}/confirm">Confirm again</a>"#
        )),
        "{fragment}"
    );

    rig.transfers.set(Mode::Instant);
    let (status, body, _) = post(&rig, &ada, &setup, "confirm", &[("version", &version)]).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    tuple_written(s, &setup).await;
    assert_eq!(rig.transfers.asked(), 2);
}

/// **Confirm with the admin link down, or a transfer not offered, writes
/// nothing** (Spec 6.2, step 2): each post is refused before any record,
/// saying the link is down, or naming admin-con's reason and `admin-con
/// setup pull`; no transfer row, no tuple and no ask; and the page says so
/// beside Confirm's button. Both name the way on, the models directory set
/// and admin-con restarted, and never a copy by hand as an alternative,
/// since Confirm refuses at the offer before it looks at any file (#276's
/// review).
#[tokio::test]
async fn confirm_refuses_a_link_down_or_a_transfer_not_offered_and_writes_nothing() {
    let Some((rig, ada, setup, version, _kept)) = at_confirm().await else {
        return;
    };
    let s = rig.store();
    let version = version.to_string();
    let before = audited(s, "setup confirm").await;
    rig.transfers.set(Mode::Down);
    let (status, body, _) = post(&rig, &ada, &setup, "confirm", &[("version", &version)]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(body.contains("admin link is down"), "{body}");
    let page = read(&rig.app, &format!("/setup/{setup}/confirm"), &ada).await;
    assert!(page.contains("admin link is down"), "{page}");

    rig.transfers
        .set(Mode::NotOffered(Some("missing".to_owned())));
    let (status, body, _) = post(&rig, &ada, &setup, "confirm", &[("version", &version)]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body.contains("its models directory does not exist"),
        "{body}"
    );
    assert!(body.contains("admin-con setup pull"), "{body}");
    assert!(
        body.contains("Set its models directory and restart it, then Confirm again"),
        "{body}"
    );
    assert!(
        !body.contains("or copy the model by hand"),
        "copying by hand never lets Confirm through: {body}"
    );
    let page = read(&rig.app, &format!("/setup/{setup}/confirm"), &ada).await;
    assert!(
        page.contains("Set its models directory and restart it, then Confirm:"),
        "{page}"
    );
    assert!(!page.contains("or copy the model by hand"), "{page}");

    assert_eq!(audited(s, "setup confirm").await, before, "no record");
    assert_eq!(rig.transfers.asked(), 0);
    assert!(s.transfer_of(&setup).await.unwrap().is_none());
    assert!(s.deployment_tuple(&setup).await.unwrap().is_none());
}

/// **A transfer begun and not asked is ended though the store refuses its
/// end** (#276's review): the link gone between the offer and the ask, the
/// post is refused saying the admin link is down; the store refuses the
/// transfer's end twice, and the row still ends `ended` within five seconds,
/// written again; Confirm again is then taken and writes the tuple.
///
/// Perturbation: write the end once, and the row stays `running`, which
/// refuses every later Confirm of the setup until a restart.
#[tokio::test]
async fn a_transfer_begun_and_not_asked_is_ended_though_the_store_refuses_its_end() {
    let Some((rig, ada, setup, version, _kept)) = at_confirm().await else {
        return;
    };
    let s = rig.store();
    let version = version.to_string();
    rig.transfers.set(Mode::GoneAtTheAsk(2));
    let (status, body, _) = post(&rig, &ada, &setup, "confirm", &[("version", &version)]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(body.contains("admin link is down"), "{body}");
    let until = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let row = s.transfer_of(&setup).await.unwrap().expect("the row begun");
        if row.state == "ended" {
            break;
        }
        assert!(
            std::time::Instant::now() < until,
            "the row is {} five seconds after its end was refused",
            row.state
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    rig.transfers.set(Mode::Instant);
    let (status, body, _) = post(&rig, &ada, &setup, "confirm", &[("version", &version)]).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    tuple_written(s, &setup).await;
}

/// **A setup whose version moved during the transfer is refused as stale**
/// (Spec 6.2, step 4): with the transfer held, the placement kept again
/// moves the version; the end landed `done` writes no tuple, its outcome
/// `failed`.
#[tokio::test]
async fn a_version_moved_during_the_transfer_writes_no_tuple() {
    let Some((rig, ada, setup, version, _kept)) = at_confirm().await else {
        return;
    };
    let s = rig.store();
    rig.transfers.set(Mode::Held);
    let (status, body, _) = post(
        &rig,
        &ada,
        &setup,
        "confirm",
        &[("version", &version.to_string())],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    sqlx::query("UPDATE agent_setup SET version = version + 1 WHERE setup_id = $1")
        .bind(&setup)
        .execute(&s.pool)
        .await
        .unwrap();
    rig.transfers.release(None).await;
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while last_outcome(s).await != Some(false) {
        assert!(std::time::Instant::now() < until, "the outcome is failed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(s.setup(&setup).await.unwrap().unwrap().state, "open");
    assert!(s.deployment_tuple(&setup).await.unwrap().is_none());
    refusal_drawn(
        &rig,
        &setup,
        &ada,
        "that row changed since the page was read",
    )
    .await;
}

/// **A stale page asks no transfer** (the fix round of 2026-11-30): a
/// Confirm naming a version the setup no longer holds is refused before
/// any record, and no transfer is asked, so no copy runs to a refusal at
/// its end.
///
/// Perturbation: check the version only at the tuple's write, and the
/// transfer is asked.
#[tokio::test]
async fn a_stale_page_asks_no_transfer() {
    let Some((rig, ada, setup, version, _kept)) = at_confirm().await else {
        return;
    };
    let s = rig.store();
    rig.transfers.set(Mode::Held);
    let records = audited(s, "setup confirm").await;
    let (status, body, _) = post(
        &rig,
        &ada,
        &setup,
        "confirm",
        &[("version", &(version + 1).to_string())],
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("changed since the page was read"), "{body}");
    assert_eq!(rig.transfers.asked(), 0, "no transfer is asked");
    assert_eq!(
        audited(s, "setup confirm").await,
        records,
        "nothing recorded"
    );
    assert!(s.transfer_of(&setup).await.unwrap().is_none());
}

/// **The tuple's write after the transfer re-checks the admin's grant, not
/// their session** (Spec 6.2, the election of 2026-11-29): with the transfer
/// held, the poster's session closed, as the gate closes one gone idle, the
/// end landed `done` writes the tuple; in a second setup, the poster's admin
/// grant withdrawn while its transfer runs, the end writes none, its
/// outcome `failed`.
///
/// Perturbation: check the session as before, and the first tuple is not
/// written.
#[tokio::test]
async fn a_transfer_outliving_its_session_lands_and_one_outliving_the_grant_does_not() {
    let Some((rig, ada, setup, version, _kept)) = at_confirm().await else {
        return;
    };
    let s = rig.store();
    rig.transfers.set(Mode::Held);
    let (status, body, _) = post(
        &rig,
        &ada,
        &setup,
        "confirm",
        &[("version", &version.to_string())],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let person: String = sqlx::query_scalar("SELECT person_id FROM person WHERE name = 'ada'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE session SET closed_at = now() WHERE person_id = $1")
        .bind(&person)
        .execute(&s.pool)
        .await
        .unwrap();
    rig.transfers.release(None).await;
    tuple_written(s, &setup).await;

    // A second admin keeps the store's last-admin rule while the first's
    // grant is withdrawn.
    let (_, bob) = crate::admin_tests::admin(
        &rig.app,
        s,
        &mut crate::passkeys_tests::authenticator(),
        "bob",
    )
    .await;
    let reported = Arc::new(Reported::default());
    *reported.pairing.lock().unwrap() = Some(crate::setup_place_tests::laid_pairing_report());
    let (second, version) = to_confirm(&rig, &reported, &bob, "lena", false, false).await;
    let (status, body, _) = post(
        &rig,
        &bob,
        &second,
        "confirm",
        &[("version", &version.to_string())],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    sqlx::query(
        "UPDATE role_grant SET revoked_at = now() WHERE person_id = \
         (SELECT person_id FROM person WHERE name = 'bob') AND role = 'admin'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    rig.transfers.release(None).await;
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while last_outcome(s).await != Some(false) {
        assert!(std::time::Instant::now() < until, "the outcome is failed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(s.setup(&second).await.unwrap().unwrap().state, "open");
    assert!(s.deployment_tuple(&second).await.unwrap().is_none());
    // A third admin reads the page the withdrawn one no longer can.
    let (_, cleo) = crate::admin_tests::admin(
        &rig.app,
        s,
        &mut crate::passkeys_tests::authenticator(),
        "cleo",
    )
    .await;
    refusal_drawn(&rig, &second, &cleo, "no longer stands").await;
}

/// **The rig's app with the reading surface beside the setup pages**, over
/// the rig's own listener ([`at_confirm_on`]), so a test follows a setup
/// page's link into an agent's pages as one browser would. The directory
/// its config names is kept with it.
fn with_reading(rig: &Rig) -> (axum::Router, tempfile::TempDir) {
    let (listener, authority) = rig.enrollment.as_ref().expect("the rig's listener");
    let dir = crate::test_dir::tempdir().unwrap();
    let policy = crate::surfaces::gate::Policy {
        origin: Some(crate::passkeys_tests::ORIGIN.to_owned()),
        idle: Duration::from_secs(3600),
        absolute: Duration::from_secs(12 * 3600),
        write_bound: Duration::from_secs(60),
        standing: None,
    };
    let reading = crate::surfaces::gate::guard(
        crate::surfaces::script_policy(crate::surfaces::reading::routes(
            crate::surfaces::reading::Seams {
                policy: policy.clone(),
                windows: listener.windows().clone(),
                recheck: crate::agents_tests::TEST_RECHECK,
                asker: listener.clone(),
                authority: authority.clone(),
                cfg: Arc::new(crate::agents_tests::server_config(
                    dir.path(),
                    listener.address(),
                )),
            },
        ))
        .with_state(rig.store().clone()),
        policy,
    );
    (rig.app.clone().merge(reading), dir)
}

/// A person's identity, by name.
async fn person_named(s: &Store, name: &str) -> String {
    sqlx::query_scalar("SELECT person_id FROM person WHERE name = $1")
        .bind(name)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// **The live `operator` grants the person holds on the setup's paired
/// agent**: each grant's identity and author.
async fn operator_grants(s: &Store, person: &str, setup: &str) -> Vec<(String, Option<String>)> {
    sqlx::query_as(
        "SELECT g.grant_id, g.author FROM role_grant g \
         JOIN agent_setup st ON st.agent_id = g.agent_id \
         WHERE g.person_id = $1 AND st.setup_id = $2 AND g.role = 'operator' \
         AND g.revoked_at IS NULL ORDER BY g.granted_at",
    )
    .bind(person)
    .bind(setup)
    .fetch_all(&s.pool)
    .await
    .unwrap()
}

/// How many `grant add` first records the audit holds.
async fn grant_adds(s: &Store) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE action = 'grant add' AND answers IS NULL \
         AND refusal IS NULL",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap()
}

/// **An admin holding no role on the agent is not sent to its pages**
/// (Spec 6.2, 6.3, 6.4; the review of 2026-12-03): after ada confirms, the
/// transfer's fragment sends ada and a second admin, bob, holding no grant
/// on the agent, to the Confirm page, where Check the model stands; once a
/// check passed, the check's fragment sends ada to the agent page with its
/// database open, the next on the path, and bob to the setup's Agent step
/// (CodeRabbit on #400), which links none of the agent's pages; the rail's
/// Agent step on every setup page leads bob to the setup's Agent step,
/// since the agent's pages would answer bob 404, and ada to the agent page.
///
/// Perturbation (measured 2026-12-15, act 2a): send every admin to the
/// agent page with its database open, and bob's redirect is a page that
/// answers 404.
#[tokio::test]
async fn an_admin_holding_no_role_is_not_sent_to_the_agents_pages() {
    let Some((rig, ada, setup, version, _kept)) = at_confirm_on(true).await else {
        return;
    };
    let s = rig.store();
    let (app, _dir) = with_reading(&rig);
    let (status, body, _) = post(
        &rig,
        &ada,
        &setup,
        "confirm",
        &[("version", &version.to_string())],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    tuple_written(s, &setup).await;
    let (agent, _) = s.setup(&setup).await.unwrap().unwrap().paired.unwrap();
    let (_, bob) = crate::admin_tests::admin(
        &rig.app,
        s,
        &mut crate::passkeys_tests::authenticator(),
        "bob",
    )
    .await;
    let redirect = |session: String, fragment: &'static str| {
        let app = rig.app.clone();
        let setup = setup.clone();
        async move {
            let (status, headers, body) = crate::admin_tests::send_as(
                &app,
                "GET",
                &format!("/setup/{setup}/confirm/{fragment}"),
                None,
                &session,
            )
            .await;
            let to = headers
                .get("HX-Redirect")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            (status, to, body)
        }
    };
    let confirm = format!("/setup/{setup}/confirm");
    for session in [&ada, &bob] {
        let (status, to, _) = redirect(session.clone(), "transfer").await;
        assert_eq!(
            (status, to.as_deref()),
            (StatusCode::OK, Some(confirm.as_str()))
        );
    }
    let tuple = s.deployment_tuple(&setup).await.unwrap().unwrap().tuple_id;
    let ada_id: String = sqlx::query_scalar("SELECT person_id FROM person WHERE name = 'ada'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    s.keep_model_check(
        "au-00000000000000c1",
        &tuple,
        agent.as_str(),
        &ada_id,
        chrono::Utc::now(),
        Some(0),
        &crate::store::model_check::CheckOutcome::Checked {
            file_type: crate::store::tuple::FileType::Bf16,
            files: 2,
            artifact: "m-00001-of-00002.gguf".into(),
        },
    )
    .await
    .unwrap();
    // **A passed check leads on to the agent's database** (Spec 6.2, 6.3):
    // the agent page with its database open for ada, who holds a role on
    // it, the setup's Agent step for bob.
    let (status, to, _) = redirect(ada.clone(), "check").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(to, Some(format!("/agents/{agent}/loop?database=open")));
    let (status, to, body) = redirect(bob.clone(), "check").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(to, Some(format!("/setup/{setup}/agent")));
    // The Confirm page drawn after the check passed links bob to the
    // setup's Agent step and none of the agent's pages.
    let landed = read(&app, &confirm, &bob).await;
    assert!(
        landed.contains(&format!(
            "href=\"/setup/{setup}/agent\">Go to the Agent step"
        )) && !landed.contains(&format!("/agents/{agent}/loop"))
            && !landed.contains(&format!("/agents/{agent}/cycle"))
            && !landed.contains(&format!("/agents/{agent}/prepare\"")),
        "{landed}"
    );
    let step = read(&app, &format!("/setup/{setup}/agent"), &bob).await;
    assert!(
        step.contains("<a class=\"step here\" href=")
            && !step.contains(&format!("/agents/{agent}/loop"))
            && !step.contains(&format!("/agents/{agent}/cycle")),
        "{step}"
    );
    // **The rail's Agent step** leads ada to the agent page and bob to the
    // setup's Agent step, on every setup page, and no step is named
    // Prepare state or Loop.
    let step = |href: String, title: &str| format!("href=\"{href}\">{title}</a>");
    for (session, at) in [
        (&ada, format!("/agents/{agent}")),
        (&bob, format!("/setup/{setup}")),
    ] {
        let agent_at = if at.starts_with("/agents") {
            format!("{at}/cycle")
        } else {
            format!("{at}/agent")
        };
        for page in ["models", "placement", "confirm", "agent"] {
            let shown = read(&app, &format!("/setup/{setup}/{page}"), session).await;
            assert!(
                shown.contains(&step(agent_at.clone(), "Agent")),
                "{page}: {shown}"
            );
            assert!(
                !shown.contains(">Prepare state</a>") && !shown.contains(">Loop</a>"),
                "{page}: {shown}"
            );
        }
    }
}

/// **The person who confirms an agent opens the agent page the Agent step
/// links** (Spec 6.2): an admin, holding no grant on the agent, confirms
/// the setup, follows the Agent step's link to the agent page, and
/// the page answers, naming `operator` among their roles; the grant is
/// theirs, authored by them, and audited as a grant is, a `grant add`
/// whose target is the grant and whose outcome is `ok`, by the person.
///
/// Perturbation: write no grant at Confirm, as main did before this act,
/// and the loop page answers "no such agent" (404).
#[tokio::test]
async fn the_person_who_confirms_opens_the_agent_page_the_agent_step_links() {
    let Some((rig, ada, setup, version, _kept)) = at_confirm_on(true).await else {
        return;
    };
    let s = rig.store();
    let (app, _dir) = with_reading(&rig);
    let person = person_named(s, "ada").await;
    assert!(operator_grants(s, &person, &setup).await.is_empty());
    let (status, body, _) = post(
        &rig,
        &ada,
        &setup,
        "confirm",
        &[("version", &version.to_string())],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    tuple_written(s, &setup).await;

    let build = read(&app, &format!("/setup/{setup}/agent"), &ada).await;
    let href = build
        .split("<a href=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .find(|href| href.starts_with("/agents/") && href.ends_with("/cycle"))
        .unwrap_or_else(|| panic!("the Agent step links no agent page: {build}"))
        .to_owned();
    let (status, _, page) = crate::admin_tests::send_as(&app, "GET", &href, None, &ada).await;
    assert_eq!(status, StatusCode::OK, "{href}: {page}");
    assert!(page.contains("your roles: operator"), "{page}");

    let grants = operator_grants(s, &person, &setup).await;
    assert_eq!(grants.len(), 1, "{grants:?}");
    let (grant, author) = &grants[0];
    assert_eq!(author.as_deref(), Some(person.as_str()), "authored by them");
    let audited: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT f.method, f.person_id, o.outcome FROM audit f \
         LEFT JOIN audit o ON o.answers = f.audit_id \
         WHERE f.action = 'grant add' AND f.target_kind = 'grant' AND f.target_id = $1 \
         AND f.answers IS NULL",
    )
    .bind(grant)
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        audited,
        vec![(
            "session".to_owned(),
            Some(person.clone()),
            Some("ok".to_owned())
        )],
        "one grant add, by the person, ok"
    );
}

/// **The Agent tab opens the agent page in its grid** (Spec 6.3; the
/// operator's walk notes 7 and 8, his design of 2026-12-15): once Confirm
/// stands and the box is paired, the setup's last step is named Agent and
/// opens the agent page, the data cycle since 2026-12-24 (Spec 6.5, act
/// (e), R0), whose rail marks the Agent tab; the ring and the database
/// carry the same rail, Agent after Confirm, and the board's left column
/// holds the deployment record as Confirm locked it.
///
/// Perturbation (measured 2026-12-15, act 2a): leave the step on the
/// setup's Agent step, and the rail's Agent links no agent page.
#[tokio::test]
async fn the_agent_tab_opens_the_agent_page_in_its_grid() {
    let Some((rig, ada, setup, version, _kept)) = at_confirm_on(true).await else {
        return;
    };
    let s = rig.store();
    let (app, _dir) = with_reading(&rig);
    let (status, body, _) = post(
        &rig,
        &ada,
        &setup,
        "confirm",
        &[("version", &version.to_string())],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    tuple_written(s, &setup).await;
    let agent = s
        .setup(&setup)
        .await
        .unwrap()
        .expect("the setup")
        .paired
        .expect("paired")
        .0;
    let confirmed = s
        .deployment_tuple(&setup)
        .await
        .unwrap()
        .expect("confirmed");
    let href = format!("/agents/{agent}/cycle");
    let looped = format!("/agents/{agent}/loop");

    let models = read(&app, &format!("/setup/{setup}/models"), &ada).await;
    assert!(
        models.contains(&format!("<a class=\"step\" href=\"{href}\">Agent</a>")),
        "{models}"
    );
    let (status, _, cycle) = crate::admin_tests::send_as(&app, "GET", &href, None, &ada).await;
    assert_eq!(status, StatusCode::OK, "{cycle}");
    assert!(
        crate::loop_tests::decoded(&cycle)
            .contains(&format!("<a class=\"step here\" href=\"{href}\">Agent</a>")),
        "the data cycle marks the Agent tab: {cycle}"
    );
    let (status, _, page) = crate::admin_tests::send_as(&app, "GET", &looped, None, &ada).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = crate::loop_tests::decoded(&page);
    assert!(
        page.contains(&format!("<a class=\"step here\" href=\"{href}\">Agent</a>")),
        "{page}"
    );
    // **The database carries the same rail** (Spec 6.3), Agent marked after
    // Confirm, the last step.
    let database = format!("/agents/{agent}/loop?database=open");
    let (status, _, shown) = crate::admin_tests::send_as(&app, "GET", &database, None, &ada).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    let rail = shown
        .split("<nav class=\"rail\"")
        .nth(1)
        .and_then(|r| r.split("</nav>").next())
        .expect("the rail");
    let (confirm_at, agent_at) = (
        rail.find(">Confirm</a>").expect("Confirm"),
        rail.find(&format!("<a class=\"step here\" href=\"{href}\">Agent</a>"))
            .expect("Agent, marked"),
    );
    assert!(confirm_at < agent_at, "{rail}");
    assert!(
        page.contains(&format!(
            "<a class=\"step\" href=\"/setup/{setup}/models\">Models</a>"
        )),
        "{page}"
    );
    // **The record** stands on the board's left column, and the ring's model
    // passes hold it too (act 2b).
    let board = format!("{looped}?board=open");
    let (status, _, board) = crate::admin_tests::send_as(&app, "GET", &board, None, &ada).await;
    assert_eq!(status, StatusCode::OK, "{board}");
    let board = crate::loop_tests::decoded(&board);
    let record = &board[board.find("id=\"deployment-record\"").expect("the record")..];
    let record = &record[..record.find("</details>").expect("its end")];
    let (status, _, ring) =
        crate::admin_tests::send_as(&app, "GET", &format!("{looped}?step=model"), None, &ada).await;
    assert_eq!(status, StatusCode::OK, "{ring}");
    let ring = crate::loop_tests::decoded(&ring);
    let model = &ring[ring.find("id=\"ring-model\"").expect("the model panel")..];
    let model = &model[..model.find("</section>").expect("its end")];
    for fact in [
        format!("<dt>tuple</dt><dd><span>{}</span></dd>", confirmed.tuple_id),
        format!(
            "<dt>context length</dt><dd><span>{} tokens</span></dd>",
            confirmed.tuple.context_length
        ),
    ] {
        assert!(model.contains(&fact), "{fact}: {model}");
    }
    for mark in [
        format!(
            "<th>tuple</th><td class=\"mono\">{}</td>",
            confirmed.tuple_id
        ),
        format!(
            "<th>context length</th><td class=\"mono\">{} tokens</td>",
            confirmed.tuple.context_length
        ),
        format!("{}</td>", confirmed.tuple.decoder.choice),
    ] {
        assert!(record.contains(&mark), "{mark}: {record}");
    }
    assert!(
        page.contains(&format!(
            "<span class=\"pill\">{}</span>",
            confirmed.tuple.decoder.choice
        )),
        "{page}"
    );
}

/// **An open `replace box` setup hides no confirmed record** (Spec 6.3;
/// the review of 2026-12-03): a setup begun since, paired to the same agent
/// as `replace box` and still open, is the setup the rail shows, and the
/// deployment record is still the confirmed setup's tuple.
///
/// Perturbation: read the record from the latest setup begun, and the page
/// says no tuple is confirmed.
#[tokio::test]
async fn an_open_replacement_setup_hides_no_confirmed_record() {
    let Some((rig, ada, setup, version, _kept)) = at_confirm_on(true).await else {
        return;
    };
    let s = rig.store();
    let (app, _dir) = with_reading(&rig);
    let (status, body, _) = post(
        &rig,
        &ada,
        &setup,
        "confirm",
        &[("version", &version.to_string())],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    tuple_written(s, &setup).await;
    let first = s.setup(&setup).await.unwrap().expect("the setup");
    let agent = first.paired.clone().expect("paired").0;
    let confirmed = s
        .deployment_tuple(&setup)
        .await
        .unwrap()
        .expect("confirmed");
    // **The replacement as the exchange leaves it**: a new open setup of
    // the same name, begun later, its row the agent's, paired as `replace
    // box`. Written by SQL, since this test is of the page and not of the
    // exchange.
    let replacement = s.mint_key("st").await.unwrap();
    sqlx::query(
        "INSERT INTO agent_setup (setup_id, name, begun_by, begun_at, agent_id, paired_as, paired_at) \
         SELECT $1, name, begun_by, begun_at + interval '1 minute', agent_id, 'replace box', now() \
         FROM agent_setup WHERE setup_id = $2",
    )
    .bind(&replacement)
    .bind(&setup)
    .execute(&s.pool)
    .await
    .unwrap();
    let shown = s.setup_of_agent(&agent).await.unwrap().expect("a setup");
    assert_eq!(
        shown.setup_id, replacement,
        "the rail's setup is the open one"
    );
    assert_eq!(shown.state, "open");
    let href = format!("/agents/{agent}/loop?board=open");
    let (status, _, page) = crate::admin_tests::send_as(&app, "GET", &href, None, &ada).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = crate::loop_tests::decoded(&page);
    assert!(
        !page.contains(crate::surfaces::loop_grid::RECORD_NONE),
        "{page}"
    );
    let record = &page[page.find("id=\"deployment-record\"").expect("the record")..];
    let record = &record[..record.find("</details>").expect("its end")];
    assert!(
        record.contains(&format!(
            "<th>tuple</th><td class=\"mono\">{}</td>",
            confirmed.tuple_id
        )),
        "{record}"
    );
}

/// **A grant held is not granted again** (Spec 6.2): where the confirming
/// person already holds a live `operator` grant on the agent, Confirm
/// writes the tuple, its outcome `ok`, and no second grant and no `grant
/// add` record.
///
/// Perturbation: drop the check for a grant held, and the second grant
/// meets the one-live-grant index, so the tuple is not written.
#[tokio::test]
async fn a_grant_held_is_not_granted_again() {
    let Some((rig, ada, setup, version, _kept)) = at_confirm().await else {
        return;
    };
    let s = rig.store();
    let person = person_named(s, "ada").await;
    sqlx::query(
        "INSERT INTO role_grant (person_id, role, agent_id) \
         SELECT $1, 'operator', agent_id FROM agent_setup WHERE setup_id = $2",
    )
    .bind(&person)
    .bind(&setup)
    .execute(&s.pool)
    .await
    .unwrap();
    let held = operator_grants(s, &person, &setup).await;
    assert_eq!(held.len(), 1);
    let adds = grant_adds(s).await;
    let (status, body, _) = post(
        &rig,
        &ada,
        &setup,
        "confirm",
        &[("version", &version.to_string())],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    tuple_written(s, &setup).await;
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while last_outcome(s).await != Some(true) {
        assert!(std::time::Instant::now() < until, "the outcome is ok");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        operator_grants(s, &person, &setup).await,
        held,
        "the one held"
    );
    assert_eq!(grant_adds(s).await, adds, "no grant add recorded");
}

/// **A refused tuple grants nothing** (Spec 6.2): a setup whose version
/// moved while its transfer ran is refused at the tuple's write, and the
/// confirming person is granted nothing and no `grant add` is recorded.
///
/// Perturbation: write the grant in a transaction of its own before the
/// tuple's, and the refused Confirm leaves a grant.
#[tokio::test]
async fn a_refused_tuple_grants_nothing() {
    let Some((rig, ada, setup, version, _kept)) = at_confirm().await else {
        return;
    };
    let s = rig.store();
    let person = person_named(s, "ada").await;
    let adds = grant_adds(s).await;
    rig.transfers.set(Mode::Held);
    let (status, body, _) = post(
        &rig,
        &ada,
        &setup,
        "confirm",
        &[("version", &version.to_string())],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    sqlx::query("UPDATE agent_setup SET version = version + 1 WHERE setup_id = $1")
        .bind(&setup)
        .execute(&s.pool)
        .await
        .unwrap();
    rig.transfers.release(None).await;
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while last_outcome(s).await != Some(false) {
        assert!(std::time::Instant::now() < until, "the outcome is failed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(s.deployment_tuple(&setup).await.unwrap().is_none());
    assert!(operator_grants(s, &person, &setup).await.is_empty());
    assert_eq!(grant_adds(s).await, adds, "no grant add recorded");
}
