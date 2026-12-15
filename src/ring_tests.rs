//! conforms: web-the-ring-draws-the-twelve-steps-around-the-database
//! conforms: web-a-step-opens-its-tables-and-a-table-lights-its-steps
//! conforms: web-a-table-the-agent-does-not-define-is-drawn-empty-and-said
//!
//! **The ring** (Spec 6.3, act 2b): the agent page's loop drawn by the
//! server around the agent's database, the selection the page's query, and
//! the tables the agent does not define drawn empty and said. Against the
//! real router and store; no test reaches an agent.
//!
//! Every perturbation below names its guard, and was measured with the
//! guard removed, per Spec section 9.

use axum::http::StatusCode;

use crate::admin_tests::{send_as, signed_in};
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::surfaces::loop_grid::RECORD_NOT_ADMIN;
use crate::surfaces::ring::{COVERS_NONE, NOT_DEFINED, PROMPTS_SAID, STEPS, TABLES};
use crate::verbs_tests::{Operated, operated};

/// karl operated, bea holding `operator` on it, and dee a person holding no
/// grant on it.
async fn ringed() -> Option<(Operated, String)> {
    let o = operated(&["show"]).await?;
    let s = o.rig.store().clone();
    let (_, dee) = signed_in(&o.rig.app, &s, &mut authenticator(), "dee").await;
    Some((o, dee))
}

/// The agent page at `query` as bea reads it, its entities decoded.
async fn read(o: &Operated, query: &str) -> String {
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop{query}", o.karl),
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{query}: {page}");
    decoded(&page)
}

/// The ring's drawing alone, the SVG.
fn ring_of(page: &str) -> &str {
    page.split("<svg class=\"ring\"")
        .nth(1)
        .and_then(|r| r.split("</svg>").next())
        .expect("the ring")
}

/// The tables column alone.
fn column_of(page: &str) -> &str {
    page.split("id=\"ring-tables\"")
        .nth(1)
        .and_then(|r| r.split("</aside>").next())
        .expect("the tables column")
}

/// The opening tag of the step or tile whose label begins `aria`.
fn tag_of<'a>(ring: &'a str, aria: &str) -> &'a str {
    let at = ring
        .find(&format!("aria-label=\"{aria}"))
        .unwrap_or_else(|| panic!("{aria}: {ring}"));
    let start = ring[..at].rfind("<a ").expect("its link");
    let end = at + ring[at..].find('>').expect("its end");
    &ring[start..end]
}

/// **The ring draws the twelve steps around the database** (Spec 6.3, act
/// 2b): the loop's address draws, for a grant holder, the SVG with the
/// twelve steps in the loop's order, each a link, the database a link to
/// the database view, and the twelve tables inside it, under the Agent tab
/// with the loop marked among the views. The board stands at `?board=open`,
/// and a board's own member still opens it; a person holding no grant is
/// answered 404 and an identity of another shape 400.
///
/// Perturbations (measured 2026-12-15): draw the steps in reverse in
/// `drawing`, and they are out of order; send the bare loop address to
/// the board, and no ring is drawn; open the board on `board=open` alone,
/// and a link with `object` draws the ring.
#[tokio::test]
async fn the_ring_draws_the_twelve_steps_around_the_database() {
    let Some((o, dee)) = ringed().await else {
        return;
    };
    let page = read(&o, "").await;
    let ring = ring_of(&page);
    let order = [
        "Person, plain English",
        "Gate in, gate",
        "English to STE, STE adapter",
        "Classify the STE, lookup",
        "State calls, state",
        "Build the prompt, re-rank",
        "Model, in STE",
        "Classify the output, lookup",
        "Supervisory, once a turn",
        "STE to English, STE adapter",
        "Check, compare",
        "Gate out, gate",
    ];
    let mut last = 0;
    for aria in order {
        let at = ring
            .find(&format!("aria-label=\"{aria}\""))
            .unwrap_or_else(|| panic!("{aria}: {ring}"));
        assert!(at > last, "{aria} out of order");
        last = at;
    }
    assert_eq!(ring.matches(" data-step ").count(), 12, "{ring}");
    assert_eq!(ring.matches(" data-table ").count(), 12, "{ring}");
    for s in &STEPS {
        assert!(
            ring.contains(&format!(
                "<a href=\"/agents/{}/loop?step={}\"",
                o.karl, s.id
            )),
            "{}",
            s.id
        );
    }
    // The database is drawn after the steps and holds the tiles, a link to
    // the database view.
    let db = ring
        .find(&format!(
            "<a href=\"/agents/{}/loop?database=open\" class=\"db\"",
            o.karl
        ))
        .expect("the database");
    assert!(db > last, "the database inside the ring");
    for t in &TABLES {
        let tile = ring
            .find(&format!("aria-label=\"{},", t.full))
            .unwrap_or_else(|| panic!("{}", t.id));
        assert!(tile > db, "{} inside the database", t.id);
    }
    assert!(!page.contains("class=\"loop-page"), "no board");
    assert!(
        page.contains(&format!(
            "<span class=\"views\" id=\"agent-views\"><a href=\"/agents/{0}/loop\" class=\"here\" aria-current=\"page\">The loop</a><a href=\"/agents/{0}/loop?database=open\">The database</a><a href=\"/agents/{0}/loop?board=open\">The board</a></span>",
            o.karl
        )),
        "{page}"
    );
    // **The board stands until act 7**, at its own address and wherever a
    // member of its own is in the query.
    for board in ["?board=open", "?object=ob-0000000000000001", "?strip=talk"] {
        let page = read(&o, board).await;
        assert!(page.contains("class=\"loop-page"), "{board}: {page}");
        assert!(!page.contains("<svg class=\"ring\""), "{board}");
        assert!(
            page.contains(&format!(
                "<a href=\"/agents/{}/loop?board=open\" class=\"here\" aria-current=\"page\">The board</a>",
                o.karl
            )),
            "{board}"
        );
    }
    let (status, _, _) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop", o.karl),
        None,
        &dee,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, said) =
        send_as(&o.rig.app, "GET", "/agents/karl/loop", None, &o.bea_session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{said}");
}

/// **A step opens its tables, and a table lights its steps** (Spec 6.3, act
/// 2b): `step` marks the step, lights the tiles of the tables it reads and
/// draws a link to each, and the column holds each table; a model pass
/// holds the model and its contexts; a step with no table says so. `table`
/// marks the tile, lights the steps it covers with a link to each, and the
/// column names them, the tools lighting the three steps where an action
/// can fire and a table that covers no step saying so. With nothing
/// selected, or a name of no step or table, the column holds the whole
/// database. `links=all` draws every link, faint, and the selection's links
/// keep it.
///
/// Perturbations (measured 2026-12-15): light no step for a selected table,
/// and Classify the STE is not lit for the tools; let a step's tables be its own
/// reads alone, and Classify the STE opens no Tools; draw no faint links,
/// and `links=all` draws only the selection's.
#[tokio::test]
async fn a_step_opens_its_tables_and_a_table_lights_its_steps() {
    let Some((o, _)) = ringed().await else {
        return;
    };
    let k = &o.karl;
    let page = read(&o, "?step=classin").await;
    let (ring, column) = (ring_of(&page), column_of(&page));
    let step = tag_of(ring, "Classify the STE");
    assert!(step.contains("class=\"step k-harness selected\""), "{step}");
    assert!(step.contains("aria-current=\"true\""), "{step}");
    for (aria, lit) in [
        ("Gate-input behaviour table", true),
        ("Vocabulary", true),
        ("Risky words", true),
        ("Tools", true),
        ("Prompts", false),
        ("Settings", false),
        ("Supervisory table", false),
    ] {
        let tile = tag_of(ring, &format!("{aria},"));
        assert_eq!(tile.contains(" cover"), lit, "{aria}: {tile}");
    }
    assert_eq!(ring.matches("<path class=\"link\"").count(), 4, "{ring}");
    assert!(
        column.contains("<h2 id=\"ring-tables-title\">Classify the STE</h2>"),
        "{column}"
    );
    let mut last = 0;
    for full in [
        "Gate-input behaviour table",
        "Vocabulary",
        "Risky words",
        "Tools",
    ] {
        let at = column
            .find(&format!("\">{full}</a></h3>"))
            .unwrap_or_else(|| panic!("{full}: {column}"));
        assert!(at > last, "{full} in order");
        last = at;
    }

    let page = read(&o, "?table=tools").await;
    let (ring, column) = (ring_of(&page), column_of(&page));
    assert!(
        tag_of(ring, "Tools,").contains(" selected"),
        "the tile marked"
    );
    for (aria, lit) in [
        ("Classify the STE", true),
        ("State calls", true),
        ("Classify the output", true),
        ("Gate in", false),
        ("Model", false),
    ] {
        let step = tag_of(ring, &format!("{aria},"));
        assert_eq!(step.contains(" cover"), lit, "{aria}: {step}");
    }
    assert_eq!(ring.matches("<path class=\"link\"").count(), 3, "{ring}");
    assert!(
        column.contains(&format!(
            "Covers: <a href=\"/agents/{k}/loop?step=classin\">Classify the STE</a>, <a href=\"/agents/{k}/loop?step=state\">State calls</a>, <a href=\"/agents/{k}/loop?step=classout\">Classify the output</a>"
        )),
        "{column}"
    );
    let page = read(&o, "?table=samples").await;
    assert!(column_of(&page).contains(COVERS_NONE), "{page}");
    assert_eq!(ring_of(&page).matches("<path class=\"link").count(), 0);

    // **A model pass holds the model and its contexts**, as the deployment
    // record holds them, for a person holding the admin grant.
    let page = read(&o, "?step=model").await;
    let column = column_of(&page);
    assert!(column.contains("id=\"ring-model\""), "{column}");
    assert!(
        column.contains("This pass runs in the plain context."),
        "{column}"
    );
    assert!(column.contains(RECORD_NOT_ADMIN), "{column}");
    let page = read(&o, "?step=en2ste").await;
    assert!(column_of(&page).contains("This pass runs in the adapter's context."));
    let page = read(&o, "?step=check").await;
    assert!(column_of(&page).contains("This step has no table. It always runs."));

    // **Nothing selected**: the whole database, every table a link.
    for nothing in ["", "?step=nope", "?table=%3Cb%3E"] {
        let page = read(&o, nothing).await;
        let (ring, column) = (ring_of(&page), column_of(&page));
        assert!(
            column.contains("The agent's database"),
            "{nothing}: {column}"
        );
        for t in &TABLES {
            assert!(
                column.contains(&format!(
                    "<a href=\"/agents/{k}/loop?table={}\">{}</a>",
                    t.id, t.full
                )),
                "{nothing}: {}",
                t.id
            );
        }
        assert!(column.contains(&format!(
            "<a href=\"/agents/{k}/loop?database=open\" id=\"open-database\">"
        )));
        assert!(!ring.contains(" selected\""), "{nothing}: nothing marked");
        assert!(!ring.contains("<path class=\"link"), "{nothing}: no link");
    }

    // **Draw every link**: fifteen faint, the selection's on top, and the
    // links keep it.
    let page = read(&o, "?step=classin&links=all").await;
    let ring = ring_of(&page);
    assert_eq!(
        ring.matches("<path class=\"link faint\"").count(),
        15,
        "{ring}"
    );
    assert_eq!(ring.matches("<path class=\"link\"").count(), 4, "{ring}");
    assert!(ring.contains(&format!("href=\"/agents/{k}/loop?step=state&links=all\"")));
    assert!(page.contains(&format!(
        "<a href=\"/agents/{k}/loop?step=classin\" id=\"every-link\" aria-pressed=\"true\">"
    )));
    let page = read(&o, "?step=classin").await;
    assert!(page.contains(&format!(
        "<a href=\"/agents/{k}/loop?step=classin&links=all\" id=\"every-link\">"
    )));
}

/// **A table the agent does not define is drawn empty and said** (Spec 6.3,
/// act 2b): every table but the prompts is drawn named, its tile saying
/// "not defined", and the column says the agent defines no such table yet,
/// selected alone or among a step's tables; the prompts read the system
/// prompt now, linked in the agent's database.
///
/// Perturbation (measured 2026-12-15): hold the vocabulary as the system
/// prompt is held, and its tile and column say nothing of its absence.
#[tokio::test]
async fn a_table_the_agent_does_not_define_is_drawn_empty_and_said() {
    let Some((o, _)) = ringed().await else {
        return;
    };
    let k = &o.karl;
    let page = read(&o, "").await;
    let ring = ring_of(&page);
    for t in &TABLES {
        let tile = tag_of(ring, &format!("{},", t.full));
        if t.id == "prompts" {
            assert!(
                tile.contains("aria-label=\"Prompts, system prompt\""),
                "{tile}"
            );
            assert!(!tile.contains(" empty"), "{tile}");
        } else {
            assert!(
                tile.contains(&format!("aria-label=\"{}, not defined\"", t.full)),
                "{tile}"
            );
            assert!(tile.contains(" empty\""), "{tile}");
        }
    }
    assert_eq!(ring.matches(">not defined</text>").count(), 11, "{ring}");
    for t in TABLES.iter().filter(|t| t.id != "prompts") {
        let page = read(&o, &format!("?table={}", t.id)).await;
        let column = column_of(&page);
        assert!(column.contains(NOT_DEFINED), "{}: {column}", t.id);
        assert!(column.contains("class=\"ring-table empty\""), "{}", t.id);
        assert!(!column.contains("<table"), "{}: no rows", t.id);
    }
    let page = read(&o, "?table=prompts").await;
    let column = column_of(&page);
    assert!(column.contains(PROMPTS_SAID), "{column}");
    assert!(!column.contains(NOT_DEFINED), "{column}");
    assert!(column.contains(&format!(
        "<a href=\"/agents/{k}/loop?database=open#system-prompt\">Read the system prompt</a>"
    )));
    let page = read(&o, "?step=classin").await;
    assert_eq!(column_of(&page).matches(NOT_DEFINED).count(), 4, "{page}");
}
