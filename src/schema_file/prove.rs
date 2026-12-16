//! conforms: web-a-named-query-is-proved-as-the-agent-proves-it
//!
//! **Each named query proved before the file is handed over** (Spec 6.4;
//! WeaverAgent's `weaver-state-Spec` section 3, the member's proof at open):
//! on an empty in-memory SQLite standing the file's tables as the member
//! stands them, each query's statement is prepared under the member's
//! authorizer, and refused where it does not prepare as exactly one
//! statement, where the authorizer denied an action or a read, where it is
//! no `SELECT`, where the engine reports it writes or is an `EXPLAIN`,
//! where the parameters it names are not exactly the declared ones, each
//! spelled `:name`, or where it reads a table an append names and selects
//! no column whose origin is that table's `origin`. Beside the file's tables
//! stand the four of the store's own a query may read, `turn`, `event`,
//! `message` and `part`, as the member stands them ([`STORE_READABLE`]).
//! The engine is `rusqlite`'s bundled one at the release
//! the member carries, so a query proved here prepares there. A refusal
//! here is the member's `query-refused: <name>` at open, found before any
//! agent exists.

use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};

use super::{ColumnType, Query, SchemaFile, Table, TableKey};

/// **The store's own tables a named query may read**, `turn`, `event`,
/// `message` and `part`, each as WeaverAgent's `weaver-state-Spec` section 3
/// writes it, read at [`super::SCHEMA_FILE_READ_AT`]. No file declares them
/// and no file takes their names, so they stand beside the file's tables
/// without meeting one.
pub const STORE_READABLE: [(&str, &str); 4] = [
    (
        "event",
        "CREATE TABLE IF NOT EXISTS event (
    id       INTEGER PRIMARY KEY,
    session  TEXT NOT NULL,
    run      TEXT NOT NULL,
    turn     TEXT,
    kind     TEXT NOT NULL,
    sequence INTEGER NOT NULL
)",
    ),
    (
        "message",
        "CREATE TABLE IF NOT EXISTS message (
    event_id INTEGER PRIMARY KEY REFERENCES event(id),
    role     TEXT,
    parts    INTEGER
)",
    ),
    (
        "part",
        "CREATE TABLE IF NOT EXISTS part (
    event_id  INTEGER NOT NULL REFERENCES event(id),
    ordinal   INTEGER NOT NULL,
    block     TEXT NOT NULL,
    text      TEXT,
    name      TEXT,
    arguments TEXT,
    content   TEXT
)",
    ),
    (
        "turn",
        "CREATE TABLE IF NOT EXISTS turn (
    run          TEXT NOT NULL,
    turn         TEXT NOT NULL,
    event_id     INTEGER NOT NULL REFERENCES event(id),
    channel      INTEGER,
    dialer       INTEGER,
    conversation TEXT,
    loop         TEXT,
    PRIMARY KEY (run, turn)
)",
    ),
];

/// **One query's verdict**: its name, and why it is refused where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub name: String,
    pub refused: Option<String>,
}

/// **The statement that stands one table**, as the member stands it:
/// `STRICT`, the key the `PRIMARY KEY` (a two-column key the table's own
/// clause, in its order), `text` as `TEXT`, `integer` as
/// `INTEGER`, `boolean` as `INTEGER` held to 0 and 1, `json` as `TEXT` held
/// to well-formed JSON, and a required column `NOT NULL`. Every name is an
/// identifier (`[a-z][a-z0-9_]*`), so quoting it is exact.
pub fn table_sql(table: &Table) -> String {
    let columns: Vec<String> = table
        .columns
        .iter()
        .map(|c| {
            let name = &c.name;
            let mut column = format!("\"{name}\" ");
            column.push_str(match c.column_type {
                ColumnType::Text | ColumnType::Json => "TEXT",
                ColumnType::Integer | ColumnType::Boolean => "INTEGER",
            });
            if table.key.one() == Some(c.name.as_str()) {
                column.push_str(" PRIMARY KEY");
            }
            if c.required {
                column.push_str(" NOT NULL");
            }
            match c.column_type {
                ColumnType::Boolean => column.push_str(&format!(" CHECK (\"{name}\" IN (0, 1))")),
                ColumnType::Json => column.push_str(&format!(" CHECK (json_valid(\"{name}\"))")),
                ColumnType::Text | ColumnType::Integer => {}
            }
            column
        })
        .collect();
    let primary = match &table.key {
        TableKey::One(_) => String::new(),
        TableKey::Two([a, b]) => format!(", PRIMARY KEY (\"{a}\", \"{b}\")"),
    };
    format!(
        "CREATE TABLE \"{}\" ({}{primary}) STRICT",
        table.name,
        columns.join(", ")
    )
}

/// **The file's tables stood** on `conn`, each by [`table_sql`].
pub fn stand(conn: &Connection, file: &SchemaFile) -> rusqlite::Result<()> {
    for table in &file.tables {
        conn.execute(&table_sql(table), [])?;
    }
    Ok(())
}

/// **Every query of the file proved**, each with its verdict, in the
/// file's order; `Err` where the tables themselves do not stand, which no
/// file the parse accepts should meet.
pub fn prove(file: &SchemaFile) -> Result<Vec<Verdict>, String> {
    let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
    stand(&conn, file).map_err(|e| format!("the tables do not stand: {e}"))?;
    for (_, sql) in STORE_READABLE {
        conn.execute(sql, [])
            .map_err(|e| format!("the store's tables do not stand: {e}"))?;
    }
    let declared: Vec<String> = file.tables.iter().map(|t| t.name.clone()).collect();
    let appended: Vec<String> = file.appends.iter().map(|a| a.table.clone()).collect();
    let denied: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let read: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let seen = denied.clone();
    let reads = read.clone();
    conn.authorizer(Some(move |ctx: AuthContext<'_>| {
        let allowed = match ctx.action {
            AuthAction::Select | AuthAction::Function { .. } | AuthAction::Recursive => true,
            AuthAction::Read { table_name, .. } => {
                declared.iter().any(|d| d == table_name)
                    || table_name == "json_each"
                    || table_name == "json_tree"
                    || STORE_READABLE.iter().any(|(name, _)| *name == table_name)
            }
            _ => false,
        };
        if allowed {
            if let AuthAction::Read { table_name, .. } = ctx.action {
                let mut read = reads.lock().unwrap_or_else(|e| e.into_inner());
                if !read.iter().any(|t| t == table_name) {
                    read.push(table_name.to_owned());
                }
            }
            Authorization::Allow
        } else {
            let mut first = seen.lock().unwrap_or_else(|e| e.into_inner());
            if first.is_none() {
                *first = Some(match ctx.action {
                    AuthAction::Read { table_name, .. } => format!(
                        "it reads {table_name}, which is no declared table, json_each, json_tree or the store's turn, event, message or part"
                    ),
                    other => format!("it asks the action {other:?}, which a query never takes"),
                });
            }
            Authorization::Deny
        }
    }));
    let verdicts = file
        .queries
        .iter()
        .map(|query| {
            *denied.lock().unwrap_or_else(|e| e.into_inner()) = None;
            read.lock().unwrap_or_else(|e| e.into_inner()).clear();
            let refused = one(&conn, query, &denied, &read, &appended).err();
            Verdict {
                name: query.name.clone(),
                refused,
            }
        })
        .collect();
    conn.authorizer(None::<fn(AuthContext<'_>) -> Authorization>);
    Ok(verdicts)
}

/// One query proved, or why not.
fn one(
    conn: &Connection,
    query: &Query,
    denied: &Mutex<Option<String>>,
    read: &Mutex<Vec<String>>,
    appended: &[String],
) -> Result<(), String> {
    let stmt = match conn.prepare(&query.sql) {
        Ok(stmt) => stmt,
        Err(rusqlite::Error::MultipleStatement) => {
            return Err("it is more than one statement".to_owned());
        }
        Err(e) => {
            let why = denied.lock().unwrap_or_else(|e| e.into_inner()).take();
            return Err(match why {
                Some(why) => why,
                None => format!("it does not prepare: {e}"),
            });
        }
    };
    if stmt.column_count() == 0 {
        return Err("it is no SELECT: it answers no column".to_owned());
    }
    if !stmt.readonly() {
        return Err("the engine reports that it writes".to_owned());
    }
    if stmt.is_explain() != 0 {
        return Err("it is an EXPLAIN".to_owned());
    }
    let mut named: Vec<&str> = Vec::new();
    for index in 1..=stmt.parameter_count() {
        match stmt.parameter_name(index) {
            None => return Err("it holds an anonymous parameter, ?".to_owned()),
            Some(name) if name.starts_with('?') => {
                return Err(format!("it holds the numbered parameter {name}"));
            }
            Some(name) => match name.strip_prefix(':') {
                Some(name) => named.push(name),
                None => {
                    return Err(format!(
                        "it holds the parameter {name}, spelled other than :name"
                    ));
                }
            },
        }
    }
    if let Some(p) = query
        .parameters
        .iter()
        .find(|p| !named.contains(&p.name.as_str()))
    {
        return Err(format!("it never references the declared :{}", p.name));
    }
    if let Some(n) = named
        .iter()
        .find(|n| !query.parameters.iter().any(|p| p.name == **n))
    {
        return Err(format!("it references :{n}, which is not declared"));
    }
    let read = read.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let columns = stmt.columns_with_metadata();
    for table in appended.iter().filter(|t| read.contains(t)) {
        let selects_origin = columns
            .iter()
            .any(|c| c.table_name() == Some(table.as_str()) && c.origin_name() == Some("origin"));
        if !selects_origin {
            return Err(format!(
                "it reads {table}, which an append names, and selects no column of its origin"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema_file::{TEMPLATE_1, parse};

    const TREE: &str = r#"
[[table]]
name = "node"
key = "id"
[[table.column]]
name = "id"
type = "integer"
required = true
[[table.column]]
name = "parent"
type = "integer"
required = false
[[table.column]]
name = "tags"
type = "json"
required = false
[[table.column]]
name = "done"
type = "boolean"
required = false
"#;

    /// The verdict of one query over the tree, with the parameters given.
    fn verdict(sql: &str, parameters: &str) -> Option<String> {
        let file = format!(
            "{TREE}\n[[query]]\nname = \"q\"\nsql = '''{sql}'''\nparameters = [{parameters}]\n"
        );
        let file = parse(file.as_bytes()).unwrap();
        prove(&file).unwrap().remove(0).refused
    }

    /// **Template 1's query proves**, as does every query the member
    /// admits: a recursive walk, `json_each` and a scalar JSON function.
    #[test]
    fn what_the_member_admits_proves() {
        let template = parse(TEMPLATE_1.as_bytes()).unwrap();
        assert_eq!(
            prove(&template).unwrap(),
            vec![Verdict {
                name: "entry".into(),
                refused: None
            }]
        );
        for (sql, parameters) in [
            (
                "SELECT id FROM node WHERE parent = :p",
                r#"{ name = "p", type = "integer" }"#,
            ),
            (
                "WITH RECURSIVE down(id) AS (SELECT id FROM node WHERE id = :root UNION ALL SELECT n.id FROM node n JOIN down d ON n.parent = d.id) SELECT id FROM down",
                r#"{ name = "root", type = "integer" }"#,
            ),
            ("SELECT n.id, j.value FROM node n, json_each(n.tags) j", ""),
            (
                "SELECT json_extract(tags, '$.a') FROM node WHERE done = :d",
                r#"{ name = "d", type = "boolean" }"#,
            ),
            (
                "SELECT id FROM node WHERE id = :a OR parent = :a",
                r#"{ name = "a", type = "integer" }"#,
            ),
        ] {
            assert_eq!(verdict(sql, parameters), None, "{sql}");
        }
    }

    /// **What the member refuses is refused**, each with why.
    ///
    /// Perturbation (measured 2026-12-12): allow a read of any table, and
    /// the engine's own schema and the pragma table read through.
    #[test]
    fn what_the_member_refuses_is_refused() {
        let p = r#"{ name = "p", type = "integer" }"#;
        for (sql, parameters, why) in [
            ("SELECT name FROM sqlite_schema", "", "reads sqlite_master"),
            (
                "SELECT * FROM pragma_table_info('node')",
                "",
                "reads pragma_table_info",
            ),
            ("SELECT 1; SELECT 2", "", "more than one statement"),
            (
                "INSERT INTO node (id) VALUES (1)",
                "",
                "a query never takes",
            ),
            ("DELETE FROM node", "", "a query never takes"),
            ("ATTACH ':memory:' AS other", "", "a query never takes"),
            ("BEGIN", "", "a query never takes"),
            ("EXPLAIN SELECT id FROM node", "", "EXPLAIN"),
            (
                "SELECT id FROM node WHERE id = ?",
                "",
                "anonymous parameter",
            ),
            (
                "SELECT id FROM node WHERE id = ?1",
                "",
                "numbered parameter ?1",
            ),
            (
                "SELECT id FROM node WHERE id = @p",
                p,
                "spelled other than :name",
            ),
            (
                "SELECT id FROM node WHERE id = $p",
                p,
                "spelled other than :name",
            ),
            (
                "SELECT id FROM node WHERE id = :q",
                p,
                "never references the declared :p",
            ),
            (
                "SELECT id FROM node WHERE id = :p OR id = :q",
                p,
                "references :q, which is not declared",
            ),
            ("SELECT id FROM nowhere", "", "does not prepare"),
            ("-- nothing", "", "no SELECT"),
        ] {
            let refused = verdict(sql, parameters).unwrap_or_else(|| panic!("{sql} proved"));
            assert!(refused.contains(why), "{sql}: {refused}");
        }
    }

    /// **The tables stand as the member stands them**: a boolean held to 0
    /// and 1, JSON held well-formed, a required column not null, and the
    /// key unique.
    #[test]
    fn the_tables_stand_as_the_member_stands_them() {
        let file = parse(TREE.as_bytes()).unwrap();
        let conn = Connection::open_in_memory().unwrap();
        stand(&conn, &file).unwrap();
        let insert = |sql: &str| conn.execute(sql, []).is_ok();
        assert!(insert(
            "INSERT INTO node (id, tags, done) VALUES (1, '[1]', 1)"
        ));
        assert!(!insert("INSERT INTO node (id, done) VALUES (2, 2)"));
        assert!(!insert(
            "INSERT INTO node (id, tags) VALUES (3, 'not json')"
        ));
        assert!(!insert("INSERT INTO node (id) VALUES (1)"));
        assert!(!insert("INSERT INTO node (id, parent) VALUES (4, 'x')"));
        // A required column refuses a null. An `integer` key is the
        // engine's rowid alias, so a null there takes the next rowid, as
        // it does in the member, which stands the same statement.
        let template = parse(TEMPLATE_1.as_bytes()).unwrap();
        stand(&conn, &template).unwrap();
        assert!(!insert(
            "INSERT INTO entries (key, value) VALUES ('a', NULL)"
        ));
        assert!(!insert(
            "INSERT INTO entries (key, value) VALUES (NULL, '1')"
        ));
        assert!(insert("INSERT INTO entries (key, value) VALUES ('a', '1')"));
    }

    /// **A key of two columns stands as one primary key** of both, in the
    /// key's order: two rows may share either column, never both.
    #[test]
    fn a_two_column_key_stands_as_one_primary_key() {
        let shape = crate::schema_file::fixed::shape("risky_words").unwrap();
        let mut table = shape.table();
        table.name = "risky".to_owned();
        assert!(table_sql(&table).ends_with(", PRIMARY KEY (\"word\", \"risky_verb\")) STRICT"));
        let file = SchemaFile {
            about: None,
            tables: vec![table],
            election: None,
            queries: vec![],
            appends: vec![],
        };
        let conn = Connection::open_in_memory().unwrap();
        stand(&conn, &file).unwrap();
        let insert = |sql: &str| conn.execute(sql, []).is_ok();
        let row = |w: &str, v: &str| {
            format!("INSERT INTO risky (word, risky_verb, source) VALUES ('{w}', '{v}', 's')")
        };
        assert!(insert(&row("a", "x")));
        assert!(insert(&row("a", "y")));
        assert!(insert(&row("b", "x")));
        assert!(!insert(&row("a", "x")));
    }

    /// **The store's `turn`, `event`, `message` and `part` may be read**,
    /// as the member admits them; its other tables may not.
    ///
    /// Perturbation: leave the store's tables out of the proof, and the
    /// read of `turn` is refused.
    #[test]
    fn the_stores_four_tables_may_be_read() {
        for sql in [
            "SELECT conversation, loop FROM turn WHERE run = :run",
            "SELECT e.kind, m.role FROM event e JOIN message m ON m.event_id = e.id WHERE e.run = :run",
            "SELECT text FROM part p JOIN event e ON p.event_id = e.id WHERE e.run = :run",
        ] {
            assert_eq!(
                verdict(sql, "{ name = \"run\", type = \"text\" }"),
                None,
                "{sql}"
            );
        }
        for sql in [
            "SELECT key FROM field",
            "SELECT perplexity FROM measurement",
        ] {
            assert!(verdict(sql, "").is_some(), "{sql}");
        }
    }

    /// The tables `note` (taking the append `keep`) and `plain`, and the
    /// query `q` of `sql`.
    fn appended(sql: &str) -> Option<String> {
        let file = format!(
            "{}\n[[query]]\nname = \"q\"\nsql = '''{sql}'''\n",
            r#"
[[table]]
name = "note"
key = "id"
[[table.column]]
name = "id"
type = "integer"
required = true
[[table.column]]
name = "origin"
type = "text"
required = true
[[table.column]]
name = "body"
type = "text"
required = true

[[table]]
name = "plain"
key = "k"
[[table.column]]
name = "k"
type = "text"
required = true

[[append]]
name = "keep"
table = "note"
binding = [{ column = "origin", input = "origin" }, { column = "body", input = "received" }]
"#
        );
        prove(&parse(file.as_bytes()).unwrap())
            .unwrap()
            .remove(0)
            .refused
    }

    /// **A query reading a table an append names selects its `origin`**,
    /// by the result columns' origins as the member reads them; one that
    /// reads the table and selects no such column is refused, in a
    /// subquery too. A query that reads no appended table is not held to it.
    ///
    /// Perturbation: skip the origin check, and the query selecting `body`
    /// alone proves.
    #[test]
    fn a_query_of_an_appended_table_selects_its_origin() {
        assert_eq!(appended("SELECT body, origin FROM note"), None);
        assert_eq!(
            appended("SELECT n.body, n.origin AS o FROM note n, plain p WHERE p.k = n.body"),
            None
        );
        assert_eq!(appended("SELECT k FROM plain"), None);
        for sql in [
            "SELECT body FROM note",
            "SELECT count(*) FROM note",
            "SELECT k FROM plain WHERE k IN (SELECT body FROM note)",
        ] {
            let refused = appended(sql).unwrap_or_else(|| panic!("{sql} proved"));
            assert!(
                refused.contains("selects no column of its origin"),
                "{sql}: {refused}"
            );
        }
    }
}
