//! conforms: web-the-board-draws-the-heads-assembly-in-calling-order
//! conforms: web-an-untested-object-is-drawn-untested
//! conforms: web-a-text-head-draws-its-line
//! conforms: web-the-board-stands-for-the-harness
//! conforms: web-a-fixed-piece-or-port-is-selected-by-its-query-member
//! conforms: web-an-object-is-selected-by-its-query-member
//! conforms: web-the-loop-page-writes-the-loop-by-assemble-alone
//! conforms: web-build-holds-the-loops-three-verbs-in-order
//! conforms: web-a-side-column-folds-to-its-rail-and-resizes-by-its-gap
//! conforms: web-each-step-shows-its-state-against-code-in-words
//! conforms: web-code-no-step-drew-stands-in-the-lane
//! conforms: web-an-empty-board-says-how-to-build-the-first-loop
//! conforms: web-a-cards-asks-and-its-wires-agree
//! conforms: web-a-steps-contract-card-names-each-ask-and-its-contract
//! conforms: web-a-wires-contract-card-says-where-it-crosses
//! conforms: web-one-contract-card-holds-a-pieces-facts
//! conforms: web-the-harness-card-stands-with-nothing-selected
//!
//! **The Loop page in its grid** (Spec 6.3, act J2): the board drawn by the
//! server from the assembly that made the saved head, in calling order; a
//! head saved as text drawn as the fixed pieces and its line; the panel of the
//! object the query names; and nothing on the page that saves. No service
//! is asked, and no name is a real one.

use askama::Template;
use axum::http::StatusCode;

use crate::admin_tests::send_as;
use crate::host;
use crate::loop_tests::decoded;
use crate::store::AgentId;
use crate::store::loop_assembly_tests::{object, object_for_version_1, save_file};
use crate::store::loop_object::Symbol;
use crate::surfaces::loop_board::{
    Against, Board, Made, NONE_SAVED, Placed, SAVED_AS_TEXT, lay_out,
};
use crate::surfaces::loop_grid::{PANEL_NONE, PANEL_NOT_ON_BOARD};
use crate::surfaces::loop_page::VERSION_1_MARK;
use crate::verbs_tests::{Operated, operated};

/// The rig, ada holding admin and operator on karl, bea operator alone.
async fn rigged() -> Option<Operated> {
    let o = operated(&["show"]).await?;
    let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    Some(o)
}

/// The Loop page, read as `session`, with `query` after its address.
async fn grid(o: &Operated, session: &str, query: &str) -> String {
    let uri = format!(
        "/agents/{}/loop{}",
        o.karl,
        if query.is_empty() {
            "?board=open"
        } else {
            query
        }
    );
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    decoded(&page)
}

/// The heads named, assembled and saved as bea.
async fn assembled(o: &Operated, order: &str) {
    let order: String = order
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'0'..=b'9' | b'_' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/loop/assemble", o.karl),
        Some(format!("version=0&order={order}")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
}

/// The text inside the page's `<main>`, the masthead's own forms left out.
fn main_of(page: &str) -> &str {
    let from = page.find("<main").expect("a main");
    let to = page.rfind("</main>").expect("its end");
    &page[from..to]
}

/// **The board draws every object of the head's assembly in calling
/// order**, numbered, and after them each object the assembly does not
/// name, unnumbered and said not assembled (act J3, child 3): each a link
/// that selects it, the objects table in the same order, and the loop
/// file's chip naming the head's digest.
///
/// Perturbations: lay the objects out in name order rather than the
/// assembly's, and the board's order is not the calling order; leave the
/// heads out of the board, and the saved object is not drawn.
#[tokio::test]
async fn the_board_draws_the_heads_assembly_in_calling_order() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let room = object(&s, &o.bea, &karl, "check_room", "fullness", true).await;
    let put = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    let late = object(&s, &o.bea, &karl, "a_note", "shape", true).await;
    let left_out = object(&s, &o.bea, &karl, "left_out", "shape", true).await;
    assembled(&o, "check_room\nput_turn\na_note").await;
    let head = s.loop_head(&karl).await.unwrap().expect("saved");

    let page = grid(&o, &o.bea_session, "").await;
    crate::surfaces::assert_framed(&page);
    assert!(page.contains("<main class=\"workspace full\">"), "{page}");
    assert!(page.contains("<div class=\"loop-grid\">"), "{page}");
    let drawn: Vec<usize> = [
        ("1", &room),
        ("2", &put),
        ("3", &late),
    ]
    .iter()
    .map(|(n, ob)| {
        let mark = format!(
            "<a class=\"object\" href=\"/agents/{}/loop?board=open&object={}#board\" aria-label=\"object {n}, {}, process, from gate to decoder\"",
            o.karl, ob.object_id, ob.name
        );
        page.find(&mark)
            .unwrap_or_else(|| panic!("{mark} in {page}"))
    })
    .collect();
    assert!(
        drawn.windows(2).all(|w| w[0] < w[1]),
        "calling order: {drawn:?}"
    );
    let loose = format!(
        "<a class=\"object\" href=\"/agents/{}/loop?board=open&object={}#board\" aria-label=\"saved object left_out, process, from gate to decoder, not assembled\"",
        o.karl, left_out.object_id
    );
    let at = page
        .find(&loose)
        .unwrap_or_else(|| panic!("{loose} in {page}"));
    assert!(drawn[2] < at, "after the assembly's objects");
    for (n, ob) in [(1, &room), (2, &put), (3, &late)] {
        assert!(page.contains(&format!("{n}. gate to decoder")), "{page}");
        assert!(
            page.contains(&format!("sha256 {}", &ob.sha256[..12])),
            "{page}"
        );
    }
    let table: Vec<usize> = [
        "check_room</a><span class=\"note read\">process, drawn and coded</span>",
        "put_turn</a><span class=\"note read\">process, drawn and coded</span>",
        "a_note</a><span class=\"note read\">process, drawn and coded</span>",
        "left_out</a><span class=\"note read\">process, not assembled, drawn and coded</span>",
    ]
    .iter()
    .map(|row| {
        page.find(&format!("\">{row}"))
            .unwrap_or_else(|| panic!("{row} in the table: {page}"))
    })
    .collect();
    assert!(table.windows(2).all(|w| w[0] < w[1]), "{table:?}");
    assert!(
        page.contains(&format!("loop file sha256 {}", &head.sha256[..12])),
        "{page}"
    );
    assert!(!page.contains("class=\"loop-frame\""), "{page}");
    assert!(page.contains(PANEL_NONE), "{page}");
}

#[derive(Template)]
#[template(path = "loop_board.html")]
struct BoardAlone {
    board: Board,
    board_aria: String,
    place_href: Option<String>,
    wires_href: String,
    remove_href: String,
    undo_href: String,
    page_href: String,
    parts: crate::surfaces::loop_parts::PartLinks,
    tee_wired: bool,
}

/// **An object with no passed test is drawn untested**: its link's class
/// dashes its legs and the words `test not passed` stand under it; a
/// passed object carries neither. An assembled object always has a pass
/// (migration `0048`), so the board's drawing is rendered alone here.
///
/// Perturbation: draw every object as passed, and the untested object
/// carries no mark.
#[test]
fn an_untested_object_is_drawn_untested() {
    let sha = "4be1c09d5e2a00112233445566778899aabbccddeeff00112233445566778899";
    let placed = |id, name, passed| Placed {
        object_id: id,
        name,
        symbol: Symbol::Decision,
        from: "decoder",
        to: "state",
        sha256: sha,
        passed,
        assembled: true,
        against: Against::Coded,
    };
    let objects = [
        placed("ob-0000000000000001", "fullness", false),
        placed("ob-0000000000000002", "recall", true),
    ];
    let board = lay_out(&objects, &[], &[], Made::Assembled, "a model", None, "/p");
    let drawn = BoardAlone {
        board,
        board_aria: "a board".into(),
        place_href: None,
        wires_href: "/p/wires".into(),
        remove_href: "/p/remove".into(),
        undo_href: "/p/undo".into(),
        page_href: "/p".into(),
        parts: crate::surfaces::loop_parts::PartLinks::of("/p", None),
        tee_wired: false,
    }
    .render()
    .unwrap();
    assert!(
        drawn.contains("<a class=\"object untested\" href=\"/p?object=ob-0000000000000001#board\""),
        "{drawn}"
    );
    assert_eq!(
        drawn.matches(">test not passed</text>").count(),
        1,
        "{drawn}"
    );
    assert!(
        drawn.contains("<a class=\"object\" href=\"/p?object=ob-0000000000000002#board\""),
        "{drawn}"
    );
}

/// **No object is drawn as a line its card does not declare** (the review
/// of 2026-12-03; the board as the harness): an object from the gate to
/// the decoder, or back, is a line between them with its arrow; one whose
/// end names a piece the board does not draw, the harness, is its symbol
/// and its ends in words, with no line and no arrow, and its link's area
/// is its symbol's width.
///
/// Perturbation: draw every object's legs, and the object to the harness
/// carries an arrow.
#[test]
fn no_object_is_drawn_as_a_line_its_card_does_not_declare() {
    let sha = "4be1c09d5e2a00112233445566778899aabbccddeeff00112233445566778899";
    let placed = |id, name, from, to| Placed {
        object_id: id,
        name,
        symbol: Symbol::Process,
        from,
        to,
        sha256: sha,
        passed: true,
        assembled: true,
        against: Against::Coded,
    };
    let objects = [
        placed("ob-0000000000000001", "put_turn", "gate", "decoder"),
        placed("ob-0000000000000002", "keep_note", "decoder", "harness"),
        placed("ob-0000000000000003", "reply", "decoder", "gate"),
    ];
    let board = lay_out(&objects, &[], &[], Made::Assembled, "a model", None, "/p");
    assert_eq!(
        board.objects.iter().map(|o| o.spans).collect::<Vec<_>>(),
        [true, false, true]
    );
    let drawn = BoardAlone {
        board,
        board_aria: "a board".into(),
        place_href: None,
        wires_href: "/p/wires".into(),
        remove_href: "/p/remove".into(),
        undo_href: "/p/undo".into(),
        page_href: "/p".into(),
        parts: crate::surfaces::loop_parts::PartLinks::of("/p", None),
        tee_wired: false,
    }
    .render()
    .unwrap();
    let link = |id: &str| {
        let at = drawn
            .find(&format!("href=\"/p?object={id}#board\""))
            .unwrap_or_else(|| panic!("{id}: {drawn}"));
        let rest = &drawn[at..];
        rest[..rest.find("</a>").unwrap()].to_owned()
    };
    for id in ["ob-0000000000000001", "ob-0000000000000003"] {
        assert_eq!(link(id).matches("class=\"leg\"").count(), 2, "{id}");
        assert!(link(id).contains("marker-end="), "{id}");
    }
    let note = link("ob-0000000000000002");
    assert!(!note.contains("class=\"leg\""), "{note}");
    assert!(!note.contains("marker-end="), "{note}");
    assert!(note.contains("from decoder to harness"), "{note}");
}

/// **A head saved as text draws the fixed pieces and its line** (the
/// board as the harness), and no assembled object; a saved object is drawn below the line,
/// unnumbered and said not assembled (act J3, child 3); with no loop saved
/// and a step standing, the empty board's words are gone and Build says no
/// loop is saved.
///
/// Perturbation: draw no line where the head was saved as text, and the
/// board says nothing of why it holds no object.
#[tokio::test]
async fn a_text_head_draws_its_line() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let _ = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;

    // **A step stands, so the empty board's words are gone** (the
    // Planner's headless drive of 2026-12-08): the saved object's step is
    // the loop begun. Build still says no loop is saved.
    let page = grid(&o, &o.bea_session, "").await;
    for line in NONE_SAVED {
        let drawn = format!(">{line}</text>");
        assert!(!page.contains(&drawn), "{drawn}: {page}");
    }
    assert!(page.contains("no loop saved"), "{page}");

    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/loop?board=open", o.karl),
        Some("version=0&text=def+on_turn%28board%2C+text%29%3A%0A++++return%0A".into()),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let page = grid(&o, &o.bea_session, "").await;
    for mark in [
        ">gate</text>",
        ">SPU</text>",
        ">decoder: no model reported</text>",
        ">STE100: not callable yet</text>",
        ">state</text>",
        ">a member</text>",
        ">tee</text>",
        "class=\"tee\"",
    ] {
        assert!(page.contains(mark), "{mark}: {page}");
    }
    // **The board stands for the harness** (the board as the harness): its
    // drawing holds no band, frame, seam or prompt line, and no link to the
    // harness or an old connector. Perturbation: draw the frame again, and
    // it fails.
    let drawing = page
        .split("<svg class=\"flow\" viewBox=\"")
        .find(|d| d.contains("role=\"img\""))
        .and_then(|d| d.split("</svg>").next())
        .unwrap_or_else(|| panic!("no drawing: {page}"));
    for gone in [
        "class=\"loop-frame\"",
        ">the loop</text>",
        "harness-band",
        "class=\"seam\"",
        "class=\"harness prompt\"",
        ">harness</text>",
        "part=harness",
        "part=residency",
        "part=classify",
        "keeps: ",
    ] {
        assert!(!drawing.contains(gone), "{gone}: {drawing}");
    }
    // **The trace's line and its pieces are gone** (child 8 of the board as
    // the agent's business process, faithful to WeaverAgent's main at
    // 28631568): the tee stands in its place, and every event going on the
    // trace is the harness's card's line. Perturbation: put the trace's
    // line or its "teed in" piece back, and it fails.
    for gone in [
        "trace: every event, in order",
        "data-end=\"trace\"",
        "class=\"trace\"",
        "harness teed",
        "teed in",
        "kind-external",
        "part=trace",
    ] {
        assert!(!page.contains(gone), "{gone}: {page}");
    }
    // **Each colour beside its word** (the look of 2026-12-07; Pieces, the
    // board as the harness, child 5): Pieces names each kind of wire it
    // draws with, beside the piece it joins drawn in that piece's colour,
    // and holds no legend of the fixed pieces; the head carries both
    // connectors as status marks, each its name and its word.
    // Perturbation: drop the head's connector marks, or a kind of wire's
    // words, and it fails.
    for word in [
        "</svg>a flow</div>",
        "</svg>a call</div>",
        "</svg>a write</div>",
        "</svg>a read</div>",
        "</svg>what the tee keeps</div>",
    ] {
        assert!(page.contains(word), "{word}: {page}");
    }
    assert!(page.contains("class=\"loop-piece kind-service\""), "{page}");
    assert!(page.contains("class=\"loop-piece kind-data\""), "{page}");
    assert!(!page.contains("class=\"loop-piece kind-route\""), "{page}");
    let head = page
        .split("<header class=\"loop-head\">")
        .nth(1)
        .and_then(|h| h.split("</header>").next())
        .unwrap_or_else(|| panic!("no head: {page}"));
    for connector in ["admin-con", "gate-con"] {
        let mark = head
            .split("<span class=\"status ")
            .skip(1)
            .find(|m| m.contains(&format!(">{connector} ")))
            .unwrap_or_else(|| panic!("no {connector} mark in the head: {head}"));
        let (hue, word) = (
            mark.split('"').next().unwrap_or(""),
            mark.split(&format!(">{connector} "))
                .nth(1)
                .and_then(|w| w.split('<').next())
                .unwrap_or(""),
        );
        assert!(
            matches!(
                (hue, word),
                ("ok", "connected") | ("ok", "not enrolled") | ("hold", "not connected")
            ),
            "{connector}: {hue} {word}: {head}"
        );
    }
    for line in SAVED_AS_TEXT {
        let drawn = format!(">{line}</text>");
        assert!(page.contains(&drawn), "{drawn}: {page}");
    }
    assert_eq!(page.matches("<a class=\"object").count(), 1, "{page}");
    assert!(
        page.contains(
            "aria-label=\"saved object put_turn, process, from gate to decoder, not assembled\""
        ),
        "{page}"
    );
    assert!(!page.contains("aria-label=\"object 1"), "{page}");
}

/// **The query member `object` selects that object and shows its
/// panel**: its legs, its hash, its test and its Python in `pre.raw`, the
/// object drawn selected; an identity on no object of the board selects
/// nothing and says so.
///
/// Perturbation: ignore the query, and no panel is shown.
#[tokio::test]
async fn the_selection_by_query_member_shows_its_panel() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let _ = object(&s, &o.bea, &karl, "check_room", "fullness", true).await;
    let put = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    assembled(&o, "check_room\nput_turn").await;

    let page = grid(&o, &o.bea_session, &format!("?object={}", put.object_id)).await;
    assert!(
        page.contains(&format!(
            "<a class=\"object selected\" href=\"/agents/{}/loop?board=open&object={}#board\"",
            o.karl, put.object_id
        )),
        "{page}"
    );
    assert!(
        page.contains("marker-end=\"url(#arrow-selected)\""),
        "{page}"
    );
    let panel = &page[page.find("id=\"panel\"").expect("the panel")..];
    for mark in [
        "<summary>put_turn <span class=\"pill\">process</span>".to_owned(),
        format!("1, {}", put.object_id),
        "gate to decoder".to_owned(),
        "<th>leg 1</th><td class=\"mono\">always | ask | decode | decode | none</td>".to_owned(),
        "<th>leg 2</th><td class=\"mono\">always | ask | end | end | none</td>".to_owned(),
        format!("sha256 {}", put.sha256),
        "Passed under Python 3.15".to_owned(),
        format!("<pre class=\"raw\">{}</pre>", put.python),
    ] {
        assert!(panel.contains(&mark), "{mark}: {panel}");
    }
    assert!(!page.contains(PANEL_NONE), "{page}");

    let page = grid(&o, &o.bea_session, "?object=ob-ffffffffffffffff").await;
    assert!(page.contains(PANEL_NOT_ON_BOARD), "{page}");
    assert!(!page.contains("object selected"), "{page}");
}

/// **A head assembled under version 1 of the loop contract marks its
/// version 1 object in the panel** (the Planner's answer of 2026-12-04),
/// with the objects pane's own words: a head saved before version 2 still
/// draws the objects it was assembled from, and an object whose card names
/// `turn` carries the mark where it is selected; a version 2 object of the
/// same head carries none. No save of today's assembles a version 1 object,
/// so the head is saved by the store's own save, past the assembler.
///
/// Perturbation: draw no mark in the panel, and the version 1 object's
/// panel says nothing of the version.
#[tokio::test]
async fn a_version_1_object_on_the_board_carries_the_mark_in_its_panel() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let room = object(&s, &o.bea, &karl, "check_room", "fullness", true).await;
    let put = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    let old = object_for_version_1(&s, &o.bea, &karl, "put_old").await;
    // The file stands in for one version 1's assembler wrote; the record
    // names the objects that head was assembled from.
    let file = crate::store::loop_assembly::assemble(&[room.clone(), put]).unwrap();
    let ids = vec![room.object_id.clone(), old.object_id.clone()];
    let (_, saved) = save_file(&s, &o.bea, &karl, 0, &file, &ids).await;
    assert!(saved.is_ok(), "{saved:?}");

    let page = grid(&o, &o.bea_session, &format!("?object={}", old.object_id)).await;
    let panel = &page[page.find("id=\"panel\"").expect("the panel")..];
    assert!(
        panel.contains("<th>leg 1</th><td class=\"mono\">always | put | turn | turn | none</td>"),
        "{panel}"
    );
    assert_eq!(decoded(panel).matches(VERSION_1_MARK).count(), 1, "{panel}");

    let page = grid(&o, &o.bea_session, &format!("?object={}", room.object_id)).await;
    let panel = &page[page.find("id=\"panel\"").expect("the panel")..];
    assert!(panel.contains("<summary>check_room "), "{panel}");
    assert!(!decoded(panel).contains(VERSION_1_MARK), "{panel}");
}

/// **The page holds no form and no script that saves**: inside its main,
/// Build's Apply, today's Install of the saved head, and Reload, today's
/// reload route, are the forms, with the columns' six (each side column's
/// open and fold, which keep a layout in the browser's cookie), with no
/// htmx write, where Claude Code's switch is off, and where it is on the
/// strip's five asks stand beside them and nothing else, and on Talk to the
/// agent's tab with gate-con connected the turn's composer and nothing
/// else; the page's scripts are the site's htmx, the board's module and
/// the columns' module, none inline; today's panes are one plain
/// link away, where the wire file stands; and Run end to end is drawn
/// disabled with its reason.
///
/// The name box over the board and the plain form in Pieces, shown only
/// where no script runs (#384, round 2), stand beside them in each view for
/// a person holding operator: each saves a drawn card, never the loop. With
/// an object on the board (act J3, child 3), Assemble is the one form that
/// writes the loop, and with the switch on and the object selected its
/// Test and the drafts' save, which write an object, stand beside it; no
/// form posts the loop's text or a draft as the loop.
///
/// Perturbation: draw today's save form on the grid, and the page holds a
/// form that saves the loop's text.
#[tokio::test]
async fn the_loop_page_writes_the_loop_by_assemble_alone() {
    let Some(o) = rigged().await else {
        return;
    };
    let page = grid(&o, &o.ada_session, "").await;
    let main = main_of(&page);
    let actions = members(main, "<form ", "action=\"");
    // **The plain form in Pieces and the name box over the board** (#384,
    // round 2) stand beside Apply and Reload for a person holding operator:
    // each saves a drawn card, never the loop.
    let sketches = format!("/agents/{}/loop/sketches", o.karl);
    let install = format!("/agents/{}/loop/install", o.karl);
    // **Undo my last act** (the board as the business process, child 3)
    // writes the operator's own drawing, never the loop.
    let undo = format!("/agents/{}/loop/undo", o.karl);
    // **The columns' four forms** (child 3): each side column's open, on
    // its rail, and its fold, at its head; they keep a layout in the
    // browser's cookie and write nothing of the agent's.
    let columns = "/loop/columns";
    assert_eq!(
        actions,
        [
            columns,
            columns,
            sketches.as_str(),
            install.as_str(),
            format!("/agents/{}/loop/reload", o.karl).as_str(),
            sketches.as_str(),
            columns,
            columns,
            undo.as_str()
        ],
        "{main}"
    );
    for write in ["hx-post", "hx-put", "hx-patch", "hx-delete"] {
        assert!(!main.contains(write), "{write}: {main}");
    }
    let scripts: Vec<&str> = page
        .split("<script ")
        .skip(1)
        .map(|s| s.split('>').next().unwrap_or(""))
        .collect();
    assert_eq!(
        scripts,
        [
            "type=\"module\" src=\"/assets/surfaces/board.js\"",
            "type=\"module\" src=\"/assets/surfaces/columns.js\"",
            "src=\"/assets/surfaces/htmx.min.js\""
        ],
        "{page}"
    );
    assert_eq!(page.matches("</script>").count(), 3, "{page}");
    assert!(!page.contains("<script>"), "{page}");
    assert!(
        main.contains(
            "<button type=\"button\" disabled aria-describedby=\"run-why\">Run end to end</button>"
        ),
        "{main}"
    );
    assert!(
        main.contains(crate::surfaces::loop_grid::RUN_NOT_YET),
        "{main}"
    );
    let panes = format!("/agents/{}/loop/panes", o.karl);
    assert!(
        main.contains(&format!("<a href=\"{panes}\" id=\"panes-link\">")),
        "{main}"
    );
    let (status, _, today) = send_as(&o.rig.app, "GET", &panes, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(today.contains("id=\"wire-file\""), "{today}");
    // bea holds no admin grant: no deployment record, its reason instead.
    let page = grid(&o, &o.bea_session, "").await;
    assert!(
        page.contains(crate::surfaces::loop_grid::RECORD_NOT_ADMIN),
        "{page}"
    );

    // **With the switch on**, the column's composer stands beside Apply
    // and Reload (act J4, child 5c): every other form, and every htmx
    // post, is the composer's turn, which writes no loop.
    let fake = crate::claude_code_tests::Fake::start(|_| String::new()).await;
    let app = o.rig.with_claude_code(crate::claude::client::Client::new(
        fake.socket.clone(),
        fake.socket.clone(),
    ));
    let (_, _, page) = send_as(
        &app,
        "GET",
        &format!("/agents/{}/loop?board=open", o.karl),
        None,
        &o.ada_session,
    )
    .await;
    let main = main_of(&page);
    let reload = format!("/agents/{}/loop/reload", o.karl);
    // The column's turn, and the read of Claude Code's memory of the agent
    // (Spec 2.16), which writes nothing.
    let asks = [
        format!("/agents/{}/claude/turn", o.karl),
        format!("/admin/claude-code/memory/{}", o.karl),
    ];
    let actions = members(main, "<form ", "action=\"");
    assert_eq!(actions.len(), 11, "{main}");
    for action in actions {
        assert!(
            action == columns
                || action == install
                || action == reload
                || action == sketches
                || action == undo
                || asks.iter().any(|a| a == action),
            "{action}: {main}"
        );
    }
    for posted in members(main, "<form ", "hx-post=\"") {
        assert!(
            posted.is_empty() || asks.iter().any(|a| a == posted),
            "{posted}"
        );
    }
    for write in ["hx-put", "hx-patch", "hx-delete"] {
        assert!(!main.contains(write), "{write}: {main}");
    }
    assert!(fake.seen().is_empty(), "a page's load asks nothing");

    // **With an object on the board, selected** (act J3, child 3).
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let put = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    let (_, _, page) = send_as(
        &app,
        "GET",
        &format!("/agents/{}/loop?object={}", o.karl, put.object_id),
        None,
        &o.ada_session,
    )
    .await;
    let main = main_of(&page);
    let assemble = format!("/agents/{}/loop/assemble", o.karl);
    let objects = format!("/agents/{}/loop/objects", o.karl);
    let test = format!("/agents/{}/loop/objects/{}/test", o.karl, put.object_id);
    // **The selected step's drawing** (child 3): a wire from it, a wire
    // from turn in to it, its removal and the undo, which write the
    // operator's drawing and never the loop.
    let wires = format!("/agents/{}/loop/wires", o.karl);
    let remove = format!("/agents/{}/loop/remove", o.karl);
    let actions = members(main, "<form ", "action=\"");
    assert_eq!(
        actions.len(),
        19,
        "six columns' forms (Details' fold and open with an object selected), the plain form in Pieces, Assemble, Apply, Reload, the name box, the composer, the memory's read, Test, the save, two wires, the removal, the undo: {main}"
    );
    for action in &actions {
        assert!(
            *action == columns
                || *action == install
                || *action == reload
                || *action == assemble
                || *action == objects
                || *action == test
                || *action == wires
                || *action == remove
                || *action == undo
                || *action == sketches
                || asks.iter().any(|a| a == action),
            "{action}: {main}"
        );
    }
    for whole in ["loop", "loop/draft"] {
        let text = format!("/agents/{}/{whole}", o.karl);
        assert!(!actions.contains(&text.as_str()), "{text}: {main}");
    }
    // Its htmx posts too (the review of 2026-12-04): a form may keep an
    // allowed `action` while its `hx-post` names another route.
    for posted in members(main, "<form ", "hx-post=\"") {
        assert!(
            posted.is_empty()
                || posted == assemble
                || posted == objects
                || posted == test
                || asks.iter().any(|a| a == posted),
            "{posted}: {main}"
        );
    }
    for write in ["hx-put", "hx-patch", "hx-delete"] {
        assert!(!main.contains(write), "{write}: {main}");
    }
    assert!(fake.seen().is_empty(), "a page's load asks nothing");

    // **On Talk to the agent's tab**, with gate-con connected, the turn's
    // composer stands beside Build's three (act J4, child 2): a turn,
    // which writes no loop, and nothing else but Assemble, the object put
    // above standing on the board, Apply, Reload, the plain form in Pieces
    // and the name box.
    let mut gate = crate::verbs_tests::dial_gate(&o).await;
    let page = grid(&o, &o.ada_session, "?strip=talk").await;
    let main = main_of(&page);
    let turn = format!("/agents/{}/turn", o.karl);
    assert_eq!(
        members(main, "<form ", "action=\""),
        [
            columns,
            columns,
            sketches.as_str(),
            assemble.as_str(),
            install.as_str(),
            reload.as_str(),
            sketches.as_str(),
            turn.as_str(),
            columns,
            columns,
            undo.as_str()
        ],
        "{main}"
    );
    for posted in members(main, "<form ", "hx-post=\"") {
        assert!(posted.is_empty() || posted == turn, "{posted}");
    }
    while let Some(frame) = gate.recv().await {
        assert!(
            !matches!(frame, crate::link::frames::ToClient::Turn { .. }),
            "a page's load places no turn"
        );
    }
}

/// Each `<form` tag's member `name`, or empty where it has none.
fn members<'p>(page: &'p str, tag: &str, name: &str) -> Vec<&'p str> {
    page.split(tag)
        .skip(1)
        .map(|f| {
            let f = f.split('>').next().unwrap_or("");
            f.split(name)
                .nth(1)
                .and_then(|a| a.split('"').next())
                .unwrap_or("")
        })
        .collect()
}

/// **The board's module pans, zooms and selects, and its writes are the
/// move and the drawing's three** (act J3, child 2; the editor, child 4 of
/// the board as the business process): it is served as a script under
/// `script-src 'self'`; its one read is a GET of a page, sent with no
/// method, body or form; its writes are three `htmx.ajax` posts: the move,
/// posting the name and place to the address the drawing names for an
/// operator alone, clamped to the board, then the board redrawn from a
/// read; the drawing's guarded write, which posts to the wire's, the
/// removal's or the undo's address the drawing names and no other, then
/// reads the selection and redraws; and the name box's (#384, round 2),
/// which posts the box's form as its fields stand to the route that form
/// names and no other; nothing in it stores, submits or opens another
/// channel; it moves the drawing's viewBox; a selection a
/// later click has passed changes nothing, a selection takes the panel
/// with its Contract card, and a click with a modifier, another button
/// or already taken keeps the browser's own way; and every hook it reads
/// stands on the page: the view, the bar's three buttons, the zoom's
/// readout, the selection, the objects table, and for an operator the
/// move's address, the pieces to draw, the drawing's status line and the
/// name box.
///
/// Perturbations: send the selection as a POST, and the module writes
/// three times; let the drawing's write send to any address, and its guard
/// is missing; send a move where the drawing names no address, and the guard is
/// missing; drop any guard of the review of 2026-12-04 (the pinch over a
/// held object, the redraw a selection passed, the move not kept, the
/// latest fill, the tab kept, the origin, the latest redraw, the move's own
/// errors, the redraw waiting for a drag, the moves sent in turn, the place
/// a second drag starts from), and its line is missing; let the name box
/// post anywhere but its form's route, and its guard is missing; read the
/// `from` form of an import alone, and the side-effect import of a module
/// that is not served passes (CodeRabbit on #407).
/// **A module's static imports' specifiers**, in the order they stand:
/// each `from "<spec>"` and each side-effect `import "<spec>"`.
fn imports_of(js: &str) -> Vec<String> {
    let mut found: Vec<(usize, String)> = ["from \"", "import \""]
        .iter()
        .flat_map(|opening| {
            js.match_indices(opening).map(move |(at, _)| {
                let rest = &js[at + opening.len()..];
                (at, rest[..rest.find('"').unwrap()].to_owned())
            })
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, spec)| spec).collect()
}

#[tokio::test]
async fn the_board_scripts_one_write_is_a_move() {
    let Some(o) = rigged().await else {
        return;
    };
    // **The script as the browser takes it**: the entry module and every
    // module it imports, each read from its own route with the entry
    // module's headers, so a count below spans all of them. A module
    // imported and not served, or served and not imported, fails here.
    let served = |path: String| {
        let app = o.rig.app.clone();
        let session = o.ada_session.clone();
        async move {
            let (status, headers, body) = send_as(&app, "GET", &path, None, &session).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(
                headers.get(axum::http::header::CONTENT_TYPE).unwrap(),
                "text/javascript; charset=utf-8",
                "{path}"
            );
            assert_eq!(
                headers
                    .get(axum::http::header::CONTENT_SECURITY_POLICY)
                    .unwrap(),
                "script-src 'self'",
                "{path}"
            );
            body
        }
    };
    // **Every static import, in both its forms** (CodeRabbit on #407): a
    // side-effect import, `import "./board/x.js";`, is requested by the
    // browser as surely as one with a `from` clause, so both are read, in
    // the order they stand; a dynamic `import(` is refused outright.
    let unserved = "import \"./board/setup.js\";\nimport { a } from \"./board/rules.js\";\n";
    assert_eq!(
        imports_of(unserved),
        ["./board/setup.js", "./board/rules.js"],
        "a side-effect import is read as an import"
    );
    let mut module = served("/assets/surfaces/board.js".to_owned()).await;
    assert!(!module.contains("import("), "no dynamic import: {module}");
    let imported: Vec<String> = imports_of(&module)
        .into_iter()
        .map(|spec| {
            let file = spec
                .strip_prefix("./board/")
                .unwrap_or_else(|| panic!("the entry imports {spec}, not a board module"));
            format!("/assets/surfaces/board/{file}")
        })
        .collect();
    let listed: Vec<String> = crate::surfaces::BOARD_MODULES
        .iter()
        .map(|(path, _)| (*path).to_owned())
        .collect();
    assert_eq!(
        imported, listed,
        "every module imported is served, in order"
    );
    for path in imported {
        let part = served(path.clone()).await;
        assert!(!part.contains("import("), "no dynamic import: {path}");
        // A module's own imports name its siblings, each served.
        for spec in imports_of(&part) {
            let file = spec
                .strip_prefix("./")
                .unwrap_or_else(|| panic!("{path} imports {spec}, not a sibling"));
            let sibling = format!("/assets/surfaces/board/{file}");
            assert!(
                listed.contains(&sibling),
                "{path} imports {sibling}, which is not served"
            );
        }
        module.push_str(&part);
    }
    assert_eq!(module.matches("fetch(").count(), 1, "{module}");
    assert!(
        module.contains("fetch(href, { credentials: \"same-origin\" })"),
        "{module}"
    );
    assert_eq!(module.matches("POST").count(), 3, "{module}");
    assert!(
        module.contains("await window.htmx.ajax(\"POST\", href, { values, swap: \"none\" });"),
        "{module}"
    );
    assert!(
        module.contains("if (!href || !WRITES.includes(href)) return;"),
        "the drawing's write sends to its three addresses alone: {module}"
    );
    // **A landed selection moves the column forms' way back with the
    // address** (#339's review, 2026-12-05), so a fold keeps the selection.
    let landed = &module[module
        .find("history.replaceState(null, \"\", href);")
        .expect("the address")..];
    let landed = &landed[..landed.find("landed += 1;").expect("the count")];
    assert!(
        landed.contains(
            "document.querySelectorAll('form[action=\"/loop/columns\"] input[name=\"back\"]')"
        ) && landed.contains("input.value = back;"),
        "{landed}"
    );
    assert!(
        module.contains(
            "const values = fixture ? { fixture: name, x, y } : { name, x, y };\n      await window.htmx.ajax(\"POST\", placeHref, { values, swap: \"none\" });"
        ),
        "{module}"
    );
    // **The name box's write** (#384, round 2): its form's fields as they
    // stand, to the route its form names alone.
    assert!(
        module.contains(
            "      if (sketchesHref && sketchesHref === nameForm.getAttribute(\"action\")) {\n        await window.htmx.ajax(\"POST\", sketchesHref, { values, swap: \"none\" });"
        ),
        "{module}"
    );
    assert!(
        module.contains(
            "for (const input of nameForm.querySelectorAll(\"input[name]\")) values[input.name] = input.value;"
        ),
        "{module}"
    );
    assert_eq!(
        module.matches("htmx").count(),
        12,
        "the four comments, the note, the two error events, the name box's \
         answer heard and dropped and the three calls: {module}"
    );
    for write in [
        "method",
        "body:",
        "PUT",
        "PATCH",
        "DELETE",
        "XMLHttpRequest",
        "sendBeacon",
        "FormData",
        "submit",
        "localStorage",
        "sessionStorage",
        "indexedDB",
        "cookie",
        "hx-",
        "WebSocket",
        "EventSource",
    ] {
        assert!(!module.contains(write), "{write}: {module}");
    }
    assert!(module.contains("svg.setAttribute(\"viewBox\""), "{module}");

    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    assembled(&o, "put_turn").await;
    let page = grid(&o, &o.ada_session, "").await;
    let main = main_of(&page);
    for hook in [
        "<div class=\"board-view\" tabindex=\"0\"",
        "data-zoom=\"out\"",
        "data-zoom=\"in\"",
        "data-zoom=\"fit\"",
        "<span class=\"zoom\">",
        "id=\"picked\"",
        "id=\"object-table\"",
        "<a class=\"object",
        "data-place=\"",
        "data-draw=\"process\"",
        "class=\"draw-said\"",
        "<form method=\"post\" action=\"",
        "class=\"name-box\" hidden",
        "<p class=\"name-said\" aria-live=\"polite\"></p>",
    ] {
        assert!(main.contains(hook), "{hook}: {main}");
    }
    // **The drawing's three writes' addresses** (child 4), each the route
    // its form in Contract posts to.
    for route in ["wires", "remove", "undo"] {
        let hook = format!("data-{route}=\"/agents/{}/loop/{route}\"", o.karl);
        assert!(main.contains(&hook), "{hook}: {main}");
    }
    // **Only the latest selection lands, and a modified click keeps the
    // browser's way** (the review of 2026-12-03): no runtime runs the
    // module here, so its guards are read as written. Perturbation: drop
    // either guard, and its line is missing.
    // The click's guard is read as one block, since the keys' handler
    // names some of the same modifiers.
    let click_guard = "    if (\n      event.defaultPrevented ||\n      event.button !== 0 ||\n      event.metaKey ||\n      event.ctrlKey ||\n      event.shiftKey ||\n      event.altKey\n    ) {\n      dragged = false;\n      return;\n    }\n    event.preventDefault();";
    for guard in [
        "const placeHref = svg.dataset.place;",
        "const node = placeHref && !drawing && event.target.closest(\"svg.flow a.object, svg.flow a[data-fixture]\");",
        "if (placeHref) {",
        "const bounded = (n) => Math.min(PLACE_MOST, Math.max(0, Math.round(n)));",
        "const PLACE_MOST = 8000;",
        "here.replaceWith(document.importNode(picked, true));",
        "for (const id of [\"tie\", \"strip-tabs\"]) {",
        "if (fresh && stale) stale.replaceWith(document.importNode(fresh, true));",
        "    } finally {\n      redraw();\n    }",
        "const ticket = ++latest;",
        "if (ticket !== latest) return;",
        "if (ticket === latest) window.location.assign(href);",
        click_guard,
        // **The review of 2026-12-04**: a second touch while an object is
        // held makes a pinch, the object back and no move sent; a redraw a
        // selection passed reads again; a move not kept is said; Escape
        // lets go of a piece in hand; a redraw takes the drawing's origin.
        "if (moving && event.pointerId !== moving.id) {",
        "held.set(id, { x: now.x, y: now.y, from: { x: now.x, y: now.y } });",
        "landed += 1;",
        "if (seen !== landed) {",
        "const NOT_KEPT = [\"htmx:responseError\", \"htmx:sendError\"];",
        "if (!kept) say(",
        "if (event.key === \"Escape\" && drawing) {",
        "home.x = size.x;",
        "home.y = size.y;",
        // Its second pass: only the latest redraw lands, and only the
        // move's own request's errors say it was not kept.
        "if (mine !== drawn) return;",
        "if (mine === drawn) window.location.reload();",
        "if (event.target !== document.body || !info || info.requestPath !== placeHref) return;",
        // The redraw's wait (`board/reading.js`), and what it waits for
        // (`board.js`).
        "      if (busy()) {\n        hold();\n        return;\n      }",
        "busy: () => moving || wiring || pending(),",
        "    hold: () => {\n      waiting = true;\n    },",
        "if (again) redraw();",
        // Its third pass: moves are sent one at a time, each after the
        // last has settled, so no move is dropped from the queue and each
        // one's errors are its own.
        "const turn = moves.then(() => send(name, x, y, fixture));",
        "moves = turn.catch(() => {});",
        // Its fourth pass: a moved object stands where it was sent, so a
        // second drag before the redraw starts from the place shown.
        "at: { x: Number(node.dataset.x) + base.x, y: Number(node.dataset.y) + base.y },",
        "node.dataset.dx = String(sent.x - Number(node.dataset.x));",
        "node.dataset.dy = String(sent.y - Number(node.dataset.y));",
    ] {
        assert!(module.contains(guard), "{guard}: {module}");
    }
    // The click's guard ends with the link's cancel, so it stands before it.
    assert_eq!(
        crate::store::loop_place::PLACE_MOST,
        8000,
        "the script's bound is the store's"
    );
    for read in [
        "\".board-view\"",
        "\".board-bar .zoom\"",
        "\".board-bar button[data-zoom]\"",
        "getElementById(\"picked\")",
        "#object-table a[href]",
        "svg.flow a.object",
        "\".board-bar .draw-said\"",
        "\"#pieces [data-draw]\"",
        "\".board form.name-box\"",
        "'input[name=\"name\"]'",
        "\".name-said\"",
        "svg.flow [data-end]",
        "\".board-view svg.flow\"",
    ] {
        assert!(module.contains(read), "{read}: {module}");
    }
}

/// **Each fixed piece and port is selected by its query member** (Todd's
/// walk of 2026-12-04, "when I click on the gate icon nothing is selected";
/// the board as the harness, 2026-12-08): the gate, the SPU, its decoder's
/// and STE100's ports, the tee and state are each a plain link carrying
/// `part`, and the panel then holds that piece's facts, each beside where
/// it is read from. A part named otherwise selects nothing, the harness and
/// the old connectors among them; a part wins over an object in the same
/// query; the strip's tabs keep the part.
///
/// Perturbations: ignore the query's `part`, and no part's panel is shown;
/// keep the nine words of the board before, and `part=harness` selects the
/// harness; (child 4 of the board as the harness, 2026-12-08) put a piece's
/// facts back in a box of their own beside its Contract card, and the column
/// holds a second box.
#[tokio::test]
async fn the_staged_parts_are_selected_by_their_query_member() {
    use crate::surfaces::loop_parts::{
        GATE_CROSSES, NO_DECLARATION, RECORD_FROM, RUNNER_UNKNOWN, TEE_IS, TEE_RULED_DEFAULT,
        TEE_UNKNOWN, TEE_WHOLE, part_said,
    };
    let Some(o) = rigged().await else {
        return;
    };
    let page = grid(&o, &o.bea_session, "").await;
    // **Each fixed piece and port a link** (the board as the harness): a
    // fixed piece carries its word to move it, a port moves with the SPU;
    // the decoder's port is an end, a dashed port none.
    for part in crate::surfaces::loop_parts::SELECTABLE {
        let fixture = crate::store::loop_place::FIXTURES.contains(&part);
        let link = format!(
            "<a class=\"staged\" href=\"/agents/{}/loop?board=open&part={part}#board\" aria-label=\"{}, of the platform: select it for its contract and its facts\"{}",
            o.karl,
            part_said(part),
            if fixture {
                format!(" data-fixture=\"{part}\" data-x=\"")
            } else {
                // A port's link marks the SPU it moves with (CodeRabbit on
                // #384).
                " data-with=\"spu\"><g".to_owned()
            }
        );
        if part == "adapter" {
            assert!(!page.contains(&link), "no adapter is declared: {page}");
            continue;
        }
        assert!(page.contains(&link), "{link}: {page}");
        assert_eq!(
            page.contains(&format!("<g data-end=\"{part}\">")),
            part != "ste100",
            "{part}: {page}"
        );
    }
    // **One Contract card holds a piece's contracts and then its facts**
    // (the operator's walk 3 of 2026-12-08), and no other box stands for
    // the piece.
    let panel_of = |page: &str| -> String {
        let at = page.find("id=\"loop-contract\"").expect("Contract");
        let column = &page[at..at + page[at..].find("</aside>").unwrap()];
        assert!(!column.contains("id=\"panel\""), "one card alone: {column}");
        assert_eq!(column.matches("id=\"contract\"").count(), 1, "{column}");
        let card = column[column.find("id=\"contract\"").unwrap()..]
            .split("</details>")
            .next()
            .unwrap()
            .to_owned();
        let facts = card.find("id=\"part-facts\"").expect("its facts");
        assert!(
            card.find("<dl class=\"facts\">").expect("its contracts") < facts,
            "its contracts, then its facts: {card}"
        );
        card
    };

    let page = grid(&o, &o.bea_session, "?part=gate").await;
    assert!(
        page.contains(&format!(
            "<a class=\"staged selected\" href=\"/agents/{}/loop?board=open&part=gate#board\" aria-label=\"the gate, of the platform, selected\" data-fixture=\"gate\"",
            o.karl
        )),
        "{page}"
    );
    let panel = panel_of(&page);
    for mark in [
        "<summary>Contract <span class=\"pill\">the gate</span> <span class=\"pill\">fixture of the platform</span>",
        GATE_CROSSES,
        "<dt>its door</dt>",
    ] {
        assert!(panel.contains(mark), "{mark}: {panel}");
    }
    assert!(
        !panel.contains(RUNNER_UNKNOWN),
        "the runner is the harness's: {panel}"
    );
    // **The harness is no part of the board now** (the board as the
    // harness): `part=harness` selects nothing; its facts stand with
    // nothing selected (child 4 of that act).
    for retired in ["harness", "residency", "classify"] {
        let page = grid(&o, &o.bea_session, &format!("?part={retired}")).await;
        assert!(!page.contains("staged selected"), "{retired}: {page}");
    }
    assert!(
        page.contains(&format!(
            "href=\"/agents/{}/loop?strip=talk&part=gate#strip\"",
            o.karl
        )),
        "{page}"
    );

    let panel = panel_of(&grid(&o, &o.bea_session, "?part=decoder").await);
    for mark in [
        "<summary>Contract <span class=\"pill\">the SPU's decoder port</span> <span class=\"pill\">port of the platform</span>",
        crate::surfaces::loop_grid::RECORD_NOT_ADMIN,
        RECORD_FROM,
        "<dt>what the agent last reported loaded</dt>",
    ] {
        assert!(panel.contains(mark), "{mark}: {panel}");
    }
    let panel = panel_of(&grid(&o, &o.ada_session, "?part=decoder").await);
    assert!(
        panel.contains(crate::surfaces::loop_grid::RECORD_NONE),
        "{panel}"
    );

    let panel = panel_of(&grid(&o, &o.bea_session, "?part=state").await);
    for mark in [
        "<summary>Contract <span class=\"pill\">the state member</span> <span class=\"pill\">fixture of the platform</span>",
        NO_DECLARATION,
        TEE_WHOLE,
        crate::surfaces::loop_grid::PROMPT_IN_THE_BOX,
    ] {
        assert!(panel.contains(mark), "{mark}: {panel}");
    }

    // **The tee's panel** (child 8): what it is, each passage its card
    // quotes from the copies carried, the election as declared (here none,
    // so the ruled default) and what Weaver Web cannot know.
    let panel = panel_of(&grid(&o, &o.bea_session, "?part=tee").await);
    let mut marks = vec![
        "<summary>Contract <span class=\"pill\">the tee</span> <span class=\"pill\">fixture of the platform</span>".to_owned(),
        TEE_WHOLE.to_owned(),
        TEE_IS.to_owned(),
        TEE_RULED_DEFAULT.to_owned(),
        TEE_UNKNOWN.to_owned(),
        "weaver-harness-loop-contract".to_owned(),
        "weaver-admin-harness-contract".to_owned(),
    ];
    for (id, section, words) in crate::surfaces::contracts::TEE_CITES {
        marks.push(words.to_owned());
        marks.push(format!("{id} {section}, the copy carried"));
    }
    for mark in marks {
        assert!(panel.contains(&mark), "{mark}: {panel}");
    }
    let page = grid(&o, &o.bea_session, "?part=trace").await;
    assert!(
        !page.contains("staged selected"),
        "the trace is no part of the board now: {page}"
    );

    let page = grid(&o, &o.bea_session, "?part=gates").await;
    assert!(
        page.contains("<details class=\"loop-box\" open id=\"objects\">"),
        "an unknown part selects nothing: {page}"
    );
    assert!(!page.contains("staged selected"), "{page}");
    let page = grid(&o, &o.bea_session, "?object=ob-ffffffffffffffff&part=state").await;
    assert!(
        panel_of(&page).contains("<span class=\"pill\">the state member</span>"),
        "{page}"
    );
    assert!(!page.contains(PANEL_NOT_ON_BOARD), "{page}");
}

/// **The Contract card names each contract of the selected piece** (walk
/// 2 of the look, 2026-12-07; Spec 6.3): STE100's card names its contract,
/// read from the copy carried at the pin, and its panel says nothing
/// launches it; classify's says the loop may not ask it; the gate's names
/// the gate-world contract as not carried and why, and the harness-gate
/// contract as carried; a page with no piece selected has no Contract card.
///
/// Perturbation: drop the Contract card from the page, and it fails.
#[tokio::test]
async fn the_contract_card_names_each_contract_of_the_selected_piece() {
    use crate::surfaces::contracts::{GATE_WORLD_NOT_CARRIED, PINNED_AT};
    use crate::surfaces::loop_parts::STE100_RUNS;
    let Some(o) = rigged().await else {
        return;
    };
    let card_of = |page: &str| -> String {
        page[page.find("id=\"contract\"").expect("the Contract card")..]
            .split("</details>")
            .next()
            .unwrap()
            .to_owned()
    };
    let page = grid(&o, &o.bea_session, "?part=ste100").await;
    let card = card_of(&page);
    for mark in [
        "<dd><span>weaver-harness-spu-ste100-contract</span></dd>".to_owned(),
        "the copy Weaver Web carries, WeaverAgent docs/crates/state-management/".to_owned(),
        format!(" at {}, sha256 ", &PINNED_AT[..8]),
    ] {
        assert!(card.contains(&mark), "{mark}: {card}");
    }
    assert!(page.contains(STE100_RUNS), "{page}");
    let card = card_of(&grid(&o, &o.bea_session, "?part=gate").await);
    for mark in [
        "<dd><span>weaver-gate-world-contract</span></dd>",
        GATE_WORLD_NOT_CARRIED,
        "<dd><span>weaver-harness-gate-contract</span></dd>",
        "the copy Weaver Web carries, WeaverAgent docs/crates/contracts/weaver-harness-gate-contract",
    ] {
        assert!(card.contains(mark), "{mark}: {card}");
    }
    // With nothing selected the one Contract card is the harness's (the
    // operator's walk 3 of 2026-12-08), no piece's or step's.
    let page = grid(&o, &o.bea_session, "").await;
    assert_eq!(page.matches("id=\"contract\"").count(), 1, "{page}");
    assert!(
        card_of(&page).contains("<span class=\"pill\">the harness</span>"),
        "{page}"
    );
    // **A selected fixture shows its contract, and no drawing form**
    // (Todd's walk of main, 2026-12-08; #384, round 2): no card's form
    // stands in Contract under a piece of the platform.
    for part in crate::surfaces::loop_parts::SELECTABLE {
        let page = grid(&o, &o.bea_session, &format!("?part={part}")).await;
        assert!(!page.contains("id=\"next-version\""), "{part}: {page}");
        assert!(page.contains("id=\"contract\""), "{part}: {page}");
    }
}

/// **A board with no loop saved draws an empty frame** (the operator's
/// ruling of 2026-12-08): Weaver Web holds no default loop, so the board
/// draws the platform and the loop's frame with no step in it, saying how
/// to build the first loop, and, with no install record of Weaver Web's,
/// that no loop was installed from it, never that the agent runs nothing.
/// `object=default` selects nothing. A saved head still says it was not
/// installed from here until an install's record stands; then neither
/// line. Reading the page writes nothing.
///
/// Perturbations: draw any step where none is saved, and the board holds
/// one; drop the install line, and it is missing; say it whatever the
/// records, and the installed board says it too.
#[tokio::test]
async fn a_board_with_no_loop_saved_draws_an_empty_frame() {
    use crate::surfaces::loop_board::NOT_INSTALLED;
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let page = grid(&o, &o.bea_session, "").await;
    let meet = page
        .find("preserveAspectRatio=\"xMidYMid meet\"")
        .expect("the board");
    let at = page[..meet].rfind("<svg").unwrap();
    let board = &page[at..at + page[at..].find("</svg>").unwrap()];
    assert!(!board.contains("<a class=\"object"), "{board}");
    assert!(!page.contains("default loop"), "{page}");
    assert!(
        board.contains(&format!(">{}</text>", NONE_SAVED[0])),
        "{board}"
    );
    assert!(
        board.contains(&format!(">{NOT_INSTALLED}</text>")),
        "{board}"
    );
    assert!(!page.contains("runs nothing"), "{page}");

    let page = grid(&o, &o.bea_session, "?object=default").await;
    assert!(page.contains(PANEL_NOT_ON_BOARD), "{page}");

    // Reading it wrote nothing.
    assert!(s.loop_head(&karl).await.unwrap().is_none());
    assert!(s.object_heads(&karl).await.unwrap().is_empty());
    assert!(s.sketch_heads(&karl).await.unwrap().is_empty());
    assert!(s.places(&karl).await.unwrap().is_empty());

    // A saved head, never installed from here, still says so.
    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/loop?board=open", o.karl),
        Some("version=0&text=def+on_turn%28board%2C+text%29%3A%0A++++return%0A".into()),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let page = grid(&o, &o.bea_session, "").await;
    assert!(!page.contains(NONE_SAVED[0]), "{page}");
    assert!(page.contains(&format!(">{NOT_INSTALLED}</text>")), "{page}");

    // An install's record of Weaver Web's ends the line.
    let head = s.loop_head(&karl).await.unwrap().unwrap();
    let first = s.mint_key("au").await.unwrap();
    s.record_loop_install(
        &first,
        &karl,
        &o.bea,
        &head.loop_id,
        &head.sha256,
        head.bytes as usize,
    )
    .await
    .unwrap();
    let page = grid(&o, &o.bea_session, "").await;
    assert!(!page.contains(NOT_INSTALLED), "{page}");
}

/// **Each step shows its state against the code, in its own words**
/// (Spec 6.3, drawing against code; the board as the business process,
/// child 5): a drawn card with no code is "drawn, no code yet"; an object
/// whose drawn step its code agrees with, "drawn and coded"; one whose code
/// says otherwise, "coded, but the code says otherwise", Contract naming
/// each difference; and an object no standing step bears, a step removed
/// among them, "code no step drew", in the lane at the board's edge with
/// the hold mark, and still on the board.
///
/// Perturbations: swap two states' words, and the coded object reads as
/// the other; drop the lane, and the code-only object stands on the line.
#[tokio::test]
async fn each_step_shows_its_state_against_code() {
    use crate::store::loop_object::NewObject;
    use crate::store::loop_object_tests::save as save_object;
    use crate::store::loop_sketch_tests::{card, draw};
    use crate::store::loop_text::Saved;
    use crate::surfaces::loop_board::{
        CODE_NO_STEP_DREW, CODE_SAYS_OTHERWISE, DRAWN_AND_CODED, DRAWN_NO_CODE, NO_STEP_SAID,
    };
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let saved = |name: &'static str, python: String, to: &'static str| {
        let (s, bea, karl) = (s.clone(), o.bea.clone(), karl.clone());
        async move {
            let mut coded = card("none");
            coded.to = to.into();
            let test = format!("import {name}\n");
            let object = NewObject {
                name,
                card: &coded,
                python: &python,
                test: &test,
                prompt_sha256: None,
            };
            let (id, _, done) = save_object(&s, &bea, &karl, 0, &object).await;
            assert_eq!(done, Saved::Done { version: 1 });
            id
        }
    };
    let turn = |name: &str| format!("def {name}(board, text):\n    board.turn([])\n");
    draw(&s, &o.bea, &karl, 0, "sketched", &card("none")).await;
    draw(&s, &o.bea, &karl, 0, "agreed", &card("none")).await;
    saved("agreed", turn("agreed"), "decoder").await;
    let mut drawn_to_state = card("none");
    drawn_to_state.to = "state".into();
    draw(&s, &o.bea, &karl, 0, "other", &drawn_to_state).await;
    let other = saved(
        "other",
        "def other(board, text):\n    board.fullness()\n    board.turn([])\n".to_owned(),
        "decoder",
    )
    .await;
    let lone = saved("lone", turn("lone"), "decoder").await;
    draw(&s, &o.bea, &karl, 0, "gone", &card("none")).await;
    saved("gone", turn("gone"), "decoder").await;
    crate::loop_object_surface_tests::step_removed(&o, "gone").await;

    let page = grid(&o, &o.bea_session, "").await;
    let meet = page
        .find("preserveAspectRatio=\"xMidYMid meet\"")
        .expect("the board");
    let at = page[..meet].rfind("<svg").unwrap();
    let board = &page[at..at + page[at..].find("</svg>").unwrap()];
    // Each object's anchor, to its close: its own words.
    let item = |name: &str| -> &str {
        let at = board
            .find(&format!("data-name=\"{name}\""))
            .unwrap_or_else(|| panic!("{name} on the board: {board}"));
        let end = at + board[at..].find("</a>").unwrap();
        &board[at..end]
    };
    let state = |name: &str, words: &str, hold: bool| {
        let i = item(name);
        assert!(
            i.contains(" state\" ") && i.contains(&format!(">{words}</text>")),
            "{name}: {i}"
        );
        assert_eq!(
            i.contains("class=\"hold-mark\""),
            hold,
            "{name}'s hold mark: {i}"
        );
    };
    state("agreed", DRAWN_AND_CODED, false);
    state("other", CODE_SAYS_OTHERWISE, true);
    state("lone", CODE_NO_STEP_DREW, true);
    state("gone", CODE_NO_STEP_DREW, true);
    let sketched = item("sketched");
    assert!(
        sketched.contains(&format!(">{DRAWN_NO_CODE}</text>"))
            && sketched.contains("stroke-dasharray=\"4 3\"")
            && !sketched.contains("hold-mark"),
        "{sketched}"
    );
    // The lane stands at the board's edge, right of every step on the
    // line, and holds the two code-only objects.
    assert!(board.contains("<rect class=\"lane\""), "{board}");
    assert!(board.contains(">code no step drew</text></g>"), "{board}");
    let x_of = |name: &str| -> i32 {
        let i = item(name);
        let at = i.find("data-x=\"").unwrap() + 8;
        i[at..at + i[at..].find('"').unwrap()].parse().unwrap()
    };
    assert_eq!(x_of("lone"), x_of("gone"), "one lane");
    assert!(
        x_of("lone") > x_of("agreed") && x_of("lone") > x_of("sketched"),
        "{board}"
    );
    // The table says each state too.
    let table = &page[page.find("id=\"object-table\"").expect("the table")..];
    for (name, words) in [
        ("sketched", DRAWN_NO_CODE),
        ("agreed", DRAWN_AND_CODED),
        ("other", CODE_SAYS_OTHERWISE),
        ("lone", CODE_NO_STEP_DREW),
    ] {
        let at = table
            .find(&format!(">{name}</a>"))
            .unwrap_or_else(|| panic!("{name}: {table}"));
        let row = &table[at..at + table[at..].find("</tr>").unwrap()];
        assert!(row.contains(&format!(", {words}</span>")), "{name}: {row}");
    }

    // Contract names each difference of the code from its drawn step.
    let page = grid(&o, &o.bea_session, &format!("?object={other}")).await;
    let panel = &page[page.find("id=\"panel\"").expect("the panel")..];
    for said in [
        "The step is drawn to state and coded to decoder.",
        "The Python asks fullness, which no drawn leg names.",
    ] {
        assert!(panel.contains(said), "{said}: {panel}");
    }
    assert!(panel.contains(CODE_SAYS_OTHERWISE), "{panel}");
    let page = grid(&o, &o.bea_session, &format!("?object={lone}")).await;
    let panel = &page[page.find("id=\"panel\"").expect("the panel")..];
    assert!(
        panel.contains(CODE_NO_STEP_DREW) && panel.contains(NO_STEP_SAID),
        "{panel}"
    );
}

/// Build's section of the page, from its box to the box's close.
fn build_of(page: &str) -> &str {
    let at = page
        .find("<details class=\"loop-box\" open id=\"build\">")
        .expect("Build");
    let end = at + page[at..].find("</details>").expect("its close");
    &page[at..end]
}

/// **Build holds the loop's three verbs and nothing else** (the unified
/// design's LoopWide, 2026-12-04; Todd's walk of 2026-12-04, "the only
/// thing in there is to reload your agent"): in the left column after the
/// pieces, Assemble, Apply and Reload, numbered, each a button on a line of
/// its own, offered or disabled with its reason in one short line and no
/// other words: Assemble for a person holding operator once an object has
/// passed its test, its version and the board's order hidden; Apply
/// posting today's Install of the saved head by the Install pane's own
/// conditions, its first failing reason beside it; Reload posting today's
/// reload route. Every reason Build can give holds one line.
///
/// **The column stands in the operator's order** (the operator's walk of
/// 2026-12-08): the Deployment record, the System prompt, Pieces, Build.
///
/// Perturbations: offer Apply whatever Install's conditions say, and the
/// page with no loop saved offers it; put Pieces first again, and the order
/// fails.
#[tokio::test]
async fn build_holds_the_loops_three_verbs_and_nothing_else() {
    use crate::surfaces::loop_grid::{
        ASSEMBLE_NO_OBJECT, ASSEMBLE_NONE_PASSED, ASSEMBLE_NOT_OPERATOR, WHY_MOST, short_why,
    };
    let Some(o) = rigged().await else {
        return;
    };
    let karl: AgentId = o.karl.parse().unwrap();
    let page = grid(&o, &o.ada_session, "").await;
    let pieces = page.find("id=\"pieces\"").expect("the pieces");
    let build = build_of(&page);
    assert!(pieces < page.find(build).unwrap(), "after the pieces");
    // **The column's order** (the operator's walk of 2026-12-08): the
    // Deployment record, the System prompt, Pieces, Build.
    let record = page.find("id=\"deployment-record\"").expect("the record");
    let prompt = page.find("id=\"system-prompt\"").expect("the prompt");
    assert!(
        record < prompt && prompt < pieces,
        "record, prompt, pieces, build"
    );
    let lines: Vec<&str> = build
        .split("<li>")
        .skip(1)
        .map(|li| li.split("</li>").next().unwrap())
        .collect();
    assert_eq!(lines.len(), 3, "{build}");
    for (line, verb) in lines.iter().zip(["Assemble", "Apply", "Reload"]) {
        assert_eq!(line.matches("<button").count(), 1, "{line}");
        assert!(line.contains(&format!(">{verb}</button>")), "{line}");
        assert!(
            !line.contains("<p") && !line.contains("<h3") && !line.contains("<textarea"),
            "{line}"
        );
        assert!(line.matches("class=\"why\"").count() <= 1, "{line}");
    }
    assert!(
        build.contains("<ol class=\"loop-steps\">"),
        "numbered: {build}"
    );
    assert!(
        lines[0].contains(&format!(
            "<button type=\"button\" class=\"verb\" disabled aria-describedby=\"assemble-why\">Assemble</button><span class=\"why\" id=\"assemble-why\">{ASSEMBLE_NO_OBJECT}</span>"
        )),
        "{build}"
    );
    let granted = o.rig.store().verbs_on(&o.ada, &karl).await.unwrap();
    let why = short_why(if granted.contains("install-loop") {
        crate::surfaces::cycle_loops::NOTHING_SAVED
    } else {
        crate::surfaces::cycle_loops::INSTALL_NOT_GRANTED
    });
    assert!(
        build.contains(&format!(
            "<form method=\"post\" action=\"/agents/{}/loop/install\"><input type=\"hidden\" name=\"loop\" value=\"\"><button type=\"submit\" class=\"verb\" disabled aria-describedby=\"install-why\">Apply</button></form><span class=\"why\" id=\"install-why\">{why}</span>",
            o.karl
        )),
        "{build}"
    );
    assert!(
        build.contains(&format!("action=\"/agents/{}/loop/reload\"", o.karl)),
        "{build}"
    );

    // **Every reason Build can give holds one line**.
    use crate::surfaces::{loop_install as i, loop_page as p};
    for reason in [
        crate::surfaces::cycle_loops::INSTALL_NOT_GRANTED,
        crate::surfaces::cycle_loops::NOTHING_SAVED,
        i::NOT_CONNECTED,
        i::NOT_HERE_YET,
        i::INSTALL_NOT_CEILING,
        p::RELOAD_NOT_OPERATOR,
        p::RELOAD_NOT_GRANTED,
        p::RELOAD_NOT_CONNECTED,
        p::RELOAD_NOT_CEILING,
    ] {
        let short = short_why(reason);
        assert!(
            short != reason && short.len() <= WHY_MOST,
            "{reason}: {short}"
        );
    }
    for short in [
        ASSEMBLE_NOT_OPERATOR,
        ASSEMBLE_NO_OBJECT,
        ASSEMBLE_NONE_PASSED,
    ] {
        assert!(short.len() <= WHY_MOST, "{short}");
    }

    // An object saved, not passed: Assemble disabled, none passed.
    let s = o.rig.store().clone();
    object(&s, &o.bea, &karl, "put_open", "turn", false).await;
    let build_page = grid(&o, &o.ada_session, "").await;
    assert!(
        build_of(&build_page).contains(ASSEMBLE_NONE_PASSED),
        "{build_page}"
    );
    // One passed: Assemble's form, its order the passed names alone.
    object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    let page = grid(&o, &o.ada_session, "").await;
    let build = build_of(&page);
    assert!(
        build.contains(&format!(
            "<form method=\"post\" action=\"/agents/{}/loop/assemble\"><input type=\"hidden\" name=\"version\" value=\"0\"><input type=\"hidden\" name=\"order\" value=\"put_turn\"><button type=\"submit\" class=\"verb primary\">Assemble</button></form>",
            o.karl
        )),
        "{build}"
    );
    assert!(!build.contains("assemble-why"), "{build}");
}

/// **The Loop page draws the columns the browser keeps** (child 3 of the
/// unified design; Todd's walk of 2026-12-04, "the columns themselves are
/// supposed to fold"): the page links the columns' stylesheet after the
/// shared one, so a kept width reaches the grid as a rule and never as a
/// `style` attribute; the page carries each kept fold as its class; Build
/// and Contract each have their fold form at their head and their rail,
/// whose open form goes back to the page as it was asked, its selection
/// kept, and whose drawer opens it over the board's edge; and each gap is
/// a focusable separator naming the column it resizes, Details' hidden
/// where the selection has nothing to set. With no cookie and nothing to
/// set the page carries Details' fold alone. A cookie kept from before
/// Contract with its panel folded draws Contract folded (its objects
/// column's fold, also kept there, draws nothing).
///
/// Perturbation: draw the page's class without the kept folds, and the
/// page asked with both folded draws none.
#[tokio::test]
async fn the_loop_page_draws_the_columns_the_browser_keeps() {
    let Some(o) = rigged().await else {
        return;
    };
    let page = grid(&o, &o.ada_session, "").await;
    assert!(
        page.contains(
            "<div class=\"loop-page fold-details\">\n<div class=\"loop-fit\">\n<div class=\"loop-grid\">"
        ),
        "{page}"
    );
    assert!(
        page.contains("data-column=\"details\" data-word=\"Resize Details\" role=\"separator\" aria-orientation=\"vertical\" aria-label=\"Resize Details\" aria-controls=\"loop-details\" tabindex=\"0\" hidden></div>"),
        "Details' gap stands hidden: {page}"
    );
    let shared = page
        .find("href=\"/assets/surfaces/instrument.css\"")
        .unwrap();
    let kept = page
        .find("<link rel=\"stylesheet\" href=\"/loop/columns.css\">")
        .expect("the columns' stylesheet");
    assert!(shared < kept, "after the shared stylesheet");
    for (column, word, controls) in [
        ("left", "Build", "loop-left"),
        ("contract", "Contract", "loop-contract"),
        ("claude", "Claude Code", "strip"),
    ] {
        assert!(
            page.contains(&format!(
                "data-column=\"{column}\" data-word=\"Resize {word}\" role=\"separator\" aria-orientation=\"vertical\" aria-label=\"Resize {word}\" aria-controls=\"{controls}\" tabindex=\"0\""
            )),
            "{column}: {page}"
        );
        assert!(
            page.contains(&format!("id=\"{controls}\"")),
            "{controls}: {page}"
        );
    }

    let query = "?strip=talk&object=ob-0123456789abcdef";
    let back = format!(
        "/agents/{}/loop{}",
        o.karl,
        if query.is_empty() {
            "?board=open"
        } else {
            query
        }
    );
    let all = format!(
        "{}; {}=fl.fo.fp.l500",
        o.ada_session,
        crate::surfaces::columns::COOKIE
    );
    let page = grid(&o, &all, query).await;
    assert!(
        page.contains("<div class=\"loop-page fold-left fold-contract fold-details\">"),
        "{page}"
    );
    for (side, name) in [("left", "Build"), ("contract", "Contract")] {
        let rail = format!("<div class=\"loop-rail {side}\">");
        let at = page
            .find(&rail)
            .unwrap_or_else(|| panic!("{side}'s rail: {page}"));
        let rail = &page[at..at + page[at..].find("</div>").unwrap()];
        assert!(
            rail.contains(&format!(
                "<input type=\"hidden\" name=\"open\" value=\"{side}\"><input type=\"hidden\" name=\"back\" value=\"{back}\">"
            )) && rail.contains("<label class=\"rail-drawer\"><input type=\"checkbox\"")
                && rail.contains(&format!("<span class=\"name\">{name}</span>")),
            "{side}'s rail: {rail}"
        );
        assert!(
            page.contains(&format!(
                "<input type=\"hidden\" name=\"fold\" value=\"{side}\"><input type=\"hidden\" name=\"back\" value=\"{back}\"><button type=\"submit\" aria-label=\"Fold {name}\">Fold</button>"
            )),
            "{side}'s fold: {page}"
        );
        // **The column is the card** (the look's walk of 2026-12-07): the
        // column opens with its pane's header, its title first and its Fold
        // inside the header, and no fold stands above the pane.
        // Perturbation: put a fold back above its pane's header, and it
        // fails.
        let open = format!("<aside class=\"loop-{side}\"");
        let at = page
            .find(&open)
            .unwrap_or_else(|| panic!("{side}'s column: {page}"));
        let column = &page[at..at + page[at..].find("</aside>").unwrap()];
        let inside = column[column.find('>').unwrap() + 1..].trim_start();
        assert!(
            inside.starts_with(&format!("<header class=\"column-head\"><h2>{name}</h2>")),
            "{side}'s column opens with its header: {column}"
        );
        let head = &inside[..inside.find("</header>").expect("the header closes")];
        assert!(
            head.contains("class=\"column-fold\"")
                && column.matches("class=\"column-fold\"").count() == 1,
            "{side}'s fold is in its header alone: {column}"
        );
    }
    assert!(!page.contains(" style="), "{page}");
    assert!(
        !page.contains("drawer-toggle"),
        "the rails open the drawers: {page}"
    );
}

/// **Contract is one panel for the objects and the selection** (Todd's walk
/// of 2026-12-07, "shoudnt those be a single column/card/panel ... instead
/// of two"; named Contract on the operator's walk 3 of 2026-12-08): the
/// Loop page has three side columns, Build, Contract and Details (child 7
/// of the board as the harness), Details drawn as a column where the
/// selection has something to set, and no objects column or panel beside
/// them. With nothing selected, Contract's first card is the
/// harness's and the objects list under it, each row selecting its object,
/// and no way back is drawn; with an object selected, Contract holds its
/// card under a plain link to the page with no selection, the strip's tab
/// kept, and not the list.
///
/// Perturbations: put the panel back as an aside of its own, and a fourth
/// side column is counted (a third with nothing selected); show the list under a selection, and the
/// selected page holds the table; drop the way back, and it is missed;
/// (child 4 of the board as the harness, 2026-12-08) draw no harness card
/// with nothing selected, and the list is the column's first card.
#[tokio::test]
async fn contract_is_one_panel_for_the_objects_and_the_selection() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let put = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    let page = grid(&o, &o.ada_session, "").await;
    assert_eq!(
        page.matches("<aside class=\"loop-").count(),
        2,
        "Build and Contract alone, with nothing set: {page}"
    );
    assert!(page.contains("<aside class=\"loop-left\""), "{page}");
    let at = page
        .find("<aside class=\"loop-contract\"")
        .expect("Contract");
    let details = &page[at..at + page[at..].find("</aside>").unwrap()];
    let picked = &details[details.find("<div id=\"picked\"").expect("the selection")..];
    let first = picked[picked.find('>').unwrap() + 1..].trim_start();
    assert!(
        first.starts_with("<details class=\"loop-box\" open id=\"contract\">")
            && first.contains("<summary>Contract <span class=\"pill\">the harness</span>"),
        "the harness's card is Contract's first: {details}"
    );
    let harness = &first[..first.find("</details>").unwrap()];
    let list = first.find("id=\"objects\"").expect("the objects list");
    assert!(
        first.find("</details>").unwrap() < list,
        "the list under the harness's card: {details}"
    );
    assert!(details.contains("<h2>Contract</h2>"), "{details}");
    // **The harness's card** (the operator's walk 3 of 2026-12-08): the
    // board stands for it, so with nothing selected its facts stand first.
    use crate::surfaces::loop_parts::{
        ASKS_SAID, CLASSIFIER_SCORING, HARNESS_IS, PROMPT_AT_LOAD, RESIDENCY_AT_LOAD,
        RUNNER_UNKNOWN, TRACE_LIVE,
    };
    for fact in [
        HARNESS_IS,
        ASKS_SAID,
        RUNNER_UNKNOWN,
        PROMPT_AT_LOAD,
        RESIDENCY_AT_LOAD,
        CLASSIFIER_SCORING,
        TRACE_LIVE,
        "weaver-loop/3",
        "the trace door",
    ] {
        assert!(harness.contains(fact), "{fact}: {harness}");
    }
    assert!(
        harness.contains("<dd><span>weaver-harness-loop-contract</span></dd>"),
        "the harness's contracts first: {harness}"
    );
    assert!(
        details.contains("<div class=\"body flush\" id=\"object-table\">"),
        "{details}"
    );
    assert!(!details.contains("All objects"), "{details}");
    let all = format!("/agents/{}/loop?board=open", o.karl);
    let row = format!("<a class=\"mono\" href=\"{all}&object=ob-");
    assert!(
        details.contains(&row),
        "a row selects its object: {details}"
    );

    let page = grid(
        &o,
        &o.ada_session,
        &format!("?strip=talk&object={}", put.object_id),
    )
    .await;
    assert_eq!(
        page.matches("<aside class=\"loop-").count(),
        3,
        "Build, Contract and Details: {page}"
    );
    let at = page
        .find("<aside class=\"loop-contract\"")
        .expect("Contract");
    let details = &page[at..at + page[at..].find("</aside>").unwrap()];
    let picked = &details[details.find("<div id=\"picked\"").expect("the selection")..];
    let first = picked[picked.find('>').unwrap() + 1..].trim_start();
    assert!(
        first.starts_with(&format!(
            "<p><a href=\"/agents/{}/loop?strip=talk\">All objects</a></p>",
            o.karl
        )),
        "the way back clears the selection and keeps the tab: {details}"
    );
    assert!(
        !details.contains("id=\"object-table\"")
            && details.contains("<summary>put_turn <span class=\"pill\">"),
        "the selected card, not the list: {details}"
    );
}

/// **A step's Contract card and a wire's** (Spec 6.3, the board as the
/// business process, child 6): a drawn card selected holds its Contract
/// card above its own card, each ask with the contract the carried loop
/// contract puts behind it, what Weaver Web checked with its result and
/// what it cannot know; an object whose card names an ask outside the
/// closed list is flagged; each wire on the board and in Contract is a
/// plain link carrying the query member `wire`, and its card says where it
/// crosses; a `bw-` identity on no wire selects nothing.
///
/// Perturbation: drop the step's Contract card from the page, and the
/// drawn card's selection names no contract.
#[tokio::test]
async fn a_steps_contract_card_and_a_wires_say_where_each_crosses() {
    use crate::store::loop_diagram::TURN_IN;
    use crate::store::loop_diagram_tests::wire;
    use crate::store::loop_sketch_tests::{card, draw};
    use crate::surfaces::step_contracts::{
        CANNOT_KNOW, FROM_TURN_IN, INSIDE_THE_LOOP, NOT_IN_LIST,
    };
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (put, _, _) = draw(&s, &o.bea, &karl, 0, "put", &card("none")).await;
    draw(&s, &o.bea, &karl, 0, "reply", &card("none")).await;
    let (inside, _) = wire(&s, &o.bea, &karl, "put", "reply", Some("yes")).await;
    let (start, _) = wire(&s, &o.bea, &karl, TURN_IN, "put", None).await;
    let card_of = |page: &str| -> String {
        page[page.find("id=\"contract\"").expect("the Contract card")..]
            .split("</details>")
            .next()
            .unwrap()
            .to_owned()
    };

    let page = grid(&o, &o.bea_session, &format!("?object={put}")).await;
    let contract = page.find("id=\"contract\"").expect("the Contract card");
    let panel = page.find("id=\"panel\"").expect("the step's card");
    assert!(contract < panel, "the Contract card above the step's card");
    let card = card_of(&page);
    for mark in [
        "<summary>Contract <span class=\"pill\">put</span></summary>",
        "<h3 class=\"mono\">decode</h3>",
        "<dd><span>weaver-harness-spu-decode-contract</span></dd>",
        "<h3 class=\"mono\">end</h3>",
        "<dd><span>weaver-harness-gate-contract</span></dd>",
        "yes: each of its 2 asks",
        "not yet: no code is saved for this step",
        "No loop installed from Weaver Web",
    ] {
        assert!(card.contains(mark), "{mark}: {card}");
    }
    for (what, why) in CANNOT_KNOW {
        assert!(
            card.contains(&format!(
                "<dt>{what}</dt><dd><span class=\"note read\">{why}</span></dd>"
            )),
            "{what}: {card}"
        );
    }
    // Each wire at the step is a link to its card, in Contract and on the
    // board.
    let link = format!("/agents/{}/loop?board=open&wire={inside}#board", o.karl);
    assert!(
        page.contains(&format!(
            "<a class=\"mono\" href=\"{link}\">wire 1, from put to reply</a>"
        )),
        "{page}"
    );
    assert!(
        page.contains(&format!("<a class=\"wire\" href=\"{link}\"")),
        "{page}"
    );

    let page = grid(&o, &o.bea_session, &format!("?wire={inside}")).await;
    let card = card_of(&page);
    assert!(card.contains(INSIDE_THE_LOOP), "{card}");
    assert!(
        card.contains("<dd><span>weaver-harness-loop-contract</span></dd>"),
        "{card}"
    );
    assert!(!card.contains("weaver-harness-gate-contract"), "{card}");
    assert!(
        page.contains(&format!("<a class=\"wire selected\" href=\"{link}\"")),
        "{page}"
    );
    assert!(
        !page.contains("id=\"object-table\""),
        "the card, not the list"
    );

    let card = card_of(&grid(&o, &o.bea_session, &format!("?wire={start}")).await);
    assert!(card.contains(FROM_TURN_IN), "{card}");
    assert!(
        card.contains("<dd><span>weaver-harness-gate-contract</span></dd>"),
        "{card}"
    );
    assert!(card.contains("turn in to put"), "{card}");

    let page = grid(&o, &o.bea_session, "?wire=bw-0000000000000000").await;
    assert!(!page.contains("id=\"contract\""), "{page}");
    assert!(page.contains(PANEL_NOT_ON_BOARD), "{page}");

    // A card stored before version 2 names `turn`, outside the closed list.
    let old = object_for_version_1(&s, &o.bea, &karl, "put_old").await;
    let card = card_of(&grid(&o, &o.bea_session, &format!("?object={}", old.object_id)).await);
    assert!(card.contains(NOT_IN_LIST), "{card}");
    assert!(card.contains("no: turn is not in it"), "{card}");
}

/// **Details shows what is set on the selection** (Spec 6.3; the operator's
/// walk 3 of 2026-12-08, and the Planner's hold of that day): for a saved
/// object, its head's Python and test, read only, and the version whose
/// test last passed beside it where that is another, named; for the tee and
/// for state, the state election as declared under the agent's name, or the
/// ruled default where none is, read only, with the line that how their
/// schema is set is under decision and whose decision it is, and no form
/// but the column's own fold; for anything else, and with nothing selected,
/// no column: Details is its rail, saying there is nothing to set, with no
/// open form and no drawer, and the page draws it folded whatever is kept.
/// A kept fold of Details stands where something is set.
///
/// Perturbations (child 7 of the board as the harness, 2026-12-08): show
/// the passed version whatever it is, and the object whose head passed
/// draws a second script; draw no election for the tee, and its Details is
/// the empty rail; leave the page's folds as they were after a selection,
/// and the script's line is missing.
#[tokio::test]
async fn details_shows_what_is_set_on_the_selection() {
    use crate::store::loop_object::NewObject;
    use crate::store::loop_object_tests::save as save_object;
    use crate::surfaces::loop_details::{
        ALL_KINDS, DECISION_WHOSE, NO_DECLARATION_FROM, NOTHING_TO_SET, UNDER_DECISION,
    };
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let details_of = |page: &str| -> Option<String> {
        let at = page.find("<aside class=\"loop-details\"")?;
        Some(page[at..at + page[at..].find("</aside>").unwrap()].to_owned())
    };
    let rail_of = |page: &str| -> String {
        let at = page
            .find("<div class=\"loop-rail details\">")
            .expect("Details' rail");
        page[at..at + page[at..].find("\n</div>").unwrap()].to_owned()
    };
    let empty = |page: &str, what: &str| {
        assert!(details_of(page).is_none(), "{what}: no column: {page}");
        let rail = rail_of(page);
        assert!(
            rail.contains(NOTHING_TO_SET)
                && !rail.contains("name=\"open\"")
                && !rail.contains("rail-drawer"),
            "{what}: the rail says so and opens nothing: {rail}"
        );
        assert!(
            page.contains("<div class=\"loop-page fold-details\">")
                || page.contains(" fold-details\">"),
            "{what}: folded: {page}"
        );
    };

    // **Nothing selected, a piece with nothing to set, a drawn card.**
    empty(&grid(&o, &o.bea_session, "").await, "nothing selected");
    empty(&grid(&o, &o.bea_session, "?part=gate").await, "the gate");
    empty(
        &grid(&o, &o.bea_session, "?part=decoder").await,
        "the decoder",
    );

    // **The tee and state, no declaration saved**: the ruled default.
    for piece in ["tee", "state"] {
        let page = grid(&o, &o.bea_session, &format!("?part={piece}")).await;
        let details = details_of(&page).unwrap_or_else(|| panic!("{piece}: {page}"));
        for mark in [
            format!("<summary>State election <span class=\"pill\">{piece}</span></summary>"),
            format!("<tr><th>all_kinds</th><td class=\"mono\">{ALL_KINDS}</td></tr>"),
            format!("<tr><th>read from</th><td>{NO_DECLARATION_FROM}</td></tr>"),
            format!("<p class=\"note read body\">{UNDER_DECISION}</p>"),
            format!("<p class=\"note read body\">{DECISION_WHOSE}</p>"),
        ] {
            assert!(details.contains(&mark), "{piece}: {mark}: {details}");
        }
        // **Nothing is staged**: the column's own fold is its one form,
        // and it links nowhere.
        assert_eq!(details.matches("<form").count(), 1, "{details}");
        assert!(details.contains("class=\"column-fold\""), "{details}");
        assert!(!details.contains("<a "), "no link: {details}");
        assert!(!rail_of(&page).contains(NOTHING_TO_SET), "{piece}");
        assert!(!page.contains("fold-details"), "{piece}: open: {page}");
    }

    // **A declaration saved under the name**: its election, its version.
    crate::declarations_tests::save(
        &s,
        &o.ada_session,
        None,
        crate::declarations_tests::posted(
            &[("store", "sqlite"), ("state_election.all_kinds", "true")],
            &[],
        ),
    )
    .await;
    let details = details_of(&grid(&o, &o.bea_session, "?part=tee").await).expect("the tee");
    assert!(
        details.contains(
            "<tr><th>read from</th><td>the declaration saved under this name, version 1</td></tr>"
        ),
        "{details}"
    );

    // **A saved object**: version 1 passed, version 2 its head, untested.
    let first = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    let python = "def put_turn(board, text):\n    board.turn([])\n    board.turn([])\n";
    let test = "import put_turn\nassert put_turn\n";
    let new = NewObject {
        name: "put_turn",
        card: &first.card,
        python,
        test,
        prompt_sha256: None,
    };
    let (head, _, saved) = save_object(&s, &o.bea, &karl, 1, &new).await;
    assert_eq!(saved, crate::store::loop_text::Saved::Done { version: 2 });
    let page = grid(&o, &o.bea_session, &format!("?object={head}")).await;
    let details = details_of(&page).unwrap_or_else(|| panic!("the object: {page}"));
    for mark in [
        "<summary>Script <span class=\"pill\">put_turn</span> <span class=\"pill\">version 2, the head</span></summary>".to_owned(),
        format!("<label>its Python, {head}</label>"),
        "    board.turn([])\n    board.turn([])\n</pre>".to_owned(),
        "import put_turn\nassert put_turn\n</pre>".to_owned(),
        "<summary>Script <span class=\"pill\">put_turn</span> <span class=\"pill\">version 1, whose test last passed</span></summary>".to_owned(),
        format!("<label>its Python, {}</label>", first.object_id),
        format!("{}</pre>", first.test),
    ] {
        assert!(details.contains(&mark), "{mark}: {details}");
    }
    assert_eq!(details.matches("<form").count(), 1, "{details}");

    // **A head that passed** draws its script alone.
    let passed = object(&s, &o.bea, &karl, "get_turn", "turn", true).await;
    let details =
        details_of(&grid(&o, &o.bea_session, &format!("?object={}", passed.object_id)).await)
            .expect("the passed object");
    assert!(details.contains("version 1, the head"), "{details}");
    assert!(!details.contains("whose test last passed"), "{details}");

    // **A kept fold stands where something is set**, its rail opening it.
    let kept = format!("{}; {}=fd", o.bea_session, crate::surfaces::columns::COOKIE);
    let page = grid(&o, &kept, "?part=tee").await;
    assert!(
        page.contains("<div class=\"loop-page fold-details\">"),
        "{page}"
    );
    let rail = rail_of(&page);
    assert!(
        rail.contains("<input type=\"hidden\" name=\"open\" value=\"details\">")
            && rail.contains("<span class=\"name\">Details</span>")
            && !rail.contains(NOTHING_TO_SET),
        "{rail}"
    );
    assert!(details_of(&page).is_some(), "the column stands to open");

    // **The board's script takes Details with a selection** (Spec 6.3): its
    // rail, its column or none, its gap's hiding and the page's folds, from
    // the page it read.
    let script = include_str!("../assets/surfaces/board/reading.js");
    let take = &script[script
        .find("const take = (page, classesBefore) => {")
        .expect("take")..];
    let take = &take[..take.find("\n  };").expect("its end")];
    for line in [
        "if (freshRail && rail) rail.replaceWith(document.importNode(freshRail, true));",
        "if (details) details.remove();",
        "if (freshDetails && railNow) railNow.after(document.importNode(freshDetails, true));",
        "if (freshGap && gap) gap.hidden = freshGap.hidden;",
        // The page's folds from the read, but a fold the person changed
        // while it was in flight (CodeRabbit on #384).
        "loopPage.className = kept.join(\" \");",
    ] {
        assert!(take.contains(line), "{line}");
    }
}

/// **A step's Contract card says whether its asks and its wires agree**
/// (Spec 6.3, the board as the harness, child 6): a drawn card asking
/// `decode` with no call wire holds the check in hold with the difference
/// named; once a call wire runs from it to the decoder's port, the check
/// is ok.
///
/// Perturbation: leave the check off a drawn card's Contract card, and
/// the card names no difference.
#[tokio::test]
async fn a_steps_contract_card_says_whether_its_asks_and_its_wires_agree() {
    use crate::store::loop_diagram_tests::wire;
    use crate::store::loop_sketch_tests::{card, draw};
    use crate::surfaces::step_contracts::WIRES_AGREE;
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (put, _, _) = draw(&s, &o.bea, &karl, 0, "put", &card("none")).await;
    let checked = |page: &str| -> String {
        let at = page.find("id=\"contract-checked\"").expect("the checks");
        page[at..].split("</dl>").next().unwrap().to_owned()
    };
    let page = grid(&o, &o.bea_session, &format!("?object={put}")).await;
    let said = checked(&page);
    assert!(
        said.contains(&format!(
            "<dt>{WIRES_AGREE}</dt><dd><span class=\"status hold\">no: put asks decode, but no call wire runs from it to the decoder's port.</span></dd>"
        )),
        "{said}"
    );
    wire(&s, &o.bea, &karl, "put", "spu.decoder", None).await;
    let page = grid(&o, &o.bea_session, &format!("?object={put}")).await;
    let said = checked(&page);
    assert!(
        said.contains(&format!(
            "<dt>{WIRES_AGREE}</dt><dd><span class=\"status ok\">yes: "
        )),
        "{said}"
    );
}
