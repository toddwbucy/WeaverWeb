//! conforms: web-a-drawing-file-is-not-taken
//!
//! **The drawing file, and the drawings older turns kept**
//! (`src/store/loop_proposal.rs`, the turn's end in
//! `src/store/claude_conversation.rs`; Spec 2.16; the operator's word of
//! 2026-12-30: no page draws a step, so none takes a drawing). Each test
//! runs on the verbs' rig, an admin `ada`, the agent `karl` and `bea`
//! holding `operator` on it, with Claude Code's surface mounted over a fake
//! weaver-claude; no test starts a service or Claude Code. No name is a real
//! one.

use axum::http::StatusCode;
use serde_json::json;

use crate::admin_tests::send_as;
use crate::claude::client::Client;
use crate::claude_code_tests::{Fake, ask, policy};
use crate::claude_conversation_tests::{Turns, ended};
use crate::page_words::decoded;
use crate::store::loop_proposal::{DRAWING_FILE, DRAWING_NOT_TAKEN, NOT_READ_BACK};
use crate::surfaces::claude_code::{Seams, routes};
use crate::surfaces::claude_conversation::PROPOSAL_KEPT_SAID;
use crate::surfaces::gate;
use crate::verbs_tests::{Operated, operated};

/// **The rig with Claude Code's surface**: the verbs' rig, its app with the
/// surface mounted over a fake weaver-claude whose runs end listing `files`.
struct Drawing {
    o: Operated,
    surface: axum::Router,
    claude: Fake,
    _wire_test: Fake,
}

async fn drawing(files: Vec<&'static str>) -> Option<Drawing> {
    let o = operated(&["show"]).await?;
    let turns = Turns::new();
    *turns.files.lock().unwrap() = files;
    let claude = Fake::start(move |line| turns.answer(line)).await;
    let wire_test = Fake::start(|_| json!({"missing": {"missing": []}}).to_string()).await;
    let store = o.rig.store().clone();
    let granted = crate::host::grant_add(&store, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let surface = o.rig.app.clone().merge(gate::guard(
        crate::surfaces::script_policy(routes(Seams {
            policy: policy(),
            client: Client::new(claude.socket.clone(), wire_test.socket.clone()),
        }))
        .with_state(store),
        policy(),
    ));
    Some(Drawing {
        o,
        surface,
        claude,
        _wire_test: wire_test,
    })
}

impl Drawing {
    /// One turn of karl's conversation, sent by the admin, waited until
    /// `count` turns have ended.
    async fn turn(&self, message: &str, count: i64) {
        let send = json!({"ask": "send", "message": message, "agent": self.o.karl});
        let (status, _, body) = ask(&self.surface, &send.to_string(), &self.o.ada_session).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        ended(self.o.rig.store(), count).await;
    }

    /// **The box of the turn of `sequence`**, as bea reads it, decoded.
    async fn box_of(&self, sequence: i32) -> String {
        let turn: String =
            sqlx::query_scalar("SELECT turn_id FROM claude_turn WHERE sequence = $1")
                .bind(sequence)
                .fetch_one(&self.o.rig.store().pool)
                .await
                .unwrap();
        let uri = format!("/agents/{}/claude/turns/{turn}", self.o.karl);
        let (status, _, answer) =
            send_as(&self.surface, "GET", &uri, None, &self.o.bea_session).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        decoded(&answer)
    }
}

/// **A drawing file a run wrote is not taken, and is said so**: the turn
/// ends with the refusal kept and no proposal, the file is never read back,
/// the box says the sentence, and the next send's facts say nothing of it.
///
/// Perturbations: write no refusal at the turn's end, and no row holds the
/// sentence; let the follow read the file, and a `read` ask is seen.
#[tokio::test]
async fn a_drawing_file_is_refused_and_never_read() {
    let Some(d) = drawing(vec![DRAWING_FILE]).await else {
        return;
    };
    d.turn("Propose the steps.", 1).await;
    let seen = d.claude.seen();
    assert!(
        !seen.iter().any(|line| line.contains("\"read\"")),
        "no file of the turn is read for a drawing: {seen:?}"
    );
    let s = d.o.rig.store();
    let said: Vec<(String, String)> =
        sqlx::query_as("SELECT outcome, said FROM loop_proposal_said")
            .fetch_all(&s.pool)
            .await
            .unwrap();
    assert_eq!(said, [("refused".to_owned(), DRAWING_NOT_TAKEN.to_owned())]);
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM loop_proposal")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(kept, 0);
    let answer = d.box_of(1).await;
    assert!(
        answer.contains(&format!(
            "<span class=\"status fail\">proposal refused</span> None of the proposed diagram is drawn. {DRAWING_NOT_TAKEN}"
        )),
        "{answer}"
    );
    d.turn("Thanks.", 2).await;
    let later = d
        .claude
        .seen()
        .into_iter()
        .rfind(|line| line.contains("\"send\""))
        .expect("a send");
    assert!(!later.contains(DRAWING_NOT_TAKEN), "{later}");
}

/// **A turn stored before keeps its box**: a drawing kept, one kept with a
/// label left out, one refused for its shape and one not read back, each as
/// its row holds it, and a turn whose send was tied to an object still shows
/// its chip. The rows are laid as the older code wrote them.
///
/// Perturbation: leave the kept line out of the box, and it is not found.
#[tokio::test]
async fn an_older_turns_drawing_and_tie_are_still_drawn() {
    let Some(d) = drawing(Vec::new()).await else {
        return;
    };
    for (n, message) in ["one", "two", "three", "four"].iter().enumerate() {
        d.turn(message, n as i64 + 1).await;
    }
    let s = d.o.rig.store();
    let left = "Wire 2 is a call and carried a label.";
    let shape = "Wire 1 names nowhere, which is no step of the proposal.";
    for (sequence, outcome, said) in [
        (2, "kept", left),
        (3, "refused", shape),
        (4, "refused", NOT_READ_BACK),
    ] {
        sqlx::query(
            "INSERT INTO loop_proposal_said (turn_id, agent_id, outcome, said) \
             SELECT turn_id, $1, $2, $3 FROM claude_turn WHERE sequence = $4",
        )
        .bind(&d.o.karl)
        .bind(outcome)
        .bind(said)
        .bind(sequence)
        .execute(&s.pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO loop_proposal (proposal_id, agent_id, turn_id, body, body_sha256) \
         SELECT weaver_key('pd'), $1, turn_id, '{}', encode(sha256(convert_to('{}', 'UTF8')), 'hex') \
         FROM claude_turn WHERE sequence IN (1, 2)",
    )
    .bind(&d.o.karl)
    .execute(&s.pool)
    .await
    .unwrap();
    // The send that tied a turn to an object wrote its chip; a turn is
    // never changed, so its trigger is set aside to lay the older row.
    for sql in [
        "ALTER TABLE claude_turn DISABLE TRIGGER claude_turn_refuses_update_and_delete",
        "UPDATE claude_turn SET chip = 'put_turn' WHERE sequence = 1",
        "ALTER TABLE claude_turn ENABLE TRIGGER claude_turn_refuses_update_and_delete",
    ] {
        sqlx::query(sql).execute(&s.pool).await.unwrap();
    }
    let first = d.box_of(1).await;
    assert!(
        first.contains(&format!(
            "<span class=\"status ok\">proposed</span> {PROPOSAL_KEPT_SAID}"
        )),
        "{first}"
    );
    assert!(
        first.contains("<span class=\"kind\">about</span> <span class=\"mono\">put_turn</span>"),
        "{first}"
    );
    let second = d.box_of(2).await;
    assert!(
        second.contains(&format!("{PROPOSAL_KEPT_SAID} {left}")),
        "{second}"
    );
    let third = d.box_of(3).await;
    assert!(
        third.contains(&format!(
            "<span class=\"status fail\">proposal refused</span> None of the proposed diagram is drawn. {shape}"
        )),
        "{third}"
    );
    let fourth = d.box_of(4).await;
    assert!(
        fourth.contains(&format!(
            "<span class=\"status hold\">proposal not read</span> None of the proposed diagram is drawn. {NOT_READ_BACK}"
        )),
        "{fourth}"
    );
}
