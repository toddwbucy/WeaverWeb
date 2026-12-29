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
//! spelled `:name`, or where it reads a table an append, a prepared write or a
//! rule names and selects no column whose origin is that table's `origin`.
//!
//! **What a query may read** is the member's list (`engine/sqlite/laid.rs`
//! at [`super::SCHEMA_FILE_READ_AT`]): a declared table that is not hidden,
//! its search index by its name, the store's own [`HISTORY_TABLES`], and `json_each`
//! and `json_tree`. The store's tables stand beside the declared ones as in
//! the member's scratch, so the authorizer, and not a missing table, is what
//! refuses `field`, `measurement` and `series`; an index's shadow tables are
//! refused by it too. It may call any function but [`REFUSED_FUNCTIONS`]:
//! this proof prepares and never runs a query, so refusing them here is
//! agreement with the member alone.
//!
//! **A second judge reads what the first is not asked** ([`Bare`]): the
//! engine asks the authorizer nothing about a column a `USING` or a
//! `NATURAL` join matches, so each statement is prepared again where only
//! the readable tables stand, and the tables its program opens are read as
//! the authorizer's are. A laid schema is never replaced, so a query the
//! member would refuse at the first load is refused here.
//!
//! The engine is `rusqlite`'s bundled one at the release
//! the member carries, so a query proved here prepares there. A refusal
//! here is the member's `query-refused: <name>` at open, found before any
//! agent exists.

use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};

use super::search::{Search, Tokenizer};
use super::{ColumnType, Query, SchemaFile, Table, TableKey};

/// **The store's own tables**, as the member stands them beside the
/// declared ones, read at the commit its first line names.
const STORE_TABLES: &str = include_str!("store-tables-3d54fb6d.sql");

/// **The store's tables a named query may read**, across every session.
pub const HISTORY_TABLES: [&str; 4] = ["turn", "event", "message", "part"];

/// The functions the member refuses: `load_extension`, which its connection
/// never enables, and `rtreecheck`, which reads a table its argument names.
const REFUSED_FUNCTIONS: [&str; 2] = ["load_extension", "rtreecheck"];

/// **One query's verdict**: its name, why it is refused where it is, and
/// the tables its preparation read, in the order the authorizer met them
/// (`json_each` and `json_tree` among them where it calls them). The data
/// cycle's band and read mark name them (Spec 6.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub name: String,
    pub refused: Option<String>,
    pub reads: Vec<String>,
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

/// **The statements that stand a table's search index**, as the member
/// stands it: the FTS5 table over the table's rows by its key, then the
/// three triggers that keep it.
pub fn search_sql(table: &Table, search: &Search) -> Vec<String> {
    let (name, on) = (&search.name, &table.name);
    // The parse admits an index only over a table of one integer key.
    let key = table.key.one().unwrap_or_default();
    let tokenizer = search.tokenizer.unwrap_or(Tokenizer::Unicode61).as_str();
    let columns = search
        .columns
        .iter()
        .map(|c| format!("\"{c}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let of = |row: &str| {
        std::iter::once(key)
            .chain(search.columns.iter().map(String::as_str))
            .map(|c| format!("{row}.\"{c}\""))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let insert = format!(
        "INSERT INTO \"{name}\" (rowid, {columns}) VALUES ({});",
        of("new")
    );
    let delete = format!(
        "INSERT INTO \"{name}\" (\"{name}\", rowid, {columns}) VALUES ('delete', {});",
        of("old")
    );
    vec![
        format!(
            "CREATE VIRTUAL TABLE \"{name}\" USING fts5({columns}, content = \"{on}\", content_rowid = \"{key}\", tokenize = '{tokenizer}')"
        ),
        format!("CREATE TRIGGER \"{name}_ai\" AFTER INSERT ON \"{on}\" BEGIN {insert} END"),
        format!("CREATE TRIGGER \"{name}_ad\" AFTER DELETE ON \"{on}\" BEGIN {delete} END"),
        format!(
            "CREATE TRIGGER \"{name}_au\" AFTER UPDATE ON \"{on}\" BEGIN {delete} {insert} END"
        ),
    ]
}

/// **The file's tables stood** on `conn`, each by [`table_sql`], its search
/// index after it, and then the store's own. The store's stand where the
/// name is free: a version saved before `turn` was the store's may declare
/// a `turn` of its own, and its queries are still proved against that one.
pub fn stand(conn: &Connection, file: &SchemaFile) -> rusqlite::Result<()> {
    for table in &file.tables {
        conn.execute(&table_sql(table), [])?;
        if let Some(search) = &table.search {
            for statement in search_sql(table, search) {
                conn.execute_batch(&statement)?;
            }
        }
    }
    conn.execute_batch(STORE_TABLES)
}

/// **Every query of the file proved**, each with its verdict, in the
/// file's order; `Err` where the tables themselves do not stand, which no
/// file the parse accepts should meet.
pub fn prove(file: &SchemaFile) -> Result<Vec<Verdict>, String> {
    let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
    stand(&conn, file).map_err(|e| format!("the tables do not stand: {e}"))?;
    // Each declared table a query may read and its search index, by name.
    let declared: Vec<String> = file
        .tables
        .iter()
        .filter(|t| file.access(&t.name).reads())
        .flat_map(|t| std::iter::once(&t.name).chain(t.search.as_ref().map(|s| &s.name)))
        .cloned()
        .collect();
    // Each hidden table and its search index, so a refusal says why.
    let hidden: Vec<String> = file
        .tables
        .iter()
        .filter(|t| !file.access(&t.name).reads())
        .flat_map(|t| std::iter::once(&t.name).chain(t.search.as_ref().map(|s| &s.name)))
        .cloned()
        .collect();
    let bare = Bare::stand(file).map_err(|e| format!("the second store does not stand: {e}"))?;
    let readable = declared.clone();
    // The tables a running agent's rows land in.
    let marked: Vec<String> = file
        .tables
        .iter()
        .filter(|t| file.takes_rows(&t.name))
        .map(|t| t.name.clone())
        .collect();
    let denied: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let read: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let seen = denied.clone();
    let reads = read.clone();
    conn.authorizer(Some(move |ctx: AuthContext<'_>| {
        let allowed = match ctx.action {
            AuthAction::Select | AuthAction::Recursive => true,
            AuthAction::Function { function_name } => !REFUSED_FUNCTIONS.contains(&function_name),
            AuthAction::Read { table_name, .. } => {
                declared.iter().any(|d| d == table_name)
                    || HISTORY_TABLES.contains(&table_name)
                    || table_name == "json_each"
                    || table_name == "json_tree"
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
                    AuthAction::Read { table_name, .. }
                        if hidden.iter().any(|h| h == table_name) =>
                    {
                        format!("it reads {table_name}, which is hidden")
                    }
                    AuthAction::Read { table_name, .. } => format!(
                        "it reads {table_name}, which is no declared table, declared search index, json_each, json_tree or the store's turn, event, message or part"
                    ),
                    AuthAction::Function { function_name } => format!(
                        "it calls {function_name}, which the agent refuses"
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
            let refused = one(&conn, &bare, query, &denied, &read, &readable, &marked).err();
            let reads = read.lock().unwrap_or_else(|e| e.into_inner()).clone();
            Verdict {
                name: query.name.clone(),
                refused,
                reads,
            }
        })
        .collect();
    conn.authorizer(None::<fn(AuthContext<'_>) -> Authorization>);
    Ok(verdicts)
}

/// One query proved, or why not.
fn one(
    conn: &Connection,
    bare: &Bare,
    query: &Query,
    denied: &Mutex<Option<String>>,
    read: &Mutex<Vec<String>>,
    readable: &[String],
    marked: &[String],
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
    for name in bare.opens(&query.sql)? {
        if !readable.contains(&name) && !HISTORY_TABLES.contains(&name.as_str()) {
            return Err(format!("it opens {name}, which no query may read"));
        }
        let mut read = read.lock().unwrap_or_else(|e| e.into_inner());
        if !read.contains(&name) {
            read.push(name);
        }
    }
    let read = read.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let columns = stmt.columns_with_metadata();
    for table in marked.iter().filter(|t| read.contains(t)) {
        let selects_origin = columns
            .iter()
            .any(|c| c.table_name() == Some(table.as_str()) && c.origin_name() == Some("origin"));
        if !selects_origin {
            return Err(format!(
                "it reads {table}, which a named append, a prepared write or a rule names, and selects no column of its origin"
            ));
        }
    }
    Ok(())
}

/// **A store of the tables a query may read and no other**, as the member's
/// second judge stands it: the history, and each declared table that is not
/// hidden with its search index. A statement naming any other does not
/// prepare on it.
struct Bare(Connection);

impl Bare {
    fn stand(file: &SchemaFile) -> rusqlite::Result<Bare> {
        let conn = Connection::open_in_memory()?;
        let mut readable = file.clone();
        readable.tables.retain(|t| file.access(&t.name).reads());
        stand(&conn, &readable)?;
        conn.execute_batch("DROP TABLE field; DROP TABLE measurement; DROP TABLE series;")?;
        // **The engine's own tables.** A module such as `dbstat` stands as a
        // table under its name with nothing declared, and `pragma_<name>`
        // does for each pragma, and no page of the program names either. A
        // view that cannot be read takes each such name; a readable table of
        // that name stands first and keeps it.
        let listed = |pragma: &str, prefix: &str| -> rusqlite::Result<Vec<String>> {
            conn.prepare(pragma)?
                .query_map([], |row| {
                    Ok(format!("{prefix}{}", row.get::<_, String>(0)?))
                })?
                .collect()
        };
        let mut names = listed("PRAGMA module_list", "")?;
        names.extend(listed("PRAGMA pragma_list", "pragma_")?);
        for name in names
            .iter()
            .filter(|n| !["json_each", "json_tree"].contains(&n.as_str()))
        {
            conn.execute_batch(&format!(
                "CREATE VIEW IF NOT EXISTS \"{name}\" AS SELECT 1 FROM \"no table a query reads\""
            ))?;
        }
        Ok(Bare(conn))
    }

    /// The tables the statement's program opens, by the root pages its steps
    /// name; the engine's own catalog among them.
    fn opens(&self, sql: &str) -> Result<Vec<String>, String> {
        let judged = |e: rusqlite::Error| format!("it names what no query may read: {e}");
        // A statement may begin with empty ones, which `EXPLAIN` may not.
        let sql = sql.trim_start_matches(|c: char| c == ';' || c.is_ascii_whitespace());
        // The program is listed and never run, so no parameter needs a value.
        let pages = || -> rusqlite::Result<Vec<(i64, i64)>> {
            let mut program = self.0.prepare(&format!("EXPLAIN {sql}"))?;
            let mut steps = program.raw_query();
            let mut pages = Vec::new();
            while let Some(step) = steps.next()? {
                let opcode: String = step.get("opcode")?;
                if matches!(opcode.as_str(), "OpenRead" | "OpenWrite" | "ReopenIdx") {
                    pages.push((step.get("p3")?, step.get("p2")?));
                }
            }
            Ok(pages)
        };
        let mut opened: Vec<String> = Vec::new();
        for page in pages().map_err(judged)? {
            let name = match page {
                (0, 1) => "sqlite_schema".to_owned(),
                (0, page) => self
                    .0
                    .query_row(
                        "SELECT tbl_name FROM sqlite_schema WHERE rootpage = ?1",
                        [page],
                        |row| row.get(0),
                    )
                    .map_err(judged)?,
                _ => "another database".to_owned(),
            };
            if !opened.contains(&name) {
                opened.push(name);
            }
        }
        Ok(opened)
    }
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
                refused: None,
                reads: vec!["entries".into()],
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
            writes: vec![],
            rules: vec![],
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

    /// **The store's `turn`, `event`, `message` and `part` are read, and no
    /// other of its tables**: `field`, `measurement` and `series` stand
    /// beside them as in the member's scratch, so the authorizer refuses
    /// each by name.
    ///
    /// Perturbations: drop [`HISTORY_TABLES`] from the authorizer, and the
    /// first query is refused; admit a read of any table, and the read of
    /// `field` proves.
    #[test]
    fn the_stores_history_is_read_and_its_other_tables_are_not() {
        let run = "{ name = \"run\", type = \"text\" }";
        for sql in [
            "SELECT conversation, loop, channel, dialer, event_id FROM turn WHERE run = :run",
            "SELECT e.kind, e.session, e.turn, e.sequence, m.role, m.parts FROM event e JOIN message m ON m.event_id = e.id WHERE e.run = :run",
            "SELECT p.block, p.text, p.name, p.arguments, p.content, p.ordinal FROM part p JOIN event e ON p.event_id = e.id WHERE e.run = :run",
            "SELECT n.id FROM node n JOIN event e ON e.id = n.id WHERE e.run = :run",
        ] {
            assert_eq!(verdict(sql, run), None, "{sql}");
        }
        for table in ["field", "measurement", "series"] {
            let refused = verdict(&format!("SELECT * FROM {table}"), "").expect(table);
            assert!(
                refused.contains(&format!("reads {table}, which is no declared table")),
                "{refused}"
            );
        }
    }

    /// **A version declaring a `turn` of its own still proves against it**,
    /// saved before the store held the name; the store's other tables stand
    /// beside it.
    #[test]
    fn a_saved_versions_own_turn_is_the_one_its_queries_read() {
        let text = format!(
            "{}\n[[query]]\nname = \"q\"\nsql = \"SELECT parent FROM turn\"\n",
            TREE.replace("name = \"node\"", "name = \"turn\"")
        );
        let file = crate::schema_file::parse_saved(text.as_bytes()).unwrap();
        assert_eq!(prove(&file).unwrap()[0].refused, None);
    }

    /// **A declared search index is read by its name and its shadow tables
    /// by no one**: the agent's own fixture proves, reading the index and
    /// its table, and `MATCH`, `snippet` and `bm25` with it; each shadow
    /// table is refused.
    ///
    /// Perturbation: leave the indexes out of the names the authorizer
    /// admits, and the fixture's query is refused.
    #[test]
    fn a_search_index_is_read_by_its_name_alone() {
        use crate::schema_file::filter_tests::SEARCH;
        let one = |sql: &str| {
            let (tables, _) = SEARCH.split_once("[[query]]").unwrap();
            let text = format!("{tables}[[query]]\nname = \"q\"\nsql = \"{sql}\"\n");
            prove(&parse(text.as_bytes()).unwrap()).unwrap().remove(0)
        };
        let fixture = prove(&parse(SEARCH.as_bytes()).unwrap()).unwrap().remove(0);
        assert_eq!(fixture.refused, None);
        assert_eq!(fixture.reads, ["docs", "docs_search"]);
        let ranked = one(
            "SELECT rowid, bm25(docs_search) FROM docs_search WHERE docs_search MATCH 'a' ORDER BY rank",
        );
        assert_eq!(ranked.refused, None);
        for suffix in crate::schema_file::search::SHADOW_SUFFIXES {
            // An index over a table's rows keeps no `_content` table.
            let refused = one(&format!("SELECT * FROM docs_search{suffix}"))
                .refused
                .expect(suffix);
            if suffix != "_content" {
                assert!(
                    refused.contains(&format!("reads docs_search{suffix}, which is no declared")),
                    "{refused}"
                );
            }
        }
    }

    /// **The index stands as the member stands it**: a row's insert, change
    /// and removal reach it.
    #[test]
    fn the_index_follows_its_tables_rows() {
        use crate::schema_file::filter_tests::SEARCH;
        let conn = Connection::open_in_memory().unwrap();
        stand(&conn, &parse(SEARCH.as_bytes()).unwrap()).unwrap();
        let found = |word: &str| -> i64 {
            conn.query_row(
                "SELECT count(*) FROM docs_search WHERE docs_search MATCH ?1",
                [word],
                |row| row.get(0),
            )
            .unwrap()
        };
        let run = |sql: &str| conn.execute(sql, []).unwrap();
        run("INSERT INTO docs (id, title, body) VALUES (1, 'gate', 'the first door')");
        assert_eq!((found("door"), found("window")), (1, 0));
        run("UPDATE docs SET body = 'the first window' WHERE id = 1");
        assert_eq!((found("door"), found("window")), (0, 1));
        run("DELETE FROM docs WHERE id = 1");
        assert_eq!(found("gate"), 0);
    }

    /// **A query calling `load_extension` is refused**, as the member's
    /// connection refuses it; any other function is admitted.
    ///
    /// Perturbation: admit every function, and the query proves.
    #[test]
    fn a_query_never_loads_an_extension() {
        let refused = verdict("SELECT load_extension('x')", "").expect("refused");
        assert!(refused.contains("load_extension"), "{refused}");
        assert_eq!(verdict("SELECT upper('x')", ""), None);
    }

    /// **The agent's own probes of a query's origin**, the member's column
    /// of each line, stood on its fixture: this proof answers as the
    /// member's does on every one.
    #[test]
    fn the_agents_origin_probes_answer_as_its_member() {
        use crate::schema_file::filter_tests::{ORIGIN_PROBES, PROBES};
        let mut read = 0;
        for line in ORIGIN_PROBES
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
        {
            let mut parts = line.splitn(4, '|');
            let (name, member) = (parts.next().unwrap(), parts.next().unwrap());
            let sql = parts.nth(1).unwrap().replace("\\n", "\n");
            let text = format!("{PROBES}\n[[query]]\nname = \"q\"\nsql = \"\"\"\n{sql}\"\"\"\n");
            let verdict = prove(&parse(text.as_bytes()).unwrap()).unwrap().remove(0);
            assert_eq!(
                verdict.refused.is_none(),
                member == "admit",
                "{name}: {:?}",
                verdict.refused
            );
            read += 1;
        }
        assert_eq!(read, 46);
    }

    /// **A query reading a rule's table selects its `origin`** too.
    ///
    /// Perturbation: mark the appends' tables alone, and the query selecting
    /// `request` alone proves.
    #[test]
    fn a_query_of_a_rules_table_selects_its_origin() {
        use crate::schema_file::filter_tests::RULE;
        let one = |sql: &str| {
            let text = format!("{RULE}\n[[query]]\nname = \"q\"\nsql = \"{sql}\"\n");
            prove(&parse(text.as_bytes()).unwrap())
                .unwrap()
                .remove(0)
                .refused
        };
        assert_eq!(one("SELECT request, origin FROM seen"), None);
        assert_eq!(one("SELECT k FROM notes"), None);
        let refused = one("SELECT request FROM seen").expect("refused");
        assert!(
            refused.contains("reads seen, which a named append, a prepared write or a rule names"),
            "{refused}"
        );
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

    /// The verdict of `sql` over the file of every mark.
    fn over_marks(sql: &str) -> Verdict {
        use crate::schema_file::access_tests::MARKED;
        let text = format!("{MARKED}\n[[query]]\nname = \"q\"\nsql = '''{sql}'''\n");
        prove(&parse(text.as_bytes()).unwrap()).unwrap().remove(0)
    }

    /// **No query reads a hidden table by any way in**, the ways of
    /// WeaverAgent's own test of its member: alone, in other letters,
    /// quoted, with its schema's name, joined, in a subquery, a later arm or
    /// a common table expression, counted with no column, and as the test of
    /// another row. The same over a table that is not hidden proves.
    ///
    /// Perturbation (measured 2026-12-29): leave the hidden table among what
    /// a query may read, in both judges, and the first way proves.
    #[test]
    fn no_query_reads_a_hidden_table() {
        for way in [
            "SELECT rule FROM TABLE",
            "SELECT rule FROM [TABLE]",
            "SELECT rule FROM main.TABLE",
            "SELECT p.rule FROM plain p JOIN TABLE s ON s.id = p.id",
            "SELECT (SELECT max(rule) FROM TABLE) AS r FROM plain",
            "SELECT rule FROM plain UNION ALL SELECT rule FROM TABLE",
            "WITH s AS (SELECT rule FROM TABLE) SELECT rule FROM s",
            "SELECT count(*) AS n FROM TABLE",
            "SELECT rule FROM plain WHERE EXISTS (SELECT 1 FROM TABLE)",
            "SELECT rule FROM plain WHERE id IN (SELECT id FROM TABLE)",
            "SELECT p.rule FROM plain p NATURAL JOIN TABLE s",
            "SELECT p.rule FROM plain p JOIN TABLE s USING (id, rule)",
        ] {
            for named in ["rules", "RULES"] {
                let asked = way.replace("TABLE", named);
                assert!(over_marks(&asked).refused.is_some(), "{asked}");
            }
            let open = way.replace("TABLE", "plain");
            assert_eq!(over_marks(&open).refused, None, "{open}");
        }
        let said = over_marks("SELECT rule FROM rules").refused.unwrap();
        assert_eq!(said, "it reads rules, which is hidden");
        let searched = crate::schema_file::filter_tests::SEARCH.replacen(
            "name = \"docs\"",
            "name = \"docs\"\naccess = \"hidden\"",
            1,
        );
        let verdict = prove(&parse(searched.as_bytes()).unwrap())
            .unwrap()
            .remove(0);
        assert!(verdict.refused.unwrap().ends_with("which is hidden"));
    }

    /// **What the authorizer is not asked, the second judge finds**: a join
    /// by `NATURAL` or `USING` that selects no column of the joined table.
    /// So a table a running agent's rows land in is held to its `origin`,
    /// and the engine's own tables are refused.
    ///
    /// Perturbation (measured 2026-12-29): leave out what `Bare::opens`
    /// answers, and a case here proves.
    #[test]
    fn a_table_joined_by_its_columns_names_is_read() {
        // The authorizer is asked of the first, whose one name is the rowid's,
        // and of no column of the second.
        for join in ["JOIN notes USING (id)", "NATURAL JOIN notes"] {
            let joined = over_marks(&format!("SELECT p.rule FROM plain p {join}"));
            assert!(joined.reads.contains(&"notes".to_owned()), "{joined:?}");
            assert!(joined.refused.unwrap().contains("reads notes"), "{join}");
        }
        let whole = over_marks("SELECT p.rule, n.origin FROM plain p JOIN notes n USING (id)");
        assert_eq!(whole.refused, None);
        for sql in [
            "SELECT p.rule FROM plain p NATURAL JOIN sqlite_schema",
            "SELECT p.rule FROM plain p NATURAL JOIN field",
            "SELECT p.rule FROM plain p NATURAL JOIN pragma_module_list",
            "SELECT rtreecheck('main', 'rules')",
        ] {
            assert!(over_marks(sql).refused.is_some(), "{sql}");
        }
        let listed = over_marks("SELECT j.value FROM plain p, json_each('[1]') j");
        assert_eq!(listed.refused, None);
    }

    /// **A query of a table a prepared write names selects its `origin`**.
    ///
    /// Perturbation (measured 2026-12-29): leave the writes out of
    /// `takes_rows`, and the query selecting `rule` alone proves.
    #[test]
    fn a_query_of_a_written_table_selects_its_origin() {
        assert_eq!(over_marks("SELECT rule, origin FROM notes").refused, None);
        let refused = over_marks("SELECT rule FROM notes").refused.unwrap();
        assert!(refused.contains("a prepared write"), "{refused}");
    }
}
