//! The programs that may talk to an agent (`src/surfaces/programs.rs`,
//! `src/store/programs.rs`, migration `0094`; Spec 2.18): who sees them, who
//! makes, renews and ends one, that a key is shown once and never kept, and
//! what the store refuses by itself. Each test runs on a database of its own.

use axum::http::{StatusCode, header};

use crate::admin_tests::{admin, form, send_as, signed_in};
use crate::grants_tests::{agent, audited, host_grant};
use crate::passkeys_tests::{app, authenticator, passkeys};
use crate::sign_in_tests::rows;
use crate::store::Store;
use crate::store::identity::digest;
use crate::store::programs::{By, KEY_BEGINS, MOST_ON_AN_AGENT, Refusal};
use crate::store::read::tests::fresh_store;

/// The key that a shown-once answer carries.
fn key_in(page: &str) -> String {
    let at = page.find("<code>").expect("a key is shown") + "<code>".len();
    let key = page[at..at + page[at..].find("</code>").unwrap()].to_owned();
    assert!(key.starts_with(KEY_BEGINS) && key.len() == KEY_BEGINS.len() + 64);
    key
}

async fn post(
    app: &axum::Router,
    uri: &str,
    ask: &[(&str, &str)],
    session: &str,
) -> (StatusCode, axum::http::HeaderMap, String) {
    send_as(app, "POST", uri, Some(form(ask)), session).await
}

/// The program of that name that stands on the agent, and its version.
async fn named(s: &Store, agent: &str, name: &str) -> (String, String) {
    let all = s.programs_on(&agent.parse().unwrap()).await.unwrap();
    let p = all.into_iter().find(|p| p.name == name).expect("it stands");
    (p.program_id, p.version.to_string())
}

async fn key_digest(s: &Store, program: &str) -> String {
    sqlx::query_scalar("SELECT key_digest FROM program WHERE program_id = $1")
        .bind(program)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// **The page is for who may talk to the agent**: a person with no grant is
/// answered as for an agent that is not there, one whose roles carry no
/// `turn` is told so, and each write's refusal is one record, with nothing
/// made.
#[tokio::test]
async fn only_who_may_talk_to_the_agent_sees_and_makes_its_programs() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let ag = agent(s, "one").await;
    let (bea, talks) = signed_in(&app, s, &mut authenticator(), "bea").await;
    let (dot, reads) = signed_in(&app, s, &mut authenticator(), "dot").await;
    let (_, none) = signed_in(&app, s, &mut authenticator(), "eve").await;
    host_grant(s, &bea, "operator", Some(&ag)).await;
    host_grant(s, &dot, "observer", Some(&ag)).await;
    let uri = format!("/agents/{ag}/programs");
    let ask = [("name", "example"), ("day_most", "5")];
    for (who, session, status) in [
        ("an observer", &reads, StatusCode::FORBIDDEN),
        ("no grant", &none, StatusCode::NOT_FOUND),
    ] {
        let (got, _, _) = send_as(&app, "GET", &uri, None, session).await;
        assert_eq!(got, status, "{who} reads");
        let (got, _, _) = post(&app, &uri, &ask, session).await;
        assert_eq!(got, status, "{who} makes");
    }
    assert_eq!(rows(s, "SELECT count(*) FROM program").await, 0);
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM audit WHERE action = 'program make' AND refusal IS NOT NULL \
             AND target_kind = 'program'"
        )
        .await,
        2,
        "each write's refusal is one record, and a read's is none"
    );
    let (status, _, page) = send_as(&app, "GET", &uri, None, &talks).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    crate::surfaces::assert_framed(&page);
    assert!(page.contains("No program talks to this agent."), "{page}");
}

/// **A key is shown once and kept as its digest**: the answer that makes a
/// program carries it under `no-store`, the page never does again, a new key
/// takes its place, and no record holds either.
#[tokio::test]
async fn a_key_is_shown_once_and_a_new_one_ends_the_old() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let ag = agent(s, "one").await;
    let (bea, session) = signed_in(&app, s, &mut authenticator(), "bea").await;
    host_grant(s, &bea, "operator", Some(&ag)).await;
    let uri = format!("/agents/{ag}/programs");
    let (status, headers, shown) = post(
        &app,
        &uri,
        &[("name", " example "), ("day_most", "5")],
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert!(headers.get(header::LOCATION).is_none(), "in no address");
    crate::surfaces::assert_framed(&shown);
    let key = key_in(&shown);
    let (program, version) = named(s, &ag, "example").await;
    assert_eq!(key_digest(s, &program).await, digest(&key));
    assert_eq!(
        audited(s, &bea, "program", &program, "program make").await,
        (1, 1, 0)
    );
    let (_, _, page) = send_as(&app, "GET", &uri, None, &session).await;
    assert!(
        page.contains("<td>example</td>") && !page.contains(&key),
        "{page}"
    );
    assert!(page.contains("0 of 5"), "{page}");

    let renew = format!("{uri}/{program}/key");
    let (status, headers, shown) = post(&app, &renew, &[("version", &version)], &session).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    let second = key_in(&shown);
    assert_ne!(key, second);
    assert_eq!(
        key_digest(s, &program).await,
        digest(&second),
        "the old one ended"
    );
    // The version the page read has moved, so a second press makes none.
    let (status, _, _) = post(&app, &renew, &[("version", &version)], &session).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(key_digest(s, &program).await, digest(&second));
    assert_eq!(
        audited(s, &bea, "program", &program, "program key").await,
        (2, 1, 1)
    );
    for kept in [&key, &second, &digest(&key), &digest(&second)] {
        let holding: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit a WHERE strpos(row_to_json(a)::text, $1) > 0",
        )
        .bind(kept)
        .fetch_one(&s.pool)
        .await
        .unwrap();
        assert_eq!(holding, 0, "no record holds a key or its digest");
    }
}

/// **An owner alone changes a program, and an admin may end any**: another
/// person who may talk to the agent is refused with one record, and the admin
/// needs no grant on it. An ended program is gone from the page, its key
/// stays a digest that nothing takes, and its name is free again.
#[tokio::test]
async fn its_owner_changes_a_program_and_its_owner_or_an_admin_ends_it() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let ag = agent(s, "one").await;
    let (ada, admins) = admin(&app, s, &mut authenticator(), "ada").await;
    let (bea, session) = signed_in(&app, s, &mut authenticator(), "bea").await;
    let (cal, other) = signed_in(&app, s, &mut authenticator(), "cal").await;
    let grant = host_grant(s, &bea, "operator", Some(&ag)).await;
    host_grant(s, &cal, "operator", Some(&ag)).await;
    let uri = format!("/agents/{ag}/programs");
    let ask = [("name", "example"), ("day_most", "5")];
    let (status, _, _) = post(&app, &uri, &ask, &session).await;
    assert_eq!(status, StatusCode::OK);
    // One name stands once on an agent, whatever its case.
    let twin = [("name", "Example"), ("day_most", "5")];
    let (status, _, _) = post(&app, &uri, &twin, &other).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (program, version) = named(s, &ag, "example").await;

    let (_, _, page) = send_as(&app, "GET", &uri, None, &other).await;
    assert!(
        page.contains("example") && !page.contains(&program),
        "no write is offered: {page}"
    );
    let day = [("version", version.as_str()), ("day_most", "7")];
    for (what, ask) in [("day", &day[..]), ("key", &day[..1]), ("end", &[][..])] {
        let (status, _, _) = post(&app, &format!("{uri}/{program}/{what}"), ask, &other).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{what}");
    }
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM audit WHERE refusal = 'not its owner'"
        )
        .await,
        3
    );
    let (status, _, _) = post(&app, &format!("{uri}/{program}/day"), &day, &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let row = s.program(&program).await.unwrap().unwrap();
    assert_eq!((row.day_most, row.owner_may), (7, true));

    // The owner's right goes: the program says so, and only an end is left.
    let mut tx = s.identity_transaction().await.unwrap();
    let v: i64 = sqlx::query_scalar("SELECT version FROM role_grant WHERE grant_id = $1")
        .bind(&grant)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert!(
        crate::store::identity::revoke_grant(&mut tx, &grant, None, v)
            .await
            .unwrap()
    );
    tx.commit().await.unwrap();
    assert!(!s.program(&program).await.unwrap().unwrap().owner_may);
    let version = row.version.to_string();
    let key = format!("{uri}/{program}/key");
    let (status, _, _) = post(&app, &key, &[("version", &version)], &session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // The agent's page is not theirs to open, and the store still names it.
    let without = async |who: &str| s.programs_without_a_right(who).await.unwrap().len();
    assert_eq!((without(&bea).await, without(&cal).await), (1, 0));
    let (status, headers, _) = post(&app, &format!("{uri}/{program}/end"), &[], &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "its owner may still end it");
    assert_eq!(headers[header::LOCATION], "/agents", "a page of theirs");
    assert_eq!(without(&bea).await, 0);
    assert_eq!(
        audited(s, &bea, "program", &program, "program end").await,
        (1, 1, 0)
    );

    // Its name is free, and an admin ends the next from the roles page.
    let (status, _, _) = post(&app, &uri, &twin, &other).await;
    assert_eq!(status, StatusCode::OK);
    let (second, _) = named(s, &ag, "Example").await;
    let (status, _, _) = post(&app, "/admin/programs/end", &[("program", &second)], &other).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "an admin's write alone");
    let (_, _, page) = send_as(&app, "GET", "/admin/grants", None, &admins).await;
    assert!(page.contains(&second) && !page.contains(&program), "{page}");
    assert!(!page.contains("agent retired"), "{page}");
    sqlx::query("UPDATE agent SET gate_state = 'revoked', admin_state = 'revoked'")
        .execute(&s.pool)
        .await
        .unwrap();
    let (_, _, page) = send_as(&app, "GET", "/admin/grants", None, &admins).await;
    let row = &page[page.find("<td>Example</td>").expect("the program's row")..];
    let row = &row[..row.find("</tr>").unwrap()];
    assert!(row.contains("agent retired"), "{row}");
    let end = [("program", second.as_str())];
    let (status, _, _) = post(&app, "/admin/programs/end", &end, &admins).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let (status, _, _) = post(&app, "/admin/programs/end", &end, &admins).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "ended once");
    assert_eq!(
        audited(s, &ada, "program", &second, "program end").await,
        (1, 1, 0)
    );
    assert!(s.standing_programs().await.unwrap().is_empty());
}

/// **What is no name and no count is refused before any record.**
#[tokio::test]
async fn a_name_and_a_days_count_are_judged_before_any_record() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let ag = agent(s, "one").await;
    let (bea, session) = signed_in(&app, s, &mut authenticator(), "bea").await;
    host_grant(s, &bea, "operator", Some(&ag)).await;
    let uri = format!("/agents/{ag}/programs");
    let long = "x".repeat(65);
    for (name, day) in [
        ("", "5"),
        ("two\nlines", "5"),
        ("two\u{2028}lines", "5"),
        ("turned\u{202e}about", "5"),
        ("\u{ad}", "5"),
        ("exam\u{ad}ple", "5"),
        ("\u{3164}", "5"),
        ("tagged\u{e0041}", "5"),
        (long.as_str(), "5"),
        ("example", "0"),
        ("example", "100001"),
        ("example", "many"),
    ] {
        let ask = [("name", name), ("day_most", day)];
        let (status, _, _) = post(&app, &uri, &ask, &session).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name:?} {day}");
    }
    assert_eq!(
        rows(s, "SELECT count(*) FROM audit WHERE action LIKE 'program%'").await,
        0
    );
    // The bounds themselves are taken, sixty-four characters of two bytes.
    let wide = "\u{e9}".repeat(64);
    let ask = [("name", wide.as_str()), ("day_most", "100000")];
    let (status, _, _) = post(&app, &uri, &ask, &session).await;
    assert_eq!(status, StatusCode::OK);
}

/// **The store asks for the right again, inside its own transaction**, and
/// holds the bound on an agent's programs: a grant that ended after the page
/// read it leaves nothing made.
#[tokio::test]
async fn the_store_checks_the_right_and_the_bound_by_itself() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let ag = agent(s, "one").await;
    let (bea, _) = signed_in(&app, s, &mut authenticator(), "bea").await;
    let session_id: i64 = sqlx::query_scalar("SELECT session_id FROM session WHERE person_id = $1")
        .bind(&bea)
        .fetch_one(&s.pool)
        .await
        .unwrap();
    let id: crate::store::AgentId = ag.parse().unwrap();
    let by = By {
        session_id,
        person: &bea,
    };
    let made = async |name: &str| {
        let program = s.mint_key("pg").await.unwrap();
        let principal = crate::store::audit::Principal::Person {
            person_id: &bea,
            method: crate::store::audit::PersonMethod::Session,
        };
        let target = crate::store::audit::Target::Program(&program);
        let first = s
            .audit_first(principal, target, "program make")
            .await
            .unwrap();
        s.make_program(by, &first, &program, &id, name, 5)
            .await
            .unwrap()
            .map(|_| ())
    };
    assert_eq!(made("early").await, Err(Refusal::AuthorityGone));
    host_grant(s, &bea, "operator", Some(&ag)).await;
    for n in 0..MOST_ON_AN_AGENT {
        assert_eq!(made(&format!("p{n}")).await, Ok(()));
    }
    assert_eq!(made("one more").await, Err(Refusal::Full));
    assert_eq!(made("P0").await, Err(Refusal::NameHeld));
    // **Another person who may talk to the agent changes nothing**, asked of
    // the store itself, past the page that refuses it first.
    let (cal, _) = signed_in(&app, s, &mut authenticator(), "cal").await;
    host_grant(s, &cal, "operator", Some(&ag)).await;
    let cals: i64 = sqlx::query_scalar("SELECT session_id FROM session WHERE person_id = $1")
        .bind(&cal)
        .fetch_one(&s.pool)
        .await
        .unwrap();
    let (program, version) = named(s, &ag, "p0").await;
    let other = By {
        session_id: cals,
        person: &cal,
    };
    let (none, version) = ("au-0000000000000000", version.parse().unwrap());
    assert_eq!(
        s.set_program_day(other, none, &program, version, 9)
            .await
            .unwrap(),
        Err(Refusal::AuthorityGone)
    );
    assert_eq!(
        s.end_program(other, none, &program).await.unwrap(),
        Err(Refusal::AuthorityGone)
    );
    // **Its owner's own change asks for their right again**, and a disabled
    // owner's program may not talk.
    let owners_may = async || s.program(&program).await.unwrap().unwrap().owner_may;
    let run = async |sql: &'static str| {
        sqlx::query(sql).bind(&bea).execute(&s.pool).await.unwrap();
    };
    assert!(owners_may().await);
    run("UPDATE person SET enabled = false WHERE person_id = $1").await;
    assert!(!owners_may().await, "a disabled owner may not");
    run("UPDATE person SET enabled = true WHERE person_id = $1").await;
    assert!(owners_may().await);
    run("UPDATE role_grant SET revoked_at = now() WHERE person_id = $1").await;
    let before = key_digest(s, &program).await;
    let renewed = s.renew_program_key(by, none, &program, version).await;
    assert_eq!(renewed.unwrap().map(|_| ()), Err(Refusal::AuthorityGone));
    let set = s.set_program_day(by, none, &program, version, 9).await;
    assert_eq!(set.unwrap(), Err(Refusal::AuthorityGone));
    assert_eq!(key_digest(s, &program).await, before, "the key stands");
    sqlx::query("UPDATE session SET closed_at = now() WHERE session_id = $1")
        .bind(session_id)
        .execute(&s.pool)
        .await
        .unwrap();
    assert_eq!(
        s.end_program(by, "au-0000000000000000", &program)
            .await
            .unwrap(),
        Err(Refusal::AuthorityGone),
        "a closed session ends nothing"
    );
}

/// **The audit's `program` principal names its program and its owner**, and
/// no other principal names one; a message's row says when it ended exactly
/// where it has an end, and one at most is under way.
#[tokio::test]
async fn the_schema_holds_the_programs_records_together() {
    crate::test_dir::clear_of_midnight().await;
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let ag = agent(s, "one").await;
    let (bea, session) = signed_in(&app, s, &mut authenticator(), "bea").await;
    host_grant(s, &bea, "operator", Some(&ag)).await;
    let ask = [("name", "example"), ("day_most", "5")];
    let (status, _, _) = post(&app, &format!("/agents/{ag}/programs"), &ask, &session).await;
    assert_eq!(status, StatusCode::OK);
    let (program, _) = named(s, &ag, "example").await;
    let record = async |principal: &str, method: &str, person: Option<&str>, pg: Option<&str>| {
        sqlx::query(
            "INSERT INTO audit (principal, method, person_id, program_id, target_kind, \
             target_id, action) VALUES ($1, $2, $3, $4, 'agent', $5, 'turn')",
        )
        .bind(principal)
        .bind(method)
        .bind(person)
        .bind(pg)
        .bind(&ag)
        .execute(&s.pool)
        .await
        .is_ok()
    };
    let (bea, pg) = (Some(bea.as_str()), Some(program.as_str()));
    assert!(record("program", "program key", bea, pg).await);
    assert!(
        !record("program", "program key", bea, None).await,
        "names no program"
    );
    assert!(
        !record("program", "program key", None, pg).await,
        "names no owner"
    );
    assert!(
        !record("program", "session", bea, pg).await,
        "another's method"
    );
    assert!(
        !record("person", "session", bea, pg).await,
        "a person names a program"
    );
    assert!(record("person", "session", bea, None).await, "as before");

    let message = async |number: i64, state: &str, ended: bool| {
        sqlx::query(
            "INSERT INTO program_message (program_id, number, run, text_sha256, text_bytes, \
             first_record, state, ended_at) VALUES ($1, $2, 'r', repeat('a', 64), 1, \
             weaver_key('au'), $3, CASE WHEN $4 THEN now() END)",
        )
        .bind(&program)
        .bind(number)
        .bind(state)
        .bind(ended)
        .execute(&s.pool)
        .await
        .is_ok()
    };
    assert!(!message(1, "answered", false).await, "an end has its time");
    assert!(!message(1, "waiting", true).await, "no end has none");
    assert!(message(1, "answered", true).await);
    assert!(!message(1, "answered", true).await, "a number stands once");
    assert!(message(2, "waiting", false).await);
    assert!(!message(3, "waiting", false).await, "one under way");
    assert!(
        message(3, "not_known", false).await,
        "that is not under way"
    );
    let row = s.program(&program).await.unwrap().unwrap();
    assert_eq!(row.today, 3);
    assert!(row.last_sent.is_some());
    sqlx::query("UPDATE program_message SET sent_at = date_trunc('day', now(), 'UTC') - interval '1 s' WHERE number = 1")
        .execute(&s.pool)
        .await
        .unwrap();
    assert_eq!(
        s.program(&program).await.unwrap().unwrap().today,
        2,
        "a day in UTC"
    );
}

/// **An owner always finds the way to their programs**: the agent's page links
/// to them with its gate not connected, and once the owner's right is gone the
/// Agents list shows them, each with its end, to the owner alone.
#[tokio::test]
async fn an_owner_finds_their_programs_with_the_agent_away_and_with_no_right() {
    let Some(o) = crate::verbs_tests::operated(&["show"]).await else {
        return;
    };
    let (app, s) = (&o.rig.app, o.rig.store().clone());
    let read = async |uri: &str, session: &str| {
        let (status, _, page) = send_as(app, "GET", uri, None, session).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        page
    };
    let agent = format!("/agents/{}", o.karl);
    let link = format!("href=\"{agent}/programs\"");
    let page = read(&agent, &o.bea_session).await;
    let away = "<tr><th>gate-con</th><td><span class=\"status hold\">not connected";
    assert!(page.contains(away), "the gate is away: {page}");
    assert!(page.contains(&link), "{page}");

    let program = s.mint_key("pg").await.unwrap();
    sqlx::query(
        "INSERT INTO program (program_id, agent_id, name, name_key, owner, key_digest, day_most) \
         VALUES ($1, $2, 'example', 'example', $3, $4, 5)",
    )
    .bind(&program)
    .bind(&o.karl)
    .bind(&o.bea)
    .bind(digest("a key"))
    .execute(&s.pool)
    .await
    .unwrap();
    let end = format!("action=\"{agent}/programs/{program}/end\"");
    let page = read("/agents", &o.bea_session).await;
    assert!(!page.contains(&program), "the right stands: {page}");
    sqlx::query("UPDATE role SET verbs = array_remove(verbs, 'turn') WHERE name = 'operator'")
        .execute(&s.pool)
        .await
        .unwrap();
    let page = read(&agent, &o.bea_session).await;
    assert!(!page.contains(&link), "no right, no link: {page}");
    let page = read("/agents", &o.bea_session).await;
    crate::surfaces::assert_framed(&page);
    assert!(page.contains(&end), "{page}");
    let page = read("/agents", &o.ada_session).await;
    assert!(!page.contains(&program), "no program of theirs: {page}");
}

/// **A retired agent's program is in no list a person works from** (Spec
/// 2.8; the operator's word of 2026-12-31): its owner's list of programs
/// that cannot talk now names it while the agent stands, and leaves it out
/// once the agent is retired, since no right brings one back.
#[tokio::test]
async fn a_retired_agents_program_leaves_its_owners_list() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let app = app(s, Some(passkeys()));
    let ag = agent(s, "one").await;
    let (bea, session) = signed_in(&app, s, &mut authenticator(), "bea").await;
    host_grant(s, &bea, "operator", Some(&ag)).await;
    let made = [("name", "example"), ("day_most", "5")];
    let (status, _, shown) = post(&app, &format!("/agents/{ag}/programs"), &made, &session).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    let removed = crate::host::grant_remove(s, &bea, "operator", Some(&ag), None).await;
    assert!(removed.ok, "{}", removed.value);
    let without = async || s.programs_without_a_right(&bea).await.unwrap().len();
    assert_eq!(without().await, 1);
    sqlx::query("UPDATE agent SET gate_state = 'revoked', admin_state = 'revoked'")
        .execute(&s.pool)
        .await
        .unwrap();
    assert_eq!(without().await, 0);
}
