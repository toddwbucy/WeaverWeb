//! The schema file's parse against the agent's grammar as read.

use super::*;

/// The passage as read, from its heading on.
const COPY: &str = include_str!("schema-file-a0510f87.md");

/// The passage's text with its line breaks as spaces, so a phrase the copy
/// wraps is found whole.
fn prose() -> String {
    COPY.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn refusal(source: &str) -> Refused {
    parse(source.as_bytes()).expect_err(source)
}

/// One table `t` keyed by `k`, with the columns given as TOML.
fn one_table(columns: &str) -> String {
    format!("[[table]]\nname = \"t\"\nkey = \"k\"\n{columns}")
}

const KEY_COLUMN: &str = "[[table.column]]\nname = \"k\"\ntype = \"text\"\nrequired = true\n";

/// **The copy is the one read at the pin**, its first line naming the
/// commit [`SCHEMA_FILE_READ_AT`] holds.
#[test]
fn the_schema_file_was_read_at_its_pin() {
    let first = COPY.lines().next().unwrap();
    assert!(first.contains(SCHEMA_FILE_READ_AT), "{first}");
    assert!(COPY.contains("### 2.1 The schema file"));
}

/// **Template 1 is the agent's, byte for byte**, and parses whole: one
/// table, its election, its query.
#[test]
fn template_1_is_the_agents_as_read() {
    let fence = COPY
        .split("```toml\n")
        .find(|block| block.starts_with("about = \"Template 1"))
        .expect("the copy writes template 1 in full")
        .split("```")
        .next()
        .unwrap();
    assert_eq!(TEMPLATE_1, fence);
    let file = parse(TEMPLATE_1.as_bytes()).unwrap();
    assert_eq!(file.tables.len(), 1);
    let entries = file.table("entries").unwrap();
    assert_eq!(entries.key, "key");
    assert_eq!(
        entries.column("value").unwrap().column_type,
        ColumnType::Json
    );
    assert!(entries.column("value").unwrap().required);
    let election = file.election.unwrap();
    assert!(election.all_kinds);
    assert_eq!(election.keys.len(), 2);
    assert_eq!(file.queries[0].name, "entry");
    assert_eq!(
        file.queries[0].parameters[0].parameter_type,
        ParameterType::Text
    );
}

/// **The reserved names are the copy's**: every identifier the passage
/// names between "A table never takes a name" and the refusal that closes
/// it, and none more, besides the names reserved ahead of the copy, each of
/// which the copy does not name yet.
#[test]
fn the_reserved_names_are_the_agents_as_read() {
    let prose = prose();
    let start = prose.find("**A table never takes a name").unwrap();
    let end = start
        + prose[start..]
            .find("Each refuses `BadValue` naming `table.<n>.name`")
            .unwrap();
    let mut named: Vec<&str> = prose[start..end]
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|token| is_identifier(token))
        .collect();
    for ahead in RESERVED_AHEAD_OF_THE_COPY {
        assert!(
            !named.contains(&ahead),
            "the copy names {ahead} now; take it off RESERVED_AHEAD_OF_THE_COPY"
        );
    }
    named.extend(RESERVED_AHEAD_OF_THE_COPY);
    named.sort_unstable();
    named.dedup();
    let mut ours: Vec<&str> = RESERVED
        .iter()
        .chain(RESERVED_PREFIXES.iter())
        .copied()
        .collect();
    ours.sort_unstable();
    assert_eq!(named, ours);
    for name in RESERVED {
        assert!(is_reserved(name), "{name}");
    }
    assert!(is_reserved("sqlite_master"));
    assert!(is_reserved("field_elected_x"));
    assert!(!is_reserved("entries"));
}

/// **The bounds are the copy's**: the file, the tables, the columns, the
/// queries, the statement and admin's entry bound.
#[test]
fn the_bounds_are_the_agents_as_read() {
    let prose = prose();
    for phrase in [
        format!("UTF-8, at most {FILE_BOUND} bytes"),
        format!("from 0 to {TABLES_BOUND} tables a file"),
        format!("Each table has 1 to {COLUMNS_BOUND} columns"),
        format!("from 0 to {QUERIES_BOUND} queries a file"),
        format!("its text 1 to {SQL_BOUND} bytes"),
        format!("at most {ENTRY_BOUND} bytes spelled"),
    ] {
        assert!(prose.contains(&phrase), "{phrase}");
    }
}

/// **An empty file is a file of no tables**, and a file past its bound or
/// not UTF-8 is `Malformed`, naming no field.
#[test]
fn the_whole_file_is_judged_first() {
    let empty = parse(b"").unwrap();
    assert!(empty.tables.is_empty() && empty.queries.is_empty() && empty.election.is_none());
    let long = format!("about = \"{}\"", "a".repeat(FILE_BOUND));
    assert_eq!(refusal(&long).word, Word::Malformed);
    let bad = parse(&[0xff, 0xfe]).unwrap_err();
    assert_eq!((bad.word, bad.field.as_str()), (Word::Malformed, ""));
    assert_eq!(refusal("about = ").word, Word::Malformed);
}

/// **Each refusal names its place**, by index from zero, with the agent's
/// word.
#[test]
fn each_refusal_names_its_place() {
    let cases: Vec<(String, Word, &str)> = vec![
        ("colour = 1".into(), Word::UnknownField, "colour"),
        (
            one_table(&format!("{KEY_COLUMN}shade = 1\n")),
            Word::UnknownField,
            "table.0.column.0.shade",
        ),
        (
            "[[table]]\nname = \"t\"\nkey = \"k\"\n".into(),
            Word::MissingField,
            "table.0.column",
        ),
        (
            "[[table]]\nname = \"t\"\n[[table.column]]\nname = \"k\"\ntype = \"text\"\nrequired = true\n".into(),
            Word::MissingField,
            "table.0.key",
        ),
        (
            one_table("[[table.column]]\nname = \"k\"\ntype = \"text\"\n"),
            Word::MissingField,
            "table.0.column.0.required",
        ),
        (
            one_table("[[table.column]]\nname = \"k\"\ntype = \"real\"\nrequired = true\n"),
            Word::BadValue,
            "table.0.column.0.type",
        ),
        (
            one_table("[[table.column]]\nname = \"k\"\ntype = \"text\"\nrequired = false\n"),
            Word::BadValue,
            "table.0.key",
        ),
        (
            format!("[[table]]\nname = \"t\"\nkey = [\"k\"]\n{KEY_COLUMN}"),
            Word::BadValue,
            "table.0.key",
        ),
        (
            format!("[[table]]\nname = \"event\"\nkey = \"k\"\n{KEY_COLUMN}"),
            Word::BadValue,
            "table.0.name",
        ),
        (
            format!("[[table]]\nname = \"sqlite_x\"\nkey = \"k\"\n{KEY_COLUMN}"),
            Word::BadValue,
            "table.0.name",
        ),
        (
            format!("[[table]]\nname = \"Bad\"\nkey = \"k\"\n{KEY_COLUMN}"),
            Word::BadValue,
            "table.0.name",
        ),
        (
            format!("{}\n{}", one_table(KEY_COLUMN), one_table(KEY_COLUMN)),
            Word::BadValue,
            "table.1.name",
        ),
        (
            one_table(&format!("{KEY_COLUMN}{KEY_COLUMN}")),
            Word::BadValue,
            "table.0.column.1.name",
        ),
        (
            "[[query]]\nname = \"q\"\nsql = \"\"\n".into(),
            Word::BadValue,
            "query.0.sql",
        ),
        (
            "[[query]]\nname = \"q\"\nsql = \"SELECT 1\\u0007\"\n".into(),
            Word::BadValue,
            "query.0.sql",
        ),
        (
            format!("[[query]]\nname = \"q\"\nsql = \"{}\"\n", "x".repeat(SQL_BOUND + 1)),
            Word::BadValue,
            "query.0.sql",
        ),
        (
            "[[query]]\nname = \"q\"\nsql = \"SELECT :a\"\nparameters = [{ name = \"a\", type = \"json\" }]\n".into(),
            Word::BadValue,
            "query.0.parameters.0.type",
        ),
        (
            "[[query]]\nname = \"q\"\nsql = \"SELECT :a\"\nparameters = [{ name = \"a\", type = \"text\" }, { name = \"a\", type = \"text\" }]\n".into(),
            Word::BadValue,
            "query.0.parameters.1.name",
        ),
        (
            "[[query]]\nname = \"q\"\n".into(),
            Word::MissingField,
            "query.0.sql",
        ),
        (
            "[election]\nall-kinds = true\n".into(),
            Word::MissingField,
            "election.keys",
        ),
        (
            "[election]\nall-kinds = true\nkeys = []\nextra = 1\n".into(),
            Word::UnknownField,
            "election.extra",
        ),
        (
            "[election]\nall-kinds = true\nkeys = [{ kind = \"nothing\", paths = [\"a\"] }]\n".into(),
            Word::BadValue,
            "election.keys.0.kind",
        ),
    ];
    for (source, word, field) in cases {
        let r = refusal(&source);
        assert_eq!((r.word, r.field.as_str()), (word, field), "{source}\n{r}");
    }
}

/// **The lists' bounds**: 33 tables, 33 columns and 33 queries are each
/// refused, naming the list; 32 of each stand.
#[test]
fn the_lists_are_bounded() {
    let table = |n: usize| format!("[[table]]\nname = \"t{n}\"\nkey = \"k\"\n{KEY_COLUMN}");
    let tables = |count: usize| (0..count).map(table).collect::<Vec<_>>().join("\n");
    assert!(parse(tables(TABLES_BOUND).as_bytes()).is_ok());
    let r = refusal(&tables(TABLES_BOUND + 1));
    assert_eq!((r.word, r.field.as_str()), (Word::BadValue, "table"));

    let column = |m: usize| {
        format!("[[table.column]]\nname = \"c{m}\"\ntype = \"text\"\nrequired = false\n")
    };
    let columns = |count: usize| (1..count).map(column).collect::<String>();
    assert!(
        parse(one_table(&format!("{KEY_COLUMN}{}", columns(COLUMNS_BOUND))).as_bytes()).is_ok()
    );
    let r = refusal(&one_table(&format!(
        "{KEY_COLUMN}{}",
        columns(COLUMNS_BOUND + 1)
    )));
    assert_eq!(
        (r.word, r.field.as_str()),
        (Word::BadValue, "table.0.column")
    );

    let query = |n: usize| format!("[[query]]\nname = \"q{n}\"\nsql = \"SELECT 1\"\n");
    let queries = |count: usize| (0..count).map(query).collect::<String>();
    assert!(parse(queries(QUERIES_BOUND).as_bytes()).is_ok());
    let r = refusal(&queries(QUERIES_BOUND + 1));
    assert_eq!((r.word, r.field.as_str()), (Word::BadValue, "query"));
}

/// **A table named `file` is refused** (reserved ahead of the copy read):
/// the agent's C2 act names the file itself `file` in its refusal, so no
/// table takes that name.
///
/// Perturbation (measured 2026-12-14): take `file` off the reserved list, and
/// the file parses.
#[test]
fn a_table_named_file_is_refused() {
    let text = TEMPLATE_1.replace("name = \"entries\"", "name = \"file\"");
    assert_ne!(text, TEMPLATE_1);
    let refused = parse(text.as_bytes()).unwrap_err();
    assert_eq!(refused.word, Word::BadValue);
    assert_eq!(refused.field, "table.0.name");
}
