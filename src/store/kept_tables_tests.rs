//! **Tables that no code writes any more, and their own rules** (Spec 2.4).
//! No migration takes a table away, so its rows stay as they were saved and
//! the schema's rules on them go on standing. Each test writes its rows by
//! statement, as no code does.

use crate::store::read::tests::fresh_store;

/// **A declaration row's authored half never changes**: an update of each
/// authored member, a delete and a truncate are refused by the trigger, and
/// the last `validate` reading moves. The key is an identity the schema
/// itself lets no update set.
#[tokio::test]
async fn a_declaration_rows_authored_half_never_changes() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let s = &fresh.store;
    sqlx::query(
        "INSERT INTO declaration (declaration_ref, name, body, corpus_commit, version, author) \
         VALUES ('de-0000000000000001', 'karl', '{\"n\": 1}', 'a commit', 1, \
         'pe-0000000000000001')",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO declaration (declaration_ref, name, body, corpus_commit, \
         parent_declaration_id, lineage_root_id, version, what_moved, \
         the_one_thing_that_moved, author) \
         SELECT 'de-0000000000000002', name, '{\"n\": 2}', corpus_commit, \
         declaration_id, declaration_id, 2, '{n}', 'n', author FROM declaration",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    for (member, value) in [
        ("declaration_ref", "'de-00000000000000ff'"),
        ("name", "'karla'"),
        ("body", "'{}'::jsonb"),
        ("corpus_commit", "'another'"),
        ("parent_declaration_id", "NULL"),
        ("lineage_root_id", "NULL"),
        ("version", "9"),
        ("saved_at", "now() - interval '1 day'"),
        ("what_moved", "'{}'"),
        ("the_one_thing_that_moved", "NULL"),
        ("author", "NULL"),
    ] {
        let error = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE declaration SET {member} = {value} \
             WHERE declaration_ref = 'de-0000000000000002'"
        )))
        .execute(&s.pool)
        .await
        .err()
        .unwrap_or_else(|| panic!("an update of {member} landed"));
        assert!(
            error.to_string().contains("authored half never changes"),
            "{member}: {error}"
        );
    }
    for statement in [
        "DELETE FROM declaration WHERE declaration_ref = 'de-0000000000000002'",
        "TRUNCATE declaration CASCADE",
    ] {
        let error = sqlx::query(statement)
            .execute(&s.pool)
            .await
            .err()
            .unwrap_or_else(|| panic!("{statement} landed"));
        assert!(
            error.to_string().contains("never removed"),
            "{statement}: {error}"
        );
    }
    let moved = sqlx::query(
        "UPDATE declaration SET last_validate_answer = '{}'::jsonb, last_validate_at = now() \
         WHERE declaration_ref = 'de-0000000000000002'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    assert_eq!(moved.rows_affected(), 1, "the last validate reading moves");
}

/// **The old Loop page's rows are never changed or removed** (Spec 6.3): in
/// each of the ten tables that it wrote, an update, a delete and a truncate
/// are refused by the schema. The page left on 2027-01-02 and the rows stay.
///
/// Perturbations: drop any one of the triggers in the test's own store before
/// the statements, and that table's statement lands.
#[cfg(feature = "passkeys")]
#[tokio::test]
async fn the_old_loop_pages_rows_are_never_changed_or_removed() {
    let Some(o) = crate::verbs_tests::operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    crate::store::test_rows::saved(&s, &o.bea, &o.karl.parse().unwrap(), 0, "loop = 1\n").await;
    let sha = |text: &str| format!("encode(sha256('{text}'::bytea), 'hex')");
    let (c, p, t) = (sha("c"), sha("p"), sha("t"));
    let rows = [
        format!(
            "INSERT INTO loop_object (object_id, agent_id, name, version, card, card_sha256, \
             python, python_sha256, test, test_sha256, sha256, saved_by) \
             SELECT 'ob-0000000000000001', $1, 'put_turn', 1, 'c', {c}, 'p', {p}, 't', {t}, \
             encode(sha256(convert_to({c} || E'\\n' || {p} || E'\\n' || {t} || E'\\n', 'UTF8')), \
             'hex'), $2"
        ),
        format!(
            "INSERT INTO loop_object_test (ask_id, object_id, agent_id, state, exit, millis, \
             python, python_sha256, test_sha256, tested_by) \
             SELECT 'ca-0000000000000001', 'ob-0000000000000001', $1, 'passed', 0, 1, '3.15', \
             {p}, {t}, $2"
        ),
        "INSERT INTO loop_assembly (loop_id, agent_id, sha256, objects) \
         SELECT loop_id, $1, sha256, ARRAY['ob-0000000000000001'] FROM agent_loop \
         WHERE saved_by = $2"
            .to_owned(),
        format!(
            "INSERT INTO loop_sketch (sketch_id, agent_id, name, version, card, card_sha256, \
             saved_by) SELECT 'dr-0000000000000001', $1, 'put_turn', 1, 'c', {c}, $2"
        ),
        "INSERT INTO loop_place (place_id, agent_id, name, x, y, placed_by) \
         SELECT 'bp-0000000000000001', $1, 'put_turn', 1, 1, $2"
            .to_owned(),
        "INSERT INTO loop_wire (wire_id, agent_id, from_end, to_end, saved_by) \
         SELECT 'bw-0000000000000001', $1, 'turn-in', 'put_turn', $2"
            .to_owned(),
        "INSERT INTO loop_wire_number (wire_id, agent_id, number) \
         SELECT wire_id, $1, 1 FROM loop_wire WHERE saved_by = $2"
            .to_owned(),
        "INSERT INTO loop_removal (removal_id, agent_id, kind, target, act, acted_by) \
         SELECT 'br-0000000000000001', $1, 'wire', 'bw-0000000000000001', 'removed', $2"
            .to_owned(),
        "INSERT INTO loop_undo (undo_id, agent_id, undone_kind, undone_id, undone_by) \
         SELECT 'bu-0000000000000001', $1, 'removal', 'br-0000000000000001', $2"
            .to_owned(),
        format!(
            "WITH f AS (INSERT INTO audit (principal, person_id, method, \
             target_kind, target_id, action) \
             VALUES ('person', $2, 'session', 'ask', 'ca-0000000000000002', 'write') \
             RETURNING audit_id) \
             INSERT INTO claude_ask (ask_id, first_record, person_id, ask, path, line_bytes, \
             agent_id, expected, text_sha256, text_bytes) \
             SELECT 'ca-0000000000000002', audit_id, $2, 'write', 'put_turn.py', 1, $1, \
             'absent', {p}, 1 FROM f"
        ),
        format!(
            "INSERT INTO draft_write (ask_id, agent_id, path, sha256, bytes, person_id) \
             SELECT 'ca-0000000000000002', $1, 'put_turn.py', {p}, 1, $2"
        ),
    ];
    for row in rows {
        let wrote = sqlx::query(sqlx::AssertSqlSafe(row.clone()))
            .bind(&o.karl)
            .bind(&o.bea)
            .execute(&s.pool)
            .await
            .unwrap_or_else(|e| panic!("{row}: {e}"));
        assert_eq!(wrote.rows_affected(), 1, "{row}");
    }
    for table in [
        "loop_object",
        "loop_object_test",
        "loop_assembly",
        "loop_sketch",
        "loop_place",
        "loop_wire",
        "loop_wire_number",
        "loop_removal",
        "loop_undo",
        "draft_write",
    ] {
        for statement in [
            format!("UPDATE {table} SET agent_id = agent_id"),
            format!("DELETE FROM {table}"),
            // The wires with their numbers, whose reference alone would
            // refuse a truncate of the wires.
            match table {
                "loop_wire" => "TRUNCATE loop_wire, loop_wire_number".to_owned(),
                _ => format!("TRUNCATE {table}"),
            },
        ] {
            let refused = sqlx::query(sqlx::AssertSqlSafe(statement.clone()))
                .execute(&s.pool)
                .await
                .expect_err(&statement);
            assert!(
                refused.to_string().contains("append-only"),
                "{statement}: {refused}"
            );
        }
    }
}
