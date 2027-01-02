//! **The agent's refusals of a laying, said** (Spec 6.4, 7.9): an install's
//! `tables_refused` naming `check`, and a lay's `schema_refused` naming
//! `routes` or a query, in sentences, as WeaverAgent's act S15-B states
//! them at its act-branch commit `ea274ae24246c49ce5d0175c0b25a30d21edc177`
//! (`weaver-admin-operator-contract` section 8.16, `weaver-admin-Spec`
//! section 4, B4 #830 and B8 #829).
//!
//! - **An install's refusal by a check** is one flat object,
//!   `{"kind":"tables_refused","cause":"check","table":"routes","row":2,"check":"spelling","column":"caller_kind"}`:
//!   `row` the row's place among the table's rows counted from 0 across its
//!   parts, absent for a check of the table whole, and `column` present for
//!   `spelling`, `approval`, `pair_word` and `origin` alone. Weaver Web sends
//!   each table as one entry, so the place is the row's among those sent,
//!   and the page names it by its key. Each of the 32 checks has its own
//!   sentence; a name the list does not hold, from a later agent, is said
//!   with its name in admin's words, never dropped. The checks run at every
//!   connection version.
//! - **A lay refused naming `routes`** is version 9's alone: the server
//!   lays no schema without `routes` at any version, so the page meets it
//!   only where a lay crossed another way.
//! - **A lay refused naming `grammar` with `field` `query.<n>`** is admin's
//!   reading of a query's text, `n` its place in the file from 0: the page
//!   names the query and the forms the reading refuses though the
//!   engine's proof, Weaver Web's at the save and the agent's at its first
//!   load, admits them.
//! - **An install refused `prompt_refused` naming `entries`** carries that
//!   cause alone: the sentence naming the entry and the table is on the run
//!   line's standard error, so the page says that sentence where it came.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::link::frames::VerbOutcome;

/// **The agent's checks of a laying**, by the name a refusal carries, each
/// with what it refuses: the 29 of the floor's `TablesCheck` and admin's
/// `origin` (`weaver-admin-operator-contract` section 8.16 at
/// `ea274ae2`, in its order), then the floor's two over `queries`
/// (`weaver-types-Spec` section 2.1 at `e2398e3f`).
pub const CHECKS: [(&str, &str); 32] = [
    (
        "spelling",
        "a value is missing or not one its column admits",
    ),
    ("duplicate_key", "two rows hold one key"),
    (
        "approval",
        "an approval's approved_by or approved_at is not in its one form",
    ),
    (
        "route_own_principal",
        "a route names the agent's own uid, or a group the agent's uid holds",
    ),
    ("route_loop_not_laid", "a route's loop names no laid loop"),
    (
        "routes_empty",
        "routes holds no row, so the gate would admit no one",
    ),
    (
        "group_routes",
        "routes holds more than 16 group rows, named at the 17th",
    ),
    (
        "scheme_digests",
        "the verb and name rows name more than one scheme digest",
    ),
    ("noun_kinds", "a noun maps to more than one kind"),
    ("name_kind", "a name row's kind names no noun-kind row"),
    (
        "pair_word",
        "a behaviour row's verb or noun kind is no vocabulary word of its part",
    ),
    (
        "saves_without_state_append",
        "a row whose saves is set does not list state-append",
    ),
    (
        "action_fits",
        "a row's action and saves do not fit its action kind, or an append row does not list state-append",
    ),
    (
        "action_resolves",
        "a row's action names no query, append or tools row of its kind",
    ),
    (
        "script_side_effects",
        "a script row lists less than its tools row lists",
    ),
    (
        "internal_reach",
        "a script row naming an internal tool lists an external side effect",
    ),
    (
        "file_receiver",
        "a row receiving a file is not a script row listing external-read",
    ),
    (
        "save_key_is_table",
        "a save row's key is a declared table's name",
    ),
    (
        "chains_to",
        "a row of another kind chains, or a chained pair names no state_output row",
    ),
    (
        "cycle",
        "the chains_to graph has a cycle through this state_output row",
    ),
    (
        "conditions",
        "a rule has fewer than two or more than three conditions, or two on one side",
    ),
    (
        "condition_names_no_row",
        "a condition names no row of its side's table",
    ),
    (
        "supervisory_append",
        "a rule's named append binds the noun, or received text where the rule receives other than the turn",
    ),
    (
        "gate_input_unsupervised",
        "a gate_input row with side effects is named by no rule",
    ),
    (
        "tool_reach",
        "a tools row placed internal lists an external side effect",
    ),
    (
        "tool_translates_internal",
        "a tools row placed internal translates its returns",
    ),
    (
        "tool_digest",
        "a tools row's script does not digest to its sha256",
    ),
    ("setting_name", "a settings row names no setting"),
    (
        "setting_value",
        "a settings row's value is not a positive integer",
    ),
    (
        "origin",
        "a row of a table a named append names holds an origin other than operator",
    ),
    (
        "query_name_taken",
        "a row of queries takes the name of a query the schema declares",
    ),
    (
        "queries_bound",
        "queries holds more than 64 rows, named at the 65th",
    ),
];

/// **A query held as a row that the agent could not prove, by its name**:
/// `config_invalid` naming `queries.<name>` (WeaverAgent's
/// `state-management-spec-15`, VB-QUERIES), which an install and a load
/// alike can answer, since admin holds no engine and proves none before the
/// run. None for any other answer.
pub fn unproved_query(outcome: &VerbOutcome) -> Option<String> {
    let answer = outcome.answer.as_ref()?.as_object()?;
    if answer.get("kind").and_then(Value::as_str) != Some("config_invalid") {
        return None;
    }
    answer
        .values()
        .filter_map(Value::as_str)
        .find_map(|v| v.strip_prefix("queries."))
        .map(cut)
}

/// **An install's `tables_refused` naming `check`, said**, the row named by
/// its key where `keys` (each table's rows sent, by key, in their places)
/// holds its place; none for any other answer.
pub fn install_said(answer: &Value, keys: &BTreeMap<String, Vec<String>>) -> Option<String> {
    if answer.get("kind").and_then(Value::as_str) != Some("tables_refused")
        || answer.get("cause").and_then(Value::as_str) != Some("check")
    {
        return None;
    }
    let text = |member: &str| answer.get(member).and_then(Value::as_str);
    let table = text("table");
    let check = text("check").unwrap_or("");
    let column = text("column")
        .map(|c| format!(", at the column {}", cut(c)))
        .unwrap_or_default();
    let what = CHECKS.iter().find(|(name, _)| *name == check).map_or_else(
        || {
            format!(
                "a check this server does not know, which admin names {}{column}",
                cut(check)
            )
        },
        |(name, what)| format!("the check {name}{column}: {what}"),
    );
    let row = match answer.get("row").and_then(Value::as_u64) {
        None => "its rows as a whole fail".to_owned(),
        Some(place) => {
            let key = usize::try_from(place)
                .ok()
                .and_then(|at| table.and_then(|t| keys.get(t)).and_then(|k| k.get(at)));
            match key {
                Some(key) => format!(
                    "the row whose key is {} (row {place}, counted from 0) fails",
                    cut(key)
                ),
                None => format!("row {place}, counted from 0, fails"),
            }
        }
    };
    let table = table.map_or_else(
        || "a table admin does not name".to_owned(),
        |t| format!("the table {}", cut(t)),
    );
    Some(format!(
        "admin refused the install: in {table}, {row} {what}. Nothing was installed, and state is as it was."
    ))
}

/// A name from an answer, cut at 60 characters as a key is.
fn cut(name: &str) -> String {
    name.chars().take(60).collect()
}

/// **A lay's `schema_refused` naming `routes`, said.**
pub const ROUTES_REFUSED: &str = "admin refused the schema: it declares no routes, which every schema laid at version 9 declares, so nothing was laid. Save a version that adds routes (template 1's second version does) and lay it.";

/// **An agent older than the schema, said** (Spec 6.4; WeaverAgent's
/// operator contract, section 8.16): `field` is the first member of the file
/// its parse does not know. Every file sent passed this server's parse, so a
/// refusal at a table's `access` or at `write` is an older agent's.
pub(crate) fn older_said(field: &str) -> Option<String> {
    let what = if field == "write" {
        "prepared writes"
    } else if field.starts_with("table.") && field.ends_with(".access") {
        "a table's access"
    } else {
        return None;
    };
    Some(format!(
        "The agent is older than the template: it does not know {what}. Nothing was laid. Bring the agent's appliance up to date, then lay the schema again."
    ))
}

/// **The same, from the connector's own check**: an older admin-con parses
/// the file before it asks, and its `not_started` names the member it does
/// not know. `message` is that fault's.
pub(crate) fn older_connector_said(message: &str) -> Option<String> {
    let (_, refused) =
        message.split_once("lay_schema frame was malformed: the schema file is refused: ")?;
    let (field, _) = refused.strip_prefix("UnknownField at ")?.split_once(": ")?;
    older_said(field)
}

/// **A lay's `schema_refused` said** where it names `routes`, a member an
/// older agent does not know ([`older_said`]), or `query.<n>`, the query
/// named from `queries`, the laid file's query names in its order; none for
/// any other answer.
pub fn lay_said(answer: &Value, queries: &[String]) -> Option<String> {
    if answer.get("kind").and_then(Value::as_str) != Some("schema_refused") {
        return None;
    }
    match answer.get("cause").and_then(Value::as_str) {
        Some("routes") => Some(ROUTES_REFUSED.to_owned()),
        Some("grammar") => {
            let field = answer.get("field").and_then(Value::as_str)?;
            if let Some(older) = older_said(field) {
                return Some(older);
            }
            let place = field.strip_prefix("query.")?.parse::<usize>().ok()?;
            let named = queries.get(place).map_or_else(
                || format!("query {place}, counted from 0"),
                |name| format!("the query {name}"),
            );
            Some(format!(
                "admin refused the schema on its reading of {named}, so nothing was laid: either it reads a table whose rows name their origin, and its first select list names no origin of that table, or admin cannot tell that it leaves a hidden table alone. {QUERY_FORMS}"
            ))
        }
        _ => None,
    }
}

/// **The forms admin's reading refuses that the proof admits**, said
/// beside the queries and with a query's refusal (`weaver-admin-Spec`
/// section 4, and its `query_origin.rs` at `8f84c962`).
pub const QUERY_FORMS: &str = "Each query is proved at the save as the agent's first load proves it, and the first load is the final judge. The lay reads the query's text first, and refuses some forms the proof admits, these among them: a star over a subquery that selects the whole table, a scalar subquery selecting origin, and, where the file hides a table, a table named in single quotes. Name the table's origin column in the outer select list, and write a table's name without quotes.";

/// **A lay's answer, said** as [`lay_said`] says it, else as a seed's.
pub fn lay_refusal_said(outcome: &VerbOutcome, queries: &[String]) -> String {
    outcome
        .answer
        .as_ref()
        .and_then(|a| lay_said(a, queries))
        .unwrap_or_else(|| crate::surfaces::prompt_box::refusal_said(outcome))
}

/// **An install refused naming `entries`, said** with admin's own sentence
/// from the run line's standard error, its last line; none where no
/// sentence came, or for any other answer. Install state sends no table a
/// rule fills, so an entry refused for one is a schema laid past this
/// server's record.
fn entries_said(outcome: &VerbOutcome) -> Option<String> {
    let answer = outcome.answer.as_ref()?;
    if answer.get("kind").and_then(Value::as_str) != Some("prompt_refused")
        || answer.get("cause").and_then(Value::as_str) != Some("entries")
    {
        return None;
    }
    let line = outcome
        .stderr
        .as_deref()?
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())?;
    let line: String = line.chars().take(ENTRIES_SENTENCE).collect();
    Some(format!(
        "admin refused the install: an entry is out of its rules, which hold a table's rows to the schema laid, a named append's table to its origin, and a rule's table to the rule alone. Nothing was installed, and state is as it was. In admin's words: {line}"
    ))
}

/// The most characters of admin's sentence shown: a key and a table's name,
/// each quoted, and its reason.
const ENTRIES_SENTENCE: usize = 400;

/// **An install's answer, said** as [`install_said`] says it, with admin's
/// sentence where an entry is refused ([`entries_said`]), else as a
/// seed's.
pub fn install_refusal_said(outcome: &VerbOutcome, keys: &BTreeMap<String, Vec<String>>) -> String {
    outcome
        .answer
        .as_ref()
        .and_then(|a| install_said(a, keys))
        .or_else(|| entries_said(outcome))
        .or_else(|| {
            unproved_query(outcome).map(|name| {
                format!(
                    "The agent refused the install: the text of its query {name} does not run on the schema laid. Nothing was installed. Correct that row of queries on the agent's Rows and install page, and approve it again."
                )
            })
        })
        .unwrap_or_else(|| crate::surfaces::prepare::install_refused_said(outcome))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// **The first 30 names are contract 8.16's**, copied in its order, and
    /// the last two the types Spec's section 2.1, all at WeaverAgent's
    /// `e2398e3f`, each once and each with its own sentence.
    #[test]
    fn the_checks_are_the_contracts_own() {
        let contract = "spelling duplicate_key approval route_own_principal route_loop_not_laid \
            routes_empty group_routes scheme_digests noun_kinds name_kind pair_word \
            saves_without_state_append action_fits action_resolves script_side_effects \
            internal_reach file_receiver save_key_is_table chains_to cycle conditions \
            condition_names_no_row supervisory_append gate_input_unsupervised tool_reach \
            tool_translates_internal tool_digest setting_name setting_value origin \
            query_name_taken queries_bound";
        let names: Vec<&str> = CHECKS.iter().map(|(n, _)| *n).collect();
        assert_eq!(names, contract.split_whitespace().collect::<Vec<_>>());
        let said: std::collections::BTreeSet<&str> = CHECKS.iter().map(|(_, w)| *w).collect();
        assert_eq!(said.len(), CHECKS.len(), "each check its own sentence");
    }

    /// **A query held as a row that does not prove is said by its name**
    /// (Spec 6.4), and no other answer is.
    ///
    /// Perturbation (measured 2026-12-28): answer none for `config_invalid`,
    /// and the refusal does not name the query.
    #[test]
    fn a_query_that_does_not_prove_is_said_by_its_name() {
        let outcome = |answer: Value| VerbOutcome {
            verb: "install-state".into(),
            agent: "karl".into(),
            exit_code: Some(1),
            answer: Some(answer),
            raw_stdout: None,
            stderr: None,
            took: None,
        };
        let unproved = json!({"kind": "config_invalid", "field": "queries.search_said"});
        let said = install_refusal_said(&outcome(unproved), &keys());
        assert!(
            said.contains("its query search_said does not run"),
            "{said}"
        );
        for other in [
            json!({"kind": "config_invalid", "field": "routes"}),
            json!({"kind": "agent_running", "field": "queries.search_said"}),
        ] {
            assert_eq!(unproved_query(&outcome(other)), None);
        }
    }

    /// **An install that carries `queries` and no other table is refused in
    /// words too** (contract 8.16 at WeaverAgent's `8fce43ee`: the checks run
    /// over it as over the nine): the row by its query's name.
    ///
    /// Perturbation (measured 2026-12-29): in `install_said`, answer none for
    /// the table `queries`, and the answer is raw.
    #[test]
    fn an_install_of_queries_alone_is_refused_in_words() {
        let sent = BTreeMap::from([(
            "queries".to_owned(),
            vec!["search_said".to_owned(), "conversations".to_owned()],
        )]);
        for (check, column, row) in [
            ("query_name_taken", None, Some(1)),
            ("spelling", Some("sql"), Some(1)),
            ("queries_bound", None, None),
        ] {
            let mut answer = json!({"kind": "tables_refused", "cause": "check",
                "table": "queries", "check": check});
            if let Some(row) = row {
                answer["row"] = json!(row);
            }
            if let Some(column) = column {
                answer["column"] = json!(column);
            }
            let said = install_said(&answer, &sent).expect(check);
            let (_, what) = CHECKS.iter().find(|(n, _)| *n == check).unwrap();
            assert!(said.contains("in the table queries"), "{said}");
            assert!(said.contains(what), "{said}");
            let named = said.contains("the row whose key is conversations");
            assert_eq!(named, row.is_some(), "{said}");
            assert!(said.contains("Nothing was installed"), "{said}");
        }
    }

    fn keys() -> BTreeMap<String, Vec<String>> {
        BTreeMap::from([(
            "routes".to_owned(),
            vec!["0".to_owned(), "1".to_owned(), "2".to_owned()],
        )])
    }

    /// **Each check is said with its name, its sentence, the row by its key
    /// and the column**, and a row past the rows sent by its place.
    /// Perturbation: say every check alike, or read the row from 1, and an
    /// assertion fails.
    #[test]
    fn a_check_is_said_with_its_row_and_column() {
        for (name, what) in CHECKS {
            let said = install_said(
                &json!({"kind":"tables_refused","cause":"check","table":"routes","row":2,"check":name}),
                &keys(),
            )
            .expect(name);
            assert!(said.contains(&format!("{name}: {what}")), "{said}");
            assert!(said.contains("the row whose key is 2 (row 2"), "{said}");
        }
        let said = install_said(
            &json!({"kind":"tables_refused","cause":"check","table":"routes","row":1,"check":"spelling","column":"caller_kind"}),
            &keys(),
        )
        .unwrap();
        assert!(said.contains("key is 1 (row 1, counted from 0)"), "{said}");
        assert!(
            said.contains("fails the check spelling, at the column caller_kind: a value"),
            "{said}"
        );
        let past = install_said(
            &json!({"kind":"tables_refused","cause":"check","table":"routes","row":7,"check":"group_routes"}),
            &keys(),
        )
        .unwrap();
        assert!(past.contains("row 7, counted from 0, fails"), "{past}");
        assert!(!past.contains("at the column"), "{past}");
        let whole = install_said(
            &json!({"kind":"tables_refused","cause":"check","table":"routes","check":"routes_empty"}),
            &keys(),
        )
        .unwrap();
        assert!(whole.contains("its rows as a whole fail"), "{whole}");
    }

    /// **A check this server does not know is said with its name**, and an
    /// answer of another cause or kind is not this module's.
    #[test]
    fn an_unknown_check_keeps_its_name() {
        let said = install_said(
            &json!({"kind":"tables_refused","cause":"check","table":"tools","row":0,"check":"tool_shape"}),
            &BTreeMap::new(),
        )
        .unwrap();
        assert!(
            said.contains("fails a check this server does not know, which admin names tool_shape."),
            "{said}"
        );
        assert!(said.contains("row 0, counted from 0"), "{said}");
        // **No table named**: the row by its place alone, and a long name
        // cut at 60 characters as a key is.
        let long = "x".repeat(80);
        let said = install_said(
            &json!({"kind":"tables_refused","cause":"check","row":1,"check":long,"column":long}),
            &keys(),
        )
        .unwrap();
        assert!(
            said.contains("in a table admin does not name, row 1, counted from 0, fails"),
            "{said}"
        );
        assert!(!said.contains(&"x".repeat(61)), "{said}");
        assert!(
            said.contains(&format!(
                "names {}, at the column {}.",
                "x".repeat(60),
                "x".repeat(60)
            )),
            "{said}"
        );
        let said = install_said(
            &json!({"kind":"tables_refused","cause":"check","table":long,"row":0,"check":"spelling"}),
            &keys(),
        )
        .unwrap();
        assert!(
            said.contains(&format!("in the table {}, row 0", "x".repeat(60))),
            "{said}"
        );
        assert_eq!(
            install_said(&json!({"kind":"tables_refused","cause":"digest"}), &keys()),
            None
        );
        assert_eq!(
            install_said(&json!({"kind":"prompt_refused","cause":"entries"}), &keys()),
            None
        );
    }

    /// **A lay refused naming `routes`, or a query by its place**, said;
    /// the query named from 0. Perturbation: read the place from 1, and the
    /// second query is not the one named.
    #[test]
    fn a_lay_refusal_names_routes_or_the_query() {
        let queries = vec!["entry".to_owned(), "notes".to_owned()];
        assert_eq!(
            lay_said(&json!({"kind":"schema_refused","cause":"routes"}), &queries).as_deref(),
            Some(ROUTES_REFUSED)
        );
        let said = lay_said(
            &json!({"kind":"schema_refused","cause":"grammar","field":"query.1"}),
            &queries,
        )
        .unwrap();
        assert!(said.contains("reading of the query notes,"), "{said}");
        assert!(said.contains(QUERY_FORMS), "{said}");
        let past = lay_said(
            &json!({"kind":"schema_refused","cause":"grammar","field":"query.5"}),
            &queries,
        )
        .unwrap();
        assert!(past.contains("query 5, counted from 0"), "{past}");
        for field in [
            None,
            Some("append.0.table"),
            Some("query.x"),
            Some("queries.1"),
        ] {
            assert_eq!(
                lay_said(
                    &json!({"kind":"schema_refused","cause":"grammar","field":field}),
                    &queries
                ),
                None,
                "{field:?}: said as a seed's refusal is"
            );
        }
        // **An agent that does not know the file's newer members is said to
        // be older**, whichever of the two parses met one: the agent's, or
        // its connector's before it.
        for (field, what) in [
            ("write", "prepared writes"),
            ("table.4.access", "a table's access"),
        ] {
            let answer = json!({"kind":"schema_refused","cause":"grammar","field":field});
            let said = lay_said(&answer, &queries).unwrap();
            assert!(
                said.starts_with("The agent is older than the template"),
                "{said}"
            );
            assert!(said.contains(what), "{said}");
            let fault = |word: &str| {
                format!(
                    "the lay_schema frame was malformed: the schema file is refused: {word} at {field}: is not a member the schema file's grammar holds; lay-schema did not run"
                )
            };
            assert_eq!(older_connector_said(&fault("UnknownField")), Some(said));
            assert_eq!(older_connector_said(&fault("BadValue")), None);
        }
        assert_eq!(older_said("table.4.name"), None);
        assert_eq!(
            older_connector_said("this invoker carries no schema lay"),
            None
        );
        assert_eq!(
            lay_said(&json!({"kind":"schema_refused","cause":"laid"}), &queries),
            None
        );
    }

    /// **An install refused naming `entries` is said with admin's own
    /// sentence** from standard error, its last line; without one, and for
    /// any other cause, as before.
    ///
    /// Perturbation: drop [`entries_said`] from [`install_refusal_said`],
    /// and the sentence is gone from the page.
    #[test]
    fn an_entry_refused_is_said_with_admins_sentence() {
        let outcome = |cause: &str, stderr: Option<&str>| VerbOutcome {
            verb: "install-state".to_owned(),
            agent: "karl".to_owned(),
            exit_code: Some(1),
            answer: Some(json!({"kind": "prompt_refused", "cause": cause})),
            raw_stdout: None,
            stderr: stderr.map(str::to_owned),
            took: None,
        };
        let sentence = "weaver-admin: install-state: the entry \"seen\" is not the rows of the table it names: a rule fills \"seen\", which no install does";
        let said = install_refusal_said(
            &outcome("entries", Some(&format!("a line before\n{sentence}\n"))),
            &keys(),
        );
        assert!(
            said.ends_with(&format!("In admin's words: {sentence}")),
            "{said}"
        );
        assert!(!said.contains("a line before"), "{said}");
        for (cause, stderr) in [
            ("entries", None),
            ("entries", Some(" \n")),
            ("digest", Some(sentence)),
        ] {
            let of = outcome(cause, stderr);
            assert_eq!(
                install_refusal_said(&of, &keys()),
                crate::surfaces::prepare::install_refused_said(&of)
            );
        }
    }

    /// **A query refused by its reading names both** a named append's table
    /// and a rule's.
    #[test]
    fn a_query_refused_is_named() {
        let said = lay_said(
            &json!({"kind": "schema_refused", "cause": "grammar", "field": "query.0"}),
            &["find_docs".to_owned()],
        )
        .unwrap();
        assert!(
            said.contains("reading of the query find_docs, so nothing was laid"),
            "{said}"
        );
    }
}
