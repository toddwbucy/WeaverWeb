//! conforms: web-a-smaller-screen-keeps-the-drawing-in-the-middle
//!
//! **Smaller screens keep the drawing in the middle** (Spec 6.3, act 3c),
//! against the real router and store, and the stylesheet and the columns'
//! module by their text: below the full width one side column stands
//! beside the ring, the one the server names, and each other side column
//! is its rail opening as a drawer through the browser's popover, which
//! needs no script; the Details column holding an entry or a row takes the
//! middle; on a phone the ring unrolls into its steps' list. The bands are
//! drawn by container queries, which no test here lays out: the toolchain
//! holds no browser.

use axum::http::StatusCode;

use crate::admin_tests::form;
use crate::agent_columns_tests::{aside_of, page, send};
use crate::prepare_rows_tests::prepared;
use crate::state_value::Shape;
use crate::store::AgentId;
use crate::store::state_tests::declare;
use crate::surfaces::agent_columns::WRITE_PATH;
use crate::surfaces::ring::{STEPS, tables_of};
use crate::verbs_tests::Operated;

/// A change to the columns as `bea` posts it from a form.
async fn change(o: &Operated, fields: &[(&str, &str)]) {
    let mut all = fields.to_vec();
    all.push(("agent", &o.karl));
    let (status, _, body) = send(
        &o.rig.app,
        "POST",
        WRITE_PATH,
        Some(form(&all)),
        Some(&o.bea_session),
        None,
        false,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
}

/// Which side column the page names as standing beside the ring.
fn standing(page: &str) -> Vec<&'static str> {
    [
        ("ring-tables", "tables"),
        ("ring-details", "details"),
        ("chat", "chat"),
    ]
    .into_iter()
    .filter(|(id, _)| aside_of(page, id).contains(" data-stands"))
    .map(|(_, word)| word)
    .collect()
}

/// **Below the full width one side column stands beside the ring, and the
/// others open as drawers**: the tables column and the chat are each a
/// popover with its door (`popovertarget`) and its Close, the Details
/// column neither; the column standing is the one giving way last where
/// none was opened, the one opened last, the next where that one is
/// folded, and the Details column while it holds an entry, which then
/// takes the middle (`data-details`). The forms stand as before, so
/// nothing here needs a script.
///
/// Perturbations (measured 2026-12-16): let the Details column stand
/// whatever the selection (`Layout::standing` ignoring `details_open`),
/// and the default page names it; draw the tables column with no
/// `popover`, and its door opens nothing.
#[tokio::test]
async fn below_the_full_width_one_column_stands_and_the_others_open_as_drawers() {
    let Some((o, _, _, _)) = prepared().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (status, drawn) = page(&o, &o.bea_session, "").await;
    assert_eq!(status, StatusCode::OK, "{drawn}");
    for (id, name) in [("ring-tables", "the tables column"), ("chat", "the chat")] {
        let aside = aside_of(&drawn, id);
        assert!(aside.contains(" popover "), "{aside}");
        assert!(
            drawn.contains(&format!(
                "<button type=\"button\" class=\"verb col-door\" popovertarget=\"{id}\" aria-label=\"Open {name}\">"
            )),
            "{drawn}"
        );
        assert!(
            drawn.contains(&format!(
                "<button type=\"button\" class=\"verb col-shut\" popovertarget=\"{id}\" popovertargetaction=\"hide\" aria-label=\"Close {name}\">"
            )),
            "{drawn}"
        );
    }
    let details = aside_of(&drawn, "ring-details");
    assert!(!details.contains("popover"), "{details}");
    assert!(!drawn.contains("popovertarget=\"ring-details\""), "{drawn}");
    assert!(!drawn.contains(" data-details"), "{drawn}");
    // Nothing opened: the chat gives way first, so the tables column stands.
    assert_eq!(standing(&drawn), ["tables"]);
    // The chat opened last stands.
    change(&o, &[("act", "open"), ("column", "chat")]).await;
    let (_, drawn) = page(&o, &o.bea_session, "").await;
    assert_eq!(standing(&drawn), ["chat"]);
    // Folded, the next stands.
    change(&o, &[("act", "fold"), ("column", "chat")]).await;
    let (_, drawn) = page(&o, &o.bea_session, "").await;
    assert_eq!(standing(&drawn), ["tables"]);
    // Every one folded: none stands.
    change(&o, &[("act", "fold"), ("column", "tables")]).await;
    let (_, drawn) = page(&o, &o.bea_session, "").await;
    assert_eq!(standing(&drawn), Vec::<&str>::new());
    // An entry open: the Details column stands and takes the middle.
    let (notes, _) = declare(&s, &o.bea, &karl, "notes", Shape::Text).await;
    let (status, drawn) = page(&o, &o.bea_session, &format!("?entry={notes}")).await;
    assert_eq!(status, StatusCode::OK, "{drawn}");
    assert_eq!(standing(&drawn), ["details"]);
    assert!(drawn.contains(" data-details>"), "{drawn}");
}

/// **On a phone the ring unrolls into its steps' list**: the twelve steps
/// in their order, each a link selecting it, the step selected marked and
/// its tables listed under it, each a link selecting the table, no other
/// step's; and the database after them.
///
/// Perturbation (measured 2026-12-16): list every step's tables, and a
/// step not selected opens its tables.
#[tokio::test]
async fn a_phone_unrolls_the_ring_into_its_steps() {
    let Some((o, _, _, _)) = prepared().await else {
        return;
    };
    let step = STEPS
        .iter()
        .find(|s| !tables_of(s).is_empty())
        .expect("a step with tables");
    let other = STEPS
        .iter()
        .find(|s| s.id != step.id && !tables_of(s).is_empty())
        .expect("another step with tables");
    let (status, drawn) = page(&o, &o.bea_session, &format!("?step={}", step.id)).await;
    assert_eq!(status, StatusCode::OK, "{drawn}");
    let list = drawn
        .split("<ol class=\"ring-steps\"")
        .nth(1)
        .and_then(|rest| rest.split("</ol>").next())
        .expect(&drawn);
    assert_eq!(list.matches("\n    <li>").count(), STEPS.len(), "{list}");
    let mut at = 0;
    for s in &STEPS {
        let found = list[at..]
            .find(&format!("?step={}\"", s.id))
            .unwrap_or_else(|| panic!("{}: {list}", s.id));
        at += found;
    }
    assert!(
        list.contains(&format!(
            "?step={}\" aria-current=\"true\">{}</a>",
            step.id,
            step.title()
        )),
        "{list}"
    );
    for t in tables_of(step) {
        assert!(
            list.contains(&format!("?table={}\">{}</a>", t.id, t.full)),
            "{list}"
        );
    }
    let only: Vec<_> = tables_of(other)
        .into_iter()
        .filter(|t| !tables_of(step).iter().any(|u| u.id == t.id))
        .collect();
    for t in only {
        assert!(!list.contains(&format!("?table={}\"", t.id)), "{list}");
    }
    assert_eq!(list.matches("<ul>").count(), 1, "{list}");
    assert!(
        drawn.contains("<p class=\"ring-steps-db\"><a href=\""),
        "{drawn}"
    );
}

/// **The bands as the stylesheet draws them**, by its text: the phone's
/// steps' list in place of the ring; the rails below 64rem, and between it
/// and the full width every side column but the one standing; the
/// standing column beside the ring; the Details column holding an entry or
/// a row taking the middle under 64rem; a drawer fixed at its kept side's
/// edge with its Close; the row marked for the module; and on a coarse
/// pointer the controls at 44px and a wider gap.
///
/// Perturbation (measured 2026-12-16): draw the drawer in the page and not
/// fixed at its edge, and the drawer's rule is missing.
#[test]
fn the_stylesheet_draws_the_bands_below_the_full_width() {
    let css = include_str!("../assets/surfaces/instrument.css");
    for rule in [
        "@container ring (width < 40rem) {\n  svg.ring, .ring-legend { display: none; }\n  .ring-steps, .ring-steps-db { display: block; }\n}",
        "@container ring (width < 64rem) {\n  .ring-grid > .ring-col[popover]:not(:popover-open) > :not(.col-door) { display: none; }",
        "@container ring (64rem <= width < 100rem) {\n  .ring-grid > .ring-col[popover]:not([data-stands]):not(:popover-open) > :not(.col-door) { display: none; }",
        "  .ring-grid > .ring-col[data-stands] { flex: 0 1 var(--ring-col-w); min-width: 20rem; max-width: 45%; }",
        "@container ring (40rem <= width < 64rem) {\n  .ring-grid[data-details] { flex-wrap: wrap; }\n  .ring-grid[data-details] > .ring-details { flex: 1 1 0; }",
        "  .ring-grid > .ring-col[popover]:popover-open { position: fixed; top: 0; bottom: 0;",
        "  .ring-grid > .ring-col[popover][data-side=\"left\"]:popover-open { left: 0; right: auto; }",
        "  .ring-grid > .ring-col[popover][data-side=\"right\"]:popover-open { right: 0; left: auto; }",
        "  .ring-grid > .ring-col[popover]:popover-open .col-shut { display: inline-flex; }",
        "  .ring-grid { --ring-row: 1;",
        "@media (pointer: coarse) {\n  .ring-col .col-tools .verb, .ring-col .col-door, .ring-col .col-rail button { min-width: 44px; min-height: 44px; }",
    ] {
        assert!(css.contains(rule), "{rule}");
    }
}

/// **The columns' module below the full width**, by its text: the row is
/// the stylesheet's mark, the standing column is named as the server names
/// it, and a drawer open when the row is drawn is closed.
#[test]
fn the_columns_module_keeps_the_standing_column() {
    let module = include_str!("../assets/surfaces/agent_columns.js");
    for line in [
        "const inRow = () => getComputedStyle(grid).getPropertyValue(\"--ring-row\").trim() === \"1\";",
        "  if (detailsOpen) return \"details\";",
        "  const never = [...GIVE_WAY].reverse().filter((id) => !kept.opened.includes(id));",
        "  const found = [...kept.opened].reverse().concat(never).find((id) => id !== \"details\" && !kept.folded[id]);",
        "      columns[id].toggleAttribute(\"data-stands\", id === stands);",
        "      if (shown && drawerOpen(columns[id])) columns[id].hidePopover();",
    ] {
        assert!(module.contains(line), "{line}");
    }
}
