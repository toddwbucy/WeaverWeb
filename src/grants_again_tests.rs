//! conforms: web-the-grants-are-read-again-at-the-next-hello
//!
//! **Read the grants again** (Spec 7.2, 2.13; `surfaces::grants_again`,
//! `Listener::read_grants_again`): the real listener, a real admin-con over
//! the fake weaver-admin service, and the reading surfaces. An admin-con
//! that said hello before the service granted anything holds an empty
//! ceiling; the person's button, or the listener's own retry, closes its
//! connection, and its next hello reads the grants the service answers by
//! then.

use std::time::Duration;

use axum::http::{StatusCode, header};

use crate::admin_tests::{admin, send_as, signed_in};
use crate::agents_tests::{Connector, Rig, rig};
use crate::host;
use crate::link::admin_con::{self, AdminConConfig};
use crate::link::client::{Backoff, LinkStatus};
use crate::link::fake_service::{FakeService, Grants};
use crate::link::frames::capability;
use crate::link::listener::GrantsAgain;
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::verbs_tests::{admission, operated_saying};

/// Fifteen of the lines that the service may grant.
const FIFTEEN: [&str; 15] = [
    "show",
    "validate",
    "load",
    "unload",
    "stop",
    "save-point",
    "restore",
    "force-unload",
    "install-loop",
    "read-loop",
    "gate-request",
    "gate-adopt",
    "read-prompt",
    "list-save-points",
    "check-model",
];

/// The fifteen, as the row keeps a ceiling: sorted.
fn fifteen() -> Vec<String> {
    let mut lines: Vec<String> = FIFTEEN.iter().map(|l| (*l).to_owned()).collect();
    lines.sort();
    lines
}

/// admin-con's redial in these tests: short, so a close is answered by a
/// hello within a second.
const FAST: Backoff = Backoff {
    base: Duration::from_millis(20),
    cap: Duration::from_millis(200),
};

/// **One agent's box, as the install lays it**: the fake service,
/// admin-con's config in a temporary directory, and admin-con run
/// as the binary runs it, its invoker chosen by the config.
pub(crate) struct Laid {
    pub(crate) service: FakeService,
    _dir: tempfile::TempDir,
    stop: tokio::sync::watch::Sender<bool>,
    status: tokio::sync::watch::Receiver<LinkStatus>,
    task: tokio::task::JoinHandle<anyhow::Result<()>>,
}

impl Drop for Laid {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
        self.task.abort();
    }
}

/// Lay `config`, an admin-con client config holding its key inline, with
/// the service granting `grants`; `speaking` false lays no service socket,
/// so admin-con runs with no verbs and states no capability.
async fn lay(config: &str, grants: &[&str], speaking: bool) -> Laid {
    lay_over(config, FakeService::start(grants, "unloaded"), speaking).await
}

/// As [`lay`], over a service that the test made.
pub(crate) async fn lay_over(config: &str, service: FakeService, speaking: bool) -> Laid {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    // admin-con reads the feed to an `idle` before a verb.
    service.with(|s| s.feed_idle = Duration::from_millis(100));
    let dir = crate::test_dir::tempdir().unwrap();
    let mut table: toml::Table = config.parse().unwrap();
    let key = table.remove("key").unwrap();
    let key_file = dir.path().join("admin-con.key");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&key_file)
        .unwrap();
    file.write_all(key.as_str().unwrap().as_bytes()).unwrap();
    drop(file);
    table.insert("key_file".into(), key_file.display().to_string().into());
    if speaking {
        table.insert(
            "admin_socket".into(),
            service.socket.display().to_string().into(),
        );
    }
    let path = dir.path().join("admin-con.toml");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .unwrap();
    file.write_all(toml::to_string(&table).unwrap().as_bytes())
        .unwrap();
    drop(file);
    let cfg = AdminConConfig::load_by(&path, &crate::link::client::Trust::invoking()).unwrap();
    let (stop, shutdown) = tokio::sync::watch::channel(false);
    let (status_tx, mut status) = tokio::sync::watch::channel(LinkStatus::default());
    let task = tokio::spawn(async move {
        admin_con::run_as_configured(cfg, None, FAST, shutdown, &status_tx).await
    });
    tokio::time::timeout(Duration::from_secs(10), status.wait_for(|s| s.admitted))
        .await
        .expect("admin-con is admitted")
        .unwrap();
    Laid {
        service,
        _dir: dir,
        stop,
        status,
        task,
    }
}

/// A rig with an admin, ada, and an agent, `box-a/karl`, its admin-con
/// laid; bea signed in and holding `operator` on karl.
async fn granted(grants: &[&str], speaking: bool) -> Option<(Rig, Laid, String, String)> {
    let rig = rig().await?;
    let s = rig.store().clone();
    let (_, ada) = admin(&rig.app, &s, &mut authenticator(), "ada").await;
    let (karl, handles) = rig.register(&ada, "box-a", "karl").await;
    let config = rig.take_config(&handles, 1, &ada).await;
    let (bea, session) = signed_in(&rig.app, &s, &mut authenticator(), "bea").await;
    let added = host::grant_add(&s, &bea, "operator", Some(&karl), None).await;
    assert!(added.ok, "{}", added.value);
    let laid = lay(&config, grants, speaking).await;
    Some((rig, laid, karl, session))
}

/// The ceiling and incarnation on the row, as admitted.
async fn row(rig: &Rig, karl: &str) -> (Option<Vec<String>>, Option<i64>) {
    let id: AgentId = karl.parse().unwrap();
    let row = rig.store().agent(&id).await.unwrap().unwrap();
    (row.ceiling, row.admin.incarnation)
}

/// Wait until the row holds `n` lines in its ceiling and the listener's
/// connection is ready, at most five seconds: the row is written at the
/// admission, a moment before the connection is marked ready.
async fn ceiling_of(rig: &Rig, karl: &str, n: usize) -> Vec<String> {
    let id: AgentId = karl.parse().unwrap();
    for _ in 0..250 {
        if let (Some(ceiling), Some(_)) = row(rig, karl).await
            && ceiling.len() == n
            && rig.listener.ceiling_carries(&id, &[]).is_some()
        {
            return ceiling;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!(
        "the ceiling never held {n} lines: {:?}",
        row(rig, karl).await
    );
}

/// The press: a form posted as the page would post it.
async fn press(rig: &Rig, karl: &str, back: &str, session: &str) -> (StatusCode, String) {
    let (status, headers, body) = send_as(
        &rig.app,
        "POST",
        &format!("/agents/{karl}/grants"),
        Some(format!(
            "back={}",
            back.replace('/', "%2F")
                .replace('?', "%3F")
                .replace('=', "%3D")
                .replace('&', "%26")
        )),
        session,
    )
    .await;
    let at = headers
        .get(header::LOCATION)
        .map(|l| l.to_str().unwrap().to_owned())
        .unwrap_or(body);
    (status, at)
}

/// The audit's rows of the act on karl: first records, outcomes `ok`, and
/// refusals.
async fn audited(rig: &Rig, karl: &str) -> (i64, i64, i64) {
    sqlx::query_as(
        "SELECT count(*) FILTER (WHERE answers IS NULL AND refusal IS NULL), \
         count(*) FILTER (WHERE outcome = 'ok'), count(*) FILTER (WHERE refusal IS NOT NULL) \
         FROM audit WHERE action = 'read grants again' AND target_id = $1",
    )
    .bind(karl)
    .fetch_one(&rig.store().pool)
    .await
    .unwrap()
}

/// **The button reads the grants again** (Spec 7.2, 2.13): an admin-con
/// admitted on an empty ceiling, the service granting since then every line
/// this connection can carry; the press is a first record, the close and its outcome, answered
/// by a 303 to the page it came from, here the agent's database, where the
/// prompt box draws the form (Spec 6.4), and admin-con's next hello declares
/// them, written on the row at that admission. Pressed again with every
/// granted verb this connection can carry inside the ceiling, it is refused
/// 403 with one record, and nothing closes.
///
/// Perturbations: pull no close in `Inner::close_to_read_grants`, and the
/// ceiling never holds the lines granted; take the
/// database out of `back_of`'s own pages, and the press goes back to the
/// agent's page (measured 2026-12-15).
#[tokio::test]
async fn the_button_reads_the_grants_again() {
    let Some((rig, laid, karl, session)) = granted(&[], true).await else {
        return;
    };
    let (ceiling, first) = row(&rig, &karl).await;
    assert_eq!(ceiling, Some(Vec::new()), "the hello declared none");
    // **Every line this connection can carry**, so that once read none is
    // outside its ceiling.
    let mut every: Vec<String> = crate::link::admin_service::lines()
        .into_iter()
        .map(str::to_owned)
        .collect();
    every.sort();
    let granted_since = every.clone();
    laid.service
        .with(|s| s.grants = Grants::List(granted_since));

    let back = format!("/agents/{karl}/loop?database=open");
    let (status, at) = press(&rig, &karl, &back, &session).await;
    assert_eq!(
        (status, at.as_str()),
        (StatusCode::SEE_OTHER, back.as_str())
    );
    assert_eq!(ceiling_of(&rig, &karl, every.len()).await, every);
    let (_, second) = row(&rig, &karl).await;
    assert_ne!(first, second, "a new incarnation was admitted");
    assert_eq!(audited(&rig, &karl).await, (1, 1, 0));

    // **Nothing outside the ceiling**: refused, and no close.
    let (status, why) = press(&rig, &karl, &back, &session).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{why}");
    assert_eq!(audited(&rig, &karl).await, (1, 1, 1));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(row(&rig, &karl).await.1, second, "nothing closed");
}

/// **Never across an outstanding ask** (Spec 7.2): with a person's `show`
/// held at the service, the press is refused 409 with one refusal record,
/// and the connection stands; once it is answered, the press closes it.
///
/// Perturbation (measured 2026-12-11): answer `false` from
/// `Inner::outstanding`, and the press is answered 303.
#[tokio::test]
async fn a_held_ask_refuses_the_press() {
    let Some((rig, laid, karl, session)) = granted(&["show"], true).await else {
        return;
    };
    // Asked only once the connection is ready, a moment after its row:
    // asked before, the person's show is refused as not connected.
    assert_eq!(ceiling_of(&rig, &karl, 1).await, vec!["show".to_owned()]);
    let (_, first) = row(&rig, &karl).await;
    // The server's own two, at the admission and at the door's opening, are
    // landed first: one made slow would hold the connection past the
    // person's answer.
    let mut landed = 0i64;
    for _ in 0..250 {
        landed = sqlx::query_scalar(
            "SELECT count(*) FROM audit WHERE action = 'show' AND answers IS NOT NULL \
             AND target_id = $1",
        )
        .bind(&karl)
        .fetch_one(&rig.store().pool)
        .await
        .unwrap();
        if landed >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(landed >= 2, "the server's shows landed: {landed}");
    laid.service
        .with(|s| s.slow = Some(("show".to_owned(), Duration::from_secs(2))));
    // The person's is the next one.
    let shows = || {
        laid.service
            .with(|s| s.ran.iter().filter(|(v, _)| v == "show").count())
    };
    let before = shows();
    let asked = crate::verbs_tests::ask(&rig, &session, &karl, "show");
    for _ in 0..200 {
        if shows() > before {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(shows() > before, "the person's show is held");

    let back = format!("/agents/{karl}");
    let (status, why) = press(&rig, &karl, &back, &session).await;
    assert_eq!(status, StatusCode::CONFLICT, "{why}");
    assert_eq!(audited(&rig, &karl).await, (0, 0, 1));
    assert_eq!(row(&rig, &karl).await.1, first, "the connection stands");
    let (status, _, page) = asked.await.unwrap();
    assert!(
        status.is_success(),
        "the held ask was answered: {status} {page}"
    );

    // The held slot is given back as the ask's outcome lands, a moment
    // after its answer: pressed until it is.
    let mut pressed = press(&rig, &karl, &back, &session).await;
    for _ in 0..50 {
        if pressed.0 != StatusCode::CONFLICT {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        pressed = press(&rig, &karl, &back, &session).await;
    }
    assert_eq!(
        (pressed.0, pressed.1.as_str()),
        (StatusCode::SEE_OTHER, back.as_str())
    );
    let (firsts, oks, _) = audited(&rig, &karl).await;
    assert_eq!((firsts, oks), (1, 1));
}

/// **An empty ceiling is read again by itself, and only from a speaking
/// service** (Spec 7.2): with the retry's first wait short, an admin-con
/// admitted on an empty ceiling is closed and says hello again, and the
/// fifteen granted since are on the row with no press; an admin-con laid
/// with no service socket, which states no capability, is never closed.
///
/// Perturbation (measured 2026-12-11): pull no close in
/// `Inner::close_to_read_grants`, and the ceiling never holds fifteen
/// lines; spawn the retry for any empty ceiling, and the second agent's
/// incarnation moves.
#[tokio::test]
async fn an_empty_ceiling_is_read_again_by_itself() {
    let Some(rig) = rig().await else { return };
    rig.listener.set_grants_again(Duration::from_millis(100));
    let s = rig.store().clone();
    let (_, ada) = admin(&rig.app, &s, &mut authenticator(), "ada").await;
    let (karl, handles) = rig.register(&ada, "box-a", "karl").await;
    let (jane, jane_handles) = rig.register(&ada, "box-b", "jane").await;
    let karl_config = rig.take_config(&handles, 1, &ada).await;
    let jane_config = rig.take_config(&jane_handles, 1, &ada).await;

    let speaking = lay(&karl_config, &[], true).await;
    let silent = lay(&jane_config, &[], false).await;
    let (_, jane_first) = row(&rig, &jane).await;
    assert_eq!(row(&rig, &jane).await.0, Some(Vec::new()));
    speaking
        .service
        .with(|s| s.grants = Grants::List(FIFTEEN.iter().map(|g| (*g).to_owned()).collect()));
    assert_eq!(ceiling_of(&rig, &karl, 15).await, fifteen());

    // Past many of the retry's first waits, the silent agent stands.
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(
        row(&rig, &jane).await.1,
        jane_first,
        "jane was never closed"
    );
    assert!(silent.status.borrow().admitted);
}

/// **While a build waits, the empty ceiling is read again at the first
/// step** (Spec 6.6), though the retry has grown past it: with eight closes
/// in a row counted and a first wait of 100 ms, whose next is 25 s, the
/// ceiling stands empty until a build's wait is held, and is then read.
///
/// Perturbation (measured 2026-12-28): leave `soon` unread in
/// `read_grants_again_later`, and the ceiling is not read in the bound.
#[tokio::test]
async fn an_empty_ceiling_is_read_again_soon_while_a_build_waits() {
    use crate::link::checks::CheckAsk;
    let Some(rig) = rig().await else { return };
    rig.listener.set_grants_again(Duration::from_millis(100));
    let s = rig.store().clone();
    let (_, ada) = admin(&rig.app, &s, &mut authenticator(), "ada").await;
    let (karl, handles) = rig.register(&ada, "box-a", "karl").await;
    let config = rig.take_config(&handles, 1, &ada).await;
    let id: AgentId = karl.parse().unwrap();
    rig.listener.set_regrants(&id, 8);

    let speaking = lay(&config, &[], true).await;
    speaking
        .service
        .with(|s| s.grants = Grants::List(FIFTEEN.iter().map(|g| (*g).to_owned()).collect()));
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(row(&rig, &karl).await.0, Some(Vec::new()), "a longer wait");

    let soon = rig.listener.look_soon(&id);
    assert!(soon.is_some());
    assert_eq!(ceiling_of(&rig, &karl, 15).await, fifteen());
}

/// **The close is the server's own** (Spec 2.14): an admin-con closed to
/// read the grants again, by the press or by the retry, raises no
/// lost-contact alert, though it says hello again on a new incarnation.
///
/// Perturbation (measured 2026-12-11): take `GRANTS_READ_AGAIN` out of
/// `SERVERS_OWN_CLOSES`, and a lost-contact alert names the close.
#[tokio::test]
async fn reading_the_grants_again_loses_no_contact() {
    let Some((rig, laid, karl, session)) = granted(&[], true).await else {
        return;
    };
    ceiling_of(&rig, &karl, 0).await;
    let (_, first) = row(&rig, &karl).await;
    laid.service
        .with(|s| s.grants = Grants::List(FIFTEEN.iter().map(|g| (*g).to_owned()).collect()));
    // An ask of the server's own at the door's opening may be outstanding: the
    // press is then refused, and says to press again once it is answered.
    let back = format!("/agents/{karl}");
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut pressed = press(&rig, &karl, &back, &session).await;
    while pressed.0 == StatusCode::CONFLICT
        && decoded(&pressed.1).contains(&GrantsAgain::Busy.to_string())
        && tokio::time::Instant::now() < until
    {
        tokio::time::sleep(Duration::from_millis(20)).await;
        pressed = press(&rig, &karl, &back, &session).await;
    }
    assert_eq!(pressed.0, StatusCode::SEE_OTHER, "{}", pressed.1);
    ceiling_of(&rig, &karl, 15).await;
    assert_ne!(row(&rig, &karl).await.1, first);
    // The alerts' worker applies in order: give it time to land a raise.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let id: AgentId = karl.parse().unwrap();
    let alerts = rig.store().alerts_on(&id, 50).await.unwrap();
    assert!(
        !alerts.iter().any(|a| a.kind == "lost_contact"),
        "no contact was lost: {:?}",
        alerts.iter().map(|a| &a.summary).collect::<Vec<_>>()
    );
}

/// **A connection closing to read the grants again takes no new work**
/// (Spec 7.2; CodeRabbit on #433): from the close's request to its
/// teardown the connection still stands, and a transfer, a verb or a held
/// ask taken in that window would end lost or of unknown outcome. Asked
/// in the same breath as the close, before its teardown can run, a
/// transfer is refused as not connected, and the press's own check says
/// the same.
///
/// Perturbation (measured 2026-12-11): find the connection by `ready`
/// alone in `Listener::ask_transfer`, and the transfer is answered by the
/// closing connection's hello (not offered).
#[tokio::test]
async fn a_connection_closing_to_read_the_grants_takes_no_new_work() {
    let Some((rig, _laid, karl, _session)) = granted(&["show"], true).await else {
        return;
    };
    assert_eq!(ceiling_of(&rig, &karl, 1).await, vec!["show".to_owned()]);
    let id: AgentId = karl.parse().unwrap();
    let incarnation = row(&rig, &karl).await.1.expect("admitted");
    let described = crate::link::frames::Described {
        agent: "karl".to_owned(),
        agent_id: karl.clone(),
        replacement: false,
        models: None,
        bytes: 0,
        laying: None,
        ssh_keys: Vec::new(),
    };
    // The server's own `show` at the door's opening may still be
    // outstanding: asked until the close is taken.
    let mut closed = rig.listener.read_grants_again(&id, incarnation);
    for _ in 0..250 {
        if closed != Err(crate::link::listener::GrantsAgain::Busy) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        closed = rig.listener.read_grants_again(&id, incarnation);
    }
    // No await between the close's request and the asks, so no teardown
    // has run.
    assert_eq!(closed, Ok(()));
    assert_eq!(
        rig.listener
            .ask_transfer(&id, "st-0000000000000001", "tr-0000000000000001", described)
            .err(),
        Some(crate::link::listener::TransferAskError::NotConnected)
    );
    let granted: std::collections::BTreeSet<String> =
        FIFTEEN.iter().map(|g| (*g).to_owned()).collect();
    assert_eq!(
        rig.listener.grants_again_offered(&id, &granted).err(),
        Some(crate::link::listener::GrantsAgain::NotConnected)
    );
}

/// **The lines counted are those this connection can carry** (Spec 7.2,
/// 2.13; issue #473): an admin-con that lacks a line in its ceiling is
/// offered the close. The replay's line and the keeping's are counted only
/// where its hello stated them, since its next hello would not declare them
/// either, and an appliance that has no agent yet carries the lifecycle verbs
/// alone. A grant that names no admin line counts nowhere. The enrollment's
/// two lines count for a person who holds `install-loop`, since no role names
/// them.
///
/// Perturbation: count every line there is, and `replay` is offered without
/// its capability.
#[tokio::test]
async fn only_the_lines_this_connection_carries_are_counted() {
    let Some(o) = operated_saying(&["show"], &[]).await else {
        return;
    };
    let id: AgentId = o.karl.parse().unwrap();
    let mut admin_con = o.admin_con;
    for (line, needs) in [
        ("validate", None),
        ("install-loop", None),
        ("read-loop", None),
        ("gate-request", None),
        ("gate-adopt", None),
        ("read-prompt", None),
        ("list-save-points", None),
        ("check-model", None),
        ("lay-schema", None),
        ("install-state", None),
        ("release-turn", None),
        ("refuse-turn", None),
        ("install-tables", None),
        ("set-conversation", None),
        ("remove-loop", None),
        ("replay", Some(capability::REPLAY)),
        ("keep-save-points", Some(capability::KEEP)),
    ] {
        // No role names the enrollment's lines: an install asks them.
        let grant = if line.starts_with("gate-") {
            "install-loop"
        } else {
            line
        };
        let granted = std::collections::BTreeSet::from([grant.to_owned(), "turn".to_owned()]);
        for stated in [true, false] {
            // One reading serves a line that needs no capability.
            if !stated && needs.is_none() {
                continue;
            }
            let mut capabilities = vec![capability::CLOSE_SHOW.to_owned()];
            if let Some(needs) = needs.filter(|_| stated) {
                capabilities.push(needs.to_owned());
            }
            drop(admin_con);
            let dialed =
                Connector::redial_saying(&o.admin_config, &["show"], Some(capabilities), None)
                    .await;
            admin_con = admission(dialed, &["show"]).await;
            // The admission's own `show` lands before the check reads it.
            let offered = settled(&o.rig, &id, &granted).await;
            if stated {
                assert!(offered.is_ok(), "{line} under {needs:?}: {offered:?}");
            } else {
                assert_eq!(
                    offered,
                    Err(GrantsAgain::NothingOutside),
                    "{line} without {needs:?}"
                );
            }
        }
    }
    // An appliance that has no agent yet states no feed: it carries the
    // lifecycle verbs alone.
    drop(admin_con);
    let _admin_con = Connector::redial_saying(&o.admin_config, &[], None, None).await;
    for (line, offered) in [
        ("validate", Ok(())),
        ("install-loop", Err(GrantsAgain::NothingOutside)),
        ("check-model", Err(GrantsAgain::NothingOutside)),
    ] {
        let granted = std::collections::BTreeSet::from([line.to_owned()]);
        let said = settled(&o.rig, &id, &granted).await.map(|_| ());
        assert_eq!(said, offered, "{line}");
    }
}

/// What the listener answers on `granted` once the connection is ready and
/// no ask is outstanding.
async fn settled(
    rig: &Rig,
    id: &AgentId,
    granted: &std::collections::BTreeSet<String>,
) -> Result<i64, GrantsAgain> {
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        match rig.listener.grants_again_offered(id, granted) {
            Err(GrantsAgain::Busy | GrantsAgain::NotConnected)
                if tokio::time::Instant::now() < until =>
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            offered => return offered,
        }
    }
}
