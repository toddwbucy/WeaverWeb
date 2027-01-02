//! conforms: web-a-verb-asks-the-service-and-reads-its-run-after-a-drop
//! conforms: web-the-loop-goes-in-and-out-at-version-2
//! conforms: web-a-runs-time-is-shown-at-version-7
//!
//! admin-con's invoker against the fake weaver-admin service
//! (`fake_service`, written from `weaver-admin-operator-contract` section
//! 8.10): every word that can answer a verb or the grants, each row of the
//! drop table, and, against the real listener, the invocation slot and the
//! orderly stop. No agent is reached and no program is run.

use super::admin_con::Invoker;
use super::admin_con_tests::restart_on_its_address;
use super::admin_con_tests::{installed, verb};
use super::admin_service::{Purpose, word};
use super::fake_service::{FakeService, Script};
use super::frames::VerbFault;
use super::listener::VerbError;
use super::service_invoker::ServiceInvoker;
use super::tests::{Lab, SOON};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use weaver_connectors::link::admin_con_rig::{GRACE, Running, Service, config};
use weaver_connectors::link::service_invoker_rig::*;

// ---------- against the real listener: the slot and the stop ----------

/// admin-con run with the service's invoker over the fake, for the slot
/// and the stop, its verb bound short so a run passes it.
struct Con {
    lab: Lab,
    service: Arc<Service>,
    id: crate::store::AgentId,
    path: PathBuf,
    _out: tempfile::TempDir,
}

const BOUND: Duration = Duration::from_millis(300);

impl Con {
    async fn open(grants: &[&str]) -> Option<Self> {
        let lab = Lab::open().await?;
        let service = Service::new(grants, "unloaded");
        // The slot and the stop alone: the feed never opens, so no `show` of
        // its opening runs beside the test's own.
        service
            .fake
            .refuse(Some(Purpose::Trace), word::NAME_REFUSED);
        let out = crate::test_dir::tempdir().unwrap();
        let (id, path) = installed(&lab, &service.fake.socket, out.path()).await;
        Some(Self {
            lab,
            service,
            id,
            path,
            _out: out,
        })
    }

    fn runs(&self) -> Vec<String> {
        self.service.fake.with(|s| s.runs.clone())
    }

    async fn start(&self, grace: Duration) -> Running {
        let mut cfg = config(&self.path);
        cfg.verb_bound = BOUND;
        cfg.stop_grace = grace;
        let invoker = ServiceInvoker::new(&self.service.fake.socket, "karl", BOUND);
        let mut con = Running::start(cfg, Arc::new(invoker));
        con.wait("admitted", |s| s.admitted).await;
        self.lab
            .wait_for(&self.id, "the admission's show", |a| {
                a.state_source.as_deref() == Some("show")
            })
            .await;
        con
    }

    async fn wait_runs(&self, n: usize) {
        let until = tokio::time::Instant::now() + SOON;
        while self.runs().len() < n {
            assert!(
                tokio::time::Instant::now() < until,
                "the service never reached {n} runs: {:?}",
                self.runs()
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Ask `verb`, past its bound: the answer is `unknown`, the run goes on.
    async fn ask_past_the_bound(&self, verb: &str) {
        match super::admin_con_tests::verb(&self.lab.listener, &self.id, verb).await {
            Err(VerbError::Fault(fault)) => assert_eq!(fault.kind, VerbFault::UNKNOWN),
            other => panic!("expected the unknown fault, got {other:?}"),
        }
        assert!(
            !self.runs().contains(&format!("end {verb}")),
            "{verb} ended inside its bound: {:?}",
            self.runs()
        );
    }
}

const SHOW_VALIDATE_SHOW: [&str; 6] = [
    "start show",
    "end show",
    "start validate",
    "end validate",
    "start show",
    "end show",
];

/// **A verb past its bound holds the slot until its final line**: the
/// answer is `unknown` and the run goes on; the next verb waits until that
/// run has ended, and never runs beside it.
#[tokio::test]
async fn a_verb_past_its_bound_holds_the_slot_until_its_final_line() {
    let Some(con) = Con::open(&["show", "validate"]).await else {
        return;
    };
    con.service.slow("validate", Duration::from_millis(1500));
    let running = con.start(GRACE).await;
    con.ask_past_the_bound("validate").await;
    let asked = tokio::time::Instant::now();
    let shown = verb(&con.lab.listener, &con.id, "show").await.unwrap();
    assert_eq!(shown.exit_code, Some(0));
    assert!(
        asked.elapsed() >= Duration::from_millis(900),
        "show waited for the run in flight: {:?}",
        asked.elapsed()
    );
    assert_eq!(con.runs(), SHOW_VALIDATE_SHOW);
    running.stop().await;
}

/// **The slot is admin-con's own, held across a reconnection**: a verb
/// past its bound runs on while the server restarts, and the fresh
/// connection's admission `show` waits for that run and never runs beside
/// it.
///
/// Perturbation (measured 2026-11-27): free the slot as the invocation's
/// task begins rather than at its end, and the admission's `show` runs
/// beside the `validate`.
#[tokio::test]
async fn the_slot_is_held_across_a_reconnection() {
    let Some(mut con) = Con::open(&["show", "validate"]).await else {
        return;
    };
    con.service.slow("validate", Duration::from_millis(2000));
    let mut running = con.start(GRACE).await;
    con.ask_past_the_bound("validate").await;
    restart_on_its_address(&mut con.lab, || {}).await;
    running
        .wait("admitted again", |s| s.admitted && s.admissions >= 2)
        .await;
    con.wait_runs(6).await;
    assert_eq!(con.runs(), SHOW_VALIDATE_SHOW);
    running.stop().await;
}

/// **The stop invokes nothing, though the grants name `unload`** (Spec 8;
/// the operator's ruling of 2026-10-14): admin-con is a conduit, and a
/// shutdown leaves the agent exactly as it stands.
#[tokio::test]
async fn the_stop_invokes_nothing_though_the_grants_name_unload() {
    let Some(con) = Con::open(&["show", "unload"]).await else {
        return;
    };
    let running = con.start(GRACE).await;
    running.stop().await;
    assert_eq!(con.runs(), ["start show", "end show"]);
}

/// **The stop waits for the verb in flight until its run ends**, within its
/// grace, and invokes nothing after it.
#[tokio::test]
async fn the_stop_waits_for_the_run_in_flight_and_invokes_nothing() {
    let Some(con) = Con::open(&["show", "validate", "unload"]).await else {
        return;
    };
    con.service.slow("validate", Duration::from_millis(1500));
    let running = con.start(GRACE).await;
    con.ask_past_the_bound("validate").await;
    running.stop().await;
    assert_eq!(
        con.runs(),
        ["start show", "end show", "start validate", "end validate"]
    );
}

/// **A run that outlasts the stop's grace goes on**: the stop ends at its
/// grace and the run ends at the service after admin-con has stopped, with
/// nothing asked after it.
#[tokio::test]
async fn a_run_that_outlasts_the_grace_goes_on() {
    let Some(con) = Con::open(&["show", "validate", "unload"]).await else {
        return;
    };
    con.service.slow("validate", Duration::from_millis(3000));
    let grace = Duration::from_millis(1000);
    let running = con.start(grace).await;
    con.ask_past_the_bound("validate").await;
    let stopped = tokio::time::Instant::now();
    running.stop().await;
    assert!(
        stopped.elapsed() < Duration::from_millis(2500),
        "the stop kept to its grace: {:?}",
        stopped.elapsed()
    );
    con.wait_runs(4).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        con.runs(),
        ["start show", "end show", "start validate", "end validate"]
    );
}

/// **A `show` lands its constituents on the row** with its date (Spec
/// 2.12), and one naming none writes none.
#[tokio::test]
async fn a_show_lands_its_constituents_on_the_row() {
    let Some(con) = Con::open(&["show"]).await else {
        return;
    };
    con.service.fake.script(Script::answer(
        Some("show"),
        json!({"kind": "state", "state": "idle", "load": {"declaration": "sha-1"},
               "constituents": [4101, 4102, 4103]}),
    ));
    let running = con.start(GRACE).await;
    let row = con
        .lab
        .wait_for(&con.id, "the constituents", |a| a.constituents.is_some())
        .await;
    assert_eq!(row.constituents, Some(vec![4101, 4102, 4103]));
    let first = row.constituents_at.expect("dated");
    verb(&con.lab.listener, &con.id, "show").await.unwrap();
    let row = con
        .lab
        .wait_for(&con.id, "no constituents", |a| a.constituents.is_none())
        .await;
    assert!(row.constituents_at.expect("dated") > first);
    assert_eq!(row.load_state.as_deref(), Some("unloaded"));
    running.stop().await;
}

/// **`not_granted` is audited as never run** (Spec 2.13, 2.14): the server
/// writes the outcome `failed` and raises a failure, never "whether admin
/// acted is unknown".
///
/// Perturbation (measured 2026-11-27): leave `not_granted` out of the
/// listener's `NEVER_RAN`, and the outcome stays unwritten.
#[tokio::test]
async fn not_granted_is_audited_as_never_run() {
    let Some(con) = Con::open(&["show", "load"]).await else {
        return;
    };
    let running = con.start(GRACE).await;
    con.service
        .fake
        .with(|s| s.granted = Some(vec!["show".into()]));
    match verb(&con.lab.listener, &con.id, "load").await {
        Err(VerbError::Fault(fault)) => assert_eq!(fault.kind, VerbFault::NOT_GRANTED),
        other => panic!("expected not_granted, got {other:?}"),
    }
    let until = tokio::time::Instant::now() + SOON;
    let outcome = loop {
        let outcome: Option<Option<String>> = sqlx::query_scalar(
            "SELECT a.outcome FROM audit a JOIN audit f ON a.answers = f.audit_id \
             WHERE f.target_id = $1 AND f.action = 'load'",
        )
        .bind(con.id.as_str())
        .fetch_optional(&con.lab.store.pool)
        .await
        .unwrap();
        if let Some(outcome) = outcome {
            break outcome;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "no answer record on load"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(outcome.as_deref(), Some("failed"));
    let kind = loop {
        let kind: Option<String> =
            sqlx::query_scalar("SELECT kind FROM alert WHERE agent_id = $1 AND subject = 'load'")
                .bind(con.id.as_str())
                .fetch_optional(&con.lab.store.pool)
                .await
                .unwrap();
        if let Some(kind) = kind {
            break kind;
        }
        assert!(tokio::time::Instant::now() < until, "no alert on load");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(kind, "failed");
    running.stop().await;
}

/// **An install of a schema holding a rule passes with the rule's table
/// left out, and an entry of it refuses** (Spec 7.9;
/// `weaver-admin-operator-contract` section 8.16 at WeaverAgent's
/// `3d54fb6d`): the frame `StateInstall` builds from the version laid is
/// `state_seeded`; the same frame with an empty array for the rule's table
/// is `prompt_refused` naming `entries`, the sentence naming the table on
/// standard error, which the page says.
///
/// Perturbation: send every table of the version laid from
/// `StateInstall::new`, and the first install is refused.
#[tokio::test]
async fn an_install_leaves_out_a_rules_table_and_an_entry_of_it_refuses() {
    let sha = |b: &[u8]| super::admin_service::sha256_hex(b);
    let fake = FakeService::start(&["lay-schema", "install-state"], "unloaded");
    let (invoker, _) = invoker(&fake, SOON);
    invoker.grants().await.unwrap();
    let mut file = crate::schema_file::parse(weaver_link::examples::RULE.as_bytes()).unwrap();
    file.tables
        .push(crate::schema_file::fixed::shape("routes").unwrap().table());
    let schema = crate::schema_file::write::write(&file).into_bytes();
    let lay = weaver_connectors::link::schema_lay::SchemaLay::judged(
        sha(&schema),
        1,
        "file".to_owned(),
        schema,
    );
    let done = tokio::time::timeout(SOON, invoker.lay_schema(AGENT, &lay.unwrap(), &person()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(done.exit_code, Some(0), "{done:?}");
    let install = |bytes: Vec<u8>| {
        let invoker = invoker.clone();
        async move {
            tokio::time::timeout(
                SOON,
                invoker.install_state(AGENT, &sha(&bytes), &bytes, &person()),
            )
            .await
            .unwrap()
            .unwrap()
        }
    };

    let routes = std::collections::BTreeMap::from([(
        "routes".to_owned(),
        vec![super::state_install::tests::approved_route(&file, 1, 1)],
    )]);
    let built =
        super::state_install::StateInstall::new("sv-0000000000000001", &file, 1, "p", &[], &routes)
            .unwrap_or_else(|e| panic!("built: {e:?}"));
    let done = install(built.bytes.clone()).await;
    assert_eq!(done.exit_code, Some(0), "{done:?}");

    for key in ["seen", "seen.2"] {
        let done = install(
            format!(r#"{{"prompt":"p","entries":[{{"key":"{key}","value":[]}}]}}"#).into_bytes(),
        )
        .await;
        assert_eq!(
            done.answer,
            Some(json!({"kind": "prompt_refused", "cause": "entries"})),
            "{done:?}"
        );
        let said = crate::surfaces::tables_refused::install_refusal_said(&done, built.row_keys());
        assert!(
            said.ends_with("a rule fills \"seen\", which no install does"),
            "{said}"
        );
    }
}
