//! conforms: web-a-schema-file-is-the-agents-grammar-as-read
//!
//! **Migration `0077` runs over a store where template 1 has more versions
//! than one** (Spec 6.4): a person may have saved version 2 of template 1
//! before `0077`, so its version 2 of the template takes the next number.

use crate::schema_file::TEMPLATE_1_V2;
use crate::store::audit::Target;
use crate::store::read::tests::fresh_store_to;
use crate::store::schema::{SAVE, TEMPLATE_1_SCHEMA, TEMPLATE_1_V2_VERSION, TEMPLATE_1_VERSION};

/// **A person's version 2 of template 1, saved at `0076`, keeps its number,
/// and `0077`'s version takes 3**, based on version 1, its text template 1
/// version 2's byte for byte; on a store with none, it is version 2.
///
/// Perturbation: number `0077`'s version 2 again, and the migration fails
/// on `schema_version_one_row_per_version`.
#[tokio::test]
async fn migration_0077_takes_the_next_number() {
    let Some(fresh) = fresh_store_to(Some(76)).await else {
        return;
    };
    let store = &fresh.store;
    let pool = &store.pool;
    let person = "pe-0000000000000001";
    sqlx::query("INSERT INTO person (person_id, name, name_key) VALUES ($1, 'ada', 'ada')")
        .bind(person)
        .execute(pool)
        .await
        .unwrap();
    // The row a person's save leaves: its first record, then the version.
    let saved = "sv-00000000000000a2";
    let first = store
        .state_first(person, Target::SchemaVersion(saved), SAVE)
        .await
        .unwrap();
    let text = "[[table]]\nname = \"entries\"\nkey = \"key\"\n\n[[table.column]]\nname = \"key\"\ntype = \"text\"\nrequired = true\n";
    sqlx::query(
        "INSERT INTO schema_version (version_id, schema_id, version, text, sha256, bytes, \
         based_on, source, person_id, first_record) \
         SELECT $1, $2, 2, t, encode(sha256(convert_to(t, 'UTF8')), 'hex'), octet_length(t), \
         $3, 'form', $4, $5 FROM (SELECT $6::text AS t) x",
    )
    .bind(saved)
    .bind(TEMPLATE_1_SCHEMA)
    .bind(TEMPLATE_1_VERSION)
    .bind(person)
    .bind(&first)
    .bind(text)
    .execute(pool)
    .await
    .unwrap();
    sqlx::migrate!("./migrations").run(pool).await.unwrap();
    let rows: Vec<(String, i64, Option<String>, String)> = sqlx::query_as(
        "SELECT version_id, version, based_on, source FROM schema_version \
         WHERE schema_id = $1 ORDER BY version",
    )
    .bind(TEMPLATE_1_SCHEMA)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![
            (
                TEMPLATE_1_VERSION.to_owned(),
                1,
                None,
                "template".to_owned()
            ),
            (
                saved.to_owned(),
                2,
                Some(TEMPLATE_1_VERSION.to_owned()),
                "form".to_owned()
            ),
            (
                TEMPLATE_1_V2_VERSION.to_owned(),
                3,
                Some(TEMPLATE_1_VERSION.to_owned()),
                "template".to_owned()
            ),
        ]
    );
    let made = store
        .schema_version(TEMPLATE_1_V2_VERSION)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(made.text, TEMPLATE_1_V2);
}
