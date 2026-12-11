//! conforms: web-a-proposal-is-claude-codes-until-a-person-accepts-it
//! conforms: web-a-proposal-file-not-of-its-shape-is-kept-as-nothing
//! conforms: web-an-accepted-proposal-is-the-persons-own-act-naming-it
//!
//! **A diagram Claude Code proposes** (`src/store/loop_proposal.rs`, the
//! proposal's route in `src/surfaces/loop_diagram.rs`, the follow's read in
//! `src/claude/follow.rs`; Spec 2.16 and 6.3, migration `0061`; the board as
//! the agent's business process, child 7). Each test runs on the verbs'
//! rig, an admin `ada`, the agent `karl` and `bea` holding `operator` on
//! it, with Claude Code's surface mounted over a fake weaver-claude whose
//! runs list the proposal file and whose reads answer it; no test starts a
//! service or Claude Code. No name is a real one.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use base64::Engine as _;
use serde_json::json;

use crate::admin_tests::{form, send_as};
use crate::claude::client::Client;
use crate::claude_code_tests::{Fake, ask, policy};
use crate::claude_conversation_tests::{Turns, ended};
use crate::host;
use crate::loop_tests::decoded;
use crate::store::AgentId;
use crate::store::loop_proposal::PROPOSAL_FILE;
use crate::surfaces::claude_code::{Seams, routes};
use crate::surfaces::gate;
use crate::surfaces::loop_board::proposed_by;
use crate::verbs_tests::{Operated, operated, send_hx};

/// A wire's row as the test reads it: ends, label, author, proposal.
type Row5 = (String, String, Option<String>, String, Option<String>);
/// A drawn card's row as the test reads it: name, version, card, author,
/// proposal.
type SketchRow = (String, i32, String, String, Option<String>);

/// A proposal of the shape: two steps, the first placed, and three wires.
const PROPOSED: &str = r#"{"steps":[{"name":"check_room","symbol":"decision","x":420,"y":160},{"name":"greet","symbol":"process"}],"wires":[{"from":"turn-in","to":"check_room"},{"from":"check_room","to":"greet","label":"yes"},{"from":"greet","to":"turn-ends"}]}"#;

/// A proposal not of the shape, though JSON: a wire to a step it does not
/// hold.
const MALFORMED: &str =
    r#"{"steps":[{"name":"wave","symbol":"process"}],"wires":[{"from":"wave","to":"nowhere"}]}"#;

/// **A read weaver-claude refuses**: the fake answers the proposal file's
/// read with a refusal where a turn's body is this.
const REFUSED_READ: &str = "the read refused";

/// **A file read otherwise than its run listed it**: the run lists this
/// text's size and digest, and the read answers [`PROPOSED`]'s bytes.
const LISTED_OTHERWISE: &str = r#"{"steps":[{"name":"other","symbol":"process"}]}"#;

/// The bytes the fake's read answers for a turn's body.
fn read_of(body: &'static str) -> &'static str {
    if body == LISTED_OTHERWISE {
        PROPOSED
    } else {
        body
    }
}

/// **The rig with Claude Code's surface**: the verbs' rig, its app with
/// the surface mounted over a fake weaver-claude whose runs end listing the
/// proposal file, and whose reads answer `files` in turn, the last again.
struct Proposing {
    o: Operated,
    karl: AgentId,
    surface: axum::Router,
    _claude: Fake,
    _wire_test: Fake,
}

async fn proposing(files: &[&'static str]) -> Option<Proposing> {
    let o = operated(&["show"]).await?;
    let turns = Turns::new();
    *turns.files.lock().unwrap() = vec![PROPOSAL_FILE];
    let bodies: Arc<Mutex<Vec<&'static str>>> = Arc::new(Mutex::new(files.to_vec()));
    let read = Arc::new(AtomicUsize::new(0));
    let claude = Fake::start(move |line| {
        let asked: serde_json::Value = serde_json::from_str(line).unwrap();
        if asked["ask"] == "read" {
            assert_eq!(asked["path"], PROPOSAL_FILE);
            let bodies = bodies.lock().unwrap();
            let n = read.fetch_add(1, Ordering::SeqCst).min(bodies.len() - 1);
            if bodies[n] == REFUSED_READ {
                return json!({"refused": {"word": "not_found", "message": "no such file"}})
                    .to_string();
            }
            let bytes = read_of(bodies[n]).as_bytes();
            return json!({"file": {
                "path": PROPOSAL_FILE,
                "size": bytes.len(),
                "bytes": base64::engine::general_purpose::STANDARD.encode(bytes),
            }})
            .to_string();
        }
        // **The run lists the proposal file as written**: the size and
        // digest of the body the next read answers (or, for
        // `LISTED_OTHERWISE`, of its own text), as weaver-claude lists it.
        let answered = turns.answer(line);
        if !answered.contains(PROPOSAL_FILE) {
            return answered;
        }
        let mut answer: serde_json::Value = serde_json::from_str(&answered).unwrap();
        if let Some(files) = answer["run"]["files"].as_array_mut() {
            let bodies = bodies.lock().unwrap();
            let body = bodies[read.load(Ordering::SeqCst).min(bodies.len() - 1)];
            for f in files.iter_mut().filter(|f| f["path"] == PROPOSAL_FILE) {
                f["size"] = json!(body.len());
                f["sha256"] = json!(crate::store::loop_text::digest(body));
            }
        }
        answer.to_string()
    })
    .await;
    let wire_test = Fake::start(|_| json!({"missing": {"missing": []}}).to_string()).await;
    let store = o.rig.store().clone();
    let surface = o.rig.app.clone().merge(gate::guard(
        crate::surfaces::script_policy(routes(Seams {
            policy: policy(),
            client: Client::new(claude.socket.clone(), wire_test.socket.clone()),
        }))
        .with_state(store),
        policy(),
    ));
    let karl = o.karl.parse().unwrap();
    Some(Proposing {
        o,
        karl,
        surface,
        _claude: claude,
        _wire_test: wire_test,
    })
}

impl Proposing {
    /// One turn of karl's conversation, sent by the admin, waited until
    /// `count` turns have ended.
    async fn turn(&self, message: &str, count: i64) {
        let send = json!({"ask": "send", "message": message, "agent": self.o.karl});
        let (status, _, body) = ask(&self.surface, &send.to_string(), &self.o.ada_session).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        ended(self.o.rig.store(), count).await;
    }

    /// The proposals kept, oldest first: their identity, their turn's
    /// sequence and their body.
    async fn kept(&self) -> Vec<(String, i32, String)> {
        sqlx::query_as(
            "SELECT p.proposal_id, t.sequence, p.body FROM loop_proposal p \
             JOIN claude_turn t ON t.turn_id = p.turn_id ORDER BY p.seq",
        )
        .fetch_all(&self.o.rig.store().pool)
        .await
        .unwrap()
    }

    /// The Loop page for `session`, decoded.
    async fn page(&self, session: &str) -> String {
        let uri = format!("/agents/{}/loop", self.o.karl);
        let (status, _, page) = send_as(&self.o.rig.app, "GET", &uri, None, session).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        decoded(&page)
    }

    /// An act on a proposal, posted by htmx.
    async fn act(
        &self,
        session: &str,
        proposal: &str,
        piece: &str,
        act: &str,
    ) -> (StatusCode, String) {
        let (status, _, body) = send_hx(
            &self.o.rig.app,
            "POST",
            &format!("/agents/{}/loop/proposal", self.o.karl),
            Some(form(&[
                ("proposal", proposal),
                ("piece", piece),
                ("act", act),
            ])),
            session,
        )
        .await;
        (status, body)
    }
}

/// **A proposal file of its shape is kept with its turn's end, and one not
/// of its shape is kept as nothing**: the follow reads the one named file
/// a run's files list, keeps the first turn's proposal in its one spelling
/// naming its turn, and keeps nothing of the second's, whose wire names a
/// step it does not hold; the first still stands, "turn 1".
///
/// Perturbation: take any JSON as a proposal, and the second turn's file
/// is kept.
#[tokio::test]
async fn a_proposal_file_not_of_its_shape_is_kept_as_nothing() {
    let Some(p) = proposing(&[PROPOSED, MALFORMED]).await else {
        return;
    };
    p.turn("Propose the steps.", 1).await;
    p.turn("Propose another.", 2).await;
    let kept = p.kept().await;
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0].1, 1, "the first turn's");
    let spelled = crate::store::loop_proposal::parse(PROPOSED.as_bytes())
        .unwrap()
        .proposed
        .body();
    assert_eq!(kept[0].2, spelled);
    let standing =
        p.o.rig
            .store()
            .standing_proposal(&p.karl)
            .await
            .unwrap()
            .expect("it stands");
    assert_eq!(standing.turn, 1);
    assert_eq!(standing.proposed.steps.len(), 2);
}

/// **A proposal file weaver-claude does not answer is kept as nothing, and
/// the turn's end still lands** (the Planner's note of 2026-12-08 on
/// child 8): the run's files list the proposal file, the read is answered
/// with a refusal, not a file, so no proposal is kept and none stands, and
/// the turn ends as any other. **It is said as not read back, not as a
/// file refused** (CodeRabbit on #411): beside the board, the turn's box
/// says "proposal not read" in the hold hue, and the next turn's facts say
/// the file was not read back and ask it written again, no fix of it.
///
/// Perturbation: skip the turn's end on an answer that is not a file, and
/// the turn does not end; keep a proposal on it, and one is kept; say every
/// refusal alike (measured 2026-12-10), and the box says "proposal
/// refused"; badge every refusal alike, and the board marks it "refused".
#[tokio::test]
async fn a_proposal_read_answered_with_an_error_keeps_nothing() {
    use crate::store::loop_proposal::NOT_READ_BACK;
    let Some(p) = proposing(&[REFUSED_READ]).await else {
        return;
    };
    p.turn("Propose the steps.", 1).await;
    let refused =
        p.o.rig
            .store()
            .latest_proposal_refused(&p.karl)
            .await
            .unwrap()
            .expect("the refusal is kept");
    let bar = crate::surfaces::loop_grid::refused_said(&refused);
    assert_eq!(
        bar,
        format!(
            "Claude Code's proposal of turn 1 was not read back, so none of it is drawn: {NOT_READ_BACK}"
        )
    );
    let page = p.page(&p.o.bea_session).await;
    assert!(
        page.contains(&format!(
            "<span class=\"status hold\">not read</span> <span class=\"proposal-said\">{bar}</span>"
        )),
        "{page}"
    );
    assert!(!page.contains(">refused</span>"), "{page}");
    let first = box_of(&p, 1).await;
    assert!(
        first.contains(&format!(
            "<span class=\"status hold\">proposal not read</span> None of the proposed diagram is drawn. {NOT_READ_BACK}"
        )),
        "{first}"
    );
    p.turn("Propose them again.", 2).await;
    let facts = facts_of(&sends(&p)[1]);
    assert!(
        facts.contains(&format!(
            "Your latest proposed-diagram.json, at turn 1, was not read back, so none of it is on the board: {NOT_READ_BACK} To propose it, write the file again.\n"
        )),
        "{facts}"
    );
    assert!(p.kept().await.is_empty(), "nothing kept");
    assert!(
        p.o.rig
            .store()
            .standing_proposal(&p.karl)
            .await
            .unwrap()
            .is_none(),
        "none stands"
    );
    let ends: i64 = sqlx::query_scalar("SELECT count(*) FROM claude_turn_end")
        .fetch_one(&p.o.rig.store().pool)
        .await
        .unwrap();
    assert_eq!(ends, 2, "each turn's end landed");
}

/// **The whole says what it left** (Spec 6.3; CodeRabbit on #370): with
/// greet drawn by bea before the proposal is accepted, accepting the whole
/// writes check_room, its place and the wire from turn in, leaves greet
/// and the two wires naming it (CodeRabbit on #384, round 5), and answers
/// 200 with the rows written and greet's reason, a success and never a
/// refusal; the accept is recorded.
///
/// Perturbation: answer the whole as a plain write, and the accept is 204
/// with nothing said.
#[tokio::test]
async fn the_whole_says_what_it_left() {
    use crate::store::loop_sketch_tests::{card, draw};
    let Some(p) = proposing(&[PROPOSED]).await else {
        return;
    };
    p.turn("Propose the steps.", 1).await;
    let s = p.o.rig.store().clone();
    let pd = p.kept().await.remove(0).0;
    draw(&s, &p.o.bea, &p.karl, 0, "greet", &card("none")).await;
    let (status, body) = p.act(&p.o.bea_session, &pd, "all", "accept").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.starts_with("Accepted: "), "{body}");
    assert!(
        body.contains(&format!(
            "Left: {}",
            crate::store::loop_proposal::drawn_before("greet")
        )),
        "{body}"
    );
    assert!(
        body.contains(&format!("/agents/{}/loop", p.o.karl)),
        "{body}"
    );
    let acts: i64 =
        sqlx::query_scalar("SELECT count(*) FROM loop_proposal_act WHERE act = 'accepted'")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(acts, 1, "the accept is recorded");
}

/// **A proposal file read otherwise than its run listed it is kept as
/// nothing** (CodeRabbit on #370): the run lists the file's size and
/// digest, the read answers other bytes of a proposal's shape, and the
/// follow keeps none, so a file changed after the run ended never stands
/// as the run's proposal.
///
/// Perturbation: skip the check against the listing, and the read's
/// proposal is kept.
#[tokio::test]
async fn a_proposal_read_otherwise_than_listed_keeps_nothing() {
    let Some(p) = proposing(&[LISTED_OTHERWISE]).await else {
        return;
    };
    p.turn("Propose the steps.", 1).await;
    assert!(p.kept().await.is_empty(), "nothing kept");
}

/// **A proposal is drawn as Claude Code's, never as the drawing**: the
/// board draws it as its own layer, marked `proposed` and labelled
/// "proposed by Claude Code, turn 1", each proposed step inside it and none
/// a step of the drawing (no link, no `data-name`, no port); the bar under
/// the board offers accept all, accept one piece and discard as plain forms
/// to bea, holding `operator`, and none to ada, holding `observer` alone.
///
/// Perturbation: draw the layer with no mark and no label, and the page
/// holds neither.
#[tokio::test]
async fn a_proposal_is_never_drawn_as_the_operators() {
    let Some(p) = proposing(&[PROPOSED]).await else {
        return;
    };
    p.turn("Propose the steps.", 1).await;
    let page = p.page(&p.o.bea_session).await;
    let label = proposed_by(1);
    let at = page
        .find(&format!(
            "<g class=\"proposed\" role=\"group\" aria-label=\"{label}\""
        ))
        .unwrap_or_else(|| panic!("the layer, marked: {page}"));
    let layer = &page[at..at + page[at..].find("</svg>").unwrap()];
    assert!(layer.contains(&format!(">{label}</text>")), "{layer}");
    for name in ["check_room", "greet"] {
        assert!(layer.contains(&format!(">{name}</text>")), "{layer}");
        assert!(
            !page.contains(&format!("data-name=\"{name}\"")),
            "{name} is no step of the drawing: {page}"
        );
        assert!(!page.contains(&format!("data-port=\"{name}\"")), "{page}");
    }
    assert!(layer.contains("class=\"proposed-symbol\""), "{layer}");
    assert!(!layer.contains("<a "), "nothing in it is a link: {layer}");
    assert!(page.contains("value=\"accept\""), "{page}");
    assert!(page.contains("value=\"discard\""), "{page}");
    assert!(page.contains("<option value=\"step:greet\">"), "{page}");
    assert!(page.contains("<option value=\"wire:2\">"), "{page}");

    let granted =
        host::grant_add(p.o.rig.store(), &p.o.ada, "observer", Some(&p.o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = p.page(&p.o.ada_session).await;
    assert!(page.contains(&label), "an observer sees it: {page}");
    assert!(!page.contains("value=\"discard\""), "{page}");
    assert!(!page.contains("/loop/proposal\""), "{page}");
}

/// **Accepting writes the person's own acts, each naming the proposal**:
/// bea accepts one step, then the whole; the step is a drawn card at
/// version 1 with no ends and no legs, its place the proposal's, every
/// wire drawn and numbered, each row bea's and naming the proposal, each act an audit
/// record of bea's with its `ok` outcome; the proposal then stands no more
/// and the page draws no layer. ada, an observer, is refused 403 with one
/// refusal record; a piece already accepted is refused 422 with none; a
/// later proposal is discarded as a record, and nothing is drawn of it.
///
/// Perturbation: write the drawn card with no link to the proposal, and its
/// row names none.
#[tokio::test]
async fn accepting_writes_the_operators_acts_naming_the_proposal() {
    let Some(p) = proposing(&[PROPOSED, r#"{"steps":[{"name":"wave","symbol":"in_out"}]}"#]).await
    else {
        return;
    };
    p.turn("Propose the steps.", 1).await;
    let s = p.o.rig.store().clone();
    let pd = p.kept().await.remove(0).0;

    let granted = host::grant_add(&s, &p.o.ada, "observer", Some(&p.o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, body) = p.act(&p.o.ada_session, &pd, "all", "accept").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    let (status, body) = p
        .act(&p.o.bea_session, &pd, "step:check_room", "accept")
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, body) = p
        .act(&p.o.bea_session, &pd, "step:check_room", "accept")
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, body) = p.act(&p.o.bea_session, &pd, "all", "accept").await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");

    let sketches: Vec<SketchRow> = sqlx::query_as(
        "SELECT name, version, card, saved_by, proposal_id FROM loop_sketch ORDER BY name",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(sketches.len(), 2, "{sketches:?}");
    for (name, version, card, saved_by, proposal) in &sketches {
        assert_eq!(*version, 1, "{name}");
        assert_eq!(saved_by, &p.o.bea, "{name}");
        assert_eq!(proposal.as_deref(), Some(pd.as_str()), "{name}");
        let parsed = crate::store::loop_object::Card::parse(card).unwrap();
        assert!(parsed.from.is_empty() && parsed.to.is_empty() && parsed.legs.is_empty());
    }
    let places: Vec<(String, i32, i32, Option<String>)> =
        sqlx::query_as("SELECT name, x, y, proposal_id FROM loop_place")
            .fetch_all(&s.pool)
            .await
            .unwrap();
    assert_eq!(
        places,
        vec![("check_room".to_owned(), 420, 160, Some(pd.clone()))]
    );
    let wires: Vec<Row5> = sqlx::query_as(
        "SELECT from_end, to_end, label, saved_by, proposal_id FROM loop_wire ORDER BY seq",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(wires.len(), 3, "{wires:?}");
    assert!(
        wires
            .iter()
            .all(|w| w.3 == p.o.bea && w.4.as_deref() == Some(pd.as_str()))
    );
    assert_eq!(wires[1].2.as_deref(), Some("yes"));
    // **Its wires take numbers when accepted** (the board as the harness,
    // child 3), in the order written, the proposal naming none.
    let numbers: Vec<i32> = sqlx::query_scalar(
        "SELECT n.number FROM loop_wire w JOIN loop_wire_number n ON n.wire_id = w.wire_id \
         ORDER BY w.seq",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(numbers, [1, 2, 3]);

    let records: Vec<(Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT a.person_id, a.refusal, o.outcome FROM audit a \
         LEFT JOIN audit o ON o.answers = a.audit_id \
         WHERE a.target_kind = 'proposal' AND a.answers IS NULL ORDER BY a.at, a.audit_id",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        records.len(),
        3,
        "the refusal and the two acts: {records:?}"
    );
    assert_eq!(records[0].0.as_deref(), Some(p.o.ada.as_str()));
    assert!(records[0].1.is_some(), "a refusal");
    for r in &records[1..] {
        assert_eq!(r.0.as_deref(), Some(p.o.bea.as_str()));
        assert_eq!(r.2.as_deref(), Some("ok"));
    }
    assert!(s.standing_proposal(&p.karl).await.unwrap().is_none());
    let page = p.page(&p.o.bea_session).await;
    assert!(!page.contains("class=\"proposed\""), "{page}");
    assert!(
        page.contains("data-name=\"greet\""),
        "now the drawing's: {page}"
    );

    // **A discard is a record**, and draws nothing.
    p.turn("Propose one more.", 2).await;
    let later = p.kept().await.remove(1).0;
    let (status, body) = p.act(&p.o.bea_session, &later, "all", "discard").await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let discarded: Vec<(String, String)> =
        sqlx::query_as("SELECT piece, act FROM loop_proposal_act WHERE proposal_id = $1")
            .bind(&later)
            .fetch_all(&s.pool)
            .await
            .unwrap();
    assert_eq!(discarded, vec![("all".to_owned(), "discarded".to_owned())]);
    let wave: i64 = sqlx::query_scalar("SELECT count(*) FROM loop_sketch WHERE name = 'wave'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(wave, 0);
    assert!(s.standing_proposal(&p.karl).await.unwrap().is_none());
}

/// The older proposal kept as karl's latest on the turn of `sequence`,
/// its identity answered.
async fn keep_older(s: &crate::store::Store, karl: &AgentId, body: &str, sequence: i32) -> String {
    sqlx::query(
        "INSERT INTO loop_proposal (proposal_id, agent_id, turn_id, body, body_sha256) \
         SELECT weaver_key('pd'), $1, turn_id, $2, encode(sha256(convert_to($2, 'UTF8')), 'hex') \
         FROM claude_turn WHERE sequence = $3",
    )
    .bind(karl.as_str())
    .bind(body)
    .bind(sequence)
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::query_scalar("SELECT proposal_id FROM loop_proposal ORDER BY seq DESC LIMIT 1")
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// **A proposal kept before a step named for a fixed piece and a wire at
/// the tee were refused still stands** (CodeRabbit on #384): read by the
/// rule it was kept under, the Loop page draws it and a discard takes it;
/// accepting its step named `tee` alone, or its wire at the tee alone, is
/// refused with the piece's sentence and writes nothing; accepting the
/// whole writes every other piece and leaves those two, each said. **A
/// proposal kept before the wire kinds stands too** (CodeRabbit on #384,
/// round 3): a step named `harness` wired from turn in, and one named
/// `state` wired from turn in, each refused by today's rule, are each drawn
/// on the Loop page and discarded; accepting either's wire alone is refused
/// with today's sentence and writes nothing, and accepting the second whole
/// writes its other step and wire and leaves the step and the wire today's
/// rule refuses, each said. Each wire to a kept step `tee`, `harness` or
/// `state` is said as naming that step (CodeRabbit on #384, round 4).
///
/// Perturbations: read a kept proposal by the new file's rule, and the
/// page answers 500; write a kept step named for a fixed piece, and a card
/// named `tee` is drawn; read a kept file's ends by today's rule alone, and
/// the page with the `harness` proposal answers 500; write a kept wire
/// today's rule refuses, and the wire from turn in to `state` is written;
/// read a wire naming a refused step by its ends alone, and the wire to the
/// step `tee` is said as a wire at the tee (measured 2026-12-08).
#[tokio::test]
async fn a_kept_proposal_of_the_older_rule_still_stands() {
    use crate::store::loop_proposal::refused_step_wire;
    let Some(p) = proposing(&[MALFORMED]).await else {
        return;
    };
    p.turn("Propose the steps.", 1).await;
    p.turn("Propose again.", 2).await;
    p.turn("Propose a third time.", 3).await;
    p.turn("Propose a fourth time.", 4).await;
    p.turn("Propose a fifth time.", 5).await;
    let s = p.o.rig.store().clone();
    let older = r#"{"steps":[{"name":"tee","symbol":"process"},{"name":"greet","symbol":"process"}],"wires":[{"from":"tee","to":"state"},{"from":"turn-in","to":"greet"}]}"#;
    assert!(crate::store::loop_proposal::parse(older.as_bytes()).is_err());
    let first = keep_older(&s, &p.karl, older, 1).await;
    let page = p.page(&p.o.bea_session).await;
    assert!(page.contains("id=\"proposal\""), "{page}");
    let (status, body) = p.act(&p.o.bea_session, &first, "step:tee", "accept").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body, crate::store::loop_object::fixed_piece_name("tee"));
    let (status, body) = p.act(&p.o.bea_session, &first, "wire:1", "accept").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body, refused_step_wire(1, "tee", "state", "tee"));
    let (status, body) = p.act(&p.o.bea_session, &first, "all", "accept").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body.contains(&crate::store::loop_object::fixed_piece_name("tee")),
        "{body}"
    );
    let names: Vec<String> = s
        .sketch_heads(&p.karl)
        .await
        .unwrap()
        .into_iter()
        .map(|k| k.name)
        .collect();
    assert_eq!(names, ["greet"]);
    let tee_wires: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM loop_wire WHERE from_end = 'tee' OR to_end = 'tee'",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(tee_wires, 0);

    let second = keep_older(&s, &p.karl, older, 2).await;
    let page = p.page(&p.o.bea_session).await;
    assert!(page.contains("id=\"proposal\""), "{page}");
    let (status, body) = p.act(&p.o.bea_session, &second, "all", "discard").await;
    assert!(status.is_success(), "{status}: {body}");
    let page = p.page(&p.o.bea_session).await;
    assert!(!page.contains("id=\"proposal\""), "{page}");

    // **Kept before the wire kinds**: an end today's rule refuses, each
    // body read and discarded, and the second accepted whole once.
    let harness = r#"{"steps":[{"name":"harness","symbol":"process"}],"wires":[{"from":"turn-in","to":"harness"}]}"#;
    let state = r#"{"steps":[{"name":"state","symbol":"process"},{"name":"hello","symbol":"process"}],"wires":[{"from":"turn-in","to":"state"},{"from":"turn-in","to":"hello"}]}"#;
    for older in [harness, state] {
        assert!(crate::store::loop_proposal::parse(older.as_bytes()).is_err());
    }
    let wires_before: i64 = sqlx::query_scalar("SELECT count(*) FROM loop_wire")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    for (older, sequence) in [(harness, 3), (state, 4)] {
        let kept = keep_older(&s, &p.karl, older, sequence).await;
        let page = p.page(&p.o.bea_session).await;
        assert!(page.contains("id=\"proposal\""), "{older}: {page}");
        let (status, body) = p.act(&p.o.bea_session, &kept, "wire:1", "accept").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        let step = if older == harness { "harness" } else { "state" };
        assert_eq!(body, refused_step_wire(1, "turn-in", step, step));
        let (status, body) = p.act(&p.o.bea_session, &kept, "all", "discard").await;
        assert!(status.is_success(), "{older}: {status}: {body}");
        let page = p.page(&p.o.bea_session).await;
        assert!(!page.contains("id=\"proposal\""), "{older}: {page}");
        assert!(
            s.standing_proposal(&p.karl).await.unwrap().is_none(),
            "{older}"
        );
    }
    let fifth = keep_older(&s, &p.karl, state, 5).await;
    let (status, body) = p.act(&p.o.bea_session, &fifth, "all", "accept").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body.contains(&refused_step_wire(1, "turn-in", "state", "state")),
        "{body}"
    );
    assert!(
        body.contains(&crate::store::loop_object::fixed_piece_name("state")),
        "{body}"
    );
    let mut names: Vec<String> = s
        .sketch_heads(&p.karl)
        .await
        .unwrap()
        .into_iter()
        .map(|k| k.name)
        .collect();
    names.sort();
    assert_eq!(names, ["greet", "hello"]);
    let wires: Vec<(String, String)> =
        sqlx::query_as("SELECT from_end, to_end FROM loop_wire ORDER BY seq DESC LIMIT 1")
            .fetch_all(&s.pool)
            .await
            .unwrap();
    assert_eq!(wires, [("turn-in".to_owned(), "hello".to_owned())]);
    let wires_after: i64 = sqlx::query_scalar("SELECT count(*) FROM loop_wire")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(wires_after, wires_before + 1);
}

/// **A kept wire from a kept step named `state` is left with it**
/// (CodeRabbit on #384, round 4): by the rule it was kept under, the wire
/// from the proposal's step `state` to its step `welcome` names that step,
/// never fixed state. Accepting the wire alone is refused 422 with its
/// sentence; accepting the whole writes `welcome` and leaves the step and
/// the wire, each with its sentence, and no read wire from state is
/// written.
///
/// Perturbation: read a wire naming a refused step by its ends alone, as
/// the stack's head did, and the wire alone is refused with another
/// sentence, and the whole writes it as a read wire from state (each
/// measured 2026-12-08).
#[tokio::test]
async fn a_kept_wire_from_a_kept_step_state_is_left_with_it() {
    use crate::store::loop_proposal::refused_step_wire;
    let Some(p) = proposing(&[MALFORMED]).await else {
        return;
    };
    p.turn("Propose the steps.", 1).await;
    let s = p.o.rig.store().clone();
    let from_state = r#"{"steps":[{"name":"state","symbol":"process"},{"name":"welcome","symbol":"process"}],"wires":[{"from":"state","to":"welcome"}]}"#;
    assert!(crate::store::loop_proposal::parse(from_state.as_bytes()).is_err());
    assert!(crate::store::loop_proposal::parse_kept(from_state.as_bytes()).is_ok());
    let wires_before: i64 = sqlx::query_scalar("SELECT count(*) FROM loop_wire")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    let sixth = keep_older(&s, &p.karl, from_state, 1).await;
    let said = refused_step_wire(1, "state", "welcome", "state");
    let (status, body) = p.act(&p.o.bea_session, &sixth, "wire:1", "accept").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body, said);
    let (status, body) = p.act(&p.o.bea_session, &sixth, "all", "accept").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let from_state_wires: i64 =
        sqlx::query_scalar("SELECT count(*) FROM loop_wire WHERE from_end = 'state'")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(from_state_wires, 0, "no read wire from state is written");
    assert!(body.contains(&said), "{body}");
    assert!(
        body.contains(&crate::store::loop_object::fixed_piece_name("state")),
        "{body}"
    );
    assert!(
        s.sketch_heads(&p.karl)
            .await
            .unwrap()
            .iter()
            .any(|k| k.name == "welcome"),
        "the other step is written"
    );
    let all_wires: i64 = sqlx::query_scalar("SELECT count(*) FROM loop_wire")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(all_wires, wires_before);
}

/// **A proposal's step that a step of the board already bears is left
/// with its wires** (CodeRabbit on #384, round 5): with `alpha` drawn by
/// bea, a kept proposal of `alpha`, `beta` and the wire `alpha` to `beta`
/// never joins its wire to bea's `alpha`. Accepting the wire alone is
/// refused 422 with its sentence and writes nothing; accepting the whole
/// writes `beta` alone and leaves the proposal's `alpha` and the wire,
/// each said. **A wire between steps the proposal placed is written**, in
/// a later act as in the same one: a second proposal's `gamma` accepted
/// alone, then its wire alone to `delta` refused while `delta` stands
/// nowhere, then the whole writes `delta` and the wire `gamma` to `delta`.
///
/// Perturbation: drop the check of who drew a step, as the stack's head
/// did, and the wire alone writes `alpha` to `beta` against bea's step
/// (measured 2026-12-08).
#[tokio::test]
async fn a_proposals_step_a_board_step_bears_is_left_with_its_wires() {
    use crate::store::loop_proposal::{drawn_before, drawn_step_wire};
    use crate::store::loop_sketch_tests::{card, draw};
    let Some(p) = proposing(&[MALFORMED]).await else {
        return;
    };
    p.turn("Propose the steps.", 1).await;
    let s = p.o.rig.store().clone();
    draw(&s, &p.o.bea, &p.karl, 0, "alpha", &card("none")).await;
    let body = r#"{"steps":[{"name":"alpha","symbol":"process"},{"name":"beta","symbol":"process"}],"wires":[{"from":"alpha","to":"beta"}]}"#;
    assert!(crate::store::loop_proposal::parse(body.as_bytes()).is_ok());
    let pd = keep_older(&s, &p.karl, body, 1).await;
    let wires_of = |from: &'static str, to: &'static str| {
        let pool = s.pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM loop_wire WHERE from_end = $1 AND to_end = $2",
            )
            .bind(from)
            .bind(to)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let said = drawn_step_wire(1, "alpha", "beta", "alpha");
    let (status, answer) = p.act(&p.o.bea_session, &pd, "wire:1", "accept").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer, said);
    assert_eq!(wires_of("alpha", "beta").await, 0, "no wire to bea's alpha");
    let (status, answer) = p.act(&p.o.bea_session, &pd, "all", "accept").await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(answer.contains(&said), "{answer}");
    assert!(answer.contains(&drawn_before("alpha")), "{answer}");
    assert_eq!(wires_of("alpha", "beta").await, 0, "no wire to bea's alpha");
    let beta: Option<String> = sqlx::query_scalar(
        "SELECT proposal_id FROM loop_sketch WHERE agent_id = $1 AND name = 'beta' AND version = 1",
    )
    .bind(p.karl.as_str())
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(beta.as_deref(), Some(pd.as_str()), "beta is written");
    let alpha: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT proposal_id FROM loop_sketch WHERE agent_id = $1 AND name = 'alpha'",
    )
    .bind(p.karl.as_str())
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(alpha, vec![None], "bea's alpha alone");

    p.turn("Propose two more.", 2).await;
    let placed = r#"{"steps":[{"name":"gamma","symbol":"process"},{"name":"delta","symbol":"process"}],"wires":[{"from":"gamma","to":"delta"}]}"#;
    let second = keep_older(&s, &p.karl, placed, 2).await;
    let (status, answer) = p
        .act(&p.o.bea_session, &second, "step:gamma", "accept")
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{answer}");
    let (status, answer) = p.act(&p.o.bea_session, &second, "wire:1", "accept").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert!(answer.contains("an end does not stand"), "{answer}");
    let (status, answer) = p.act(&p.o.bea_session, &second, "all", "accept").await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{answer}");
    assert_eq!(
        wires_of("gamma", "delta").await,
        1,
        "the proposal's own steps join"
    );
}

/// **A proposal with a label on a call**, as Claude Code wrote one on the
/// operator's walk of 2026-12-10: its second wire, to the decoder's port,
/// labelled with words no label may hold.
const LABELLED_CALL: &str = r#"{"steps":[{"name":"ask_model","symbol":"process"}],"wires":[{"from":"turn-in","to":"ask_model"},{"from":"ask_model","to":"spu.decoder","label":"decode, T=0"},{"from":"ask_model","to":"turn-ends"}]}"#;

/// **The box of the turn of `sequence`**, as bea reads it, decoded.
async fn box_of(p: &Proposing, sequence: i32) -> String {
    let turn: String = sqlx::query_scalar("SELECT turn_id FROM claude_turn WHERE sequence = $1")
        .bind(sequence)
        .fetch_one(&p.o.rig.store().pool)
        .await
        .unwrap();
    let uri = format!("/agents/{}/claude/turns/{turn}", p.o.karl);
    let (status, _, answer) = send_as(&p.surface, "GET", &uri, None, &p.o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    decoded(&answer)
}

/// The `HX-Trigger` the turn's box answers with, read as its last re-read.
async fn box_trigger(p: &Proposing, sequence: i32) -> Option<String> {
    let turn: String = sqlx::query_scalar("SELECT turn_id FROM claude_turn WHERE sequence = $1")
        .bind(sequence)
        .fetch_one(&p.o.rig.store().pool)
        .await
        .unwrap();
    let uri = format!("/agents/{}/claude/turns/{turn}", p.o.karl);
    let (status, headers, answer) = send_as(&p.surface, "GET", &uri, None, &p.o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    headers
        .get("hx-trigger")
        .map(|v| v.to_str().unwrap().to_owned())
}

/// The sends weaver-claude was asked, in order, as JSON.
fn sends(p: &Proposing) -> Vec<serde_json::Value> {
    p._claude
        .seen()
        .into_iter()
        .filter(|line| line.contains("\"send\""))
        .map(|line| serde_json::from_str(&line).unwrap())
        .collect()
}

/// The agent's facts a send carried.
fn facts_of(send: &serde_json::Value) -> String {
    send["context"]
        .as_array()
        .expect("a context")
        .iter()
        .find(|c| c["text"]["name"] == crate::surfaces::claude_context::AGENT_TEXT)
        .and_then(|c| c["text"]["text"].as_str())
        .unwrap_or_else(|| panic!("no facts in {send}"))
        .to_owned()
}

/// **A refused proposal is said on the board, in its turn's box and to
/// Claude Code** (Spec 2.16 and 6.3; the operator's walk of 2026-12-10,
/// item 8): the first turn's file names a step it does not hold, so none
/// of it is kept, and the refusal's row holds why; the Loop page says
/// beside the board that turn 1's proposal was refused with why, and the
/// turn's box says "proposal refused" with it; the second turn's send
/// carries it in the agent's facts. The second turn's file is kept, so the
/// board no longer says the refusal, its box says "proposed", and the third
/// send's facts name the proposal standing. **Both bars stand in one
/// container the board's redraw takes**, and the box of a turn that wrote
/// a file answers its last re-read with the event the board redraws at
/// (CodeRabbit on #411; a turn that wrote none never, in
/// `claude_column_tests`).
///
/// Perturbations (measured 2026-12-10): keep no row for a refused file, and
/// no refusal is read; leave the refusal out of the note, and the
/// second send's facts hold none; read the latest refusal whatever was kept
/// later, and the page still says it after turn 2. Measured 2026-12-11:
/// fire no event at a proposing turn's end, and turn 1's box answers none;
/// set the bars in a container without its identity, and the page holds
/// none; listen for no event in `board.js`, and its line is missing;
/// suppress the event on a post's answer, or drop the header in the
/// composer's rebuild, and a turn ended before its post read it answers
/// none; leave a placing out of the redraw's wait, or reload at a quiet
/// redraw's failure, and its pinned line is missing.
#[tokio::test]
async fn a_refused_proposal_is_said_on_the_board_in_its_box_and_to_claude_code() {
    use crate::surfaces::loop_grid::refused_said;
    let Some(p) = proposing(&[MALFORMED, PROPOSED]).await else {
        return;
    };
    p.turn("Propose the steps.", 1).await;
    let why = "Wire 1 names nowhere, which is no step of the proposal.";
    let refused =
        p.o.rig
            .store()
            .latest_proposal_refused(&p.karl)
            .await
            .unwrap()
            .expect("the refusal is kept");
    assert_eq!((refused.turn, refused.said.as_str()), (1, why));
    let page = p.page(&p.o.bea_session).await;
    assert!(page.contains("id=\"proposal-refused\""), "{page}");
    let bars = &page[page
        .find("<div id=\"proposal-bars\">")
        .expect("the bars' container")..];
    assert!(
        bars[..bars.find("</section>").unwrap()].contains("id=\"proposal-refused\""),
        "{bars}"
    );
    use crate::surfaces::claude_conversation::PROPOSAL_SAID_EVENT;
    assert_eq!(
        box_trigger(&p, 1).await.as_deref(),
        Some(PROPOSAL_SAID_EVENT)
    );
    // **A turn that ended before its post read it** answers the post with
    // the event too, kept through the composer's out-of-band field
    // (CodeRabbit on #411): the post's own path, on the ended turn.
    {
        use crate::surfaces::claude_conversation::{drawn, with_composer};
        let turn: String = sqlx::query_scalar("SELECT turn_id FROM claude_turn WHERE sequence = 1")
            .fetch_one(&p.o.rig.store().pool)
            .await
            .unwrap();
        let posted =
            with_composer(drawn(p.o.rig.store(), &p.o.bea, &p.karl, &turn, true).await).await;
        assert_eq!(
            posted
                .headers()
                .get("hx-trigger")
                .map(|v| v.to_str().unwrap()),
            Some(PROPOSAL_SAID_EVENT)
        );
    }
    assert!(
        page.contains(&format!(
            "<span class=\"status fail\">refused</span> <span class=\"proposal-said\">{}</span>",
            refused_said(&refused)
        )),
        "{page}"
    );
    let first = box_of(&p, 1).await;
    assert!(
        first.contains(&format!(
            "<span class=\"status fail\">proposal refused</span> None of the proposed diagram is drawn. {why}"
        )),
        "{first}"
    );

    p.turn("Propose them again.", 2).await;
    let sent = sends(&p);
    assert_eq!(sent.len(), 2);
    assert!(
        facts_of(&sent[1]).contains(&format!(
            "Your latest proposed-diagram.json, at turn 1, was refused, so none of it is on the board: {why}"
        )),
        "{}",
        facts_of(&sent[1])
    );
    assert!(
        !facts_of(&sent[0]).contains("proposed-diagram.json"),
        "the first turn knew of none"
    );
    let page = p.page(&p.o.bea_session).await;
    assert!(!page.contains("id=\"proposal-refused\""), "{page}");
    assert!(page.contains("id=\"proposal\""), "{page}");
    let second = box_of(&p, 2).await;
    assert!(
        second.contains(&format!(
            "<span class=\"status ok\">proposed</span> {}",
            crate::surfaces::claude_conversation::PROPOSAL_KEPT_SAID
        )),
        "{second}"
    );
    assert_eq!(
        box_trigger(&p, 2).await.as_deref(),
        Some(PROPOSAL_SAID_EVENT)
    );
    p.turn("Thanks.", 3).await;
    let board = include_str!("../assets/surfaces/board.js");
    assert!(
        board.contains(&format!(
            "document.body.addEventListener(\"{PROPOSAL_SAID_EVENT}\", () => redraw(true));"
        )),
        "the board redraws at the event"
    );
    let reading = include_str!("../assets/surfaces/board/reading.js");
    for line in [
        // The redraw takes the bars where they changed, and keeps them
        // where they did not.
        "if (freshBars && bars && freshBars.innerHTML !== bars.innerHTML) {\n        bars.replaceWith(document.importNode(freshBars, true));",
        // A quiet redraw reloads nothing; one the person's act asked is
        // owed until one lands; a held one keeps its quietness.
        "if (mine === drawn && owed) window.location.reload();",
        "    if (!quiet) owed = true;",
        "      owed = false;\n    } catch {",
        "        heldQuiet = !owed;\n        hold();",
        "      quiet = heldQuiet === true;\n      heldQuiet = null;",
    ] {
        assert!(reading.contains(line), "{line}");
    }
    for line in [
        // The redraw waits for a placing and a keyboard wire, and runs
        // when either ends.
        "busy: () => moving || wiring || pending() || placing !== null || connecting !== null,",
        "    // **A redraw held for the placing or the wire** runs now that it ends.\n    if (waiting) {\n      waiting = false;\n      redraw();\n    }",
    ] {
        assert!(board.contains(line), "{line}");
    }
    let sent = sends(&p);
    assert!(
        facts_of(&sent[2])
            .contains("Your proposal of turn 2 stands over the board, not yet the drawing"),
        "{}",
        facts_of(&sent[2])
    );
}

/// **A label on a wire that is not a flow is left out, and the proposal
/// kept** (the Planner's answer of 2026-12-10, D5): Claude Code's file
/// labels its call to the decoder's port `decode, T=0`; the proposal is
/// kept with no label on that wire, the board's bar and the turn's box say
/// the label was left out, and accepting the whole draws the call with no
/// label.
///
/// Perturbations (measured 2026-12-10): check every label by a way out's
/// rule, and nothing is kept; keep the dropped label's words out of the
/// row, and the bar does not say it.
#[tokio::test]
async fn a_label_on_a_call_is_left_out_and_the_proposal_kept() {
    use crate::store::loop_diagram::WireKind;
    use crate::store::loop_proposal::label_dropped;
    let Some(p) = proposing(&[LABELLED_CALL]).await else {
        return;
    };
    p.turn("Propose the steps.", 1).await;
    let kept = p.kept().await;
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(!kept[0].2.contains("decode, T=0"), "{}", kept[0].2);
    let left = label_dropped(2, WireKind::Call);
    let page = p.page(&p.o.bea_session).await;
    assert!(
        page.contains(&format!("Left out when it was kept: {left}")),
        "{page}"
    );
    let first = box_of(&p, 1).await;
    assert!(
        first.contains(&format!(
            "<span class=\"status ok\">proposed</span> {} {left}",
            crate::surfaces::claude_conversation::PROPOSAL_KEPT_SAID
        )),
        "{first}"
    );
    let (status, body) = p.act(&p.o.bea_session, &kept[0].0, "all", "accept").await;
    assert!(status.is_success(), "{status} {body}");
    let call: Option<String> = sqlx::query_scalar(
        "SELECT label FROM loop_wire WHERE from_end = 'ask_model' AND to_end = 'spu.decoder'",
    )
    .fetch_one(&p.o.rig.store().pool)
    .await
    .unwrap();
    assert_eq!(call, None);
}

/// **A kept proposal's label on a call is read as saved and left out of
/// an accept's write** (rule B; D5): a proposal kept before the rule, its
/// call labelled `decode` (a way out's characters, which the older rule
/// took on any wire), still stands and is offered with its label; accepting
/// the whole writes its step and the call with no label and says so, a
/// success.
///
/// Perturbation (measured 2026-12-10): write a kept label whatever the
/// wire's kind, and the call is written labelled.
#[tokio::test]
async fn a_kept_label_on_a_call_is_left_out_of_the_accept() {
    use crate::store::loop_diagram::WireKind;
    use crate::store::loop_proposal::label_dropped;
    let Some(p) = proposing(&[REFUSED_READ]).await else {
        return;
    };
    p.turn("Propose the steps.", 1).await;
    let s = p.o.rig.store().clone();
    let older = r#"{"steps":[{"name":"ask_model","symbol":"process"}],"wires":[{"from":"ask_model","to":"spu.decoder","label":"decode"}]}"#;
    let pd = keep_older(&s, &p.karl, older, 1).await;
    let page = p.page(&p.o.bea_session).await;
    assert!(
        page.contains(", labelled decode</option>"),
        "read as saved: {page}"
    );
    let (status, body) = p.act(&p.o.bea_session, &pd, "all", "accept").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains(&label_dropped(1, WireKind::Call)), "{body}");
    let call: Option<String> = sqlx::query_scalar(
        "SELECT label FROM loop_wire WHERE from_end = 'ask_model' AND to_end = 'spu.decoder'",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(call, None);
}
