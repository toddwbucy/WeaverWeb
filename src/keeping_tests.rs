//! **What an agent keeps of its save points** (Spec 7.13; the operator
//! contract's section 8.22, version 14): a person's number and marks through
//! the page and the real listener, the server's own mark for a pack, and an
//! agent that takes no such ask. The connector is a fake that answers as
//! WeaverAgent's transcript of its service does. No name is a real one.

use std::time::Duration;

use axum::http::{StatusCode, header};
use serde_json::{Value, json};

use crate::admin_tests::{form, send_as, signed_in};
use crate::host;
use crate::link::frames::{FromClient, Principal, ToClient, VerbFault, VerbOutcome, capability};
use crate::link::listener::VerbError;
use crate::packing::{Keeper, Kept};
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::verbs_tests::{Operated, answer, operated_saying, readmitted_admin};

const LINE: &str = "keep-save-points";
const LIST: &str = "list-save-points";
const LINES: [&str; 3] = ["show", LIST, LINE];
const STATES: [&str; 2] = [capability::PROMPT, capability::KEEP];
const PACK: &str = "tp-0123456789abcdef";

fn digest(of: char) -> String {
    of.to_string().repeat(64)
}

/// A listing at version 14: each save point's letter and its marks, the oldest
/// first, a day apart.
fn listed(keep: u64, cut: bool, points: &[(char, &[&str])]) -> Value {
    let line = |(i, (of, marks)): (usize, &(char, &[&str]))| {
        json!({
            "name": format!("{:04}-2026120{}T100000Z.save-point", i + 1, i + 1),
            "sha256": digest(*of), "ordinal": i + 1,
            "taken": format!("2026-12-0{}T10:00:00Z", i + 1), "how": "published",
            "prompt": null, "loadable": true, "marks": marks,
        })
    };
    let lines: Vec<Value> = points.iter().enumerate().map(line).collect();
    json!({"kind": "save_points", "keep": keep, "cut": 2 * u64::from(cut), "lines": lines})
}

fn kept(keep: u64, marks: &[(char, &str)]) -> Value {
    let mark = |(of, owner): &(char, &str)| json!({"save_point": digest(*of), "owner": owner});
    let marks: Vec<Value> = marks.iter().map(mark).collect();
    json!({"kind": "save_points_kept", "keep": keep, "marks": marks})
}

async fn page(o: &Operated, session: &str, query: &str) -> String {
    let uri = format!("/agents/{}/trace/store{query}", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    crate::surfaces::assert_framed(&page);
    let (_, part) = page.split_once("id=\"save-points\"").unwrap();
    part.split_once("</section>").unwrap().0.to_owned()
}

type Pressed = tokio::task::JoinHandle<(StatusCode, axum::http::HeaderMap, String)>;

fn press(o: &Operated, session: &str, act: &str, value: &str) -> Pressed {
    let (app, session) = (o.rig.app.clone(), session.to_owned());
    let uri = format!("/agents/{}/trace/save-points", o.karl);
    let body = form(&[("act", act), ("value", value)]);
    tokio::spawn(async move { send_as(&app, "POST", &uri, Some(body), &session).await })
}

/// The next frame but the server's own bookkeeping.
async fn next(o: &mut Operated) -> ToClient {
    loop {
        match o.admin_con.recv().await.expect("a frame") {
            ToClient::Ack { .. } | ToClient::Landed { .. } => {}
            frame => return frame,
        }
    }
}

/// The next ask, which must be for what is kept: its id, who asks, and the ask
/// as the contract writes it.
async fn asked(o: &mut Operated) -> (u64, Principal, Value) {
    match next(o).await {
        ToClient::KeepSavePoints {
            id,
            principal,
            keep,
            mark,
            unmark,
        } => {
            let ask = json!({"keep": keep, "mark": mark, "unmark": unmark});
            let ask = ask.as_object().unwrap().clone();
            let ask = ask.into_iter().filter(|(_, v)| !v.is_null()).collect();
            (id, principal, Value::Object(ask))
        }
        frame => panic!("{frame:?}"),
    }
}

async fn says(o: &mut Operated, id: u64, said: Result<VerbOutcome, VerbFault>) {
    let (outcome, error) = match said {
        Ok(outcome) => (Some(outcome), None),
        Err(fault) => (None, Some(fault)),
    };
    let frame = FromClient::Verb { id, outcome, error };
    o.admin_con.send(frame).await;
}

/// Where a press leads, which is this page again.
async fn leads(pressed: Pressed) -> String {
    let (status, headers, body) = pressed.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let to = headers[header::LOCATION].to_str().unwrap();
    let (_, to) = to.split_once("/trace/store").unwrap();
    to.strip_suffix("#save-points").unwrap().to_owned()
}

async fn lists(o: &mut Operated, listing: Value) {
    let pressed = press(o, &o.bea_session, "list", "");
    let ToClient::Verb { id, verb, .. } = next(o).await else {
        panic!("a listing is asked");
    };
    assert_eq!(verb, LIST);
    says(o, id, Ok(answer(LIST, listing, 0))).await;
    assert_eq!(leads(pressed).await, "");
}

async fn alerts(o: &Operated) -> Vec<String> {
    let raised = "SELECT summary FROM alert ORDER BY 1";
    let raised = sqlx::query_scalar(raised);
    raised.fetch_all(&o.rig.store().pool).await.unwrap()
}

fn holds(page: &str, said: &[&str]) {
    for said in said {
        assert!(page.contains(said), "{said}: {page}");
    }
}

fn lacks(page: &str, said: &[&str]) {
    for said in said {
        assert!(!page.contains(said), "{said}: {page}");
    }
}

/// **A person sets what the agent keeps.** The page says what goes before
/// anything is asked, and who marked each save point. A person takes off a
/// person's mark alone. Each press is one ask of theirs, and the page then
/// draws the agent's answer, or says in one sentence why it was not done.
///
/// Perturbations: count a marked save point among those that go; leave the next
/// unload's own out of the count; name the newest in place of the oldest, or
/// none, in the list; offer to lift a pack's mark; write no answer at the door;
/// take the answer to another ask; let a cut list forget the marks
/// on what it leaves out; write no record beside the first; raise an alert for a
/// mark that finds no room; or say that nothing changed where that is not known.
///
/// conforms: web-what-goes-of-the-save-points-is-said-before-it-is-asked
#[tokio::test]
async fn a_person_sets_what_the_agent_keeps() {
    let Some(mut o) = operated_saying(&LINES, &STATES).await else {
        return;
    };
    let first = page(&o, &o.bea_session, "").await;
    holds(
        &first,
        &["The agent has not said here how many save points it keeps."],
    );
    holds(
        &first,
        &["The agent has not listed its save points here yet."],
    );
    lacks(&first, &["disabled", "Keep this one"]);

    let points: [(char, &[&str]); 6] = [
        ('a', &[PACK]),
        ('b', &[]),
        ('c', &["person"]),
        ('d', &[]),
        ('e', &[]),
        // The same bytes under another name.
        ('e', &[]),
    ];
    lists(&mut o, listed(10, false, &points)).await;
    let shown = page(&o, &o.bea_session, "").await;
    holds(
        &shown,
        &[
            "The agent keeps its last 10 states, as it said at ",
            "<td>Weaver Web</td>",
            "<td>a person</td>",
            "value=\"10\"",
        ],
    );
    assert_eq!(shown.matches("Take the mark off").count(), 1, "{shown}");
    // Beside a pack's mark a person may put their own.
    assert_eq!(shown.matches("Keep this one").count(), 5, "{shown}");
    let pack_line = shown.split("<tr>").find(|l| l.contains("Weaver Web"));
    lacks(pack_line.unwrap(), &["Take the mark off"]);

    for (number, said) in [
        (
            "4",
            "No save point goes at the end of the next clean unload.",
        ),
        (
            "3",
            "at most 1 save point goes, the oldest that nobody marked.",
        ),
        (
            "1",
            "at most 3 save points go, the oldest that nobody marked.",
        ),
    ] {
        let looked = page(&o, &o.bea_session, &format!("?keep={number}")).await;
        holds(&looked, &["Nothing is removed now.", said]);
        // The list names just those, the oldest that nobody marked.
        let goes = format!("may go at the next clean unload, with {number} kept");
        let named = ['e', 'd', 'b'].map(|of| {
            let short = &digest(of)[..12];
            let line = looked.split("<tr>").find(|line| line.contains(short));
            line.unwrap().contains(&goes)
        });
        let of: usize = number.parse().unwrap();
        assert_eq!(named, [of < 2, of < 3, of < 4], "{number}: {looked}");
        assert_eq!(
            looked.matches(&goes).count(),
            named.iter().filter(|n| **n).count() + usize::from(of < 2)
        );
        holds(&looked, &["The agent keeps its last 10 states"]);
    }
    // The list may be older than what the agent holds (#693).
    for (state, at, more) in [
        ("unloaded", "- interval '1 hour'", false),
        ("unloaded", "+ interval '1 hour'", true),
        ("idle", "- interval '1 hour'", true),
    ] {
        let set = format!(
            "UPDATE agent SET load_state = $2, load_state_at = now() {at} WHERE agent_id = $1"
        );
        let set = sqlx::query(sqlx::AssertSqlSafe(set))
            .bind(o.karl.as_str())
            .bind(state);
        set.execute(&o.rig.store().pool).await.unwrap();
        let looked = page(&o, &o.bea_session, "?keep=4").await;
        holds(
            &looked,
            &["This is counted from the list that the agent gave at "],
        );
        let said = looked.contains("It may have run since, so more may go.");
        assert_eq!(said, more, "{state} {at}: {looked}");
    }
    let same = page(&o, &o.bea_session, "?keep=10").await;
    lacks(&same, &["Nothing is removed now."]);
    for wrong in ["0", "1001", "x", ""] {
        let looked = page(&o, &o.bea_session, &format!("?keep={wrong}")).await;
        holds(&looked, &["Write a whole number, 1 to 1000."]);
        lacks(&looked, &["Nothing is removed now."]);
        let refused = press(&o, &o.bea_session, "keep", wrong).await.unwrap();
        assert_eq!(refused.0, StatusCode::BAD_REQUEST, "{wrong}");
    }
    let (frames, closed) = o.admin_con.frames_within(Duration::from_millis(100)).await;
    assert!(frames.is_empty() && !closed, "{frames:?}");

    let bea = Principal::Person {
        person_id: o.bea.clone(),
    };
    let marks = [('a', PACK), ('c', "person")];
    let pressed = press(&o, &o.bea_session, "keep", "3");
    let (id, by, ask) = asked(&mut o).await;
    assert_eq!((by, ask), (bea.clone(), json!({"keep": 3})));
    says(&mut o, id, Ok(answer(LINE, kept(3, &marks), 0))).await;
    assert_eq!(leads(pressed).await, "");
    let shown = page(&o, &o.bea_session, "").await;
    holds(&shown, &["The agent keeps its last 3 states"]);
    assert_eq!(shown.matches("Keep this one").count(), 5, "{shown}");
    // With the number that stands the oldest that nobody marked may go next.
    let next = "may go at the next clean unload</span>";
    assert_eq!(shown.matches(next).count(), 1, "{shown}");
    let line = shown.split("<tr>").find(|line| line.contains(next));
    assert!(line.unwrap().contains(&digest('b')[..12]), "{shown}");

    // What the agent answers, where the press leads, and what it says.
    let full = json!({"kind": "keep_refused", "cause": "count"});
    let gone = json!({"kind": "save_point_not_here", "save_point": digest('b')});
    let busy = json!({"kind": "invocation_in_flight"});
    let unread = json!({"kind": "io_error"});
    let fault = |kind: &str| {
        Err(VerbFault {
            kind: kind.to_owned(),
            message: "said by the box".to_owned(),
        })
    };
    let ran = |said, exit| Ok(answer(LINE, said, exit));
    let quiet = 4;
    let later = "The agent has not answered yet.";
    let trials = [
        (
            ran(full, 1),
            "?said=full",
            "The agent holds 100 marks already",
        ),
        (
            ran(gone, 0),
            "?said=gone",
            "The agent no longer has that save point",
        ),
        (
            ran(busy, 1),
            "?said=busy",
            "The agent is at something else now.",
        ),
        (
            ran(unread, 1),
            "?said=refused",
            "The agent refused it, and nothing",
        ),
        (
            fault(VerbFault::BUSY),
            "?said=busy",
            "The agent is at something else now.",
        ),
        (
            fault(VerbFault::NOT_STARTED),
            "?said=refused",
            "The agent refused it, and nothing",
        ),
        // What this did is not known.
        (fault(VerbFault::UNKNOWN), "?said=late", later),
    ];
    for (n, (said, to, sentence)) in trials.into_iter().enumerate() {
        if n < quiet {
            assert_eq!(alerts(&o).await, Vec::<String>::new());
        }
        let pressed = press(&o, &o.bea_session, "mark", &digest('b'));
        let (id, by, ask) = asked(&mut o).await;
        let mark = json!({"mark": {"save_point": digest('b'), "owner": "person"}});
        assert_eq!((by, ask), (bea.clone(), mark));
        says(&mut o, id, said).await;
        assert_eq!(leads(pressed).await, to);
        holds(&page(&o, &o.bea_session, to).await, &[sentence]);
    }
    lacks(
        &page(&o, &o.bea_session, "?said=other").await,
        &["role=\"alert\""],
    );

    // The list is cut: the mark on what it leaves out is known from before.
    lists(&mut o, listed(3, true, &[('d', &[]), ('e', &["person"])])).await;
    let row = o.rig.store().kept_points(&o.karl.parse().unwrap()).await;
    let row = row.unwrap().unwrap();
    assert_eq!(row.owners(&digest('a')).collect::<Vec<_>>(), [PACK]);
    assert_eq!(row.owners(&digest('c')).collect::<Vec<_>>(), ["person"]);
    assert_eq!(row.owners(&digest('e')).collect::<Vec<_>>(), ["person"]);
    assert_eq!(
        ['a', 'd'].map(|of| row.stands(&digest(of))),
        [None, Some(true)]
    );
    let looked = page(&o, &o.bea_session, "?keep=2").await;
    holds(
        &looked,
        &[
            "How many go at the end of the next clean unload is not known here",
            "and of those in the list none.",
        ],
    );
    let looked = page(&o, &o.bea_session, "?keep=1").await;
    holds(&looked, &["and of those in the list at most 1."]);

    let pressed = press(&o, &o.bea_session, "unmark", &digest('c'));
    let (id, _, ask) = asked(&mut o).await;
    let mark = json!({"unmark": {"save_point": digest('c'), "owner": "person"}});
    assert_eq!(ask, mark);
    // The state before the ask is no answer to it, and the connection goes.
    says(&mut o, id, Ok(answer(LINE, kept(3, &marks), 0))).await;
    assert_eq!(leads(pressed).await, "?said=late");
    let (_, closed) = o.admin_con.frames_within(Duration::from_secs(5)).await;
    assert!(closed);

    let asks = o.rig.store().keep_asks(&o.karl.parse().unwrap()).await;
    let asks = asks.unwrap();
    let by_bea = |act: &str, keep, of: Option<char>| {
        let (bea, owner) = (o.bea.clone(), of.map(|_| "person".to_owned()));
        (Some(bea), act.to_owned(), keep, of.map(digest), owner)
    };
    assert_eq!(
        asks,
        [
            by_bea("keep", Some(3), None),
            by_bea("mark", None, Some('b')),
            by_bea("mark", None, Some('b')),
            by_bea("mark", None, Some('b')),
            by_bea("mark", None, Some('b')),
            by_bea("mark", None, Some('b')),
            by_bea("mark", None, Some('b')),
            by_bea("mark", None, Some('b')),
            by_bea("unmark", None, Some('c')),
        ]
    );
}

/// **An agent that takes no such ask is asked nothing**, and the page says why:
/// one below version 14, one whose admin does not grant the line, and one that
/// is not connected, whose last word stays with its time. A person without the
/// line in their roles is offered nothing, and a press is refused.
///
/// Perturbations: ask by the capability alone, or by the ceiling alone; offer
/// the buttons there; offer them to an observer; or raise an alert for a press.
#[tokio::test]
async fn an_agent_without_the_ask_is_asked_nothing() {
    for (lines, states) in [(&LINES[..], &STATES[..1]), (&LINES[..2], &STATES[..])] {
        let Some(mut o) = operated_saying(lines, states).await else {
            return;
        };
        lists(&mut o, json!({"kind": "save_points", "lines": []})).await;
        let shown = page(&o, &o.bea_session, "?keep=5").await;
        holds(
            &shown,
            &["This needs a newer agent", "did not say how many it keeps"],
        );
        holds(&shown, &["The agent has no save point."]);
        holds(&shown, &["disabled>Keep the last 5 states"]);
        let refused = press(&o, &o.bea_session, "keep", "5");
        assert_eq!(leads(refused).await, "?said=newer");
        let (agent, listener) = (o.karl.parse::<AgentId>().unwrap(), &o.rig.listener);
        assert_eq!(listener.keep(&agent, &digest('a'), PACK).await, Kept::Away);
        let (frames, _) = o.admin_con.frames_within(Duration::from_millis(100)).await;
        assert!(frames.is_empty(), "{frames:?}");
        assert_eq!(alerts(&o).await, Vec::<String>::new());
    }

    let Some(mut o) = operated_saying(&LINES, &STATES).await else {
        return;
    };
    lists(&mut o, listed(10, false, &[('a', &[])])).await;
    let s = o.rig.store();
    let (cal, session) = signed_in(&o.rig.app, s, &mut authenticator(), "cal").await;
    let granted = host::grant_add(s, &cal, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let shown = page(&o, &session, "?keep=5").await;
    holds(&shown, &["The agent keeps its last 10 states"]);
    let why = "Your roles on this agent do not carry <code>keep-save-points</code>";
    holds(&shown, &[why]);
    lacks(&shown, &["<button", "<form", "Nothing is removed now."]);
    let refused = press(&o, &session, "keep", "5").await.unwrap();
    assert_eq!(refused.0, StatusCode::FORBIDDEN, "{}", refused.2);

    o.admin_con.shut().await;
    let agent: AgentId = o.karl.parse().unwrap();
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    while o.rig.listener.takes_keeps(&agent).is_some() {
        assert!(tokio::time::Instant::now() < until);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let shown = page(&o, &o.bea_session, "?keep=5").await;
    holds(
        &shown,
        &["The agent is not connected", "keeps its last 10 states"],
    );
    holds(&shown, &["disabled>Keep the last 5 states"]);
    let refused = press(&o, &o.bea_session, "keep", "5");
    assert_eq!(leads(refused).await, "?said=away");
}

/// **The page offers and says no more than is so.** It names 50 save points
/// beside every marked one. The button for the list stands only for a person
/// whose roles carry that ask too. Where the agent's answer could not be written
/// down, the press says so, since the page shows an older one.
///
/// Perturbations: count the marked ones among the 50; look for the right to keep
/// alone; or take an answer that no row took for one that the page shows.
#[tokio::test]
async fn the_page_says_no_more_than_is_so() {
    let Some(mut o) = operated_saying(&LINES, &STATES).await else {
        return;
    };
    let many: Vec<Value> = (1..=54)
        .map(|n| {
            json!({
                "name": format!("{n:04}-20261201T100000Z.save-point"),
                "sha256": format!("{n:064x}"), "ordinal": n,
                "taken": "2026-12-01T10:00:00Z", "how": "published", "prompt": null,
                "loadable": true,
                "marks": if n > 51 { vec!["person"] } else { Vec::new() },
            })
        })
        .collect();
    let many = json!({"kind": "save_points", "keep": 10, "lines": many});
    lists(&mut o, many).await;
    let shown = page(&o, &o.bea_session, "").await;
    assert_eq!(shown.matches("Take the mark off").count(), 3);
    assert_eq!(shown.matches("Keep this one").count(), 50);
    holds(
        &shown,
        &["1 earlier ones that nobody marked are not shown."],
    );

    // The number is set, and the row does not take the answer.
    let of = |sql: &'static str| sqlx::raw_sql(sql).execute(&o.rig.store().pool);
    let refuses = "CREATE FUNCTION no_write() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN RAISE EXCEPTION 'no room'; END $$; \
         CREATE TRIGGER no_write BEFORE UPDATE ON trace.kept_points \
         FOR EACH ROW EXECUTE FUNCTION no_write()";
    of(refuses).await.unwrap();
    let pressed = press(&o, &o.bea_session, "keep", "2");
    let (id, _, ask) = asked(&mut o).await;
    assert_eq!(ask, json!({"keep": 2}));
    let marks: Vec<Value> = (52..=54)
        .map(|n| json!({"save_point": format!("{n:064x}"), "owner": "person"}))
        .collect();
    let now = json!({"kind": "save_points_kept", "keep": 2, "marks": marks});
    says(&mut o, id, Ok(answer(LINE, now, 0))).await;
    assert_eq!(leads(pressed).await, "?said=unwritten");
    let shown = page(&o, &o.bea_session, "?said=unwritten").await;
    let said = "It is done at the agent, and Weaver Web could not write its answer down";
    holds(&shown, &[said, "The agent keeps its last 10 states"]);

    let s = o.rig.store();
    let only = ["show", LINE].map(str::to_owned);
    let set = host::role_set(s, "operator", &only, None).await;
    assert!(set.ok, "{}", set.value);
    let shown = page(&o, &o.bea_session, "").await;
    holds(
        &shown,
        &[
            "Keep this one",
            "do not carry <code>list-save-points</code>",
        ],
    );
    lacks(&shown, &["Ask the agent for its save points</button>"]);
}

/// **The server marks for a pack, and lifts that mark alone** (Spec 7.13).
/// Only the state after the ask says that the mark stands. A save point that is
/// gone, and an agent with no room, end the try. Whatever leaves it unknown is
/// asked again.
///
/// Perturbations: take a fault, or an answer that never came, for a mark that
/// stands; take a full agent for one that is away; or raise no alert for a
/// refusal that is neither that nor an invocation in flight.
///
/// conforms: web-a-pack-is-sealed-only-where-its-mark-stands
#[tokio::test]
async fn the_server_marks_for_a_pack() {
    let Some(mut o) = operated_saying(&LINES, &STATES).await else {
        return;
    };
    let agent: AgentId = o.karl.parse().unwrap();
    let refused = |cause: &str| json!({"kind": "keep_refused", "cause": cause});
    let gone = json!({"kind": "save_point_not_here", "save_point": digest('a')});
    let in_flight = VerbFault {
        kind: "InvocationInFlight".to_owned(),
        message: "an invocation stands".to_owned(),
    };
    let unknown = VerbFault {
        kind: VerbFault::UNKNOWN.to_owned(),
        message: "how it ended is not known".to_owned(),
    };
    let ran = |said: Value, exit| Ok(answer(LINE, said, exit));
    for (said, kept) in [
        (ran(kept(10, &[('a', PACK)]), 0), Ok(())),
        (ran(gone, 0), Err(Some("no longer has the save point"))),
        (ran(refused("count"), 1), Err(Some("holds 100 marks"))),
        (ran(json!({"kind": "invocation_in_flight"}), 1), Err(None)),
        (Err(in_flight), Err(None)),
        (Err(unknown), Err(None)),
        (ran(refused("input"), 1), Err(Some("(keep_refused)"))),
    ] {
        assert_eq!(alerts(&o).await, Vec::<String>::new());
        let (listener, of) = (o.rig.listener.clone(), agent.clone());
        let marks = tokio::spawn(async move { listener.keep(&of, &digest('a'), PACK).await });
        let (id, by, ask) = asked(&mut o).await;
        let mark = json!({"mark": {"save_point": digest('a'), "owner": PACK}});
        assert_eq!((by, ask), (Principal::Server, mark));
        says(&mut o, id, said).await;
        match (marks.await.unwrap(), kept) {
            (Kept::Stands, Ok(())) | (Kept::Away, Err(None)) => {}
            (Kept::Refused(why), Err(Some(said))) => assert!(why.contains(said), "{why}"),
            other => panic!("{other:?}"),
        }
    }
    // The last of them is a refusal that an operator must see.
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    while alerts(&o).await.is_empty() {
        assert!(tokio::time::Instant::now() < until);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    for stands in [false, true] {
        let (listener, of) = (o.rig.listener.clone(), agent.clone());
        let lifts = tokio::spawn(async move { listener.let_go(&of, &digest('a'), PACK).await });
        let (id, by, ask) = asked(&mut o).await;
        let mark = json!({"unmark": {"save_point": digest('a'), "owner": PACK}});
        assert_eq!((by, ask), (Principal::Server, mark));
        if stands {
            o.admin_con.shut().await;
        } else {
            says(&mut o, id, ran(kept(10, &[('a', "person")]), 0)).await;
        }
        assert_eq!(lifts.await.unwrap(), !stands);
    }
    let asks = o.rig.store().keep_asks(&agent).await.unwrap();
    assert_eq!(asks.len(), 9);
    for (person, _, _, of, owner) in &asks {
        assert_eq!((person, of), (&None, &Some(digest('a'))));
        assert_eq!(owner.as_deref(), Some(PACK));
    }
    let firsts = "SELECT count(*) FROM audit WHERE action = $1 AND principal = 'server' \
         AND answers IS NULL";
    let firsts = sqlx::query_scalar::<_, i64>(firsts).bind(LINE);
    assert_eq!(firsts.fetch_one(&o.rig.store().pool).await.unwrap(), 9);

    o.admin_con = readmitted_admin(&o.admin_config, &["show"]).await;
    let by = crate::verbs_tests::bea_asker(&o).await;
    let ask = crate::link::keeping::PersonKeeps::number(5).unwrap();
    let refused = o.rig.listener.keep_for_person(&by, &agent, ask).await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { verb, .. }) if verb == LINE),
        "{refused:?}"
    );
}
