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
