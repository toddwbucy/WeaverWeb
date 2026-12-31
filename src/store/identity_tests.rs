//! The identity rows and their rules at the store (migration `0015`,
//! `src/store/identity.rs`). The pure rules run without a database; the
//! store-bound ones each run on a database of their own (`fresh_store`),
//! and every statement that would change a row is rolled back.

use super::identity::{
    CHECK_LINES, FACE_LINES, HOLD_LINES, KEEP_LINES, LOOP_LINES, MOVE_LINES, PROMPT_LINES,
    REPLAY_LINES, bearer, name_key,
};
use super::read::tests::fresh_store;

/// **A name's canonical form folds case, width and composition** (design
/// section 6): the compatibility caseless form of D146, full case folding
/// included, so `Ada`, `ADA`, `Ada` in full-width letters, and a name
/// with an accent composed or decomposed are each one name, and surrounding
/// white space is no part of it.
#[test]
fn a_names_canonical_form_folds_case_width_and_composition() {
    assert_eq!(name_key("Ada"), name_key("ADA"));
    assert_eq!(
        name_key("Ada"),
        name_key("\u{FF21}\u{FF44}\u{FF41}"),
        "full-width"
    );
    assert_eq!(
        name_key("Ren\u{E9}e"),
        name_key("Rene\u{301}e"),
        "composition"
    );
    assert_eq!(
        name_key("Stra\u{DF}e"),
        name_key("STRASSE"),
        "full case folding"
    );
    assert_eq!(name_key("  Ada\t"), name_key("Ada"), "white space trimmed");
    assert_ne!(name_key("Ada"), name_key("Adb"));
}

/// **A bearer is the operating system's randomness, not a counter or a
/// clock** (design section 6): consecutive bearers share no prefix of eight
/// bytes, which a counter's or a clock's high bytes would, and the chance
/// of two random ones doing so is one in 2^64.
#[test]
fn consecutive_bearers_share_no_prefix() {
    let drawn: Vec<[u8; 32]> = (0..16).map(|_| bearer()).collect();
    for pair in drawn.windows(2) {
        assert_ne!(pair[0][..8], pair[1][..8], "two bearers share a prefix");
    }
}

/// **Every new check is false, never unknown, on a missing value**
/// (0014's rule carried to 0015): for each check guarding a member that may
/// be missing, the row with that member missing is refused by that check by
/// name.
#[tokio::test]
async fn every_identity_check_refuses_its_member_missing() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    sqlx::query(
        "INSERT INTO person (person_id, name, name_key) VALUES ('pe-0000000000000001', 'a', 'a')",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    let cases: [(&str, &str, &str); 6] = [
        (
            "a token ended with no reason",
            "INSERT INTO enrollment_token (token_digest, person_id, expires_at, ended_at) \
             VALUES (repeat('a', 64), 'pe-0000000000000001', now() + interval '1 hour', now())",
            "enrollment_token_ends_with_a_reason",
        ),
        (
            "a role's verb missing",
            "INSERT INTO role (name, scope, verbs) VALUES ('watcher', 'agent', ARRAY['show', NULL])",
            "role_verbs_are_the_vocabulary",
        ),
        (
            "a per-agent grant with no agent",
            "INSERT INTO role_grant (person_id, role) VALUES ('pe-0000000000000001', 'observer')",
            "role_grant_admin_is_server_wide_alone",
        ),
        (
            "a person target with no identity",
            "INSERT INTO audit (principal, method, target_kind, action) \
             VALUES ('host', 'host', 'person', 'test')",
            "audit_a_person_target_names_its_row",
        ),
        (
            "a grant target with no identity",
            "INSERT INTO audit (principal, method, target_kind, action) \
             VALUES ('host', 'host', 'grant', 'test')",
            "audit_a_grant_target_names_its_row",
        ),
        (
            "a role target with no name",
            "INSERT INTO audit (principal, method, target_kind, action) \
             VALUES ('host', 'host', 'role', 'test')",
            "audit_a_role_target_names_one",
        ),
    ];
    for (what, statement, check) in cases {
        let mut tx = s.pool.begin().await.unwrap();
        let result = sqlx::query(statement).execute(&mut *tx).await;
        tx.rollback().await.unwrap();
        let error = result
            .err()
            .unwrap_or_else(|| panic!("{what} landed where {check} should refuse it"));
        assert!(error.to_string().contains(check), "{what}: {error}");
    }
}

/// **Every target the audit writes is checked by its kind** (0018's
/// sweep, 0019's alert and 0023's declaration): a passkey target out of its
/// `pk-` shape, an alert target out of its `al-` shape or naming none, a
/// declaration target out of its `de-` shape or naming none, an authority
/// target naming a row, and a target of no kind the writer knows are each
/// refused by their check's name.
#[tokio::test]
async fn every_audit_target_is_checked_by_its_kind() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let cases: [(&str, &str, &str); 8] = [
        (
            "a passkey target out of shape",
            "INSERT INTO audit (principal, method, target_kind, target_id, action) \
             VALUES ('host', 'host', 'passkey', 'pk-0123', 'test')",
            "audit_a_passkey_target_names_its_row",
        ),
        (
            "a passkey target with no identity",
            "INSERT INTO audit (principal, method, target_kind, action) \
             VALUES ('host', 'host', 'passkey', 'test')",
            "audit_a_passkey_target_names_its_row",
        ),
        (
            "an alert target out of shape",
            "INSERT INTO audit (principal, method, target_kind, target_id, action) \
             VALUES ('host', 'host', 'alert', 'al-0123', 'test')",
            "audit_an_alert_target_names_its_row",
        ),
        (
            "an alert target with no identity",
            "INSERT INTO audit (principal, method, target_kind, action) \
             VALUES ('host', 'host', 'alert', 'test')",
            "audit_an_alert_target_names_its_row",
        ),
        (
            "a declaration target out of shape",
            "INSERT INTO audit (principal, method, target_kind, target_id, action) \
             VALUES ('host', 'host', 'declaration', 'de-0123', 'test')",
            "audit_a_declaration_target_names_its_row",
        ),
        (
            "a declaration target with no identity",
            "INSERT INTO audit (principal, method, target_kind, action) \
             VALUES ('host', 'host', 'declaration', 'test')",
            "audit_a_declaration_target_names_its_row",
        ),
        (
            "an authority target naming a row",
            "INSERT INTO audit (principal, method, target_kind, target_id, action) \
             VALUES ('host', 'host', 'authority', 'ag-0123456789abcdef', 'test')",
            "audit_an_authority_target_names_no_row",
        ),
        (
            "a target of no known kind",
            "INSERT INTO audit (principal, method, target_kind, action) \
             VALUES ('host', 'host', 'session', 'test')",
            "audit_a_target_is_a_known_kind",
        ),
    ];
    for (what, statement, check) in cases {
        let mut tx = s.pool.begin().await.unwrap();
        let result = sqlx::query(statement).execute(&mut *tx).await;
        tx.rollback().await.unwrap();
        let error = result
            .err()
            .unwrap_or_else(|| panic!("{what} landed where {check} should refuse it"));
        assert!(error.to_string().contains(check), "{what}: {error}");
    }
}

/// **The audit's person is a person** (0015's foreign key): a record naming
/// a person no row holds is refused.
#[tokio::test]
async fn the_audit_names_no_person_that_is_not_one() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let mut tx = fresh.store.pool.begin().await.unwrap();
    let result = sqlx::query(
        "INSERT INTO audit (principal, person_id, method, target_kind, action) \
         VALUES ('person', 'pe-0000000000000009', 'session', 'authority', 'test')",
    )
    .execute(&mut *tx)
    .await;
    tx.rollback().await.unwrap();
    let error = result.expect_err("a record naming no person is refused");
    assert!(
        error.to_string().contains("audit_person_is_a_person"),
        "{error}"
    );
}

/// **The admin role is fixed by the store** (Spec 2.13): an update or a
/// delete of its row is refused by the trigger, whatever statement tries.
#[tokio::test]
async fn the_admin_role_is_fixed_by_the_store() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    for statement in [
        "UPDATE role SET verbs = '{show}' WHERE name = 'admin'",
        "DELETE FROM role WHERE name = 'admin'",
    ] {
        let mut tx = fresh.store.pool.begin().await.unwrap();
        let result = sqlx::query(statement).execute(&mut *tx).await;
        tx.rollback().await.unwrap();
        let error = result.expect_err(statement);
        assert!(
            error.to_string().contains("fixed by the store"),
            "{statement}: {error}"
        );
    }
}

/// **Migration 0016 widens the seeded `operator` role and no other**
/// (WeaverAgent's A3.2, the operator's ruling of 2026-10-08): on a fresh
/// store `operator` carries the three save-point verbs, 0041's two lines
/// and 0051's three beside them; the migration run again over an `operator` an admin
/// narrowed leaves it as it stands, and over 0015's seed written in
/// another order widens it. The observer is put back to 0015's seed
/// first, since the vocabulary 0016 states holds no loop line.
#[tokio::test]
async fn the_seeded_operator_gains_the_save_point_verbs_and_an_edited_one_is_left() {
    const MIGRATION: &str = include_str!("../../migrations/0016_the_save_point_verbs.sql");
    const WIDENED: [&str; 9] = [
        "show",
        "validate",
        "load",
        "unload",
        "stop",
        "save-point",
        "restore",
        "force-unload",
        "turn",
    ];
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(operator.verbs[..9], WIDENED);
    assert_eq!(operator.verbs[9..11], LOOP_LINES);
    assert_eq!(operator.verbs[11..14], PROMPT_LINES);
    assert_eq!(operator.verbs[14..15], CHECK_LINES);
    assert_eq!(operator.verbs[15..17], MOVE_LINES);
    assert_eq!(operator.verbs[17..19], HOLD_LINES);
    assert_eq!(operator.verbs[19..22], FACE_LINES);
    assert_eq!(operator.verbs[22..23], REPLAY_LINES);
    assert_eq!(operator.verbs[23..], KEEP_LINES);
    assert_eq!(operator.version, 10);
    sqlx::query("UPDATE role SET verbs = '{show}' WHERE name = 'observer'")
        .execute(&s.pool)
        .await
        .unwrap();

    sqlx::query(
        "UPDATE role SET verbs = '{show,turn}', version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::raw_sql(MIGRATION).execute(&s.pool).await.unwrap();
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(
        operator.verbs,
        ["show", "turn"],
        "an operator role an admin narrowed was left as it stands"
    );
    assert_eq!(operator.version, 11);

    sqlx::query(
        "UPDATE role SET verbs = '{turn,stop,unload,load,validate,show}', version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::raw_sql(MIGRATION).execute(&s.pool).await.unwrap();
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(operator.verbs, WIDENED);
    assert_eq!(operator.version, 13);
}

/// **Migration 0041 gives the seeded roles the loop's lines and leaves an
/// edited role as it stands** (Spec 2.13 and 7.4; `weaver-admin-operator-
/// contract` section 8.9 at WeaverAgent `d18e1ec2`, and the box's role
/// split, where an operator's rule adds its lines to an observer's): on a
/// fresh store `observer` carries `show` and `read-loop`, `operator`
/// 0016's nine and both lines, each with 0051's lines after them and its
/// version one past 0041's, and `admin` is untouched; its role statements run again over roles an admin wrote
/// leave them as they stand, and over the seeds written in another order
/// widen them, each version moving with its verbs. Perturbations: drop
/// the observer's statement, and a fresh observer carries `show` alone;
/// drop either set comparison, and an edited role is widened.
#[tokio::test]
async fn the_seeded_roles_gain_the_loops_lines_and_an_edited_one_is_left() {
    // The role statements alone: the migration's table stands once.
    let roles = include_str!("../../migrations/0041_the_loops_two_lines.sql")
        .split("-- **What an install's first record")
        .next()
        .unwrap();
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let observer = s.role("observer").await.unwrap().unwrap();
    assert_eq!(observer.verbs[..2], ["show", "read-loop"]);
    assert_eq!(observer.version, 3);
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(
        operator.verbs[..11],
        [
            "show",
            "validate",
            "load",
            "unload",
            "stop",
            "save-point",
            "restore",
            "force-unload",
            "turn",
            "install-loop",
            "read-loop"
        ]
    );
    assert_eq!(operator.version, 10);
    let admin = s.role("admin").await.unwrap().unwrap();
    assert!(
        admin
            .verbs
            .iter()
            .all(|v| !LOOP_LINES.contains(&v.as_str())),
        "{:?}",
        admin.verbs
    );

    sqlx::query(
        "UPDATE role SET verbs = '{show,validate}', version = version + 1 WHERE name = 'observer'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE role SET verbs = '{show,validate,load,unload,stop,save-point,restore,force-unload,turn,read-loop}', \
         version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::raw_sql(roles).execute(&s.pool).await.unwrap();
    let (observer, operator) = (
        s.role("observer").await.unwrap().unwrap(),
        s.role("operator").await.unwrap().unwrap(),
    );
    assert_eq!(
        observer.verbs,
        ["show", "validate"],
        "an edited observer is left"
    );
    assert_eq!(observer.version, 4);
    assert!(
        !operator.verbs.iter().any(|v| v == "install-loop"),
        "an operator an admin narrowed is left: {:?}",
        operator.verbs
    );
    assert_eq!(operator.version, 11);

    sqlx::query("UPDATE role SET verbs = '{show}', version = version + 1 WHERE name = 'observer'")
        .execute(&s.pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE role SET verbs = '{turn,force-unload,restore,save-point,stop,unload,load,validate,show}', \
         version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::raw_sql(roles).execute(&s.pool).await.unwrap();
    let (observer, operator) = (
        s.role("observer").await.unwrap().unwrap(),
        s.role("operator").await.unwrap().unwrap(),
    );
    assert_eq!(observer.verbs, ["show", "read-loop"]);
    assert_eq!(observer.version, 6);
    assert_eq!(operator.verbs[9..], LOOP_LINES);
    assert_eq!(operator.version, 13);
}

/// **Migration 0051 gives the seeded roles the prompt's lines and leaves an
/// edited role as it stands** (Spec 2.13 and 7.5;
/// `weaver-admin-operator-contract` section 8.12 at WeaverAgent
/// `b3ab595b`, where an operator's rule grants all three new lines and an
/// observer's the two reads and never `seed`): on a fresh store `observer`
/// carries 0041's two and `read-prompt` and `list-save-points` at version 3,
/// `operator` 0041's eleven and the three at version 4, and `admin` none of
/// them; its role statements run again over roles an admin wrote leave them
/// as they stand, and over 0041's seeds written in another order widen
/// them, each version moving with its verbs.
///
/// Perturbations (each measured 2026-12-05): drop the observer's statement,
/// and a fresh observer carries no prompt line; give the observer `seed`,
/// and the fresh observer's verbs are named; drop either set comparison,
/// and an edited role is widened.
#[tokio::test]
async fn the_seeded_roles_gain_the_prompts_lines_and_an_edited_one_is_left() {
    // The role statements alone: the migration's tables stand once.
    let roles = include_str!("../../migrations/0051_the_prompts_lines.sql")
        .split("-- **What a seed's first record")
        .next()
        .unwrap();
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let observer = s.role("observer").await.unwrap().unwrap();
    assert_eq!(
        observer.verbs,
        ["show", "read-loop", "read-prompt", "list-save-points"]
    );
    assert_eq!(observer.version, 3);
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(operator.verbs.len(), 24);
    assert_eq!(operator.verbs[9..11], LOOP_LINES);
    assert_eq!(operator.verbs[11..14], PROMPT_LINES);
    assert_eq!(operator.verbs[14..15], CHECK_LINES);
    assert_eq!(operator.version, 10);
    let admin = s.role("admin").await.unwrap().unwrap();
    assert!(
        admin
            .verbs
            .iter()
            .all(|v| !PROMPT_LINES.contains(&v.as_str())),
        "{:?}",
        admin.verbs
    );

    sqlx::query(
        "UPDATE role SET verbs = '{show,read-loop,read-prompt}', version = version + 1          WHERE name = 'observer'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE role SET verbs = '{show,validate,load,unload,stop,save-point,restore,force-unload,turn,read-loop}',          version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::raw_sql(roles).execute(&s.pool).await.unwrap();
    let (observer, operator) = (
        s.role("observer").await.unwrap().unwrap(),
        s.role("operator").await.unwrap().unwrap(),
    );
    assert_eq!(
        observer.verbs,
        ["show", "read-loop", "read-prompt"],
        "an edited observer is left"
    );
    assert_eq!(observer.version, 4);
    assert!(
        !operator.verbs.iter().any(|v| v == "seed"),
        "an operator an admin narrowed is left: {:?}",
        operator.verbs
    );
    assert_eq!(operator.version, 11);

    sqlx::query(
        "UPDATE role SET verbs = '{read-loop,show}', version = version + 1 WHERE name = 'observer'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE role SET verbs = '{read-loop,install-loop,turn,force-unload,restore,save-point,stop,unload,load,validate,show}',          version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::raw_sql(roles).execute(&s.pool).await.unwrap();
    let (observer, operator) = (
        s.role("observer").await.unwrap().unwrap(),
        s.role("operator").await.unwrap().unwrap(),
    );
    assert_eq!(
        observer.verbs,
        ["show", "read-loop", "read-prompt", "list-save-points"]
    );
    assert_eq!(observer.version, 6);
    assert_eq!(operator.verbs[11..], PROMPT_LINES);
    assert_eq!(operator.version, 13);
}

/// **Migration 0066 gives an unedited `operator` the check's line and
/// leaves an edited one as it stands** (Spec 2.13 and 6.2;
/// `weaver-admin-operator-contract` section 8.13 at WeaverAgent main
/// `29021b0f`, where #750 merged; rule B): on a fresh store `operator` carries 0051's
/// fourteen and `check-model`, 0073's two and 0076's two after it at
/// version 8, and
/// `observer` never carries
/// it; its role statements run again over an `operator` an admin narrowed
/// leave it as it stands, and over 0051's fourteen written in another order
/// widen it, the version moving with its verbs, `observer` untouched.
///
/// Perturbation (measured 2026-12-10): drop the statement's superset test,
/// and the narrowed operator is widened.
#[tokio::test]
async fn the_unedited_operator_gains_the_checks_line_and_an_edited_one_is_left() {
    // The role statements alone: the migration's tables stand once.
    let roles = include_str!("../../migrations/0066_the_models_check.sql")
        .split("-- **One row per check's outcome**")
        .next()
        .unwrap();
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let observer = s.role("observer").await.unwrap().unwrap();
    assert!(
        !observer.verbs.iter().any(|v| v == CHECK_LINES[0]),
        "{:?}",
        observer.verbs
    );
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(operator.verbs.len(), 24);
    assert_eq!(operator.verbs[14..15], CHECK_LINES);
    assert_eq!(operator.version, 10);

    sqlx::query(
        "UPDATE role SET verbs = '{show,validate,load,unload,stop,save-point,restore,force-unload,turn,install-loop,read-loop,read-prompt,list-save-points}', \
         version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::raw_sql(roles).execute(&s.pool).await.unwrap();
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(
        operator.verbs.len(),
        13,
        "an operator an admin narrowed is left"
    );
    assert!(!operator.verbs.iter().any(|v| v == CHECK_LINES[0]));
    assert_eq!(operator.version, 11);

    sqlx::query(
        "UPDATE role SET verbs = '{list-save-points,read-prompt,seed,read-loop,install-loop,turn,force-unload,restore,save-point,stop,unload,load,validate,show}', \
         version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::raw_sql(roles).execute(&s.pool).await.unwrap();
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(operator.verbs[9..11], LOOP_LINES);
    assert_eq!(operator.verbs[11..14], PROMPT_LINES);
    assert_eq!(operator.verbs[14..], CHECK_LINES);
    assert_eq!(operator.version, 13);
    let after = s.role("observer").await.unwrap().unwrap();
    assert_eq!(
        (after.verbs, after.version),
        (observer.verbs, observer.version)
    );
}

/// **Migration 0073 gives the unedited `operator` the move's two lines**
/// (Spec 2.13 and 7.9): on a fresh store `operator` carries 0066's fifteen
/// and `lay-schema` and `install-state`, 0076's two, 0079's three and 0093's
/// one after them, at version 9, and `observer` carries neither; its role statements run again over an `operator` an admin
/// narrowed leave it as it stands, and over 0066's fifteen written in
/// another order widen it, the version moving with its verbs, `observer`
/// untouched.
///
/// Perturbation (measured 2026-12-15): drop the statement's superset test,
/// and the narrowed operator is widened.
#[tokio::test]
async fn the_unedited_operator_gains_the_moves_lines_and_an_edited_one_is_left() {
    // The role statements alone: the migration's tables stand once.
    let roles = include_str!("../../migrations/0073_the_move.sql")
        .split("-- **A lay a person asked**")
        .next()
        .unwrap();
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let observer = s.role("observer").await.unwrap().unwrap();
    assert!(
        !observer
            .verbs
            .iter()
            .any(|v| MOVE_LINES.contains(&v.as_str())),
        "{:?}",
        observer.verbs
    );
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(operator.verbs.len(), 24);
    assert_eq!(operator.verbs[15..17], MOVE_LINES);
    assert_eq!(operator.verbs[17..19], HOLD_LINES);
    assert_eq!(operator.verbs[19..22], FACE_LINES);
    assert_eq!(operator.verbs[22..23], REPLAY_LINES);
    assert_eq!(operator.verbs[23..], KEEP_LINES);
    assert_eq!(operator.version, 10);

    sqlx::query(
        "UPDATE role SET verbs = '{show,validate,load,unload,stop,turn,seed}', \
         version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::raw_sql(roles).execute(&s.pool).await.unwrap();
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(
        operator.verbs.len(),
        7,
        "an operator an admin narrowed is left"
    );
    assert_eq!(operator.version, 11);

    sqlx::query(
        "UPDATE role SET verbs = '{check-model,list-save-points,read-prompt,seed,read-loop,install-loop,turn,force-unload,restore,save-point,stop,unload,load,validate,show}', \
         version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::raw_sql(roles).execute(&s.pool).await.unwrap();
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(operator.verbs[14..15], CHECK_LINES);
    assert_eq!(operator.verbs[15..], MOVE_LINES);
    assert_eq!(operator.version, 13);
    let after = s.role("observer").await.unwrap().unwrap();
    assert_eq!(
        (after.verbs, after.version),
        (observer.verbs, observer.version)
    );
}

/// **Migration 0076 gives the unedited `operator` a held turn's two lines**
/// (`weaver-admin-operator-contract` section 8.17 at WeaverAgent main
/// `f459becb`, where #809 merged; the Planner's pick of 2026-12-16): on a
/// fresh store `operator` carries 0073's seventeen and `release-turn` and
/// `refuse-turn`, 0079's three and 0093's one and 0098's after them, at version 10, and `observer`
/// carries neither; its role
/// statements run again over an `operator` an admin narrowed leave it as it
/// stands, and over 0073's seventeen written in another order widen it, the
/// version moving with its verbs, `observer` untouched. The vocabulary
/// takes both, and no role may name a line outside it (`install-tables`
/// joined it in 0079).
///
/// Perturbation (measured 2026-12-16): drop the statement's superset test,
/// and the narrowed operator is widened.
#[tokio::test]
async fn the_unedited_operator_gains_a_held_turns_lines_and_an_edited_one_is_left() {
    // The role statements alone: the migration's table stands once.
    let roles = include_str!("../../migrations/0076_the_held_turn.sql")
        .split("-- **An answer a person asked**")
        .next()
        .unwrap();
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let observer = s.role("observer").await.unwrap().unwrap();
    assert!(
        !observer
            .verbs
            .iter()
            .any(|v| HOLD_LINES.contains(&v.as_str())),
        "{:?}",
        observer.verbs
    );
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(operator.verbs.len(), 24);
    assert_eq!(operator.verbs[17..19], HOLD_LINES);
    assert_eq!(operator.version, 10);
    assert_eq!(super::identity::VOCABULARY[17..19], HOLD_LINES);

    sqlx::query(
        "UPDATE role SET verbs = '{show,validate,load,unload,stop,turn,lay-schema}', \
         version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::raw_sql(roles).execute(&s.pool).await.unwrap();
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(
        operator.verbs.len(),
        7,
        "an operator an admin narrowed is left"
    );
    assert_eq!(operator.version, 11);

    sqlx::query(
        "UPDATE role SET verbs = '{install-state,lay-schema,check-model,list-save-points,read-prompt,seed,read-loop,install-loop,turn,force-unload,restore,save-point,stop,unload,load,validate,show}', \
         version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::raw_sql(roles).execute(&s.pool).await.unwrap();
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(operator.verbs[15..17], MOVE_LINES);
    assert_eq!(operator.verbs[17..], HOLD_LINES);
    assert_eq!(operator.version, 13);
    let after = s.role("observer").await.unwrap().unwrap();
    assert_eq!(
        (after.verbs, after.version),
        (observer.verbs, observer.version)
    );
    let refused = sqlx::query(
        "UPDATE role SET verbs = '{show,list-loops}', version = version + 1 \
         WHERE name = 'observer'",
    )
    .execute(&s.pool)
    .await;
    assert!(refused.is_err(), "list-loops is in no role's vocabulary");
}

/// **Migration 0079 gives the unedited `operator` the faces' three lines**
/// (`weaver-admin-operator-contract` sections 8.9, 8.18 and 8.19 at
/// WeaverAgent main `1d869a61`; the operator's approval of 2026-12-18): on
/// a fresh store `operator` carries 0076's nineteen and `install-tables`,
/// `set-conversation` and `remove-loop`, 0093's one and 0098's after them, at version 10, and `observer`
/// carries none; its role statements run again over an `operator` an admin
/// narrowed leave it as it stands, over one an admin widened past 0076's
/// lines too, and over 0076's nineteen written in another order widen it,
/// the version moving with its verbs, `observer` untouched.
///
/// Perturbation (measured 2026-12-18): drop the statement's subset test,
/// and the operator an admin widened is rewritten.
#[tokio::test]
async fn the_unedited_operator_gains_the_faces_lines_and_an_edited_one_is_left() {
    // The role statements alone: the migration's tables stand once.
    let roles = include_str!("../../migrations/0079_the_faces_lines.sql")
        .split("-- **A channel's conversation a person asked set**")
        .next()
        .unwrap();
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let observer = s.role("observer").await.unwrap().unwrap();
    assert!(
        !observer
            .verbs
            .iter()
            .any(|v| FACE_LINES.contains(&v.as_str())),
        "{:?}",
        observer.verbs
    );
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(operator.verbs.len(), 24);
    assert_eq!(operator.verbs[19..22], FACE_LINES);
    assert_eq!(operator.verbs[22..23], REPLAY_LINES);
    assert_eq!(operator.verbs[23..], KEEP_LINES);
    assert_eq!(operator.version, 10);
    assert_eq!(super::identity::VOCABULARY[19..22], FACE_LINES);

    sqlx::query(
        "UPDATE role SET verbs = '{show,validate,load,unload,stop,turn,remove-loop}', \
         version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::raw_sql(roles).execute(&s.pool).await.unwrap();
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(
        operator.verbs.len(),
        7,
        "an operator an admin narrowed is left"
    );
    assert_eq!(operator.version, 11);

    let nineteen: Vec<&str> = super::identity::VOCABULARY[..19].to_vec();
    let widened: Vec<&str> = nineteen
        .iter()
        .copied()
        .chain(["set-conversation"])
        .collect();
    sqlx::query("UPDATE role SET verbs = $1, version = version + 1 WHERE name = 'operator'")
        .bind(&widened)
        .execute(&s.pool)
        .await
        .unwrap();
    sqlx::raw_sql(roles).execute(&s.pool).await.unwrap();
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(
        (operator.verbs.len(), operator.version),
        (20, 12),
        "an operator an admin widened past 0076's lines is left"
    );

    let reversed: Vec<&str> = nineteen.iter().rev().copied().collect();
    sqlx::query("UPDATE role SET verbs = $1, version = version + 1 WHERE name = 'operator'")
        .bind(&reversed)
        .execute(&s.pool)
        .await
        .unwrap();
    sqlx::raw_sql(roles).execute(&s.pool).await.unwrap();
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(operator.verbs.len(), 22);
    assert_eq!(operator.verbs[17..19], HOLD_LINES);
    assert_eq!(operator.verbs[19..], FACE_LINES);
    assert_eq!(operator.version, 14);
    let after = s.role("observer").await.unwrap().unwrap();
    assert_eq!(
        (after.verbs, after.version),
        (observer.verbs, observer.version)
    );
}

/// **Migration 0093 gives the unedited `operator` the line of a replay** (Spec
/// 2.13 and 7.16): on a fresh store 0098's one stands after it, at version
/// 10, and `observer` never carries it. Its role statements run again over 0093's
/// own twenty-three, or over an `operator` that an admin narrowed, leave it as it
/// stands, and over 0079's twenty-two written in another order widen it.
///
/// Perturbations: drop the statement's superset test, and the narrowed operator
/// is widened; drop its subset test, and the fresh one is written again.
#[tokio::test]
async fn the_unedited_operator_gains_a_replays_line_and_an_edited_one_is_left() {
    let migration = include_str!("../../migrations/0093_a_replay_is_asked.sql");
    // The role statements alone: the migration's table stands once.
    let (roles, _) = migration
        .split_once("-- **A replay a person asked**")
        .unwrap();
    gains_a_line(roles, 22, "replay").await;
}

/// **Migration 0098 gives the unedited `operator` the line of what is kept**
/// (Spec 2.13 and 7.13), last of the twenty-four, on the same terms.
///
/// Perturbations: 0093's.
#[tokio::test]
async fn the_unedited_operator_gains_the_keeping_line_and_an_edited_one_is_left() {
    let migration = include_str!("../../migrations/0098_what_an_agent_keeps.sql");
    let (roles, _) = migration
        .split_once("-- **An ask of what is kept**")
        .unwrap();
    gains_a_line(roles, 23, "keep-save-points").await;
}

/// `roles`, the role statements of the migration that added the vocabulary's
/// line at `at`, over each `operator` they may meet.
async fn gains_a_line(roles: &'static str, at: usize, line: &str) {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    let whole = super::identity::VOCABULARY;
    assert_eq!(whole[at], line);
    let operator = s.role("operator").await.unwrap().unwrap();
    assert_eq!(
        (&operator.verbs[..], operator.version),
        (&whole.map(str::to_owned)[..], 10)
    );
    let observer = s.role("observer").await.unwrap().unwrap();
    assert!(!observer.verbs.contains(&line.to_owned()));

    let own = whole[..=at].to_vec();
    let narrowed = whole[..at - 1].to_vec();
    let mut turned = whole[..at].to_vec();
    turned.reverse();
    for (verbs, version, after) in [
        (own, 11, at + 1),
        (narrowed, 12, at - 1),
        (turned, 14, at + 1),
    ] {
        sqlx::query("UPDATE role SET verbs = $1, version = version + 1 WHERE name = 'operator'")
            .bind(&verbs)
            .execute(&s.pool)
            .await
            .unwrap();
        sqlx::raw_sql(roles).execute(&s.pool).await.unwrap();
        let operator = s.role("operator").await.unwrap().unwrap();
        assert_eq!((operator.verbs.len(), operator.version), (after, version));
    }
    let after = s.role("observer").await.unwrap().unwrap();
    assert_eq!(
        (after.verbs, after.version),
        (observer.verbs, observer.version)
    );
}
