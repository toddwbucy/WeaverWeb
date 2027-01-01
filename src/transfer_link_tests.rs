//! conforms: web-a-ticketed-pull-is-admitted-beside-the-live-link-and-nothing-else-is
//! conforms: web-a-transfer-is-asked-only-of-a-live-admin-con-offering-it-and-ends-with-its-link
//! conforms: web-a-transfers-end-is-landed-before-confirm-hears-it-and-done-only-where-every-path-is-right
//!
//! **The transfer's server half** (Spec 8.3, 6.2): the real listener, a box
//! enrolled against it whose picks the real puller verified, and a fake
//! admin-con holding the live admin connection with the hello it is given.
//! The ticketed pulls are the box's own `setup` asks through the real client
//! half. No test reaches an agent.

use std::path::Path;
use std::time::Duration;

use crate::agents_tests::{Connector, Heartbeating};
use crate::enrollment_tests::Enrolling;
use crate::link::client::Pulled;
use crate::link::frames::{
    Described, FromClient, Plane, Refusal, SetupAsk, ToClient, TransferFile, TransferProgress,
    capability,
};
use crate::link::listener::{AskPoint, TransferAskError, TransferOffer};
use crate::link::transfers::TransferEnd;
use crate::setup_pull_tests::{decoder_files, ready, refusal, replace_part, served, split, zeros};
use crate::store::{AgentId, Store};

/// The enrolled box's row, admin fingerprint and the config text a fake
/// admin-con dials with, its key read in.
async fn the_box(s: &Store, on_box: &Path) -> (AgentId, String, String) {
    let text = std::fs::read_to_string(on_box.join("admin-con.toml")).unwrap();
    let mut table: toml::Table = text.parse().unwrap();
    let key = std::fs::read_to_string(table["key_file"].as_str().unwrap()).unwrap();
    table.insert("key".into(), key.into());
    let agent: AgentId = table["agent_id"].as_str().unwrap().parse().unwrap();
    let fingerprint: String =
        sqlx::query_scalar("SELECT admin_fingerprint FROM agent WHERE agent_id = $1")
            .bind(agent.as_str())
            .fetch_one(&s.pool)
            .await
            .unwrap();
    (agent, fingerprint, toml::to_string(&table).unwrap())
}

/// A fake admin-con admitted and kept alive, its hello offering
/// `capabilities` and giving `no_transfer`, past the teardown of one just
/// dropped. Its ceiling grants no `show`, so the admission asks it nothing.
async fn admin_con(config: &str, capabilities: &[&str], no_transfer: Option<&str>) -> Heartbeating {
    Connector::redial_saying(
        config,
        &["load"],
        Some(capabilities.iter().map(|c| (*c).to_owned()).collect()),
        no_transfer.map(str::to_owned),
    )
    .await
    .heartbeating()
}

/// The next frame that is not a `show` or other server ask the admission
/// sends, within the fake's bound.
async fn next_transfer(c: &mut Heartbeating) -> (String, String, Box<Described>) {
    for _ in 0..16 {
        match c.recv().await {
            Some(ToClient::Transfer {
                transfer,
                ticket,
                described,
            }) => return (transfer, ticket, described),
            Some(_) => continue,
            None => break,
        }
    }
    panic!("no transfer frame reached the fake admin-con");
}

/// A ticketed pull on the box's own config, answered.
async fn ticketed(on_box: &Path, ticket: &str, blob: &str) -> Pulled {
    let link = crate::link::box_commands::setup_link(
        &on_box.join("admin-con.toml"),
        &crate::link::client::Trust::invoking(),
    )
    .unwrap();
    let ask = FromClient::Setup {
        agent: link.config().agent.clone(),
        plane: Plane::Admin,
        ask: SetupAsk::TicketedPull {
            ticket: ticket.to_owned(),
            blob: blob.to_owned(),
            offset: 0,
        },
    };
    link.pull_within(ask, Duration::from_secs(10)).await
}

/// A plain pull on the box's own config, answered.
async fn plain(on_box: &Path, blob: &str) -> Pulled {
    let link = crate::link::box_commands::setup_link(
        &on_box.join("admin-con.toml"),
        &crate::link::client::Trust::invoking(),
    )
    .unwrap();
    let ask = FromClient::Setup {
        agent: link.config().agent.clone(),
        plane: Plane::Admin,
        ask: SetupAsk::Pull {
            blob: blob.to_owned(),
            offset: 0,
        },
    };
    link.pull_within(ask, Duration::from_secs(10)).await
}

async fn person(s: &Store, name: &str) -> String {
    sqlx::query_scalar("SELECT person_id FROM person WHERE name = $1")
        .bind(name)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// A transfer begun at the store and asked of the listener, as Confirm
/// asks it: its identity and the waiter.
async fn asked(
    rig: &crate::setup_tests::Rig,
    agent: &AgentId,
    fingerprint: &str,
    setup: &str,
) -> (String, tokio::sync::oneshot::Receiver<TransferEnd>) {
    let s = rig.store();
    let transfer = s.mint_key("tr").await.unwrap();
    let ada = person(s, "ada").await;
    s.begin_transfer(&transfer, setup, &ada)
        .await
        .unwrap()
        .unwrap();
    let described = s.described(agent, fingerprint).await.unwrap().unwrap();
    let end = rig
        .listener()
        .ask_transfer(agent, setup, &transfer, described)
        .unwrap();
    (transfer, end)
}

/// **Every path of the plan as admin-con names it in its end**: the
/// described file's path under the models place, its blob, size and
/// SHA-256, each with `result`.
fn reported(described: &Described, result: &str) -> Vec<TransferFile> {
    described
        .models
        .iter()
        .flat_map(|models| models.values())
        .flat_map(|model| model.files.iter())
        .map(|f| TransferFile {
            path: f.path.clone(),
            blob: f.blob.clone(),
            bytes: f.bytes,
            sha256: f.sha256.clone(),
            result: result.to_owned(),
            reason: None,
        })
        .collect()
}

fn file(path: &str, blob: &str, sha256: &str, bytes: u64, result: &str) -> TransferFile {
    TransferFile {
        path: path.to_owned(),
        blob: blob.to_owned(),
        bytes,
        sha256: Some(sha256.to_owned()),
        result: result.to_owned(),
        reason: (result == "failed").then(|| "mismatch".to_owned()),
    }
}

/// **A ticket admits a pull beside the live admin connection, and nothing
/// else does** (Spec 8.3; the operator's ruling of 2026-11-29): with a fake
/// admin-con live and offering `transfer`, a transfer asked sends it one
/// `transfer` frame carrying a ticket of 64 hexadecimal digits and the
/// plan; the ticket admits a pull of a blob of the plan, served whole, while
/// the admin connection stays live, heard and offered. A plain pull beside
/// the live connection is still refused `already_connected`; a ticket of no
/// transfer is refused `no_ticket`; a blob outside the plan `not_picked`,
/// a blob the setup picked but the ticket's plan leaves out among them;
/// and once admin-con's end lands, the ticket admits nothing more.
///
/// Perturbations: compare no ticket's digest, and the stranger's ticket is
/// served; skip the plan's blob check, and the blob outside it is served.
#[tokio::test]
async fn a_ticket_admits_a_pull_beside_the_live_link_and_nothing_else_does() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let (agent, fingerprint, config) = the_box(s, on_box.path()).await;
    let mut con = admin_con(
        &config,
        &[capability::CLOSE_SHOW, capability::TRANSFER],
        None,
    )
    .await;
    assert_eq!(
        rig.listener().transfer_offer(&agent),
        TransferOffer::Offered
    );

    let (transfer, end) = asked(&rig, &agent, &fingerprint, &setup).await;
    let (said, ticket, described) = next_transfer(&mut con).await;
    assert_eq!(said, transfer);
    assert!(crate::link::transfers::is_ticket(&ticket), "{ticket}");
    let files = decoder_files(s, &setup).await;
    let planned: Vec<String> = described.models.as_ref().unwrap()["decoder"]
        .files
        .iter()
        .map(|f| f.blob.clone())
        .collect();
    assert_eq!(planned.len(), files.len());

    let (_, blob, _, size) = files[0].clone();
    let whole = std::fs::read(rig.puller.cache().blob(&split(), &blob).unwrap()).unwrap();
    let body = served(
        ticketed(on_box.path(), &ticket, &blob).await,
        &blob,
        size,
        0,
    )
    .await;
    assert_eq!(body, whole, "served whole beside the live link");
    assert_eq!(
        rig.listener().transfer_offer(&agent),
        TransferOffer::Offered
    );
    assert!(rig.listener().last_heard(&agent, Plane::Admin).is_some());

    assert_eq!(
        refusal(plain(on_box.path(), &blob).await),
        Refusal::AlreadyConnected,
        "only a ticket is the exception"
    );
    let stranger = crate::link::transfers::mint_ticket();
    assert_eq!(
        refusal(ticketed(on_box.path(), &stranger, &blob).await),
        Refusal::NoTicket
    );
    let outside = "0".repeat(64);
    assert_eq!(
        refusal(ticketed(on_box.path(), &ticket, &outside).await),
        Refusal::NotPicked
    );

    con.send(FromClient::TransferDone {
        transfer: transfer.clone(),
        outcome: "done".to_owned(),
        reason: None,
        files: reported(&described, "pulled"),
    });
    match tokio::time::timeout(Duration::from_secs(10), end).await {
        Ok(Ok(TransferEnd::Done { outcome, .. })) => assert_eq!(outcome, "done"),
        other => panic!("expected the end, got {other:?}"),
    }
    assert_eq!(
        refusal(ticketed(on_box.path(), &ticket, &blob).await),
        Refusal::NoTicket,
        "the ticket ends with the transfer"
    );
    assert_eq!(
        rig.listener().transfer_offer(&agent),
        TransferOffer::Offered
    );

    // A plan naming the first part alone: the second, picked and verified,
    // is outside this ticket's plan.
    let transfer = s.mint_key("tr").await.unwrap();
    s.begin_transfer(&transfer, &setup, &person(s, "ada").await)
        .await
        .unwrap()
        .unwrap();
    let mut described = s.described(&agent, &fingerprint).await.unwrap().unwrap();
    described
        .models
        .as_mut()
        .unwrap()
        .get_mut("decoder")
        .unwrap()
        .files
        .truncate(1);
    let _end = rig
        .listener()
        .ask_transfer(&agent, &setup, &transfer, described)
        .unwrap();
    let (_, ticket, _) = next_transfer(&mut con).await;
    let (_, second, _, _) = files[1].clone();
    assert_eq!(
        refusal(ticketed(on_box.path(), &ticket, &second).await),
        Refusal::NotPicked,
        "a pick outside the ticket's plan"
    );
    drop(con);
}

/// **A ticket is one row's** (Spec 8.3): a second agent's transfer's
/// ticket, presented on the first agent's credential, is refused
/// `no_ticket`, though the blob is of both plans.
///
/// Perturbation: look the ticket up in every agent's transfer, and the
/// other row's ticket is served.
#[tokio::test]
async fn another_rows_ticket_is_refused() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let (agent, fingerprint, config) = the_box(s, on_box.path()).await;
    let (_, _, lena_setup) = crate::setup_tests::begin(s, &ada, "lena").await;
    let lena_setup = lena_setup.unwrap();
    let lena_box = crate::test_dir::tempdir().unwrap();
    crate::enrollment_tests::enrolled_on_box_as(
        &rig,
        &ada,
        &lena_setup,
        lena_box.path(),
        "box-b",
        None,
        "lena",
    )
    .await;
    let (lena, _, lena_config) = the_box(s, lena_box.path()).await;
    let _karl_con = admin_con(&config, &[capability::TRANSFER], None).await;
    let mut lena_con = admin_con(&lena_config, &[capability::TRANSFER], None).await;

    // Lena's transfer carries karl's plan, so the blob is of both.
    let transfer = s.mint_key("tr").await.unwrap();
    s.begin_transfer(&transfer, &lena_setup, &person(s, "ada").await)
        .await
        .unwrap()
        .unwrap();
    let described = s.described(&agent, &fingerprint).await.unwrap().unwrap();
    let _end = rig
        .listener()
        .ask_transfer(&lena, &lena_setup, &transfer, described)
        .unwrap();
    let (_, lenas_ticket, _) = next_transfer(&mut lena_con).await;
    let (_, blob, _, _) = decoder_files(s, &setup).await[0].clone();
    assert_eq!(
        refusal(ticketed(on_box.path(), &lenas_ticket, &blob).await),
        Refusal::NoTicket
    );
}

/// **A transfer is asked only of a live admin-con offering it, one at a
/// time, and ends with its link** (Spec 8.3, 6.2): with no admin connection
/// the ask is refused not connected; an admin-con whose hello offers no
/// transfer is refused with the word it gave, and a word of no known kind
/// is kept as none; one offering it takes one transfer and a second ask
/// while it runs is refused running; its progress is held for the page,
/// progress naming another transfer is dropped without touching it, and a
/// blob outside the plan is not kept; and when its connection drops,
/// Confirm hears the link ended, the row is ended, and the ticket admits
/// nothing more. Past its bound a transfer ends the same way.
///
/// Perturbations: take a transfer as offered whatever the hello says, and
/// the hello without it is asked; let the transfer outlive its connection,
/// and the waiter hears nothing; keep progress whatever transfer it names,
/// and no line says it was dropped; keep every blob a frame names, and the
/// stranger is held; write a refused end once, and the row stays
/// `running`.
#[tokio::test]
async fn a_transfer_is_asked_only_where_offered_and_ends_with_its_link() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let (agent, fingerprint, config) = the_box(s, on_box.path()).await;
    let described = s.described(&agent, &fingerprint).await.unwrap().unwrap();
    let ask = |transfer: &str| {
        rig.listener()
            .ask_transfer(&agent, &setup, transfer, described.clone())
            .map(|_| ())
    };
    assert_eq!(
        rig.listener().transfer_offer(&agent),
        TransferOffer::NotConnected
    );
    assert_eq!(
        ask("tr-0000000000000001"),
        Err(TransferAskError::NotConnected)
    );

    let older = admin_con(&config, &[capability::CLOSE_SHOW], Some("missing")).await;
    assert_eq!(
        rig.listener().transfer_offer(&agent),
        TransferOffer::NotOffered(Some("missing".to_owned()))
    );
    assert_eq!(
        ask("tr-0000000000000001"),
        Err(TransferAskError::NotOffered(Some("missing".to_owned())))
    );
    drop(older);
    let odd = admin_con(&config, &[], Some("a word of no kind")).await;
    assert_eq!(
        rig.listener().transfer_offer(&agent),
        TransferOffer::NotOffered(None)
    );
    drop(odd);

    let mut con = admin_con(&config, &[capability::TRANSFER], None).await;
    let (transfer, end) = asked(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!(ask("tr-0000000000000002"), Err(TransferAskError::Running));
    let (_, ticket, _) = next_transfer(&mut con).await;
    let (_, blob, _, size) = decoder_files(s, &setup).await[0].clone();
    let at = |done| {
        vec![TransferProgress {
            blob: blob.clone(),
            bytes: size,
            done,
        }]
    };
    let held_as = |want: Vec<TransferProgress>| {
        let rig = &rig;
        let agent = &agent;
        async move {
            let until = tokio::time::Instant::now() + Duration::from_secs(5);
            while rig.listener().transfer_progress(agent).map(|p| p.1) != Some(want.clone()) {
                assert!(
                    tokio::time::Instant::now() < until,
                    "the progress is held: {want:?}"
                );
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    };
    con.send(FromClient::TransferProgress {
        transfer: transfer.clone(),
        files: at(3),
    });
    held_as(at(3)).await;
    // **Another transfer's progress is dropped** (#276's review): a value
    // of its own, and the listener's line saying it dropped it is the
    // barrier, the connection's frames read in order, before the progress
    // is read again.
    let capture = crate::test_log::global_capture();
    let mark = capture.mark();
    con.send(FromClient::TransferProgress {
        transfer: "tr-ffffffffffffffff".to_owned(),
        files: at(7),
    });
    assert!(
        capture
            .logged(
                mark,
                &["sent progress of tr-ffffffffffffffff", "dropped"],
                Duration::from_secs(5),
            )
            .await,
        "the other transfer's progress was not dropped"
    );
    assert_eq!(
        rig.listener().transfer_progress(&agent).map(|p| p.1),
        Some(at(3)),
        "another transfer's progress changed this one's"
    );
    // **A blob outside the plan is not kept** (#276's review), one of no
    // shape among them, whose name the page would cut inside a character.
    let mut with_stranger = at(5);
    with_stranger.push(TransferProgress {
        blob: format!("{}\u{e9}", "0".repeat(15)),
        bytes: 1,
        done: 1,
    });
    con.send(FromClient::TransferProgress {
        transfer: transfer.clone(),
        files: with_stranger,
    });
    held_as(at(5)).await;

    // **An end the store refuses is written again** (#276's review): the
    // link's end is refused twice, the waiter hears it at once, and the row
    // still ends within five seconds.
    crate::store::transfer::fail_next_ends(&transfer, 2);
    drop(con);
    match tokio::time::timeout(Duration::from_secs(10), end).await {
        Ok(Ok(TransferEnd::Lost(why))) => assert!(why.contains("admin link ended"), "{why}"),
        other => panic!("expected the link's end, got {other:?}"),
    }
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    let row = loop {
        let row = s.transfer_of(&setup).await.unwrap().unwrap();
        if row.state != "running" || tokio::time::Instant::now() >= until {
            break row;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(
        (row.transfer_id.as_str(), row.state.as_str()),
        (transfer.as_str(), "ended")
    );
    assert_eq!(
        refusal(ticketed(on_box.path(), &ticket, &blob).await),
        Refusal::NoTicket
    );

    rig.listener().shorten_transfer_bound(200);
    let mut con = admin_con(&config, &[capability::TRANSFER], None).await;
    let (transfer, end) = asked(&rig, &agent, &fingerprint, &setup).await;
    let _ = next_transfer(&mut con).await;
    match tokio::time::timeout(Duration::from_secs(10), end).await {
        Ok(Ok(TransferEnd::Lost(why))) => assert!(why.contains("bound"), "{why}"),
        other => panic!("expected the bound's end, got {other:?}"),
    }
    let row = s.transfer_of(&setup).await.unwrap().unwrap();
    assert_eq!(
        (row.transfer_id.as_str(), row.state.as_str()),
        (transfer.as_str(), "ended")
    );
}

/// **No transfer is asked of an admin connection whose teardown has begun**
/// (Spec 8.3; the fix round of 2026-11-30): the teardown held past its
/// transfer's loss, its live entry still standing and still read as
/// offering the transfer, a transfer asked then is refused `not_connected`,
/// never bound to the dying incarnation to wait out its bound with no form
/// on the page.
///
/// Perturbation: mark no entry torn, and the ask is taken and its waiter
/// hears nothing.
#[tokio::test]
async fn no_transfer_is_asked_of_a_connection_whose_teardown_began() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let (agent, fingerprint, config) = the_box(s, on_box.path()).await;
    let con = admin_con(&config, &[capability::TRANSFER], None).await;
    let (reached, release) = rig.listener().pause_ask_at(AskPoint::AfterTransferLoss);
    drop(con);
    tokio::time::timeout(Duration::from_secs(10), reached.notified())
        .await
        .expect("the teardown did not reach its transfer's loss");
    assert_eq!(
        rig.listener().transfer_offer(&agent),
        TransferOffer::Offered,
        "the window is not the one between the loss and the entry's removal"
    );
    let transfer = s.mint_key("tr").await.unwrap();
    let ada = person(s, "ada").await;
    s.begin_transfer(&transfer, &setup, &ada)
        .await
        .unwrap()
        .unwrap();
    let described = s.described(&agent, &fingerprint).await.unwrap().unwrap();
    let asked = rig
        .listener()
        .ask_transfer(&agent, &setup, &transfer, described)
        .map(|_| ());
    release.notify_one();
    assert_eq!(asked, Err(TransferAskError::NotConnected));
}

/// **admin-con's progress ticker ends with its transfer** (Spec 8.3; the
/// fix round of 2026-11-30): a transfer run by admin-con's slot, its file's
/// read held at the listener so the transfer stands mid-copy and its ticker
/// runs, is ended as a lost link ends it; within five seconds no sender of
/// the connection's write path is left, so the connection's close waits on
/// nothing.
///
/// Perturbation: spawn the ticker apart with no guard, and its sender
/// outlives the transfer.
#[tokio::test]
async fn a_transfers_ticker_ends_with_it() {
    use crate::link::admin_con::AdminConConfig;
    use crate::link::client::{Connect, Incoming, Link};
    use crate::link::transfer_box::TransferSlot;
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let (agent, fingerprint, _) = the_box(s, on_box.path()).await;
    let models = crate::test_dir::tempdir().unwrap();
    let slot = TransferSlot::paced(
        Some(models.path().to_path_buf()),
        crate::setup_pull_tests::PACE,
    );
    let link = AdminConConfig::load_by(
        &on_box.path().join("admin-con.toml"),
        &crate::link::client::Trust::invoking(),
    )
    .unwrap()
    .link;
    slot.at_hello(&link).unwrap();
    // The connectors' own connection, whose write path the transfer is given.
    let hello = FromClient::Hello {
        agent: link.agent.clone(),
        plane: Plane::Admin,
        tail: None,
        ceiling: Some(vec!["load".to_owned()]),
        door: Some(false),
        capabilities: Some(vec![capability::TRANSFER.to_owned()]),
        no_transfer: None,
        uid: None,
    };
    let dialed = Link::new(link).unwrap().connect(hello).await;
    let Connect::Admitted(mut con) = dialed else {
        panic!("the hello was not taken");
    };
    let (transfer, _end) = asked(&rig, &agent, &fingerprint, &setup).await;
    let (ticket, described) = loop {
        match con.recv().await {
            Incoming::Frame(ToClient::Transfer {
                ticket, described, ..
            }) => break (ticket, described),
            Incoming::Frame(_) => {}
            _ => panic!("no transfer frame came"),
        }
    };
    let hold = rig.listener().read_hold();
    hold.keep_all();
    let tx = con.sender().unwrap();
    slot.start(tx, transfer, ticket, *described).await;
    let until = tokio::time::Instant::now() + Duration::from_secs(10);
    while hold.arrived() == 0 {
        assert!(
            tokio::time::Instant::now() < until,
            "the transfer never reached a read"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    slot.end();
    // The writer ends once its last sender is gone, or at the bound.
    let began = tokio::time::Instant::now();
    con.close_within(Duration::from_secs(5)).await;
    let closed = began.elapsed() < Duration::from_secs(5);
    hold.open();
    assert!(
        closed,
        "a sender of the connection's write path outlived its transfer"
    );
}

/// **admin-con's end is landed before Confirm hears it, and `done` only
/// where every path is right** (Spec 8.3, 6.2): an end saying done over a
/// failed path lands `failed` with its file rows, and the waiter hears
/// `failed`; a `done` leaving a path of the plan out lands `failed` naming
/// it; an end whose report the store refuses lands `failed` saying
/// so, with no file rows; and a restart's start ends a running transfer.
///
/// Perturbations: tell the waiter before landing, and the row still runs
/// when it hears; land the box's word as given, and done over a failed path
/// lands done; end no running transfer at the start, and it runs on.
#[tokio::test]
async fn a_transfers_end_is_landed_first_and_done_only_where_every_path_is_right() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let (agent, fingerprint, config) = the_box(s, on_box.path()).await;
    let files = decoder_files(s, &setup).await;
    let mut con = admin_con(&config, &[capability::TRANSFER], None).await;

    let (transfer, end) = asked(&rig, &agent, &fingerprint, &setup).await;
    let (_, _, described) = next_transfer(&mut con).await;
    let mut said = reported(&described, "found");
    said[1].result = "failed".to_owned();
    said[1].reason = Some("mismatch".to_owned());
    con.send(FromClient::TransferDone {
        transfer: transfer.clone(),
        outcome: "done".to_owned(),
        reason: None,
        files: said,
    });
    match tokio::time::timeout(Duration::from_secs(10), end).await {
        Ok(Ok(TransferEnd::Done {
            outcome, reason, ..
        })) => {
            assert_eq!(outcome, "failed");
            assert!(reason.unwrap().contains("not on the disk"));
        }
        other => panic!("expected the end, got {other:?}"),
    }
    let row = s.transfer_of(&setup).await.unwrap().unwrap();
    assert_eq!(row.state, "failed", "landed before the waiter heard");
    assert_eq!(row.files.len(), files.len());
    assert_eq!(row.files.iter().filter(|f| f.result == "failed").count(), 1);

    // **A short list is not `done`** (the fix round of 2026-11-30): the
    // plan the listener kept with the transfer names the path left out.
    let (transfer, end) = asked(&rig, &agent, &fingerprint, &setup).await;
    let (_, _, described) = next_transfer(&mut con).await;
    let mut short = reported(&described, "found");
    let left_out = short.remove(0);
    con.send(FromClient::TransferDone {
        transfer: transfer.clone(),
        outcome: "done".to_owned(),
        reason: None,
        files: short,
    });
    match tokio::time::timeout(Duration::from_secs(10), end).await {
        Ok(Ok(TransferEnd::Done {
            outcome, reason, ..
        })) => {
            assert_eq!(outcome, "failed");
            assert_eq!(
                reason,
                Some(format!("the box named no result for {}", left_out.path))
            );
        }
        other => panic!("expected the end, got {other:?}"),
    }

    let (transfer, end) = asked(&rig, &agent, &fingerprint, &setup).await;
    let _ = next_transfer(&mut con).await;
    con.send(FromClient::TransferDone {
        transfer: transfer.clone(),
        outcome: "done".to_owned(),
        reason: None,
        files: vec![file("a", "not a blob", "not a digest", 1, "pulled")],
    });
    match tokio::time::timeout(Duration::from_secs(10), end).await {
        Ok(Ok(TransferEnd::Done {
            outcome, reason, ..
        })) => {
            assert_eq!(outcome, "failed");
            assert_eq!(
                reason.as_deref(),
                Some("the box's report could not be recorded")
            );
        }
        other => panic!("expected the end, got {other:?}"),
    }
    let row = s.transfer_of(&setup).await.unwrap().unwrap();
    assert_eq!((row.state.as_str(), row.files.len()), ("failed", 0));

    let left = s.mint_key("tr").await.unwrap();
    s.begin_transfer(&left, &setup, &person(s, "ada").await)
        .await
        .unwrap()
        .unwrap();
    assert!(
        s.begin_transfer(
            &s.mint_key("tr").await.unwrap(),
            &setup,
            &person(s, "ada").await
        )
        .await
        .unwrap()
        .is_err(),
        "one runs per setup"
    );
    assert_eq!(s.end_running_transfers().await.unwrap(), 1);
    let row = s.transfer_of(&setup).await.unwrap().unwrap();
    assert_eq!(
        (row.transfer_id.as_str(), row.state.as_str()),
        (left.as_str(), "ended")
    );
    drop(con);
}

/// **A revoke ends a ticketed pull in flight** (Spec 8.3; the Planner's
/// decision of 2026-11-29 on #258's review, which ends a setup pull at its
/// credential's revoke, carried to the ticketed pull, which claims nothing):
/// with a 32 MiB part's ticketed pull served to a box that reads nothing,
/// its permit is held, and the admin credential's revoke frees it within a
/// second, far short of the writer's silence bound.
///
/// Perturbation: close neither its connection, whose end is its transfer's,
/// nor the pull, and the permit is held past that second.
#[tokio::test]
async fn a_revoke_ends_a_ticketed_pull_in_flight() {
    use crate::link::listener::TRANSFERS_IN_FLIGHT;
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let size = 32u64 << 20;
    let (_, blob) = replace_part(&rig, &setup, 0, size, zeros(size)).await;
    let (agent, fingerprint, config) = the_box(s, on_box.path()).await;
    let mut con = admin_con(&config, &[capability::TRANSFER], None).await;
    let (_transfer, _end) = asked(&rig, &agent, &fingerprint, &setup).await;
    let (_, ticket, _) = next_transfer(&mut con).await;
    let Pulled::Serving(serving) = ticketed(on_box.path(), &ticket, &blob).await else {
        panic!("the ticketed pull was not served");
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        rig.listener().transfers_free(),
        TRANSFERS_IN_FLIGHT - 1,
        "the ticketed pull streams on while its credential is live"
    );
    let revoked = crate::link::verbs::revoke(s, agent.as_str(), Plane::Admin, None).await;
    assert!(revoked.ok, "{}", revoked.value);
    let until = std::time::Instant::now() + Duration::from_secs(1);
    while rig.listener().transfers_free() < TRANSFERS_IN_FLIGHT {
        assert!(
            std::time::Instant::now() < until,
            "the ticketed pull's permit is still held a second after its credential's revoke"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    drop(serving);
    drop(con);
}

/// **A revoke whose notification was lost ends a ticketed pull at the
/// sweep** (Spec 8.3): with a 32 MiB part's ticketed pull served to a box
/// that reads nothing, the admin credential revoked at the store with no
/// notification, the permit stays held until the sweep, which frees it within
/// a second.
///
/// Perturbation: sweep neither the connection, whose end is its transfer's,
/// nor its pull, and the permit is held past that second.
#[tokio::test]
async fn a_lost_revoke_ends_a_ticketed_pull_at_the_sweep() {
    use crate::link::listener::TRANSFERS_IN_FLIGHT;
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let size = 32u64 << 20;
    let (_, blob) = replace_part(&rig, &setup, 0, size, zeros(size)).await;
    let (agent, fingerprint, config) = the_box(s, on_box.path()).await;
    let mut con = admin_con(&config, &[capability::TRANSFER], None).await;
    let (_transfer, _end) = asked(&rig, &agent, &fingerprint, &setup).await;
    let (_, ticket, _) = next_transfer(&mut con).await;
    let Pulled::Serving(serving) = ticketed(on_box.path(), &ticket, &blob).await else {
        panic!("the ticketed pull was not served");
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(rig.listener().transfers_free(), TRANSFERS_IN_FLIGHT - 1);
    sqlx::query(
        "UPDATE agent SET admin_state = 'revoked', admin_state_at = now() WHERE agent_id = $1",
    )
    .bind(agent.as_str())
    .execute(&s.pool)
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        rig.listener().transfers_free(),
        TRANSFERS_IN_FLIGHT - 1,
        "no notification, so the ticketed pull streams on until the sweep"
    );
    rig.listener().sweep_revoked().await;
    let until = std::time::Instant::now() + Duration::from_secs(1);
    while rig.listener().transfers_free() < TRANSFERS_IN_FLIGHT {
        assert!(
            std::time::Instant::now() < until,
            "the ticketed pull's permit is still held a second after the sweep"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    drop(serving);
}

/// **A transfer's end cuts its pull in flight** (#287): nobody waits for the
/// rest of its bytes, so the place it held is free within two seconds, far
/// short of the writer's silence bound.
///
/// Perturbation: close no pull as its transfer ends.
#[tokio::test]
async fn a_transfers_end_cuts_its_ticketed_pull() {
    use crate::link::listener::TRANSFERS_IN_FLIGHT;
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let size = 32u64 << 20;
    let (_, blob) = replace_part(&rig, &setup, 0, size, zeros(size)).await;
    let (agent, fingerprint, config) = the_box(s, on_box.path()).await;
    let mut con = admin_con(&config, &[capability::TRANSFER], None).await;
    rig.listener().shorten_transfer_bound(3000);
    let (_transfer, end) = asked(&rig, &agent, &fingerprint, &setup).await;
    let (_, ticket, _) = next_transfer(&mut con).await;
    // The transfer keeps its short bound; a connection from here on has a
    // long one, so the writer's silence does not free the permit.
    rig.listener().set_transfer_bound(Duration::from_secs(300));
    let Pulled::Serving(serving) = ticketed(on_box.path(), &ticket, &blob).await else {
        panic!("the ticketed pull was not served");
    };
    assert_eq!(rig.listener().transfers_free(), TRANSFERS_IN_FLIGHT - 1);
    let ended = tokio::time::timeout(Duration::from_secs(10), end).await;
    assert!(matches!(ended, Ok(Ok(TransferEnd::Lost(_)))), "{ended:?}");
    let until = std::time::Instant::now() + Duration::from_secs(2);
    while rig.listener().transfers_free() < TRANSFERS_IN_FLIGHT && std::time::Instant::now() < until
    {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        rig.listener().transfers_free(),
        TRANSFERS_IN_FLIGHT,
        "the ticketed pull still holds its permit after its transfer ended"
    );
    drop(serving);
    drop(con);
}

/// **One appliance holds one place** (#284): while a pull of a transfer is
/// served to a box that reads nothing, the next pull of that transfer takes
/// its place and not a further one.
///
/// Perturbation: keep the pull before beside the new one.
#[tokio::test]
async fn one_appliance_holds_one_place_of_the_transfers() {
    use crate::link::listener::TRANSFERS_IN_FLIGHT;
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let size = 32u64 << 20;
    let (_, blob) = replace_part(&rig, &setup, 0, size, zeros(size)).await;
    let (agent, fingerprint, config) = the_box(s, on_box.path()).await;
    let mut con = admin_con(&config, &[capability::TRANSFER], None).await;
    let (_transfer, _end) = asked(&rig, &agent, &fingerprint, &setup).await;
    let (_, ticket, _) = next_transfer(&mut con).await;
    let mut pulls = Vec::new();
    for n in 0..TRANSFERS_IN_FLIGHT {
        let Pulled::Serving(serving) = ticketed(on_box.path(), &ticket, &blob).await else {
            panic!("pull {n} was not served");
        };
        pulls.push(serving);
        let until = std::time::Instant::now() + Duration::from_secs(2);
        while rig.listener().transfers_free() != TRANSFERS_IN_FLIGHT - 1 {
            assert!(
                std::time::Instant::now() < until,
                "after pull {n} one appliance holds {} places",
                TRANSFERS_IN_FLIGHT - rig.listener().transfers_free()
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    drop(pulls);
    drop(con);
}

/// A transfer's end whose landing stalls still answers its waiter within a
/// bound, and the stalled landing never lands (#296).
///
/// Perturbation: await the landing with no bound, and the waiter hears nothing
/// while the row is held.
#[tokio::test]
async fn a_stalled_landing_still_answers_the_waiter() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let (agent, fingerprint, config) = the_box(s, on_box.path()).await;
    let mut con = admin_con(&config, &[capability::TRANSFER], None).await;
    rig.listener().shorten_transfer_bound(3000);
    let (transfer, end) = asked(&rig, &agent, &fingerprint, &setup).await;
    let (_, _, described) = next_transfer(&mut con).await;
    let mut held = s.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM setup_transfer WHERE transfer_id = $1 FOR UPDATE")
        .bind(&transfer)
        .execute(&mut *held)
        .await
        .unwrap();
    con.send(FromClient::TransferDone {
        transfer: transfer.clone(),
        outcome: "done".to_owned(),
        reason: None,
        files: reported(&described, "found"),
    });
    let heard = tokio::time::timeout(Duration::from_secs(40), end).await;
    let row = s.transfer_of(&setup).await.unwrap().unwrap();
    held.rollback().await.unwrap();
    assert!(
        matches!(heard, Ok(Ok(_))),
        "the waiter heard nothing in 40 s, the row {}: {heard:?}",
        row.state
    );
    // The row is free again, and the landing that was let go did not land.
    for _ in 0..250 {
        if s.transfer_of(&setup).await.unwrap().unwrap().state != "running" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let row = s.transfer_of(&setup).await.unwrap().unwrap();
    assert_eq!(row.state, "ended");
    drop(con);
}
