//! conforms: web-the-bar-stands-in-two-rows
//! conforms: web-the-theme-is-chosen-in-the-masthead-and-drawn-by-the-server
//! conforms: web-every-page-declares-its-tab-and-sub-tab
//! conforms: web-a-pages-way-forward-stands-where-its-condition-holds
//! conforms: web-the-agent-page-leads-on-to-record-and-links-no-retired-screen
//! conforms: web-the-agents-list-is-the-agents-tabs-one-page
//! conforms: web-the-retired-screens-answer-not-found
//!
//! The bar and the path (Spec 2.8, 2.13 and 6.1; the operator's words of
//! 2026-11-13): the bar stands in two rows, four tabs on top (Agents,
//! Analysis, Operations, IAM) with the status at the right and the page's tab's
//! sub-tabs beneath, the Agents tab's two, an admin's sub-tabs absent for
//! a person, and every page declaring its tab and sub-tab; each page's way
//! forward stands where its condition holds and nowhere else; and no
//! mark of the agent page's rail is a link. Each test runs on a store of its own. No name is a real one.

use axum::http::StatusCode;

use crate::admin_tests::{admin, form, send_as, signed_in};
use crate::agents_tests::rig;
use crate::declarations_tests::{posted, save};
use crate::host;
use crate::passkeys_tests::authenticator;
use crate::reading_tests::rail;

/// The text of `html` with its tags dropped and its spaces collapsed.
fn text(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' => {
                tag = false;
                out.push(' ');
            }
            c if !tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// **One row of the bar as a person reads it**, in its order: each link as
/// its address, its text and whether it is marked current, and who is
/// signed in as `who`.
type Row = Vec<(String, String, bool)>;

fn row(nav: &str) -> Row {
    let mut items = Vec::new();
    let mut rest = nav;
    loop {
        let link = rest.find("<a href=\"");
        let who = rest.find(r#"<span class="who">"#);
        match (link, who) {
            (Some(a), w) if w.is_none_or(|w| a < w) => {
                let at = &rest[a + "<a href=\"".len()..];
                let href = at[..at.find('"').unwrap()].to_owned();
                let tag = &at[..at.find('>').unwrap()];
                let body = &at[at.find('>').unwrap() + 1..];
                let end = body.find("</a>").unwrap();
                items.push((href, text(&body[..end]), tag.contains(r#"class="here""#)));
                rest = &body[end..];
            }
            (_, Some(w)) => {
                items.push(("who".to_owned(), String::new(), false));
                rest = &rest[w + r#"<span class="who">"#.len()..];
            }
            _ => break,
        }
    }
    items
}

/// The `<nav>` that opens with `open`, none where the page has none.
fn nav<'a>(page: &'a str, open: &str) -> Option<&'a str> {
    let start = page.find(open)?;
    Some(&page[start..start + page[start..].find("</nav>").unwrap()])
}

/// **The bar's two rows**: the top row, and the second where one stands.
fn bar(page: &str) -> (Row, Option<Row>) {
    let top = nav(page, r#"<nav class="masthead">"#).expect("a top row");
    (
        row(top),
        nav(page, r#"<nav class="masthead tabs""#).map(row),
    )
}

/// A row's links, each as its address and its text.
fn links(row: &Row) -> Vec<(String, String)> {
    row.iter().map(|(h, t, _)| (h.clone(), t.clone())).collect()
}

/// The texts a row marks current.
fn current(row: &Row) -> Vec<String> {
    row.iter()
        .filter(|(_, _, here)| *here)
        .map(|(_, t, _)| t.clone())
        .collect()
}

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(h, t)| ((*h).to_owned(), (*t).to_owned()))
        .collect()
}

/// A page of the bar, answered 200, under a session.
async fn page(app: &axum::Router, uri: &str, session: &str) -> String {
    let (status, _, page) = send_as(app, "GET", uri, None, session).await;
    assert_eq!(status, StatusCode::OK, "{uri}: {page}");
    page
}

/// **The top row holds four tabs, and the status at the right** (the
/// operator's words of 2026-11-13, and their approval of 2026-12-30 for
/// Analysis): Agents, Analysis, Operations and IAM, each
/// tab opening the first of its sub-tabs the person may open; then, at the
/// right, the open-alert count, a status and not a tab, and who is signed
/// in. A page without a session names Operations and
/// sign-in, as it named Record and sign-in before (The Record itself
/// answers such a reader with the way to sign in), and the sign-in page,
/// of no tab, has no second row.
#[tokio::test]
async fn the_top_row_holds_four_tabs_and_the_status_at_the_right() {
    let Some(rig) = rig().await else {
        return;
    };
    let s = rig.store();
    let (ada_id, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, bea) = signed_in(&rig.app, s, &mut authenticator(), "bea").await;

    let (top, _) = bar(&page(&rig.app, "/passkeys", &ada).await);
    assert_eq!(
        links(&top),
        pairs(&[
            ("/agents", "Agents"),
            ("/analysis", "Analysis"),
            ("/record", "Operations"),
            ("/admin/persons", "IAM"),
            ("who", ""),
        ]),
        "the admin's top row"
    );
    let (top, _) = bar(&page(&rig.app, "/passkeys", &bea).await);
    assert_eq!(
        links(&top),
        pairs(&[
            ("/agents", "Agents"),
            ("/analysis", "Analysis"),
            ("/record", "Operations"),
            ("/passkeys", "IAM"),
            ("who", ""),
        ]),
        "a person's tabs open the sub-tab they may open"
    );

    // An open alert on an agent the admin holds a grant on: the count
    // stands before the settings and who, never among the tabs.
    let (karl, _) = rig.register(&ada, "box-a", "karl").await;
    let granted = host::grant_add(s, &ada_id, "observer", Some(&karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    s.raise_alert(&crate::store::alerts::Raise {
        agent: karl.parse::<crate::store::AgentId>().unwrap(),
        kind: crate::store::alerts::AlertKind::Failed,
        subject: "load".into(),
        summary: "load failed".into(),
        detail: String::new(),
        first: None,
        options: Vec::new(),
        run: None,
        source: "server",
        once: false,
    })
    .await
    .unwrap();
    let (top, _) = bar(&page(&rig.app, "/record", &ada).await);
    assert_eq!(
        links(&top),
        pairs(&[
            ("/agents", "Agents"),
            ("/analysis", "Analysis"),
            ("/record", "Operations"),
            ("/admin/persons", "IAM"),
            ("/agents", "1 open alert"),
            ("who", ""),
        ]),
        "the count is a status at the right"
    );

    let signed_out = page(&rig.app, "/sign-in", "no-session").await;
    let (top, second) = bar(&signed_out);
    assert_eq!(
        links(&top),
        pairs(&[("/record", "Operations"), ("/sign-in", "Sign in")]),
        "nobody is named where nobody is signed in: {signed_out}"
    );
    assert_eq!(current(&top), ["Sign in"]);
    assert!(
        second.is_none(),
        "the sign-in page is of no tab: {signed_out}"
    );
}

/// **Sign out stands beside the person's name, last in the bar, apart from
/// the settings** (#669): the build-status switch and the theme come first,
/// and the name and the button are one group of their own after them.
///
/// Perturbation: draw the person's group before the theme, and the theme
/// follows it.
#[tokio::test]
async fn sign_out_stands_beside_the_name_at_the_bars_end() {
    let Some(rig) = rig().await else {
        return;
    };
    let (_, ada) = admin(&rig.app, rig.store(), &mut authenticator(), "ada").await;
    let page = page(&rig.app, "/passkeys", &ada).await;
    let top = nav(&page, r#"<nav class="masthead">"#).unwrap();
    let at = |what: &str| top.find(what).unwrap_or_else(|| panic!("no {what}: {top}"));
    let (switch, theme) = (at(r#"action="/build-status""#), at(r#"action="/theme""#));
    let (person, out) = (at(r#"<span class="person">"#), at(r#"action="/sign-out""#));
    assert!(switch < theme && theme < person && person < out, "{top}");
    assert!(
        top[person..out].contains(r#"<span class="who">ada &middot; admin</span>"#),
        "the name stands beside the button: {top}"
    );
    assert!(!top[out..].contains("<a href"), "nothing follows: {top}");
}

/// **The bar breaks its line where the window is too narrow, at every
/// width** (#669), so nothing of it runs past the page's edge. A browser
/// draws it; the stylesheet's own rule is what this reads.
///
/// Perturbation: break the line under 760 px alone, and the bar's own rule
/// no longer does.
#[test]
fn the_bar_breaks_its_line_at_every_width() {
    let css = include_str!("../assets/surfaces/instrument.css");
    let rule = &css[css.find("\n.masthead {").unwrap()..];
    let rule = &rule[..rule.find('}').unwrap()];
    assert!(
        rule.contains("flex-wrap: wrap") && !rule.contains(" height:"),
        "the bar breaks its line at every width: {rule}"
    );
}

/// **The second row holds the sub-tabs of the page's tab**, the current
/// one marked and the row named by its tab: under Agents, the Agents list,
/// marked on every page of the tab but the Workbench's, the declaration
/// among them (the operator's words of 2026-11-27), and the
/// Workbench (Spec 6.6); under Operations, The Record alone, nothing
/// being built there yet; under IAM, Persons, Grants, Register, Hugging Face
/// and Passkeys. A person who is not an admin sees the sub-tabs they may
/// open: Agents, The Record and Passkeys.
#[tokio::test]
async fn the_second_row_holds_the_sub_tabs_of_the_pages_tab() {
    let Some(rig) = rig().await else {
        return;
    };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, bea) = signed_in(&rig.app, s, &mut authenticator(), "bea").await;
    let agents = pairs(&[("/agents", "Agents")]);
    let both = pairs(&[("/agents", "Agents"), ("/workbench", "Workbench")]);
    let operations = pairs(&[("/record", "The Record")]);
    let analysis = pairs(&[
        ("/analysis", "Conversations"),
        ("/analysis/benchmarks", "Benchmarks"),
    ]);
    let iam = pairs(&[
        ("/admin/persons", "Persons"),
        ("/admin/grants", "Grants"),
        ("/admin/agents", "Register"),
        ("/admin/hugging-face", "Hugging Face"),
        ("/passkeys", "Passkeys"),
    ]);
    for (uri, session, tab, want, here) in [
        (
            "/record",
            &ada,
            "Operations",
            operations.clone(),
            "The Record",
        ),
        ("/admin/grants", &ada, "IAM", iam.clone(), "Grants"),
        (
            "/analysis",
            &ada,
            "Analysis",
            analysis.clone(),
            "Conversations",
        ),
        (
            "/analysis",
            &bea,
            "Analysis",
            analysis.clone(),
            "Conversations",
        ),
        (
            "/analysis/benchmarks",
            &bea,
            "Analysis",
            analysis.clone(),
            "Benchmarks",
        ),
        ("/agents", &bea, "Agents", agents.clone(), "Agents"),
        (
            "/record",
            &bea,
            "Operations",
            operations.clone(),
            "The Record",
        ),
        (
            "/admin/hugging-face",
            &ada,
            "IAM",
            iam.clone(),
            "Hugging Face",
        ),
        ("/agents", &ada, "Agents", both.clone(), "Agents"),
        ("/workbench/make", &ada, "Agents", both.clone(), "Workbench"),
        ("/admin/agents", &ada, "IAM", iam.clone(), "Register"),
        ("/passkeys", &bea, "IAM", vec![iam[4].clone()], "Passkeys"),
    ] {
        let page = page(&rig.app, uri, session).await;
        let (top, second) = bar(&page);
        let second = second.unwrap_or_else(|| panic!("{uri}: a second row: {page}"));
        assert_eq!(current(&top), [tab], "{uri}: the tab");
        assert_eq!(links(&second), want, "{uri}: the sub-tabs");
        assert_eq!(current(&second), [here], "{uri}: the sub-tab");
        let label = &page[page.find(r#"<nav class="masthead tabs""#).unwrap()..];
        assert!(
            label.starts_with(&format!(
                r#"<nav class="masthead tabs" aria-label="{tab}">"#
            )),
            "{uri}: the second row is named by its tab"
        );
    }
    // A page's heading is its sub-tab's name.
    assert!(
        page(&rig.app, "/record", &bea)
            .await
            .contains("<h1>The Record</h1>")
    );
    assert!(
        page(&rig.app, "/agents", &bea)
            .await
            .contains("<h1>Agents</h1>")
    );
}

/// **A retired agent is in no list a person works from** (Spec 2.8; the
/// operator's word of 2026-12-31): not in the Agents list, in Analysis or
/// where the grants page picks an agent, and its open alerts are not in the
/// count at the top. One line under the Agents list opens it, with its
/// alerts on its own row and its page behind it, for an admin and for one
/// who holds a grant alone; the register folds its rows the same way.
///
/// Perturbations (each measured 2026-12-31): count a retired agent's
/// alerts; leave it in the Agents list; leave it in `standing_agents`,
/// which Analysis reads; leave it in the grants page's pick; leave it in
/// the register's first table.
#[tokio::test]
async fn a_retired_agent_is_in_no_working_list_and_one_line_opens_it() {
    let Some(rig) = rig().await else {
        return;
    };
    let s = rig.store();
    let (ada_id, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (bea_id, bea) = signed_in(&rig.app, s, &mut authenticator(), "bea").await;
    let (jane, _) = rig.register(&ada, "box-c", "jane").await;
    let (ivan, _) = rig.register(&ada, "box-d", "ivan").await;
    for agent in [&jane, &ivan] {
        for person in [&ada_id, &bea_id] {
            let granted = host::grant_add(s, person, "observer", Some(agent), None).await;
            assert!(granted.ok, "{}", granted.value);
        }
        s.raise_alert(&crate::store::alerts::Raise {
            agent: agent.parse::<crate::store::AgentId>().unwrap(),
            kind: crate::store::alerts::AlertKind::Failed,
            subject: "load".into(),
            summary: "load failed".into(),
            detail: String::new(),
            first: None,
            options: Vec::new(),
            run: None,
            source: "server",
            once: false,
        })
        .await
        .unwrap();
    }
    let count = async |session: &str| {
        let (top, _) = bar(&page(&rig.app, "/record", session).await);
        // The last of the bar is who is signed in, the count before it.
        let links = links(&top);
        links[links.len() - 2].1.clone()
    };
    assert_eq!(count(&bea).await, "2 open alerts");
    let before = page(&rig.app, "/agents", &bea).await;
    assert!(!before.contains(" retired</summary>"), "{before}");

    let retire = Some(form(&[("agent", &ivan)]));
    let (status, _, answer) = send_as(&rig.app, "POST", "/admin/agents/retire", retire, &ada).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert_eq!(count(&bea).await, "1 open alert");

    // The list, and what one line under it opens.
    for session in [&ada, &bea] {
        let list = page(&rig.app, "/agents", session).await;
        let (above, under) = list
            .split_once("<summary>1 retired</summary>")
            .unwrap_or_else(|| panic!("no line opens it: {list}"));
        assert!(above.contains(">box-c/jane</a>"), "{list}");
        assert!(!above.contains("box-d/ivan"), "{list}");
        let row = format!("<a href=\"/agents/{ivan}\">box-d/ivan</a>");
        assert!(under.contains(&row), "{list}");
        assert!(under.contains("1 open alert<"), "{list}");
    }
    page(&rig.app, &format!("/agents/{ivan}"), &bea).await;

    // Analysis, and the grants page's pick.
    let home = page(&rig.app, "/analysis", &bea).await;
    assert!(
        home.contains("box-c/jane") && !home.contains("box-d/ivan"),
        "{home}"
    );
    let grants = page(&rig.app, "/admin/grants", &ada).await;
    let option = |agent: &str| format!("<option value=\"{agent}\">");
    assert!(grants.contains(&option(&jane)), "{grants}");
    assert!(!grants.contains(&option(&ivan)), "{grants}");

    let register = page(&rig.app, "/admin/agents", &ada).await;
    let (above, under) = register
        .split_once("<summary>1 retired</summary>")
        .unwrap_or_else(|| panic!("the register folds it: {register}"));
    assert!(!above.contains("box-d/ivan"), "{register}");
    assert!(under.contains("retired; register it again"), "{register}");

    // One who holds a grant on a retired agent alone has it under the line.
    let revoked = host::grant_remove(s, &bea_id, "observer", Some(&jane), None).await;
    assert!(revoked.ok, "{}", revoked.value);
    let list = page(&rig.app, "/agents", &bea).await;
    assert!(
        list.contains("You hold no grant on an agent that is in use."),
        "{list}"
    );
    assert!(list.contains("<summary>1 retired</summary>"), "{list}");
}

/// **The Agents list is the Agents tab's one page** (Spec 2.8; the
/// operator's words of 2026-11-27: "on the first tab we should have a list
/// of agents and teh create new agent button that is all"). An admin's
/// names every agent and every open setup, by name, each with one plain
/// state word, sorted by name, and holds one button, Make an agent,
/// which opens the Pair step, and nothing else. A setup's row opens its
/// declaration: its Pair page while it waits for its appliance, its
/// Models page once paired, confirmed or not. An agent no setup names
/// opens its own page under a grant and its row on the register without
/// one. **A load state is said only under a grant.** A person who is not an
/// admin sees the agents they hold a grant on, each opening its own page,
/// and no button. `GET /setup`, Declarations, leads to the list.
///
/// Perturbations: say the load state without a grant, and jane reads
/// loaded to the admin; drop the button's admin condition, and bea's page
/// holds it; open an admin's setup row at its agent page, and mara's row
/// fails; leave the setups in their pairing step out, and otto is missing;
/// list every open setup as a row of its own, paired ones too, and the
/// count of rows fails, since a paired agent is one row; drop the retired row's
/// note, and it is missing; keep a confirmed setup's step as the word
/// (measured 2026-12-30), and an unloaded mara reads confirmed and not
/// ready.
#[tokio::test]
async fn the_agents_list_names_each_agent_by_one_word_and_opens_its_declaration() {
    let Some(rig) = rig().await else {
        return;
    };
    let s = rig.store();
    let (ada_id, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (bea_id, bea) = signed_in(&rig.app, s, &mut authenticator(), "bea").await;
    let mut setups = std::collections::HashMap::new();
    for name in ["otto", "karl", "lena", "mara"] {
        let (_, _, setup) = crate::setup_tests::begin(s, &ada, name).await;
        let setup = setup.expect("a setup opens");
        if name != "otto" {
            crate::setup_tests::paired(s, &setup).await;
        }
        setups.insert(name, setup);
    }
    let agent_of = async |name: &str| -> String {
        sqlx::query_scalar("SELECT agent_id FROM agent_setup WHERE setup_id = $1")
            .bind(&setups[name])
            .fetch_one(&s.pool)
            .await
            .unwrap()
    };
    let mara = agent_of("mara").await;
    sqlx::query("UPDATE agent_setup SET turn_context = 'continuous' WHERE setup_id = $1")
        .bind(&setups["lena"])
        .execute(&s.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE agent_setup SET state = 'confirmed' WHERE setup_id = $1")
        .bind(&setups["mara"])
        .execute(&s.pool)
        .await
        .unwrap();
    let (jane, _) = rig.register(&ada, "box-c", "jane").await;
    let (ivan, _) = rig.register(&ada, "box-d", "ivan").await;
    let (status, _, answer) = send_as(
        &rig.app,
        "POST",
        "/admin/agents/retire",
        Some(form(&[("agent", &ivan)])),
        &ada,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    // **A name retired and registered again** is two rows of one box and
    // name: the live row in the list, the retired one folded under it,
    // saying so and naming its identity beside its label.
    let (ivan_again, _) = rig.register(&ada, "box-d", "ivan").await;
    assert_ne!(ivan_again, ivan);
    for agent in [&jane, &mara] {
        sqlx::query(
            "UPDATE agent SET load_state = 'loaded', load_state_at = now() WHERE agent_id = $1",
        )
        .bind(agent)
        .execute(&s.pool)
        .await
        .unwrap();
    }
    for (person, agent) in [(&ada_id, &mara), (&bea_id, &mara)] {
        let granted = host::grant_add(s, person, "observer", Some(agent), None).await;
        assert!(granted.ok, "{}", granted.value);
    }

    let row = |href: &str, label: &str, state: &str| {
        format!("<td><a href=\"{href}\">{label}</a></td>\n      <td>{state}</td>")
    };
    // An agent the person holds a grant on opens its Talk from its row (Spec
    // 6.6).
    let talked = |href: &str, label: &str, state: &str, agent: &str| {
        let talk = format!(
            "<a class=\"btn\" href=\"/workbench/talk/{agent}\" aria-label=\"Talk to {label}\">Talk</a>"
        );
        row(href, label, state).replacen("</a></td>", &format!("</a> {talk}</td>"), 1)
    };
    // **An agent's row carries its status** beside its word (Spec 2.14, the
    // operator's walk of 2026-12-10): no connector stands in this rig, so
    // every agent reads as not connected, and
    // mara's state as the last word of it; a waiting setup and a retired row carry none.
    let off = |state: &str| format!("{state} <span class=\"status hold\">not connected</span>");
    let retired = format!(
        "<td><a href=\"/admin/agents\">box-d/ivan</a> <span class=\"mono\">retired, {ivan}</span></td>\n      <td>retired</td>"
    );
    let in_order = |page: &str, rows: &[String]| {
        let mut from = 0;
        for want in rows {
            let at = page[from..]
                .find(want.as_str())
                .unwrap_or_else(|| panic!("{want} after {from}: {page}"));
            from += at + want.len();
        }
    };
    let main = |page: &str| page[page.find("<main").unwrap()..].to_owned();

    let list = page(&rig.app, "/agents", &ada).await;
    crate::surfaces::assert_framed(&list);
    in_order(
        &list,
        &[
            row("/admin/agents", "box-d/ivan", &off("registered")),
            row("/admin/agents", "box-c/jane", &off("registered")),
            row(
                &format!("/workbench/make/{}", setups["karl"]),
                "box-karl/karl",
                &off("paired"),
            ),
            row(
                &format!("/workbench/make/{}", setups["lena"]),
                "box-lena/lena",
                &off("declaring"),
            ),
            talked(
                &format!("/workbench/make/{}", setups["mara"]),
                "box-mara/mara",
                &off("loaded when last heard"),
                &mara,
            ),
            row(
                &format!("/pair/{}", setups["otto"]),
                "otto",
                "waiting for its appliance",
            ),
            "<summary>1 retired</summary>".to_owned(),
            retired.clone(),
        ],
    );
    let body = main(&list);
    assert_eq!(
        body.matches("<tr>").count(),
        9,
        "six rows, the retired one, and two heads: {body}"
    );
    assert_eq!(
        body.matches(r#"<section class="pane">"#).count(),
        1,
        "{body}"
    );
    assert_eq!(body.matches("<form").count(), 1, "one button: {body}");
    assert!(
        body.contains(r#"<form method="get" action="/workbench/make"><button type="submit">Make an agent</button></form>"#),
        "{body}"
    );

    // **A made agent reads ready, and not its setup's last step**: a
    // confirmed setup stands under it for good. Not connected, its state is
    // the last word.
    for (connected, state, status) in [
        (true, "ready", "gate-con down"),
        (false, "not loaded when last heard", "not connected"),
    ] {
        sqlx::query(
            "UPDATE agent SET load_state = 'unloaded', admin_connected = $2 WHERE agent_id = $1",
        )
        .bind(&mara)
        .bind(connected)
        .execute(&s.pool)
        .await
        .unwrap();
        let list = page(&rig.app, "/agents", &ada).await;
        in_order(
            &list,
            &[talked(
                &format!("/workbench/make/{}", setups["mara"]),
                "box-mara/mara",
                &format!("{state} <span class=\"status hold\">{status}</span>"),
                &mara,
            )],
        );
    }
    sqlx::query("UPDATE agent SET load_state = 'loaded' WHERE agent_id = $1")
        .bind(&mara)
        .execute(&s.pool)
        .await
        .unwrap();

    // Without a grant mara's word comes from its setup, confirmed; with
    // one on jane, jane's row opens its page and says its load state.
    let revoked = host::grant_remove(s, &ada_id, "observer", Some(&mara), None).await;
    assert!(revoked.ok, "{}", revoked.value);
    let granted = host::grant_add(s, &ada_id, "observer", Some(&jane), None).await;
    assert!(granted.ok, "{}", granted.value);
    let list = page(&rig.app, "/agents", &ada).await;
    in_order(
        &list,
        &[
            talked(
                &format!("/agents/{jane}"),
                "box-c/jane",
                &off("loaded when last heard"),
                &jane,
            ),
            row(
                &format!("/workbench/make/{}", setups["mara"]),
                "box-mara/mara",
                &off("confirmed"),
            ),
        ],
    );

    // A person without the admin grant: the agents they hold a grant on,
    // each opening its own page, and no button.
    let list = page(&rig.app, "/agents", &bea).await;
    let body = main(&list);
    assert!(
        body.contains(&talked(
            &format!("/agents/{mara}"),
            "box-mara/mara",
            &off("loaded when last heard"),
            &mara
        )),
        "{body}"
    );
    assert_eq!(
        body.matches("<tr>").count(),
        2,
        "one row and the head: {body}"
    );
    assert!(!body.contains("<form"), "{body}");
    assert!(!body.contains("Make an agent"), "{body}");

    let (status, headers, _) = send_as(&rig.app, "GET", "/setup", None, &ada).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(headers[axum::http::header::LOCATION], "/agents");
}

/// **Every page declares its tab and sub-tab**: each page an admin opens
/// marks the tab and the sub-tab it belongs to, and every page a surface
/// serves names a sub-tab whose tab the table holds, or is a page without
/// a session.
#[tokio::test]
async fn every_page_declares_its_tab_and_sub_tab() {
    let Some(rig) = rig().await else {
        return;
    };
    let s = rig.store();
    let (ada_id, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (status, _, handover) = send_as(
        &rig.app,
        "POST",
        "/admin/agents/register",
        Some(form(&[("box", "box-a"), ("name", "karl")])),
        &ada,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{handover}");
    let karl: String = sqlx::query_scalar("SELECT agent_id FROM agent WHERE name = 'karl'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    let granted = host::grant_add(s, &ada_id, "observer", Some(&karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (_, _, setup) = crate::setup_tests::begin(rig.store(), &ada, "otto").await;
    let setup = setup.expect("a setup opens");
    crate::setup_tests::paired(s, &setup).await;

    let mut pages = Vec::new();
    for uri in [
        "/admin/agents",
        "/agents",
        &format!("/agents/{karl}"),
        "/record",
        "/admin/persons",
        "/admin/grants",
        "/admin/hugging-face",
        "/passkeys",
        &format!("/pair/{setup}"),
        &format!("/setup/{setup}/adapter"),
        &format!("/workbench/make/{setup}"),
        "/workbench/make",
    ] {
        pages.push((uri.to_owned(), page(&rig.app, uri, &ada).await));
    }
    pages.insert(1, ("the hand-over".to_owned(), handover));
    let want = [
        ("IAM", Some("Register")),
        ("IAM", Some("Register")),
        ("Agents", Some("Agents")),
        ("Agents", Some("Agents")),
        ("Operations", Some("The Record")),
        ("IAM", Some("Persons")),
        ("IAM", Some("Grants")),
        ("IAM", Some("Hugging Face")),
        ("IAM", Some("Passkeys")),
        ("Agents", Some("Agents")),
        ("Agents", Some("Agents")),
        ("Agents", Some("Workbench")),
        ("Agents", Some("Workbench")),
    ];
    assert_eq!(pages.len(), want.len());
    for ((uri, page), (tab, sub)) in pages.iter().zip(want) {
        let (top, second) = bar(page);
        assert_eq!(current(&top), [tab], "{uri}: the tab");
        assert_eq!(
            second.map(|r| current(&r)),
            sub.map(|s| vec![s.to_owned()]),
            "{uri}: the sub-tab"
        );
    }

    // Every `here` a surface declares names a sub-tab of a tab, or a page
    // without a session.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/surfaces");
    let mut seen = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        for (at, _) in source.match_indices("here: \"") {
            let rest = &source[at + "here: \"".len()..];
            let here = &rest[..rest.find('"').unwrap()];
            seen += 1;
            assert!(
                !crate::surfaces::tab_of(here).is_empty()
                    || ["sign-in", "enroll", "refused"].contains(&here),
                "{}: the page `{here}` names no tab",
                path.display()
            );
        }
    }
    assert!(seen >= 16, "the scan read the surfaces' pages ({seen})");
}

/// **The register's form fills a name of the register's grammar alone**,
/// from its `name` query, and leaves the field empty otherwise.
#[tokio::test]
async fn the_registers_form_fills_a_name_of_its_grammar_alone() {
    let Some(rig) = rig().await else {
        return;
    };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;

    for (uri, filled) in [
        ("/admin/agents?name=karl", "karl"),
        ("/admin/agents?name=box-a%2Fkarl", ""),
        ("/admin/agents?name=", ""),
        ("/admin/agents", ""),
    ] {
        let (status, _, page) = send_as(&rig.app, "GET", uri, None, &ada).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {page}");
        assert!(
            page.contains(&format!(
                r#"<input id="name" type="text" name="name" value="{filled}""#
            )),
            "{uri}: the name field holds {filled:?}: {page}"
        );
    }
}

/// **The retired screens answer not found** (the Planner's brief of
/// 2026-11-28, part 5): the declaration screen's bare routes and the SSH
/// keys page's, to an admin, each 404 as any path no surface serves. Each
/// is a request the retired route answered otherwise (a page, a redirect
/// or a refusal), so each case can fail.
///
/// Perturbation: serve `/declarations` again, or `/admin/ssh-key`, and its
/// case answers.
#[tokio::test]
async fn the_retired_screens_answer_not_found() {
    let Some(rig) = rig().await else {
        return;
    };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    for (method, uri) in [
        ("GET", "/declarations"),
        ("GET", "/declarations/new"),
        ("POST", "/declarations"),
        ("GET", "/admin/ssh-key"),
        ("POST", "/admin/ssh-key"),
    ] {
        let body = (method == "POST").then(|| form(&[("line", "x")]));
        let (status, _, page) = send_as(&rig.app, method, uri, body, &ada).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}: {page}");
    }
}

/// The hand-over page's way forward, its text.
fn way_forward(page: &str) -> String {
    let next = &page[page.find(r#"<p class="next">"#).expect("a way forward")..];
    next[..next.find("</p>").unwrap()].to_owned()
}

/// **The hand-over leads on to the agent's page where the admin holds a
/// grant on it, and otherwise says why not**, linking to Grants; both say
/// what is done on the box between the two steps.
#[tokio::test]
async fn the_hand_over_leads_on_to_the_agents_page_or_says_why_not() {
    let Some(rig) = rig().await else {
        return;
    };
    let s = rig.store();
    let (ada_id, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (status, _, page) = send_as(
        &rig.app,
        "POST",
        "/admin/agents/register",
        Some(form(&[("box", "box-a"), ("name", "karl")])),
        &ada,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let karl: String = sqlx::query_scalar("SELECT agent_id FROM agent WHERE name = 'karl'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    let next = way_forward(&page);
    assert!(
        next.contains(r#"href="/admin/grants""#)
            && text(&next).contains("you hold none")
            && !next.contains("/agents/ag-"),
        "no grant: Grants, and why: {next}"
    );
    assert!(text(&next).contains("install both configs"), "{next}");

    let granted = host::grant_add(s, &ada_id, "observer", Some(&karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, _, page) = send_as(
        &rig.app,
        "POST",
        "/admin/agents/rotate",
        Some(form(&[("agent", &karl)])),
        &ada,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let next = way_forward(&page);
    assert!(
        next.contains(&format!(r#"href="/agents/{karl}""#))
            && !next.contains("/admin/grants")
            && text(&next).contains("Next, Run"),
        "a grant: the agent's page: {next}"
    );
    assert!(text(&next).contains("install both configs"), "{next}");
}

/// The rail's links: each linked mark as its numeral and name, with its
/// address.
fn rail_links(page: &str) -> Vec<(String, String)> {
    let start = page.find(r#"<nav class="rail""#).expect("a rail");
    let nav = &page[start..start + page[start..].find("</nav>").unwrap()];
    nav.split(r#"<a class="step" href=""#)
        .skip(1)
        .map(|link| {
            let href = link[..link.find('"').unwrap()].to_owned();
            let mark = link.split("<b>").nth(1).unwrap();
            let (number, rest) = mark.split_once("</b> ").unwrap();
            let name = rest.split('<').next().unwrap();
            (format!("{number} {name}"), href)
        })
        .collect()
}

/// A paragraph of the page by its class, its text and its markup, or none.
fn paragraph(page: &str, class: &str) -> Option<String> {
    let at = page.find(&format!(r#"<p class="{class}">"#))?;
    let p = &page[at..];
    Some(p[..p.find("</p>").unwrap()].to_owned())
}

/// **The agent page leads on to The Record, and links no retired screen**:
/// The Record for every reader, saying it is the whole record and not this
/// agent's. No screen writes a declaration now (the Planner's brief of
/// 2026-11-28, part 5), so no way back to one stands, whether a declaration
/// is saved under the name or not. No mark of the rail is a link, an
/// admin's page no other: the register is named Register and nothing else
/// (the operator's word of 2026-12-31).
#[tokio::test]
async fn the_agent_page_leads_on_to_record_and_links_no_retired_screen() {
    let Some(rig) = rig().await else {
        return;
    };
    let s = rig.store();
    let (ada_id, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (karl, _) = rig.register(&ada, "box-a", "karl").await;
    let (bea_id, bea) = signed_in(&rig.app, s, &mut authenticator(), "bea").await;
    for person in [&ada_id, &bea_id] {
        let granted = host::grant_add(s, person, "observer", Some(&karl), None).await;
        assert!(granted.ok, "{}", granted.value);
    }
    let page_of = async |session: &str| {
        let (status, _, page) =
            send_as(&rig.app, "GET", &format!("/agents/{karl}"), None, session).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        page
    };

    let page = page_of(&bea).await;
    let onward = paragraph(&page, "next").expect("the way on");
    assert!(
        onward.contains(r#"href="/record""#)
            && text(&onward)
                .replace(" ,", ",")
                .starts_with("Onward: The Record,")
            && text(&onward).contains("not filtered by this agent"),
        "{onward}"
    );
    assert!(paragraph(&page, "back").is_none(), "{page}");
    assert!(rail_links(&page).is_empty(), "{page}");
    assert_eq!(rail(&page).len(), 8, "{page}");

    let admins = async || {
        let page = page_of(&ada).await;
        assert!(paragraph(&page, "next").is_some(), "{page}");
        assert!(paragraph(&page, "back").is_none(), "{page}");
        assert!(rail_links(&page).is_empty(), "no stage is a screen: {page}");
        assert_eq!(rail(&page).len(), 8, "{page}");
        assert!(!page.contains("/declarations"), "{page}");
        page
    };
    admins().await;

    // Two versions of karl's lineage and another lineage: the pane names
    // the head, and still nothing links a retired screen.
    let first = save(rig.store(), &ada, None, posted(&[], &[])).await;
    save(
        rig.store(),
        &ada,
        Some(&first),
        posted(&[("sampler.seed", "7")], &[]),
    )
    .await;
    save(rig.store(), &ada, None, posted(&[("name", "jane")], &[])).await;
    let page = admins().await;
    assert!(
        page.contains("The declaration saved under the name karl: version 2"),
        "{page}"
    );
}

/// A theme post with the headers htmx sends, or without them.
async fn post_theme(app: &axum::Router, theme: &str, htmx: bool) -> axum::response::Response {
    use tower::ServiceExt;
    let mut request = axum::http::Request::builder()
        .method("POST")
        .uri("/theme")
        .header(axum::http::header::ORIGIN, crate::passkeys_tests::ORIGIN)
        .header(
            axum::http::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        );
    if htmx {
        request = request.header("HX-Request", "true");
    }
    app.clone()
        .oneshot(
            request
                .body(axum::body::Body::from(form(&[("theme", theme)])))
                .unwrap(),
        )
        .await
        .unwrap()
}

/// **The theme is chosen in the masthead and drawn by the server** (Spec
/// 2.8; the Planner's brief of 2026-11-28, part 6): every page carries the
/// drop-down at the masthead's right, with or without a session; a post
/// keeps dark or light in the browser's cookie, or clears it for auto,
/// answering htmx with a reload and the form alone with a redirect, and
/// refusing any other value; and a page leaves the server with `data-theme`
/// on its root and the choice selected, auto setting no attribute. A
/// stored older theme is drawn as the theme of its kind, and is never kept
/// from a post.
///
/// Perturbation: drop the layer's call from `script_policy`, and a page
/// with the cookie leaves with no theme; keep any value posted, and the
/// odd one is kept; drop the drop-down from the page without a session,
/// and the sign-in page has none.
#[tokio::test]
async fn the_theme_is_chosen_in_the_masthead_and_drawn_by_the_server() {
    let Some(rig) = rig().await else {
        return;
    };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;

    let answer = post_theme(&rig.app, "light", true).await;
    assert_eq!(answer.status(), StatusCode::NO_CONTENT);
    assert_eq!(answer.headers()["hx-refresh"], "true");
    let cookie = answer.headers()[axum::http::header::SET_COOKIE]
        .to_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        cookie,
        "__Host-weaver_theme=light; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age=31536000"
    );
    let answer = post_theme(&rig.app, "auto", false).await;
    assert_eq!(answer.status(), StatusCode::SEE_OTHER);
    assert_eq!(answer.headers()[axum::http::header::LOCATION], "/");
    assert!(
        answer.headers()[axum::http::header::SET_COOKIE]
            .to_str()
            .unwrap()
            .ends_with("Max-Age=0")
    );
    for odd in ["Light", "solarized", "", "dark; Path=/x", "slate", "paper"] {
        let answer = post_theme(&rig.app, odd, true).await;
        assert_eq!(answer.status(), StatusCode::BAD_REQUEST, "{odd}");
        assert!(
            !answer
                .headers()
                .contains_key(axum::http::header::SET_COOKIE),
            "{odd}"
        );
    }

    let karl = format!("{ada}; __Host-weaver_theme=umber");
    // umber, an older dark, is drawn as Dark.
    for uri in ["/agents", "/record", "/admin/persons"] {
        let (status, headers, page) = send_as(&rig.app, "GET", uri, None, &karl).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {page}");
        assert!(
            page.contains(r#"<html lang="en" data-theme="dark">"#),
            "{uri}: {page}"
        );
        assert!(
            page.contains(r#"<option value="dark" selected>Dark</option>"#),
            "{uri}: {page}"
        );
        for other in ["auto", "light"] {
            assert!(
                !page.contains(&format!(r#"<option value="{other}" selected>"#)),
                "{uri}: {other}"
            );
        }
        assert_eq!(headers["content-security-policy"], "script-src 'self'");
    }
    let (_, _, page) = send_as(&rig.app, "GET", "/agents", None, &ada).await;
    assert!(
        page.contains(r#"<html lang="en">"#) && !page.contains("data-theme"),
        "{page}"
    );
    assert!(
        page.contains(r#"<option value="auto" selected>Auto</option>"#),
        "{page}"
    );
    let masthead = &page[page.find(r#"<nav class="masthead">"#).unwrap()..];
    let masthead = &masthead[..masthead.find("</nav>").unwrap()];
    assert!(
        masthead.find(r#"<select name="theme""#).unwrap() < masthead.find("Sign out").unwrap(),
        "the theme stands at the right, before the person: {masthead}"
    );

    let (status, _, page) = send_as(
        &rig.app,
        "GET",
        "/sign-in",
        None,
        "none; __Host-weaver_theme=paper",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains(r#"<html lang="en" data-theme="light">"#)
            && page.contains(r#"<option value="light" selected>Light</option>"#),
        "a page without a session carries the choice, paper drawn as Light: {page}"
    );
    // A fragment carries neither the root nor the drop-down.
    let (_, _, fragment) = send_as(&rig.app, "GET", "/availability", None, &karl).await;
    assert!(
        !fragment.contains("<html") && !fragment.contains("data-theme"),
        "{fragment}"
    );
}
