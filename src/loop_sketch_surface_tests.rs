//! conforms: web-a-drawn-card-is-saved-before-any-python
//! conforms: web-a-drawn-card-changes-on-its-contract-card
//! conforms: web-a-step-stands-on-its-name-and-symbol-alone
//!
//! **A drawn card saved from the Loop page's panel** (Spec 6.3; act J3,
//! child 1), against the real router with Claude Code's switch off, since
//! drawing asks no service: an operator's card saved before any Python and
//! drawn on the board dashed with no code yet, in the table, its panel
//! showing its card and, on its Contract card, the form for its next
//! version; the plain form that places a step with no script, in Pieces, an
//! operator's alone; the save's refusals in
//! an object save's order, each a grant refusal one record and every other
//! none; a name an object bears refused.

use axum::http::{StatusCode, header};

use crate::admin_tests::{form, send_as, signed_in};
use crate::host;
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::store::loop_object::{Card, Leg, NewObject, Symbol};
use crate::store::loop_object_tests::save as save_object;
use crate::surfaces::loop_board::{DRAWN_NO_ASKS, ENDS_BY_WIRES, NO_CODE_YET};
use crate::surfaces::loop_grid::{NEXT_VERSION_SAID, NO_ASKS_SAID, PLACE_SAID, SKETCH_NO_CODE};
use crate::surfaces::loop_sketch::{NAME_IS_AN_OBJECT, NOT_THE_SKETCH_FORM};
use crate::verbs_tests::{Operated, operated};

const LEGS: &str = "always | put | turn | decode | none\nalways | end | pass | end | none";

/// A drawn card's form as it posts, the version read `version`.
fn drawn(name: &str, legs: &str, version: &str) -> String {
    form(&[
        ("name", name),
        ("symbol", "process"),
        ("from", "gate"),
        ("to", "decoder"),
        ("legs", legs),
        ("version", version),
    ])
}

/// A drawing posted by `session`: its status, its `Location` and its body.
async fn post(o: &Operated, session: &str, body: String) -> (StatusCode, Option<String>, String) {
    let (status, headers, body) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/loop/sketches", o.karl),
        Some(body),
        session,
    )
    .await;
    let location = headers
        .get(header::LOCATION)
        .map(|l| l.to_str().unwrap().to_owned());
    (status, location, body)
}

/// The grid page for `session`, decoded.
async fn grid(o: &Operated, session: &str, query: &str) -> String {
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!(
            "/agents/{}/loop{}",
            o.karl,
            if query.is_empty() {
                "?board=open"
            } else {
                query
            }
        ),
        None,
        session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    decoded(&page)
}

/// Every audit record whose target is a drawn card, oldest first: its
/// person, its outcome and its refusal.
async fn sketch_records(o: &Operated) -> Vec<(Option<String>, Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT person_id, outcome, refusal FROM audit WHERE target_kind = 'sketch' \
         ORDER BY at, audit_id",
    )
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

/// **An operator draws a card before any Python, and the board draws it
/// dashed with no code yet**: the save answers 303 to the board with the new
/// version selected, whatever Claude Code's switch; the board draws the card
/// as a dashed object row, the table lists it with no code yet, and its
/// panel shows its card and the form for its next version, its name fixed;
/// that form's save is version 2.
///
/// Perturbations: draw a drawn card as an object, and the board's row is
/// not dashed; leave the drawn cards out of the board's read, and the page
/// draws nothing.
#[tokio::test]
async fn an_operator_draws_a_card_and_the_board_draws_it_dashed() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let (status, location, body) = post(&o, &o.bea_session, drawn("put_turn", LEGS, "0")).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let location = location.expect("the board");
    let prefix = format!("/agents/{}/loop?object=dr-", o.karl);
    assert!(
        location.starts_with(&prefix) && location.ends_with("#board"),
        "{location}"
    );
    let id = &location["/agents/".len() + o.karl.len() + "/loop?object=".len()..location.len() - 6];

    let page = grid(&o, &o.bea_session, &format!("?object={id}")).await;
    assert!(page.contains("class=\"object sketch selected\""), "{page}");
    assert!(page.contains("stroke-dasharray=\"4 3\""), "{page}");
    assert!(page.contains(NO_CODE_YET), "{page}");
    assert!(
        page.contains("drawn card put_turn, process, from gate to decoder, no code yet"),
        "{page}"
    );
    assert!(page.contains(SKETCH_NO_CODE), "{page}");
    for leg in [
        "always | put | turn | decode | none",
        "always | end | pass | end | none",
    ] {
        assert!(page.contains(leg), "{leg}: {page}");
    }
    assert!(page.contains(&format!("1, {id}")), "{page}");
    assert!(
        page.contains("<input type=\"hidden\" name=\"name\" value=\"put_turn\">"),
        "the next version's form, its name fixed: {page}"
    );
    assert!(
        page.contains("<input type=\"hidden\" name=\"version\" value=\"1\">"),
        "{page}"
    );

    let (status, location, body) = post(
        &o,
        &o.bea_session,
        drawn(
            "put_turn",
            "always | put | turn | decode | the turn\nalways | end | pass | end | none",
            "1",
        ),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_ne!(location.as_deref(), Some(location_of(&o, id).as_str()));
    let karl: AgentId = o.karl.parse().unwrap();
    let heads = o.rig.store().sketch_heads(&karl).await.unwrap();
    assert_eq!(heads.len(), 1);
    assert_eq!(heads[0].version, 2);
    assert_eq!(heads[0].card.legs[0].keeps, "the turn");
    let records = sketch_records(&o).await;
    assert_eq!(
        records.len(),
        4,
        "two firsts and their outcomes: {records:?}"
    );
}

fn location_of(o: &Operated, id: &str) -> String {
    format!("/agents/{}/loop?object={id}#board", o.karl)
}

/// **A step is saved on its name and its symbol alone** (the Planner's
/// headless drive of 2026-12-08): no ends and no legs, 303 to the board with
/// it selected; the board draws it with no card's line, its ends said as its
/// wires' and its state as no asks or code yet, and its panel says it has no
/// asks drawn.
///
/// Perturbation: check a drawn card as an object's card, and the save is
/// 400 "The line's start is empty."
#[tokio::test]
async fn a_step_is_saved_on_its_name_and_symbol_alone() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let body = form(&[
        ("name", "check_room"),
        ("symbol", "decision"),
        ("from", ""),
        ("to", ""),
        ("legs", ""),
        ("version", "0"),
        ("x", "300"),
        ("y", "120"),
    ]);
    let (status, location, said) = post(&o, &o.bea_session, body).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let location = location.expect("the board");
    let id = &location["/agents/".len() + o.karl.len() + "/loop?object=".len()..location.len() - 6];
    let page = grid(&o, &o.bea_session, &format!("?object={id}")).await;
    assert!(
        page.contains(&format!(
            "drawn card check_room, decision, {ENDS_BY_WIRES}, {DRAWN_NO_ASKS}"
        )),
        "{page}"
    );
    assert!(page.contains(NO_ASKS_SAID), "{page}");
    assert!(
        page.contains(&format!("<td class=\"mono\">{ENDS_BY_WIRES}</td>")),
        "{page}"
    );
    let start = page.find("data-name=\"check_room\"").expect("its link");
    let end = start + page[start..].find("</a>").expect("its end");
    assert!(
        !page[start..end].contains("class=\"leg\""),
        "no card's line: {}",
        &page[start..end]
    );
}

/// The part of `page` from `start` to the first `end` after it.
fn between<'p>(page: &'p str, start: &str, end: &str) -> &'p str {
    let at = page
        .find(start)
        .unwrap_or_else(|| panic!("{start}: {page}"));
    &page[at..at + page[at..].find(end).expect("its end")]
}

/// **A drawn card changes on its Contract card, and no drawing form stands
/// in Contract** (Spec 6.3; #384, round 2): with nothing selected Contract
/// holds no form for a new card and no link to one, and `draw=new` selects
/// nothing, as any query member the page does not read; a step is placed
/// with no script by the plain form in Pieces, shown only where no script
/// runs, its name and its symbol alone posting to the drawn cards' route,
/// and never in Contract; a drawn card selected carries on its Contract
/// card its next version's form, its symbol and its legs, its name fixed
/// and its written ends carried as they stand, no field writing either;
/// that form's save is the card's next version, its ends kept. An observer
/// is offered neither form, and a selected object no drawn card's form.
///
/// Perturbations: put the form for a new card back in Contract, and the
/// plain page holds it; move the next version's form off the Contract
/// card, and the card holds none; offer either form whatever the grant,
/// and the observer's page holds it; write the plain form's ends as fields,
/// and its fields are more than its name and its symbol.
#[tokio::test]
async fn a_drawn_card_changes_on_its_contract_card() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let action = format!("action=\"/agents/{}/loop/sketches\"", o.karl);
    for query in ["", "?board=open&draw=new"] {
        let page = grid(&o, &o.bea_session, query).await;
        let contract = between(&page, "id=\"loop-contract\"", "</aside>");
        assert!(!contract.contains(&action), "{query}: {contract}");
        for gone in [
            "Draw a step",
            "Draw an object",
            "id=\"draw\"",
            "name=\"from\" class",
        ] {
            assert!(!page.contains(gone), "{query} {gone}: {page}");
        }
        if query.is_empty() {
            assert!(!page.contains("draw=new"), "no link to it: {page}");
        }
        // **The plain form with no script**, in Pieces.
        let pieces = between(&page, "id=\"pieces\"", "</details>");
        let plain = between(pieces, "<noscript>", "</noscript>");
        assert!(
            plain.starts_with(&format!(
                "<noscript><form method=\"post\" {action} class=\"field\" id=\"place-step\">"
            )),
            "{plain}"
        );
        assert!(plain.contains(PLACE_SAID), "{plain}");
        let fields: Vec<&str> = plain
            .split(" name=\"")
            .skip(1)
            .map(|f| &f[..f.find('"').unwrap()])
            .collect();
        assert_eq!(
            fields,
            [
                "name", "symbol", "symbol", "symbol", "from", "to", "legs", "version"
            ],
            "{plain}"
        );
        for hidden in ["from", "to", "legs"] {
            assert!(
                plain.contains(&format!(
                    "<input type=\"hidden\" name=\"{hidden}\" value=\"\">"
                )),
                "{hidden}: {plain}"
            );
        }
        assert!(
            plain.contains("<input type=\"hidden\" name=\"version\" value=\"0\">"),
            "{plain}"
        );
        assert!(
            plain.contains("name=\"name\" class=\"mono\" required"),
            "{plain}"
        );
    }
    // **The plain form's post**, with no place: 303 to the board with the
    // step selected, and no place written.
    let (status, location, body) = post(
        &o,
        &o.bea_session,
        form(&[
            ("name", "put_turn"),
            ("symbol", "process"),
            ("from", ""),
            ("to", ""),
            ("legs", ""),
            ("version", "0"),
        ]),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let karl: AgentId = o.karl.parse().unwrap();
    assert!(o.rig.store().places(&karl).await.unwrap().is_empty());
    let location = location.expect("the board");
    let id = &location["/agents/".len() + o.karl.len() + "/loop?object=".len()..location.len() - 6];

    // **Its next version on its Contract card**: its symbol and its legs,
    // its name and its ends carried.
    let page = grid(&o, &o.bea_session, &format!("?object={id}")).await;
    let card = between(
        &page,
        "<details class=\"loop-box\" open id=\"contract\">",
        "</details>",
    );
    let next = between(card, "<h3 id=\"next-version\">", "</form>");
    assert!(
        next.contains(&action) && next.contains(NEXT_VERSION_SAID),
        "{next}"
    );
    for kept in [
        "<input type=\"hidden\" name=\"name\" value=\"put_turn\">",
        "<input type=\"hidden\" name=\"from\" value=\"\"><input type=\"hidden\" name=\"to\" value=\"\">",
        "<input type=\"hidden\" name=\"version\" value=\"1\">",
        "name=\"symbol\" value=\"process\" required checked",
        "<textarea name=\"legs\"",
    ] {
        assert!(next.contains(kept), "{kept}: {next}");
    }
    for symbol in ["process", "decision", "in_out"] {
        assert!(
            next.contains(&format!("name=\"symbol\" value=\"{symbol}\"")),
            "{symbol}: {next}"
        );
    }
    for written in [
        "type=\"text\" name=\"from\"",
        "type=\"text\" name=\"to\"",
        "type=\"text\" name=\"name\"",
    ] {
        assert!(!next.contains(written), "{written}: {next}");
    }
    assert!(
        next.contains("decode, write, read, end"),
        "version 3's asks: {next}"
    );
    let (status, _, body) = post(
        &o,
        &o.bea_session,
        form(&[
            ("name", "put_turn"),
            ("symbol", "decision"),
            ("legs", LEGS),
            ("from", ""),
            ("to", ""),
            ("version", "1"),
        ]),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let heads = o.rig.store().sketch_heads(&karl).await.unwrap();
    assert_eq!(heads.len(), 1);
    assert_eq!(
        (heads[0].version, heads[0].card.symbol),
        (2, Symbol::Decision)
    );
    assert_eq!(heads[0].card.legs.len(), 2);
    assert!(heads[0].card.from.is_empty() && heads[0].card.to.is_empty());

    // **An observer is offered neither form**, the card selected at its
    // head.
    let head = heads[0].sketch_id.clone();
    let page = grid(&o, &o.bea_session, &format!("?object={head}")).await;
    assert!(
        page.contains("id=\"next-version\""),
        "the head selected: {page}"
    );
    let s = o.rig.store().clone();
    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    for query in [String::new(), format!("?object={head}")] {
        let page = grid(&o, &cara_session, &query).await;
        assert!(!page.contains(&action), "{query}: {page}");
        assert!(
            !page.contains(NEXT_VERSION_SAID) && !page.contains(PLACE_SAID),
            "{page}"
        );
    }

    let page = grid(&o, &o.bea_session, "?object=ob-0000000000000001").await;
    assert!(!page.contains("id=\"next-version\""), "{page}");
}

/// **A save's refusals take an object save's order**: a malformed form is
/// 400 with no record; a person whose grant carries no `operator` is 403
/// and one without a grant 404 as an unknown agent, each one refusal
/// record; nothing is saved.
///
/// Perturbation: drop the route's `operator` check, and the observer is
/// refused only inside the save's transaction, with no refusal record.
#[tokio::test]
async fn a_drawn_card_without_operator_is_refused_with_one_record() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let (status, _, body) = post(&o, &o.bea_session, "name=put_turn".to_owned()).await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::BAD_REQUEST, NOT_THE_SKETCH_FORM)
    );
    let (status, _, _) = post(
        &o,
        &o.bea_session,
        drawn("put_turn", "always | put | turn | turn | none", "0"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "a version 1 ask");
    assert!(
        sketch_records(&o).await.is_empty(),
        "a malformed form: no record"
    );

    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (dan, dan_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dan").await;
    let (status, _, _) = post(&o, &cara_session, drawn("put_turn", LEGS, "0")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, stranger) = post(&o, &dan_session, drawn("put_turn", LEGS, "0")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, _, unknown) = send_as(
        &o.rig.app,
        "POST",
        "/agents/ag-ffffffffffffffff/loop/sketches",
        Some(drawn("put_turn", LEGS, "0")),
        &dan_session,
    )
    .await;
    assert_eq!(stranger, unknown, "identical to an unknown agent's answer");
    let records = sketch_records(&o).await;
    let who: Vec<_> = records.iter().map(|r| r.0.clone().unwrap()).collect();
    assert_eq!(who, [cara.clone(), dan.clone(), dan]);
    assert!(records.iter().all(|r| r.2.is_some()), "{records:?}");
    let karl: AgentId = o.karl.parse().unwrap();
    assert!(s.sketch_heads(&karl).await.unwrap().is_empty());
}

/// **A card under a name an object bears is refused**, 422 with no record
/// and nothing saved, since the object's card changes with its next
/// version.
#[tokio::test]
async fn a_drawn_card_under_an_objects_name_is_refused() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let card = Card {
        symbol: Symbol::Process,
        from: "gate".into(),
        to: "decoder".into(),
        legs: vec![Leg {
            when: "always".into(),
            verb: "put".into(),
            noun: "turn".into(),
            ask: "decode".into(),
            keeps: "none".into(),
        }],
    };
    let object = NewObject {
        name: "put_turn",
        card: &card,
        python: "def put_turn(board, text):\n    board.decode([])\n",
        test: "import put_turn\n",
        prompt_sha256: None,
    };
    save_object(&s, &o.bea, &karl, 0, &object).await;
    let (status, _, body) = post(&o, &o.bea_session, drawn("put_turn", LEGS, "0")).await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, NAME_IS_AN_OBJECT)
    );
    assert!(sketch_records(&o).await.is_empty());
    assert!(s.sketch_heads(&karl).await.unwrap().is_empty());
}
