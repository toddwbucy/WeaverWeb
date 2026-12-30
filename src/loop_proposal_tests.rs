//! conforms: web-a-proposal-is-claude-codes-until-a-person-accepts-it
//! conforms: web-a-proposal-file-not-of-its-shape-is-kept-as-nothing
//! conforms: web-an-accepted-proposal-is-the-persons-own-act-naming-it
//!
//! **A diagram Claude Code proposes** (`src/store/loop_proposal.rs`, the
//! follow's read in `src/claude/follow.rs`; Spec 2.16 and 6.3, migration
//! `0061`; the board as the agent's business process, child 7). No page
//! draws a proposal or acts on it since the Board went, so an accept and a
//! discard are driven at the store. Each test runs on the verbs'
//! rig, an admin `ada`, the agent `karl` and `bea` holding `operator` on
//! it, with Claude Code's surface mounted over a fake weaver-claude whose
//! runs list the proposal file and whose reads answer it; no test starts a
//! service or Claude Code. No name is a real one.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use base64::Engine as _;
use serde_json::json;

use crate::admin_tests::send_as;
use crate::claude::client::Client;
use crate::claude_code_tests::{Fake, ask, policy};
use crate::claude_conversation_tests::{Turns, ended};
use crate::host;
use crate::page_words::decoded;
use crate::store::AgentId;
use crate::store::loop_proposal::{Act, PROPOSAL_FILE, Piece, ProposalActed};
use crate::store::test_rows::session_of;
use crate::surfaces::claude_code::{Seams, routes};
use crate::surfaces::gate;
use crate::verbs_tests::{Operated, operated};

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

    /// An act on a proposal as `person`, at the store: the first record,
    /// then the write, a refusal's outcome recorded.
    async fn act(&self, person: &str, proposal: &str, piece: &str, act: Act) -> ProposalActed {
        let s = self.o.rig.store();
        let piece = Piece::of(piece).expect("a piece");
        let act_id = s.mint_key("pa").await.unwrap();
        let first = s
            .proposal_first(person, &act_id, act, &piece, proposal)
            .await
            .unwrap();
        let session = session_of(s, person).await;
        let acted = s
            .act_on_proposal(
                session, person, &self.karl, &act_id, proposal, &piece, act, &first,
            )
            .await
            .unwrap();
        if !matches!(acted, ProposalActed::Done { .. }) {
            s.audit_outcome(&first, false).await.unwrap();
        }
        acted
    }
}

/// The pieces an accept that wrote something left, each in words.
fn left_of(acted: ProposalActed) -> Vec<String> {
    match acted {
        ProposalActed::Done { left, .. } => left,
        other => panic!("written: {other:?}"),
    }
}

/// Why nothing of the piece could be written.
fn nothing_of(acted: ProposalActed) -> String {
    match acted {
        ProposalActed::Nothing(why) => why,
        other => panic!("nothing written: {other:?}"),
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
/// file refused** (CodeRabbit on #411): the turn's box
/// says "proposal not read" in the hold hue, and the next turn's facts say
/// the file was not read back and ask it written again, no fix of it.
///
/// Perturbation: skip the turn's end on an answer that is not a file, and
/// the turn does not end; keep a proposal on it, and one is kept; say every
/// refusal alike (measured 2026-12-10), and the box says "proposal
/// refused".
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
    assert_eq!((refused.turn, refused.said.as_str()), (1, NOT_READ_BACK));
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
/// the rows written and greet's reason, a success and never a refusal; the
/// accept is recorded.
///
/// Perturbation: answer the whole as a plain write, and nothing is said
/// left.
#[tokio::test]
async fn the_whole_says_what_it_left() {
    use crate::store::test_rows::{card, draw};
    let Some(p) = proposing(&[PROPOSED]).await else {
        return;
    };
    p.turn("Propose the steps.", 1).await;
    let s = p.o.rig.store().clone();
    let pd = p.kept().await.remove(0).0;
    draw(&s, &p.o.bea, &p.karl, 0, "greet", &card("none")).await;
    let acted = p.act(&p.o.bea, &pd, "all", Act::Accept).await;
    let ProposalActed::Done { written, left } = acted else {
        panic!("written: {acted:?}");
    };
    assert!(written > 0);
    assert!(
        left.contains(&crate::store::loop_proposal::drawn_before("greet")),
        "{left:?}"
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

/// **Accepting writes the person's own acts, each naming the proposal**:
/// bea accepts one step, then the whole; the step is a drawn card at
/// version 1 with no ends and no legs, its place the proposal's, every
/// wire drawn and numbered, each row bea's and naming the proposal, each act an audit
/// record of bea's with its `ok` outcome; the proposal then stands no more.
/// ada, an observer, writes nothing; a piece already accepted is stale; a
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
    assert!(matches!(
        p.act(&p.o.ada, &pd, "all", Act::Accept).await,
        ProposalActed::AuthorityGone
    ));
    let step = "step:check_room";
    assert!(left_of(p.act(&p.o.bea, &pd, step, Act::Accept).await).is_empty());
    assert!(matches!(
        p.act(&p.o.bea, &pd, step, Act::Accept).await,
        ProposalActed::Stale
    ));
    assert!(left_of(p.act(&p.o.bea, &pd, "all", Act::Accept).await).is_empty());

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

    let records: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT o.outcome FROM audit a LEFT JOIN audit o ON o.answers = a.audit_id \
         WHERE a.target_kind = 'proposal' AND a.answers IS NULL AND a.person_id = $1 \
         ORDER BY a.at, a.audit_id",
    )
    .bind(&p.o.bea)
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        records,
        [
            Some("ok".to_owned()),
            Some("failed".to_owned()),
            Some("ok".to_owned())
        ]
    );
    assert!(s.standing_proposal(&p.karl).await.unwrap().is_none());
    assert!(
        s.sketch_heads(&p.karl)
            .await
            .unwrap()
            .iter()
            .any(|k| k.name == "greet"),
        "now the drawing's"
    );

    // **A discard is a record**, and draws nothing.
    p.turn("Propose one more.", 2).await;
    let later = p.kept().await.remove(1).0;
    assert!(left_of(p.act(&p.o.bea, &later, "all", Act::Discard).await).is_empty());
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
/// rule it was kept under, it stands and a discard takes it;
/// accepting its step named `tee` alone, or its wire at the tee alone, is
/// refused with the piece's sentence and writes nothing; accepting the
/// whole writes every other piece and leaves those two, each said. **A
/// proposal kept before the wire kinds stands too** (CodeRabbit on #384,
/// round 3): a step named `harness` wired from turn in, and one named
/// `state` wired from turn in, each refused by today's rule, each stand and
/// are discarded; accepting either's wire alone is refused
/// with today's sentence and writes nothing, and accepting the second whole
/// writes its other step and wire and leaves the step and the wire today's
/// rule refuses, each said. Each wire to a kept step `tee`, `harness` or
/// `state` is said as naming that step (CodeRabbit on #384, round 4).
///
/// Perturbations: read a kept proposal by the new file's rule, and its read
/// fails; write a kept step named for a fixed piece, and a card
/// named `tee` is drawn; read a kept file's ends by today's rule alone, and
/// the `harness` proposal's read fails; write a kept wire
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
    assert!(s.standing_proposal(&p.karl).await.unwrap().is_some());
    let why = nothing_of(p.act(&p.o.bea, &first, "step:tee", Act::Accept).await);
    assert_eq!(why, crate::store::loop_object::fixed_piece_name("tee"));
    let why = nothing_of(p.act(&p.o.bea, &first, "wire:1", Act::Accept).await);
    assert_eq!(why, refused_step_wire(1, "tee", "state", "tee"));
    let left = left_of(p.act(&p.o.bea, &first, "all", Act::Accept).await).join(" ");
    assert!(
        left.contains(&crate::store::loop_object::fixed_piece_name("tee")),
        "{left}"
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
    assert!(s.standing_proposal(&p.karl).await.unwrap().is_some());
    left_of(p.act(&p.o.bea, &second, "all", Act::Discard).await);
    assert!(s.standing_proposal(&p.karl).await.unwrap().is_none());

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
        assert!(
            s.standing_proposal(&p.karl).await.unwrap().is_some(),
            "{older}"
        );
        let why = nothing_of(p.act(&p.o.bea, &kept, "wire:1", Act::Accept).await);
        let step = if older == harness { "harness" } else { "state" };
        assert_eq!(why, refused_step_wire(1, "turn-in", step, step));
        left_of(p.act(&p.o.bea, &kept, "all", Act::Discard).await);
        assert!(
            s.standing_proposal(&p.karl).await.unwrap().is_none(),
            "{older}"
        );
    }
    let fifth = keep_older(&s, &p.karl, state, 5).await;
    let body = left_of(p.act(&p.o.bea, &fifth, "all", Act::Accept).await).join(" ");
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
    let why = nothing_of(p.act(&p.o.bea, &sixth, "wire:1", Act::Accept).await);
    assert_eq!(why, said);
    let body = left_of(p.act(&p.o.bea, &sixth, "all", Act::Accept).await).join(" ");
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
    use crate::store::test_rows::{card, draw};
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
    let why = nothing_of(p.act(&p.o.bea, &pd, "wire:1", Act::Accept).await);
    assert_eq!(why, said);
    assert_eq!(wires_of("alpha", "beta").await, 0, "no wire to bea's alpha");
    let answer = left_of(p.act(&p.o.bea, &pd, "all", Act::Accept).await).join(" ");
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
    assert!(left_of(p.act(&p.o.bea, &second, "step:gamma", Act::Accept).await).is_empty());
    let why = nothing_of(p.act(&p.o.bea, &second, "wire:1", Act::Accept).await);
    assert!(why.contains("an end does not stand"), "{why}");
    assert!(left_of(p.act(&p.o.bea, &second, "all", Act::Accept).await).is_empty());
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

/// **A refused proposal is said in its turn's box and to Claude Code** (Spec 2.16 and 6.3; the operator's walk of 2026-12-10,
/// item 8): the first turn's file names a step it does not hold, so none
/// of it is kept, and the refusal's row holds why; the turn's box says
/// "proposal refused" with it; the second turn's send
/// carries it in the agent's facts. The second turn's file is kept, so its
/// box says "proposed", and the third
/// send's facts name the proposal standing.
///
/// Perturbations (measured 2026-12-10): keep no row for a refused file, and
/// no refusal is read; leave the refusal out of the note, and the
/// second send's facts hold none.
#[tokio::test]
async fn a_refused_proposal_is_said_in_its_box_and_to_claude_code() {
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
    let second = box_of(&p, 2).await;
    assert!(
        second.contains(&format!(
            "<span class=\"status ok\">proposed</span> {}",
            crate::surfaces::claude_conversation::PROPOSAL_KEPT_SAID
        )),
        "{second}"
    );
    p.turn("Thanks.", 3).await;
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
/// kept with no label on that wire, the turn's box says the label was left
/// out, and accepting the whole draws the call with no label.
///
/// Perturbations (measured 2026-12-10): check every label by a way out's
/// rule, and nothing is kept; keep the dropped label's words out of the
/// row, and the box does not say it.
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
    let first = box_of(&p, 1).await;
    assert!(
        first.contains(&format!(
            "<span class=\"status ok\">proposed</span> {} {left}",
            crate::surfaces::claude_conversation::PROPOSAL_KEPT_SAID
        )),
        "{first}"
    );
    left_of(p.act(&p.o.bea, &kept[0].0, "all", Act::Accept).await);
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
/// took on any wire), still stands and reads with its label; accepting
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
    let standing = s.standing_proposal(&p.karl).await.unwrap().expect("stands");
    assert_eq!(
        standing.proposed.wires[0].label.as_deref(),
        Some("decode"),
        "read as saved"
    );
    let body = left_of(p.act(&p.o.bea, &pd, "all", Act::Accept).await).join(" ");
    assert!(body.contains(&label_dropped(1, WireKind::Call)), "{body}");
    let call: Option<String> = sqlx::query_scalar(
        "SELECT label FROM loop_wire WHERE from_end = 'ask_model' AND to_end = 'spu.decoder'",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(call, None);
}
