//! conforms: web-check-the-model-follows-confirm-in-confirms-own-pane-and-once-passed-leads-to-the-loop-page
//! conforms: web-each-models-check-is-kept-against-the-tuple-and-the-latest-stands
//! conforms: web-an-agents-load-is-refused-while-its-tuple-has-no-model-checked
//!
//! **Check the model and the load it gates** (Spec 6.2 and 7.6; the
//! operator's ruling of 2026-12-10, Q2; migration `0066`). The pane's tests
//! stand [`CheckStand`] in for the listener, answering as a test sets it;
//! the gate's test runs the real listener with an enrolled box's admin
//! connection, the stand handing the page's check to it.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use futures::future::BoxFuture;
use serde_json::json;

use crate::agents_tests::Heartbeating;
use crate::link::checks::{CheckAsk, CheckAsked};
use crate::link::frames::{FromClient, ToClient, VerbFault, VerbOutcome};
use crate::link::listener::{Asker, Listener, VerbError};
use crate::setup_place_tests::{Reported, confirmed, laid_pairing_report, post, read};
use crate::store::Store;
use crate::store::key::AgentId;
use crate::store::model_check::CheckOutcome;

/// **What the stand answers a check**: admin's outcome at its exit, or a
/// refusal the listener would give, made fresh for each ask.
#[derive(Clone)]
pub(crate) enum Answering {
    Outcome(i32, serde_json::Value),
    Fault(&'static str),
    Unanswered,
    NotGranted,
    Shed,
}

/// **The model's check, stood in** (this module's doc): whether the agent's
/// admin-con takes it, what it answers, and whether the answer is held
/// until a test lets it go. With a listener set, every ask is the
/// listener's.
pub(crate) struct CheckStand {
    takes: Mutex<Option<bool>>,
    /// Whether a standing connection's ceiling carries `check-model`.
    ceiling: Mutex<bool>,
    answering: Mutex<Answering>,
    hold: tokio::sync::watch::Sender<bool>,
    listener: Mutex<Option<Listener>>,
    pub(crate) asked: AtomicUsize,
    /// The first record of each ask the stand answered itself.
    pub(crate) firsts: Mutex<Vec<String>>,
}

impl CheckStand {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            takes: Mutex::new(Some(true)),
            ceiling: Mutex::new(true),
            answering: Mutex::new(Answering::Outcome(
                0,
                json!({"kind": "model_checked", "file_type": "bf16", "files": 2,
                       "artifact": "models--org--split/snapshots/x/m-00001-of-00002.gguf"}),
            )),
            hold: tokio::sync::watch::channel(false).0,
            listener: Mutex::new(None),
            asked: AtomicUsize::new(0),
            firsts: Mutex::new(Vec::new()),
        })
    }

    pub(crate) fn takes_as(&self, takes: Option<bool>) {
        *self.takes.lock().unwrap() = takes;
    }

    /// Whether a standing connection's ceiling carries `check-model`.
    pub(crate) fn carries_as(&self, carries: bool) {
        *self.ceiling.lock().unwrap() = carries;
    }

    pub(crate) fn answer(&self, answering: Answering) {
        *self.answering.lock().unwrap() = answering;
    }

    /// Hold every answer until [`CheckStand::release`].
    pub(crate) fn hold(&self) {
        self.hold.send_replace(true);
    }

    pub(crate) fn release(&self) {
        self.hold.send_replace(false);
    }

    /// Hand every ask to the listener.
    pub(crate) fn through(&self, listener: Listener) {
        *self.listener.lock().unwrap() = Some(listener);
    }
}

impl CheckAsk for CheckStand {
    fn takes(&self, agent: &AgentId) -> Option<bool> {
        match self.listener.lock().unwrap().as_ref() {
            Some(listener) => listener.takes_checks(agent),
            None => *self.takes.lock().unwrap(),
        }
    }

    /// The listener's ceiling where asks go through it, else the stand's
    /// wherever a connection stands.
    fn carries(&self, agent: &AgentId) -> Option<bool> {
        match self.listener.lock().unwrap().as_ref() {
            Some(listener) => listener.carries(agent),
            None => self
                .takes
                .lock()
                .unwrap()
                .map(|_| *self.ceiling.lock().unwrap()),
        }
    }

    fn ask(&self, asker: Asker, agent: AgentId) -> BoxFuture<'_, Result<CheckAsked, VerbError>> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let listener = self.listener.lock().unwrap().clone();
        if let Some(listener) = listener {
            return Box::pin(async move { CheckAsk::ask(&listener, asker, agent).await });
        }
        let answering = self.answering.lock().unwrap().clone();
        let mut held = self.hold.subscribe();
        Box::pin(async move {
            if matches!(answering, Answering::NotGranted) {
                return Err(VerbError::NotGranted {
                    verb: "check-model".into(),
                });
            }
            if matches!(answering, Answering::Shed) {
                return Err(VerbError::Shed);
            }
            let mut bytes = [0u8; 8];
            getrandom::fill(&mut bytes).unwrap();
            let first = format!("au-{}", crate::store::identity::hex(&bytes));
            self.firsts.lock().unwrap().push(first.clone());
            let answer: BoxFuture<'static, Result<VerbOutcome, VerbError>> = Box::pin(async move {
                while *held.borrow_and_update() {
                    if held.changed().await.is_err() {
                        break;
                    }
                }
                match answering {
                    Answering::Outcome(exit, object) => Ok(VerbOutcome {
                        verb: "check-model".into(),
                        agent: "karl".into(),
                        exit_code: Some(exit),
                        answer: Some(object),
                        raw_stdout: None,
                        stderr: None,
                        took: None,
                    }),
                    Answering::Fault(kind) => Err(VerbError::Fault(VerbFault {
                        kind: kind.into(),
                        message: "the stand's fault".into(),
                    })),
                    Answering::Unanswered => Err(VerbError::Unanswered),
                    Answering::NotGranted | Answering::Shed => unreachable!(),
                }
            });
            Ok(CheckAsked {
                first,
                at: chrono::Utc::now(),
                answer,
            })
        })
    }
}

/// The tuple's latest check, once one is kept within ten seconds whose
/// first record is not one of `seen`.
async fn kept_after(
    s: &Store,
    tuple: &str,
    seen: &[String],
) -> crate::store::model_check::ModelCheck {
    for _ in 0..200 {
        if let Some(check) = s.latest_model_check(tuple).await.unwrap()
            && !seen.contains(&check.first_record)
        {
            return check;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("no new check of {tuple} was kept within ten seconds");
}

/// **The next `verb` frame naming `verb`**, other frames passed over: its
/// id.
async fn verb_named(admin_con: &mut Heartbeating, verb: &str) -> u64 {
    loop {
        match admin_con.recv().await {
            Some(ToClient::Verb {
                id, verb: named, ..
            }) if named == verb => return id,
            Some(_) => {}
            None => panic!("no {verb} frame within five seconds"),
        }
    }
}

/// Admin's answer to the verb `id`.
fn answered(admin_con: &Heartbeating, id: u64, outcome: VerbOutcome) {
    admin_con.send(FromClient::Verb {
        id,
        outcome: Some(outcome),
        error: None,
    });
}

/// Whether a `verb` frame naming `verb` arrives within `within`.
async fn asked_within(admin_con: &mut Heartbeating, verb: &str, within: Duration) -> bool {
    let until = tokio::time::Instant::now() + within;
    loop {
        match tokio::time::timeout_at(until, admin_con.inbox.recv()).await {
            Err(_) | Ok(None) => return false,
            Ok(Some(ToClient::Verb { verb: named, .. })) if named == verb => return true,
            Ok(Some(_)) => {}
        }
    }
}

/// The setup's tuple's identity.
async fn tuple_of(s: &Store, setup: &str) -> String {
    s.deployment_tuple(setup).await.unwrap().unwrap().tuple_id
}

/// The check's fragment: its status, its `HX-Redirect` and its body.
async fn fragment(
    rig: &crate::setup_tests::Rig,
    setup: &str,
    session: &str,
) -> (StatusCode, Option<String>, String) {
    let (status, headers, body) = crate::admin_tests::send_as(
        &rig.app,
        "GET",
        &format!("/setup/{setup}/confirm/check"),
        None,
        session,
    )
    .await;
    let redirect = headers
        .get("HX-Redirect")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    (status, redirect, body)
}

/// **Check the model follows Confirm in Confirm's own pane, and once passed
/// leads to the agent's Loop page** (Spec 6.2, steps 1 to 4; the operator's
/// ruling of 2026-12-10, Q2): once confirmed, the pane offers Check the
/// model; its post answers at once, to the Confirm page; while the check
/// runs the pane draws it running with no form and polls, its fragment
/// answering 200, and a second post is refused 409 with nothing asked; the
/// answer `model_checked` at exit 0 is kept against the tuple, by the
/// person, and the fragment then leads to the agent's Prepare state page,
/// the next on the path (Spec 6.4); the page draws the
/// pass, the file type and the files read, and the way on, with no form.
///
/// Perturbations (each measured 2026-12-10): take no place for the tuple,
/// and the second post is asked; keep no row, and no check is kept.
#[tokio::test]
async fn check_the_model_follows_confirm_and_once_passed_leads_to_prepare_state() {
    let reported = Arc::new(Reported::default());
    *reported.pairing.lock().unwrap() = Some(laid_pairing_report());
    let Some((rig, _fake, _, _cache)) =
        crate::setup_models_tests::rig_boxed(true, reported.clone()).await
    else {
        return;
    };
    let s = rig.store();
    let _identities = crate::hugging_face::base_identity::BaseIdentities::start(
        s.clone(),
        rig.puller.cache().cloned(),
        rig.puller.verified(),
    );
    let (_, ada) = crate::admin_tests::admin(
        &rig.app,
        s,
        &mut crate::passkeys_tests::authenticator(),
        "ada",
    )
    .await;
    let setup = confirmed(&rig, &reported, &ada, "karl", false).await;
    crate::laid_report_tests::laid(s, &setup).await;
    let tuple = tuple_of(s, &setup).await;
    let confirm = format!("/setup/{setup}/confirm");
    let action = format!(r#"action="/setup/{setup}/confirm/check""#);

    let page = read(&rig.app, &confirm, &ada).await;
    assert!(page.contains("<h3>Check the model</h3>"), "{page}");
    assert!(page.contains(&action), "{page}");
    assert!(page.contains(">Check the model</button>"), "{page}");
    // The pane says whom the check holds: a first load through this
    // server, and not a load made at the box's console (CodeRabbit on #400).
    assert!(
        page.contains("before its first load through this server")
            && page.contains("console after that records no first load"),
        "{page}"
    );

    rig.checks.hold();
    let (status, body, location) = post(&rig, &ada, &setup, "confirm/check", &[]).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(location.as_deref(), Some(confirm.as_str()));
    let running = read(&rig.app, &confirm, &ada).await;
    assert!(running.contains(">running</span>"), "{running}");
    assert!(
        running.contains(&format!(
            r#"hx-get="/setup/{setup}/confirm/check" hx-trigger="every 3s""#
        )),
        "{running}"
    );
    assert!(
        !running.contains(&action),
        "no form while it runs: {running}"
    );
    let (status, redirect, body) = fragment(&rig, &setup, &ada).await;
    assert_eq!((status, redirect), (StatusCode::OK, None), "{body}");
    assert!(body.contains(">running</span>"), "{body}");
    let (status, body, _) = post(&rig, &ada, &setup, "confirm/check", &[]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("a check of this tuple runs"), "{body}");
    assert_eq!(rig.checks.asked.load(Ordering::SeqCst), 1);

    rig.checks.release();
    let kept = kept_after(s, &tuple, &[]).await;
    assert!(kept.passed(), "{kept:?}");
    assert_eq!(kept.first_record, rig.checks.firsts.lock().unwrap()[0]);
    let ada_id: String = sqlx::query_scalar("SELECT person_id FROM person WHERE name = 'ada'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(kept.person_id, ada_id);
    // The place is given up once the row is written.
    let mut redirect = None;
    for _ in 0..100 {
        let (status, to, body) = fragment(&rig, &setup, &ada).await;
        if let Some(to) = to {
            assert_eq!(status, StatusCode::OK, "{body}");
            redirect = Some(to);
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let redirect = redirect.expect("the fragment leads on once the check passed");
    assert!(
        redirect.starts_with("/agents/ag-") && redirect.ends_with("/prepare"),
        "{redirect}"
    );
    let passed = read(&rig.app, &confirm, &ada).await;
    assert!(passed.contains(">passed</span>"), "{passed}");
    assert!(passed.contains("<td class=\"mono\">bf16</td>"), "{passed}");
    assert!(
        passed.contains(&format!(r#"<a href="{redirect}">"#)),
        "{passed}"
    );
    assert!(!passed.contains(&action), "no form once passed: {passed}");
    assert!(!passed.contains("hx-trigger=\"every 3s\""), "{passed}");
}

/// **Each check's outcome is kept against the tuple, the latest standing,
/// and one that did not pass is named, with Check the model again** (Spec
/// 6.2, steps 3 and 4): a mismatch of the base's SHA-256 shows the check,
/// the declared and found values and the path; an unread base its path
/// and reason, a NUL in it written `\u0000`; admin's other refusal and admin-con's `busy` are refused in
/// words; admin-con's `fault` a fault; an answer that never came unknown.
/// Each is one row of its kind, the latest standing, and the pane offers the
/// check again. A refusal before the ask (the person's roles not carrying
/// `check-model`) keeps no row and is drawn on the page.
///
/// Perturbations (measured 2026-12-10): read admin-con's `busy` as a
/// fault, and its row's kind is `fault`; keep a NUL as sent, and the row
/// of the reason holding one is never kept; name no later setup, and a
/// superseded setup's pane offers the check; redirect a passed check
/// before its supersession is read, and the superseded setup's passed pane
/// answers an `HX-Redirect`; draw the way on for a superseded pass, and the
/// pane links to the Loop page.
#[tokio::test]
async fn each_check_is_kept_and_one_not_passed_is_named_and_offered_again() {
    let reported = Arc::new(Reported::default());
    *reported.pairing.lock().unwrap() = Some(laid_pairing_report());
    let Some((rig, _fake, _, _cache)) =
        crate::setup_models_tests::rig_boxed(true, reported.clone()).await
    else {
        return;
    };
    let s = rig.store();
    let _identities = crate::hugging_face::base_identity::BaseIdentities::start(
        s.clone(),
        rig.puller.cache().cloned(),
        rig.puller.verified(),
    );
    let (ada_id, ada) = crate::admin_tests::admin(
        &rig.app,
        s,
        &mut crate::passkeys_tests::authenticator(),
        "ada",
    )
    .await;
    let setup = confirmed(&rig, &reported, &ada, "karl", false).await;
    crate::laid_report_tests::laid(s, &setup).await;
    let tuple = tuple_of(s, &setup).await;
    let confirm = format!("/setup/{setup}/confirm");
    let sha = "a".repeat(64);
    let cases: Vec<(Answering, &str, Vec<&str>)> = vec![
        (
            Answering::Outcome(
                1,
                json!({"kind": "model_mismatch", "check": "base-sha256", "declared": sha,
                       "found": "b".repeat(64), "path": "m-00002-of-00002.gguf"}),
            ),
            "model_mismatch",
            vec![
                "the base's SHA-256 on the box is not the declared one",
                "base-sha256",
                "m-00002-of-00002.gguf",
            ],
        ),
        (
            Answering::Outcome(
                1,
                json!({"kind": "model_unread", "path": "m-00001-of-00002.gguf",
                       "reason": "the header runs past its bound"}),
            ),
            "model_unread",
            vec![
                "the check could not read the base",
                "the header runs past its bound: not a word of the contract's list, said as admin sent it",
            ],
        ),
        // **Each reason of the contract's list is said in plain words**
        // (contract section 8.13, WeaverAgent #757).
        (
            Answering::Outcome(
                1,
                json!({"kind": "model_unread", "path": "m-00001-of-00002.gguf",
                       "reason": "header-bound"}),
            ),
            "model_unread",
            vec!["header-bound: a header runs past 100,000,000 bytes"],
        ),
        // **A mismatch's found value as the contract says it**: a GGUF's
        // file type in decimal, and at a digest of the wrong shape the two
        // counts.
        (
            Answering::Outcome(
                1,
                json!({"kind": "model_mismatch", "check": "file-type", "declared": "bf16",
                       "found": "1", "path": "m-00001-of-00002.gguf"}),
            ),
            "model_mismatch",
            vec!["1, a GGUF's general.file_type or a safetensors dtype of that name"],
        ),
        (
            Answering::Outcome(
                1,
                json!({"kind": "model_mismatch", "check": "base-sha256", "declared": "1",
                       "found": "2", "path": "m-00001-of-00002.gguf"}),
            ),
            "model_mismatch",
            vec!["1 digests", "2 files"],
        ),
        // A reason holding a NUL, which PostgreSQL's text holds none of,
        // is kept with it written out (CodeRabbit on #400).
        (
            Answering::Outcome(
                1,
                json!({"kind": "model_unread", "path": "m-00001-of-00002.gguf",
                       "reason": "the header\u{0}stops"}),
            ),
            "model_unread",
            vec!["the header\\u0000stops"],
        ),
        (
            Answering::Outcome(
                1,
                json!({"kind": "artifact_unresolvable", "message": "no such file"}),
            ),
            "refused",
            vec!["refused: artifact_unresolvable: no such file"],
        ),
        (
            Answering::Fault(VerbFault::BUSY),
            "refused",
            vec!["refused: busy: the stand's fault"],
        ),
        (
            Answering::Fault(VerbFault::FAULT),
            "fault",
            vec!["a fault: fault: the stand's fault"],
        ),
        (
            Answering::Unanswered,
            "unknown",
            vec!["its outcome is unknown"],
        ),
    ];
    let mut seen = Vec::new();
    for (answering, kind, shown) in cases {
        rig.checks.answer(answering);
        let (status, body, _) = post(&rig, &ada, &setup, "confirm/check", &[]).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{kind}: {body}");
        let kept = kept_after(s, &tuple, &seen).await;
        seen.push(kept.first_record.clone());
        let stored: String =
            sqlx::query_scalar("SELECT kind FROM model_check WHERE first_record = $1")
                .bind(&kept.first_record)
                .fetch_one(&s.pool)
                .await
                .unwrap();
        assert_eq!(stored, kind);
        assert!(!kept.passed());
        // Wait for the place to go, so the page offers the check again.
        let mut page = String::new();
        for _ in 0..100 {
            page = read(&rig.app, &confirm, &ada).await;
            if page.contains(">Check the model again</button>") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(page.contains(">not passed</span>"), "{kind}: {page}");
        assert!(
            page.contains(">Check the model again</button>"),
            "{kind}: {page}"
        );
        for words in shown {
            assert!(page.contains(words), "{kind}: {words}: {page}");
        }
    }
    let count = |s: Store| async move {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM model_check")
            .fetch_one(&s.pool)
            .await
            .unwrap()
    };
    assert_eq!(count(s.clone()).await, 10);
    rig.checks.answer(Answering::NotGranted);
    let (status, body, _) = post(&rig, &ada, &setup, "confirm/check", &[]).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(body.contains("do not carry check-model"), "{body}");
    assert_eq!(
        count(s.clone()).await,
        10,
        "a refusal before the ask keeps no row"
    );
    // **An ask shed before anything was sent is 503, to try again**, as a
    // verb's post answers it, with no row (CodeRabbit on #400).
    rig.checks.answer(Answering::Shed);
    let (status, body, _) = post(&rig, &ada, &setup, "confirm/check", &[]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(body.contains("ask it again shortly"), "{body}");
    assert_eq!(count(s.clone()).await, 10, "a shed ask keeps no row");
    // **A superseded setup's page asks nothing** (CodeRabbit on #400): a
    // later setup of the agent, confirmed a second later, holds the tuple
    // the box lays, so the earlier setup's post is refused 409 before the
    // ask and keeps no row.
    let later = "st-00000000000000aa";
    let later_tuple = "dt-00000000000000aa";
    for sql in [
        "INSERT INTO agent_setup SELECT (jsonb_populate_record(NULL::agent_setup, \
         to_jsonb(a) || jsonb_build_object('setup_id', $2::text))).* \
         FROM agent_setup a WHERE setup_id = $1",
        "INSERT INTO deployment_tuple SELECT (jsonb_populate_record(NULL::deployment_tuple, \
         to_jsonb(t) || jsonb_build_object('setup_id', $2::text, 'tuple_id', $3::text, \
         'confirmed_at', t.confirmed_at + interval '1 second'))).* \
         FROM deployment_tuple t WHERE setup_id = $1",
    ] {
        sqlx::query(sql)
            .bind(&setup)
            .bind(later)
            .bind(later_tuple)
            .execute(&s.pool)
            .await
            .unwrap();
    }
    assert_eq!(
        s.agent_tuple(&tuple_agent(s, &setup).await)
            .await
            .unwrap()
            .map(|(t, _)| t)
            .as_deref(),
        Some(later_tuple)
    );
    crate::laid_report_tests::laid(s, later).await;
    let asked = rig.checks.asked.load(Ordering::SeqCst);
    rig.checks.answer(Answering::Outcome(
        0,
        json!({"kind": "model_checked", "file_type": "bf16", "files": 2, "artifact": "m"}),
    ));
    let (status, body, _) = post(&rig, &ada, &setup, "confirm/check", &[]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body.contains("a later setup of this agent is confirmed"),
        "{body}"
    );
    assert_eq!(
        rig.checks.asked.load(Ordering::SeqCst),
        asked,
        "nothing is asked"
    );
    assert_eq!(
        count(s.clone()).await,
        10,
        "a superseded setup's post keeps no row"
    );
    // **A superseded setup's pane offers no check and warns of no hold**:
    // it names the later setup's Confirm page, whose tuple the gate reads,
    // with its kept rows or with none (CodeRabbit on #400). A setup
    // confirmed a second before the original stands for one with no row.
    let earlier = "st-00000000000000ab";
    for sql in [
        "INSERT INTO agent_setup SELECT (jsonb_populate_record(NULL::agent_setup, \
         to_jsonb(a) || jsonb_build_object('setup_id', $2::text))).* \
         FROM agent_setup a WHERE setup_id = $1",
        "INSERT INTO deployment_tuple SELECT (jsonb_populate_record(NULL::deployment_tuple, \
         to_jsonb(t) || jsonb_build_object('setup_id', $2::text, 'tuple_id', $3::text, \
         'confirmed_at', t.confirmed_at - interval '1 second'))).* \
         FROM deployment_tuple t WHERE setup_id = $1",
    ] {
        sqlx::query(sql)
            .bind(&setup)
            .bind(earlier)
            .bind("dt-00000000000000ab")
            .execute(&s.pool)
            .await
            .unwrap();
    }
    let link = format!("<a href=\"/setup/{later}/confirm\">Go to its Confirm page</a>");
    for superseded in [setup.as_str(), earlier] {
        let (status, _, pane) = fragment(&rig, superseded, &ada).await;
        assert_eq!(status.as_u16(), 286, "{superseded}: {pane}");
        assert!(pane.contains(&link), "{superseded}: {pane}");
        assert!(
            !pane.contains("<form") && !pane.contains("that load is refused"),
            "{superseded}: {pane}"
        );
    }
    let (_, _, latest) = fragment(&rig, later, &ada).await;
    assert!(
        latest.contains("that load is refused") && latest.contains("<form"),
        "the latest setup keeps its warning and its form: {latest}"
    );
    // **Supersession wins over a pass** (CodeRabbit on #400): the original
    // setup's own check passes while the later setup stands, as an answer
    // kept after the later setup was confirmed. Its pane still names the
    // later setup's Confirm page and stops polling, with no redirect and
    // no way on to the Loop or build page.
    s.keep_model_check(
        "au-00000000000000b1",
        &tuple,
        &tuple_agent(s, &setup).await,
        &ada_id,
        chrono::Utc::now(),
        Some(0),
        &CheckOutcome::Checked {
            file_type: crate::store::tuple::FileType::Bf16,
            files: 2,
            artifact: "m".into(),
        },
    )
    .await
    .unwrap();
    let (status, redirect, pane) = fragment(&rig, &setup, &ada).await;
    assert_eq!(redirect, None, "{pane}");
    assert_eq!(status.as_u16(), 286, "{pane}");
    assert!(pane.contains("passed") && pane.contains(&link), "{pane}");
    assert!(
        !pane.contains("Go to the agent's Prepare state page")
            && !pane.contains("Go to the Prepare state step"),
        "{pane}"
    );
}

/// The agent a setup is paired with.
async fn tuple_agent(s: &Store, setup: &str) -> String {
    sqlx::query_scalar("SELECT agent_id FROM agent_setup WHERE setup_id = $1")
        .bind(setup)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// **The form is held where the agent's admin link is down, its service
/// takes no check, or its connection's ceiling lacks the check** (Spec 6.2,
/// 7.6, 7.2): each says so in the pane, offering no check, and the page
/// stands. Beside the ceiling's reason stands "Read the grants again", for
/// the confirming admin, whose `operator` carries `check-model`.
///
/// Perturbation (measured 2026-12-11): read the ceiling's reason on no
/// connection's ceiling, and the pane offers the check.
#[tokio::test]
async fn the_check_is_not_offered_where_admin_con_is_down_or_takes_none() {
    let reported = Arc::new(Reported::default());
    *reported.pairing.lock().unwrap() = Some(laid_pairing_report());
    let Some((rig, _fake, _, _cache)) =
        crate::setup_models_tests::rig_boxed(true, reported.clone()).await
    else {
        return;
    };
    let s = rig.store();
    let _identities = crate::hugging_face::base_identity::BaseIdentities::start(
        s.clone(),
        rig.puller.cache().cloned(),
        rig.puller.verified(),
    );
    let (_, ada) = crate::admin_tests::admin(
        &rig.app,
        s,
        &mut crate::passkeys_tests::authenticator(),
        "ada",
    )
    .await;
    let setup = confirmed(&rig, &reported, &ada, "karl", false).await;
    crate::laid_report_tests::laid(s, &setup).await;
    let confirm = format!("/setup/{setup}/confirm");
    for (takes, words) in [
        (None, "The agent's admin link is down"),
        (
            Some(false),
            "speaks an earlier version of the operator contract",
        ),
    ] {
        rig.checks.takes_as(takes);
        let page = read(&rig.app, &confirm, &ada).await;
        assert!(page.contains(words), "{takes:?}: {page}");
        assert!(
            !page.contains(">Check the model</button>"),
            "{takes:?}: {page}"
        );
        assert!(!page.contains("Read the grants again"), "{takes:?}: {page}");
    }
    rig.checks.takes_as(Some(true));
    rig.checks.carries_as(false);
    let agent = tuple_agent(s, &setup).await;
    let page = read(&rig.app, &confirm, &ada).await;
    assert!(
        page.contains(crate::surfaces::grants_again::CHECK_NOT_CEILING),
        "{page}"
    );
    assert!(!page.contains(">Check the model</button>"), "{page}");
    assert!(
        page.contains(&format!(
            "<form method=\"post\" action=\"/agents/{agent}/grants\"><input type=\"hidden\" name=\"back\" value=\"{confirm}\">"
        )),
        "{page}"
    );
}

/// **An agent's `load` is refused while its tuple has no `model_checked`,
/// and an agent that has loaded is not held** (Spec 6.2; the operator's
/// ruling of 2026-12-10, Q2; rule B), end to end against the real listener:
/// a box enrolled through the pairing, its setup confirmed, its admin
/// connection admitted with its state `idle`, stating `check`: a load made
/// at the box's console stands at the reconnect, and is not stopped. The
/// confirming admin holds `operator` from Confirm, which carries `load` and
/// `check-model`. A `load` is refused `CheckOwed` with one refusal record and
/// no frame; after a check kept `model_mismatch` it still is; the page's
/// Check the model reaches the connection as a `check-model` verb, whose
/// `model_checked` answer is kept, and the next `load` reaches the
/// connection. That load, answered at exit 0, records the row's first load,
/// through the listener, though the store refuses its outcome's first two
/// writes, and a later failed check holds no `load`. An agent
/// that loaded before the act, its row filled by the migration's statement,
/// is not held either. A connection that did not state `check` is asked no
/// check.
///
/// Perturbations (measured 2026-12-10): read the gate on no verb, and the
/// first `load` is sent to the connection and waits past the bound; record
/// a first load from a load state, as the act's first pass did, and the
/// console's load standing at the reconnect lets the first `load` through;
/// write a verb's outcome once, and the admitted load, its first two
/// outcome writes refused, is never recorded.
#[cfg(feature = "enrollment")]
#[tokio::test]
async fn a_load_is_refused_until_the_check_passes_and_a_loaded_agent_is_not_held() {
    let reported = Arc::new(Reported::default());
    *reported.pairing.lock().unwrap() = Some(laid_pairing_report());
    let (fake, base) = crate::setup_models_tests::fake().await;
    let _fake = fake;
    let cache = crate::test_dir::tempdir().unwrap();
    let Some(rig) = crate::setup_tests::rig_full_with(
        None,
        Some(cache.path().to_path_buf()),
        &base,
        reported.clone(),
    )
    .await
    else {
        return;
    };
    let s = rig.store();
    use crate::enrollment_tests::Enrolling;
    let listener = rig.listener().clone();
    listener.serve_models_from(rig.puller.cache().cloned());
    let _identities = crate::hugging_face::base_identity::BaseIdentities::start(
        s.clone(),
        rig.puller.cache().cloned(),
        rig.puller.verified(),
    );
    let (ada, setup) = crate::setup_models_tests::setup_unpaired_of(&rig, "karl").await;
    let on_box = crate::test_dir::tempdir().unwrap();
    let answer =
        crate::enrollment_tests::enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None)
            .await;
    let agent: AgentId = answer.agent_id.parse().unwrap();
    let version = crate::enrollment_tests::version_of(s, &setup).await;
    crate::setup_place_tests::decoder_picked(&rig, &ada, &setup, &version).await;
    let version = crate::enrollment_tests::version_of(s, &setup).await;
    let (status, body, _) = post(
        &rig,
        &ada,
        &setup,
        "placement",
        &[
            ("version", &version),
            ("context_length", "4096"),
            ("turn_context", "independent"),
            ("device", "0"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    crate::setup_place_tests::identity_kept(s).await;
    let version = crate::enrollment_tests::version_of(s, &setup).await;
    let (status, body, _) = post(&rig, &ada, &setup, "confirm", &[("version", &version)]).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    crate::confirm_transfer_tests::tuple_written(s, &setup).await;
    let tuple = tuple_of(s, &setup).await;
    crate::laid_report_tests::laid(s, &setup).await;

    // The admin connection, its admission's `show` answered idle: a load
    // made at the box's console stands at the reconnect.
    // The adopted config names its key's file; the test's connector takes
    // the key itself.
    let config = std::fs::read_to_string(on_box.path().join("admin-con.toml")).unwrap();
    let mut table: toml::Table = config.parse().unwrap();
    let key = std::fs::read_to_string(table["key_file"].as_str().unwrap()).unwrap();
    table.insert("key".into(), toml::Value::String(key));
    let config = toml::to_string(&table).unwrap();
    let ceiling = ["show", "load", "check-model"];
    let stated = vec![
        crate::link::frames::capability::CLOSE_SHOW.to_owned(),
        crate::link::frames::capability::CHECK.to_owned(),
    ];
    let mut admin_con =
        crate::agents_tests::Connector::dial_saying(&config, &ceiling, Some(stated), None).await;
    assert!(matches!(
        admin_con.recv().await,
        Some(ToClient::HelloAnswer { .. })
    ));
    let show = match admin_con.recv().await {
        Some(ToClient::Verb { id, verb, .. }) if verb == "show" => id,
        other => panic!("expected the admission's show, got {other:?}"),
    };
    admin_con
        .send(FromClient::Verb {
            id: show,
            outcome: Some(crate::verbs_tests::answer(
                "show",
                json!({"kind": "state", "state": "idle"}),
                0,
            )),
            error: None,
        })
        .await;
    let mut admin_con = admin_con.heartbeating();
    let first_loaded = |s: Store, agent: AgentId| async move {
        sqlx::query_scalar::<_, Option<chrono::DateTime<chrono::Utc>>>(
            "SELECT first_loaded_at FROM agent WHERE agent_id = $1",
        )
        .bind(agent.as_str())
        .fetch_one(&s.pool)
        .await
        .unwrap()
    };
    // The console's load must stand on the row before the gate is asked,
    // or the 409 below proves nothing (CodeRabbit on #400).
    let mut standing = false;
    for _ in 0..100 {
        let state: Option<String> =
            sqlx::query_scalar("SELECT load_state FROM agent WHERE agent_id = $1")
                .bind(agent.as_str())
                .fetch_one(&s.pool)
                .await
                .unwrap();
        if state.as_deref() == Some("idle") {
            standing = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(standing, "the admission's show records the agent idle");
    let ada_id: String = sqlx::query_scalar("SELECT person_id FROM person WHERE name = 'ada'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    let session_id: i64 = sqlx::query_scalar(
        "SELECT session_id FROM session WHERE person_id = $1 ORDER BY session_id DESC LIMIT 1",
    )
    .bind(&ada_id)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    for _ in 0..100 {
        if listener.takes_checks(&agent) == Some(true) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let refusals = |s: Store| async move {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit WHERE action = 'load' AND refusal LIKE '%model''s check is owed%'",
        )
        .fetch_one(&s.pool)
        .await
        .unwrap()
    };
    // **Bounded**: a load the gate let through waits on an answer the
    // connection never sends.
    let held = |listener: Listener, agent: AgentId, asker: Asker| async move {
        tokio::time::timeout(
            Duration::from_secs(10),
            listener.verb_for_person(&asker, &agent, "load"),
        )
        .await
        .expect("the gate answers before any frame, within ten seconds")
    };
    match held(
        listener.clone(),
        agent.clone(),
        Asker {
            session_id,
            person_id: ada_id.clone(),
        },
    )
    .await
    {
        Err(VerbError::CheckOwed { setup: named }) => assert_eq!(named, setup),
        other => panic!("the load is held: {other:?}"),
    }
    assert_eq!(refusals(s.clone()).await, 1);
    assert_eq!(
        first_loaded(s.clone(), agent.clone()).await,
        None,
        "a load state records no first load"
    );
    assert!(
        !asked_within(&mut admin_con, "load", Duration::from_millis(500)).await,
        "no load frame left"
    );
    s.keep_model_check(
        "au-00000000000000a1",
        &tuple,
        agent.as_str(),
        &ada_id,
        chrono::Utc::now(),
        Some(1),
        &CheckOutcome::Mismatch {
            check: "file-type".into(),
            declared: "bf16".into(),
            found: "q8_0".into(),
            path: "m-00001-of-00002.gguf".into(),
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        held(
            listener.clone(),
            agent.clone(),
            Asker {
                session_id,
                person_id: ada_id.clone()
            }
        )
        .await,
        Err(VerbError::CheckOwed { .. })
    ));
    assert_eq!(refusals(s.clone()).await, 2);

    // The page's check, through the listener to the connection.
    rig.checks.through(listener.clone());
    let (status, body, _) = post(&rig, &ada, &setup, "confirm/check", &[]).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let check = verb_named(&mut admin_con, "check-model").await;
    answered(
        &admin_con,
        check,
        crate::verbs_tests::answer(
            "check-model",
            json!({"kind": "model_checked", "file_type": "bf16", "files": 2,
                   "artifact": "models--org--split/snapshots/x/m-00001-of-00002.gguf"}),
            0,
        ),
    );
    let kept = kept_after(s, &tuple, &["au-00000000000000a1".to_owned()]).await;
    assert!(kept.passed(), "{kept:?}");
    // **The store refuses the admitted load's first two outcome writes**
    // (CodeRabbit on #400): a sequence's value survives the refused write's
    // rollback, so the third try lands, and with it the first load. The
    // rig's database is its own.
    for sql in [
        "CREATE SEQUENCE load_outcome_refusals",
        "CREATE FUNCTION load_outcome_refused_twice() RETURNS trigger AS $$ \
         BEGIN IF nextval('load_outcome_refusals') <= 2 THEN \
         RAISE EXCEPTION 'the test refuses this write'; END IF; RETURN NEW; END \
         $$ LANGUAGE plpgsql",
        "CREATE TRIGGER load_outcome_refused_twice BEFORE INSERT ON audit \
         FOR EACH ROW WHEN (NEW.action = 'load' AND NEW.answers IS NOT NULL) \
         EXECUTE FUNCTION load_outcome_refused_twice()",
    ] {
        sqlx::query(sql).execute(&s.pool).await.unwrap();
    }

    let asking = {
        let (listener, agent) = (listener.clone(), agent.clone());
        let asker = Asker {
            session_id,
            person_id: ada_id.clone(),
        };
        tokio::spawn(async move { listener.verb_for_person(&asker, &agent, "load").await })
    };
    let load = verb_named(&mut admin_con, "load").await;
    answered(
        &admin_con,
        load,
        crate::verbs_tests::answer("load", json!({"kind": "loaded"}), 0),
    );
    assert_eq!(asking.await.unwrap().unwrap().exit_code, Some(0));

    // **The gate's load, answered at exit 0, records the first load**, its
    // outcome written as the answer lands; a later failed check then holds
    // none.
    let mut recorded = None;
    for _ in 0..250 {
        recorded = first_loaded(s.clone(), agent.clone()).await;
        if recorded.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(recorded.is_some(), "the admitted load is recorded");
    let tries: i64 = sqlx::query_scalar("SELECT last_value FROM load_outcome_refusals")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(tries, 3, "recorded on the third try");
    s.keep_model_check(
        "au-00000000000000a2",
        &tuple,
        agent.as_str(),
        &ada_id,
        chrono::Utc::now(),
        None,
        &CheckOutcome::Fault("a later fault".into()),
    )
    .await
    .unwrap();
    assert_eq!(s.load_held(agent.as_str()).await.unwrap(), None);
    let asking = {
        let (listener, agent) = (listener.clone(), agent.clone());
        let asker = Asker {
            session_id,
            person_id: ada_id.clone(),
        };
        tokio::spawn(async move { listener.verb_for_person(&asker, &agent, "load").await })
    };
    let load = verb_named(&mut admin_con, "load").await;
    answered(
        &admin_con,
        load,
        crate::verbs_tests::answer("load", json!({"kind": "loaded"}), 0),
    );
    assert_eq!(asking.await.unwrap().unwrap().exit_code, Some(0));

    // **An agent that loaded before the act is not held**: its row as the
    // migration found it, no first load recorded and its latest check
    // failed, is held; the migration's own statement fills it, and its
    // `load` reaches the connection.
    let after: &'static str = include_str!("../migrations/0066_the_models_check.sql")
        .split("-- **The rows standing now**")
        .nth(1)
        .unwrap();
    let filling = &after[after.find('\n').unwrap()..];
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "ALTER TABLE agent DISABLE TRIGGER agent_keeps_its_first_load; \
         UPDATE agent SET first_loaded_at = NULL WHERE agent_id = '{}'; \
         ALTER TABLE agent ENABLE TRIGGER agent_keeps_its_first_load",
        agent.as_str()
    )))
    .execute(&s.pool)
    .await
    .unwrap();
    assert!(s.load_held(agent.as_str()).await.unwrap().is_some());
    sqlx::raw_sql(filling).execute(&s.pool).await.unwrap();
    assert_eq!(s.load_held(agent.as_str()).await.unwrap(), None);
    let asking = {
        let (listener, agent) = (listener.clone(), agent.clone());
        let asker = Asker {
            session_id,
            person_id: ada_id.clone(),
        };
        tokio::spawn(async move { listener.verb_for_person(&asker, &agent, "load").await })
    };
    let load = verb_named(&mut admin_con, "load").await;
    answered(
        &admin_con,
        load,
        crate::verbs_tests::answer("load", json!({"kind": "loaded"}), 0),
    );
    assert_eq!(asking.await.unwrap().unwrap().exit_code, Some(0));
}

/// **A check goes only to a connection that stated `check`** (Spec 7.6,
/// 8): an admin-con whose ceiling names `check-model` and whose hello
/// stated no `check` is asked none, the ask refused as outside what it
/// carries, with no frame.
///
/// Perturbation (measured 2026-12-10): drop the capability's check, and the
/// check is sent and goes unanswered.
#[tokio::test]
async fn a_check_goes_only_to_a_connection_that_stated_check() {
    let Some(mut o) = crate::verbs_tests::operated_saying(&["show", "check-model"], &[]).await
    else {
        return;
    };
    let s = o.rig.store().clone();
    let bea_id: String = sqlx::query_scalar("SELECT person_id FROM person WHERE name = 'bea'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    let session_id: i64 = sqlx::query_scalar(
        "SELECT session_id FROM session WHERE person_id = $1 ORDER BY session_id DESC LIMIT 1",
    )
    .bind(&bea_id)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    let asker = Asker {
        session_id,
        person_id: bea_id,
    };
    let karl: AgentId = o.karl.parse().unwrap();
    match o
        .rig
        .listener
        .verb_for_person(&asker, &karl, "check-model")
        .await
    {
        Err(VerbError::OutsideCeiling { verb, .. }) => assert_eq!(verb, "check-model"),
        other => panic!("refused as outside what it carries: {other:?}"),
    }
    let (frames, _) = o.admin_con.frames_within(Duration::from_millis(500)).await;
    assert!(
        frames
            .iter()
            .all(|f| !matches!(f, ToClient::Verb { verb, .. } if verb == "check-model")),
        "{frames:?}"
    );
}

/// **The agent row keeps its first load, and the rows standing at the
/// migration are filled** (Spec 6.2; rule B; migration `0066`): a row whose
/// load state becomes `idle` records nothing, since a load made at the box's
/// console passed no gate; a `load` the audit answers `ok` records its time,
/// kept when the agent unloads and never cleared; one answered `failed`
/// records none. Over rows written before the triggers, the migration's own
/// statement fills a row loaded now and a row whose `load` the audit answers
/// `ok`, and leaves a row whose `load` failed and a row never loaded, so no
/// deployment that ran before the act is held.
///
/// Perturbations (each measured 2026-12-10): drop the trigger's keep, and a
/// write clearing the first load clears it; drop the audit's half of the
/// statement, and the row loaded once is held; record a first load from a
/// load state, as the act's first pass did, and the `idle` row records one.
#[tokio::test]
async fn the_agent_row_keeps_its_first_load_and_the_rows_standing_are_filled() {
    // The statement alone, from the line after its comment's first.
    let after: &'static str = include_str!("../migrations/0066_the_models_check.sql")
        .split("-- **The rows standing now**")
        .nth(1)
        .unwrap();
    let filling = &after[after.find('\n').unwrap()..];
    let Some(fresh) = crate::store::read::tests::fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let mut ids = Vec::new();
    for (n, name) in ["a", "b", "c", "d", "e"].into_iter().enumerate() {
        let id: AgentId = s.mint_key("ag").await.unwrap().parse().unwrap();
        let mut conn = s.pool.acquire().await.unwrap();
        let print = |k: usize| format!("{:x}{}", 3 * n + k + 1, "0".repeat(63));
        Store::register_agent_on(
            &mut conn,
            &id,
            "box-a",
            name,
            None,
            &print(0),
            &print(1),
            &print(2),
        )
        .await
        .unwrap();
        ids.push(id);
    }
    let first = |id: AgentId| {
        let s = s.clone();
        async move {
            sqlx::query_scalar::<_, Option<chrono::DateTime<chrono::Utc>>>(
                "SELECT first_loaded_at FROM agent WHERE agent_id = $1",
            )
            .bind(id.as_str())
            .fetch_one(&s.pool)
            .await
            .unwrap()
        }
    };
    let state = |id: AgentId, to: &'static str| {
        let s = s.clone();
        async move {
            sqlx::query(
                "UPDATE agent SET load_state = $1, load_state_at = now() WHERE agent_id = $2",
            )
            .bind(to)
            .bind(id.as_str())
            .execute(&s.pool)
            .await
            .unwrap();
        }
    };
    // A `load` and its outcome, as the held ask writes them.
    let audited = |id: AgentId, outcome: &'static str| {
        let s = s.clone();
        async move {
            let asked: String = sqlx::query_scalar(
                "INSERT INTO audit (principal, method, target_kind, target_id, action) \
                 VALUES ('server', 'server', 'agent', $1, 'load') RETURNING audit_id",
            )
            .bind(id.as_str())
            .fetch_one(&s.pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO audit (principal, method, target_kind, target_id, action, answers, outcome) \
                 VALUES ('server', 'server', 'agent', $1, 'load', $2, $3)",
            )
            .bind(id.as_str())
            .bind(&asked)
            .bind(outcome)
            .execute(&s.pool)
            .await
            .unwrap();
        }
    };
    state(ids[0].clone(), "idle").await;
    assert_eq!(
        first(ids[0].clone()).await,
        None,
        "a load state records none"
    );
    audited(ids[0].clone(), "failed").await;
    assert_eq!(
        first(ids[0].clone()).await,
        None,
        "a failed load records none"
    );
    audited(ids[0].clone(), "ok").await;
    let loaded = first(ids[0].clone()).await.expect("the first load is kept");
    audited(ids[0].clone(), "ok").await;
    assert_eq!(
        first(ids[0].clone()).await,
        Some(loaded),
        "the first stands"
    );
    state(ids[0].clone(), "unloaded").await;
    assert_eq!(first(ids[0].clone()).await, Some(loaded), "kept on unload");
    sqlx::query("UPDATE agent SET first_loaded_at = NULL WHERE agent_id = $1")
        .bind(ids[0].as_str())
        .execute(&s.pool)
        .await
        .unwrap();
    assert_eq!(first(ids[0].clone()).await, Some(loaded), "never cleared");
    state(ids[1].clone(), "unloaded").await;
    assert_eq!(first(ids[1].clone()).await, None);
    assert_eq!(
        s.load_held(ids[1].as_str()).await.unwrap(),
        None,
        "no tuple"
    );

    // **Rows written before the triggers**: loaded now; unloaded with a
    // load answered ok; unloaded with a load that failed; never loaded.
    sqlx::query("ALTER TABLE audit DISABLE TRIGGER audit_records_an_agents_first_load")
        .execute(&s.pool)
        .await
        .unwrap();
    state(ids[1].clone(), "active").await;
    for (id, outcome) in [
        (&ids[2], Some("ok")),
        (&ids[3], Some("failed")),
        (&ids[4], None),
    ] {
        state(id.clone(), "unloaded").await;
        let Some(outcome) = outcome else { continue };
        audited(id.clone(), outcome).await;
    }
    sqlx::query("ALTER TABLE audit ENABLE TRIGGER audit_records_an_agents_first_load")
        .execute(&s.pool)
        .await
        .unwrap();
    for id in &ids[1..] {
        assert_eq!(first(id.clone()).await, None, "written before the triggers");
    }
    sqlx::raw_sql(filling).execute(&s.pool).await.unwrap();
    assert!(first(ids[1].clone()).await.is_some(), "loaded now");
    assert!(first(ids[2].clone()).await.is_some(), "a load answered ok");
    assert_eq!(first(ids[3].clone()).await, None, "a load that failed");
    assert_eq!(first(ids[4].clone()).await, None, "never loaded");
}

/// **A check whose row fails to write is kept on a later try** (Spec 6.2,
/// step 3; CodeRabbit on #400): with the store refusing the first two
/// writes of `model_check`, an answered check's row still lands, once, by
/// its first record, and the pane draws it passed.
///
/// Perturbation (measured 2026-12-10): write the row once, and no row is
/// kept within the wait.
#[tokio::test]
async fn a_check_whose_row_fails_to_write_is_kept_on_a_later_try() {
    let reported = Arc::new(Reported::default());
    *reported.pairing.lock().unwrap() = Some(laid_pairing_report());
    let Some((rig, _fake, _, _cache)) =
        crate::setup_models_tests::rig_boxed(true, reported.clone()).await
    else {
        return;
    };
    let s = rig.store();
    let _identities = crate::hugging_face::base_identity::BaseIdentities::start(
        s.clone(),
        rig.puller.cache().cloned(),
        rig.puller.verified(),
    );
    let (_, ada) = crate::admin_tests::admin(
        &rig.app,
        s,
        &mut crate::passkeys_tests::authenticator(),
        "ada",
    )
    .await;
    let setup = confirmed(&rig, &reported, &ada, "karl", false).await;
    crate::laid_report_tests::laid(s, &setup).await;
    let tuple = tuple_of(s, &setup).await;
    // A sequence's value survives the refused write's rollback, so the
    // trigger refuses the first two writes and admits the third. The rig's
    // database is its own.
    for sql in [
        "CREATE SEQUENCE model_check_refusals",
        "CREATE FUNCTION model_check_refused_twice() RETURNS trigger AS $$ \
         BEGIN IF nextval('model_check_refusals') <= 2 THEN \
         RAISE EXCEPTION 'the test refuses this write'; END IF; RETURN NEW; END \
         $$ LANGUAGE plpgsql",
        "CREATE TRIGGER model_check_refused_twice BEFORE INSERT ON model_check \
         FOR EACH ROW EXECUTE FUNCTION model_check_refused_twice()",
    ] {
        sqlx::query(sql).execute(&s.pool).await.unwrap();
    }
    rig.checks.answer(Answering::Outcome(
        0,
        json!({"kind": "model_checked", "file_type": "bf16", "files": 2,
               "artifact": "m-00001-of-00002.gguf"}),
    ));
    let (status, body, _) = post(&rig, &ada, &setup, "confirm/check", &[]).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let kept = kept_after(s, &tuple, &[]).await;
    assert!(kept.passed());
    let (rows, tries): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM model_check), \
         (SELECT last_value FROM model_check_refusals)",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!((rows, tries), (1, 3), "one row, on the third try");
}

/// **A setup paired before the laid stage is never held on a laying**
/// (Spec 6.2; migration `0071`): its setup script laid the agent's account
/// and folder right after the pairing and sends no laid report, so a tuple
/// confirmed from it after the migration reads `laid_follows` false, the
/// check is offered with no laid report kept, and a laid report that
/// arrives anyway is shown and holds nothing, never "not laid".
///
/// Perturbation (measured 2026-12-12): set `laid_follows` true for every
/// new tuple, from Confirm's time alone, and the tuple of a setup paired
/// before the stage reads it true.
#[tokio::test]
async fn a_setup_paired_before_the_laid_stage_is_never_held_on_a_laying() {
    let reported = Arc::new(Reported::default());
    *reported.pairing.lock().unwrap() = Some(laid_pairing_report());
    let Some((rig, _fake, _, _cache)) =
        crate::setup_models_tests::rig_boxed(true, reported.clone()).await
    else {
        return;
    };
    let s = rig.store();
    let _identities = crate::hugging_face::base_identity::BaseIdentities::start(
        s.clone(),
        rig.puller.cache().cloned(),
        rig.puller.verified(),
    );
    let (_, ada) = crate::admin_tests::admin(
        &rig.app,
        s,
        &mut crate::passkeys_tests::authenticator(),
        "ada",
    )
    .await;
    let (setup, version) =
        crate::setup_place_tests::to_confirm(&rig, &reported, &ada, "karl", false, true).await;
    sqlx::query(
        "UPDATE agent_setup SET paired_at = (SELECT began_at FROM laid_stage) - interval '1 day' \
         WHERE setup_id = $1",
    )
    .bind(&setup)
    .execute(&s.pool)
    .await
    .unwrap();
    let (status, body, _) = post(
        &rig,
        &ada,
        &setup,
        "confirm",
        &[("version", &version.to_string())],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    crate::confirm_transfer_tests::tuple_written(s, &setup).await;
    let confirmed = s.deployment_tuple(&setup).await.unwrap().unwrap();
    assert!(!confirmed.laid_follows, "paired before the laid stage");

    let confirm = format!("/setup/{setup}/confirm");
    let action = format!(r#"action="/setup/{setup}/confirm/check""#);
    let page = read(&rig.app, &confirm, &ada).await;
    assert!(!page.contains("<h3>Laid</h3>"), "{page}");
    assert!(page.contains(&action), "{page}");
    assert!(
        !page.contains(&format!(
            r#"hx-get="/setup/{setup}/confirm/check" hx-trigger="every 15s""#
        )),
        "{page}"
    );

    sqlx::query(
        "INSERT INTO agent_setup_laid (setup_id, seq, report, arrived_at) \
         VALUES ($1, 1, $2, now())",
    )
    .bind(&setup)
    .bind(crate::laid_report_tests::laid_report_of(
        &confirmed.tuple_id,
        "refused",
        Some(1),
    ))
    .execute(&s.pool)
    .await
    .unwrap();
    let page = read(&rig.app, &confirm, &ada).await;
    assert!(page.contains("<h3>Laid</h3>"), "{page}");
    assert!(page.contains("laid at the pairing</span>"), "{page}");
    assert!(!page.contains("not laid</span>"), "{page}");
    assert!(page.contains(&action), "{page}");
}
