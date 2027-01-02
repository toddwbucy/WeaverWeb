//! The `state` election against the agent's own passages, through the
//! document that carries it.

use serde_json::{Value, json};

use super::state_election::{KINDS, STATE_ELECTION_READ_AT, StateElection};
use crate::declaration::render::{CORPUS_COMMIT, Meta, agent_toml};
use crate::declaration::{Document, Kind};

/// The passages as read at [`STATE_ELECTION_READ_AT`].
const READ: &str = include_str!("state-election-5ec7ecf8.md");

/// **The fenced text under the heading naming `file` and `lines`**, one
/// passage the copy holds.
fn passage(file: &str, lines: &str) -> &'static str {
    let heading = format!("## `{file}`, lines {lines}\n");
    let at = READ
        .find(&heading)
        .unwrap_or_else(|| panic!("the copy holds no passage of {file}, lines {lines}"));
    let rest = &READ[at..];
    let open = rest.find("```rust\n").expect("a passage opens its fence") + "```rust\n".len();
    let close = rest[open..]
        .find("\n```")
        .expect("a passage closes its fence");
    &rest[open..open + close]
}

/// The passage's lines, trimmed, its doc comments and comments left out.
pub(super) fn code(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .collect()
}

const CONFIG: &str = "crates/weaver-types/src/config.rs";

/// A snake_case name as kebab-case writes it.
fn kebab(name: &str) -> String {
    name.replace('_', "-")
}

/// **A struct's fields as the copy declares them**, each its name, its
/// type and whether a serde default sits on the line before it; the
/// struct's head checked kebab-case and closed to unknown members.
fn fields(lines: &[&str], strukt: &str) -> Vec<(String, String, bool)> {
    let head = lines
        .iter()
        .position(|l| *l == format!("pub struct {strukt} {{"))
        .unwrap_or_else(|| panic!("the copy declares no struct {strukt}"));
    assert_eq!(
        lines[head - 1],
        "#[serde(rename_all = \"kebab-case\", deny_unknown_fields)]",
        "{strukt}'s members are kebab-case in the file and closed to unknown ones"
    );
    let close = lines[head..].iter().position(|l| *l == "}").unwrap() + head;
    lines[head + 1..close]
        .iter()
        .enumerate()
        .filter_map(|(k, l)| {
            let (name, ty) = l
                .strip_prefix("pub ")?
                .strip_suffix(',')?
                .split_once(": ")?;
            let defaulted = lines[head + k].starts_with("#[serde(default");
            Some((name.to_owned(), ty.to_owned(), defaulted))
        })
        .collect()
}

/// **The canonical kinds, as the copy spells them**, in the enum's order.
fn canonical_kinds() -> Vec<String> {
    let lines = code(passage("crates/weaver-trace/src/event.rs", "117 to 212"));
    assert!(
        lines.contains(&"pub enum Kind {"),
        "the copy declares the enum Kind"
    );
    lines
        .iter()
        .filter_map(|l| {
            l.strip_prefix("#[serde(rename = \"")
                .and_then(|r| r.strip_suffix("\")]"))
                .map(str::to_owned)
        })
        .collect()
}

/// **The kind the tee never sends**, as the copy holds it: the kind its
/// distillation answers with nothing before the election is read.
fn never_crosses() -> String {
    let lines = code(passage("crates/weaver-trace/src/tee.rs", "124 to 131"));
    let at = lines
        .iter()
        .position(|l| l.starts_with("if event.kind == \""))
        .expect("the tee tests one kind before the election");
    assert_eq!(
        lines[at + 1],
        "return None;",
        "the kind the tee tests is never sent"
    );
    lines[at]
        .strip_prefix("if event.kind == \"")
        .and_then(|r| r.strip_suffix("\" {"))
        .expect("the tee names the kind")
        .to_owned()
}

/// A whole document the stores and elections admit, `sqlite` its store.
fn whole() -> Value {
    json!({
        "name": "karl",
        "boxes": [{
            "models": [{"function": "decoder", "artifact": "decoder-a", "format": "gguf"}],
            "gpu": {"card": "card-0"},
        }],
        "sampler": {
            "temperature": 0.7, "top_k": 40, "top_p": 0.95, "seed": 1,
            "repetition_penalty": 1.1, "repetition_window": 64,
            "max_tokens_per_turn": 512, "context_capacity": 4096,
        },
        "store": "sqlite",
        "gate": {"tools": []},
        "prompt": null,
        "turn_context": "continuous",
        "residual_readout_election": false,
        "surprisal_election": false,
    })
}

/// The file a document derives, as text and read as TOML.
pub(super) fn file_of(value: &Value) -> (String, toml::Table) {
    let document = Document::parse(value).unwrap_or_else(|e| panic!("{e}"));
    let text = agent_toml(
        &document,
        &Meta {
            de: "de-0000000000000001",
            version: 1,
        },
    );
    let table = toml::from_str::<toml::Table>(&text)
        .unwrap_or_else(|e| panic!("the file is TOML 1.0: {e}\n{text}"));
    (text, table)
}

/// **Every kind that crosses may be named in a row, and no other**: the
/// thirty-nine of `weaver-link`, which holds them to the agent's own source
/// by a test beside it. The kinds of the copy, read earlier, are the first of
/// them, in the same order, less `save_point`, which the tee never sends.
/// Each is admitted in a row; the two never sent and a kind outside the set
/// are refused by their kind, naming the row's kind.
#[test]
fn a_row_names_the_kinds_that_cross_and_no_other() {
    let canonical = canonical_kinds();
    assert_eq!(canonical.len(), 26, "the canonical kinds as read");
    let never = never_crosses();
    assert_eq!(never, "save_point", "the kind the tee never sends");
    let crossing: Vec<&str> = canonical
        .iter()
        .map(String::as_str)
        .filter(|k| *k != never)
        .collect();
    assert_eq!(KINDS.len(), 39, "the kinds a row may name");
    assert_eq!(KINDS[..crossing.len()], crossing, "as the copy has them");

    for kind in KINDS {
        let mut v = whole();
        v["state_election"] = json!({"all_kinds": false, "keys": [{"kind": kind, "paths": []}]});
        let document = Document::parse(&v).unwrap_or_else(|e| panic!("{kind} is refused: {e}"));
        let election = document.state_election.expect("the election is held");
        assert_eq!(election.keys[0].kind, kind);
    }
    for kind in [
        never.as_str(),
        "admin.act",
        "message.users",
        "Message.user",
        "",
    ] {
        let mut v = whole();
        v["state_election"] = json!({"all_kinds": true, "keys": [{"kind": kind, "paths": []}]});
        let refused = Document::parse(&v)
            .err()
            .unwrap_or_else(|| panic!("the kind {kind:?} was admitted"));
        let expected = if kind.is_empty() {
            Kind::Missing
        } else {
            Kind::Election
        };
        assert_eq!(
            (refused.kind, refused.field.as_str()),
            (expected, "state_election.keys[0].kind"),
            "{kind:?}: {refused}"
        );
    }
}

/// **The screen's state election is the agent's at the pin, as read**:
/// `state_election` an option of `AgentConfig` with a serde default, so
/// a file without the table parses and its absence is the default; the
/// two structs closed and kebab-case, every member of a present table
/// required; each member written under its kebab-case name at its
/// place, and each refused naming its path where a document lacks it;
/// the default's spelling the agent's; and admin's refusal of a present
/// table beside the store `none` held at the screen.
#[test]
fn the_state_election_is_the_agents_as_read() {
    // `AgentConfig`: kebab-case at the file's top level, the member an
    // option defaulted.
    let mut agent = code(passage(CONFIG, "43 to 45"));
    agent.extend(code(passage(CONFIG, "68 to 74")));
    agent.push("}");
    let top = fields(&agent, "AgentConfig");
    assert_eq!(
        top,
        [(
            "state_election".to_owned(),
            "Option<StateElection>".to_owned(),
            true
        )],
        "AgentConfig's state_election as read"
    );
    let table_name = kebab(&top[0].0);

    // The two structs, every member required inside a present table.
    let structs = code(passage(CONFIG, "207 to 238"));
    let election = fields(&structs, "StateElection");
    assert_eq!(
        election,
        [
            ("all_kinds".to_owned(), "bool".to_owned(), false),
            (
                "keys".to_owned(),
                "Vec<ElectedKindConfig>".to_owned(),
                false
            ),
        ],
        "StateElection as read"
    );
    let entry = fields(&structs, "ElectedKindConfig");
    assert_eq!(
        entry,
        [
            ("kind".to_owned(), "String".to_owned(), false),
            ("paths".to_owned(), "Vec<String>".to_owned(), false),
        ],
        "ElectedKindConfig as read"
    );

    // The default's spelling: every kind, no key paths.
    let open = structs
        .iter()
        .position(|l| *l == "impl Default for StateElection {")
        .expect("the copy spells the default");
    let spelled = &structs[open..];
    assert!(
        spelled.contains(&"all_kinds: true,") && spelled.contains(&"keys: Vec::new(),"),
        "the default is every kind and no keys: {spelled:?}"
    );
    assert_eq!(
        StateElection::agents_default(),
        StateElection {
            all_kinds: true,
            keys: Vec::new(),
        }
    );
    assert!(StateElection::agents_default().is_default());

    // Each member written under its name at its place, as given.
    let mut v = whole();
    v["state_election"] = json!({
        "all_kinds": false,
        "keys": [
            {"kind": "message.user", "paths": ["content", "content.0.text"]},
            {"kind": "turn.closed", "paths": []},
        ],
    });
    let (text, table) = file_of(&v);
    let written = table
        .get(&table_name)
        .and_then(toml::Value::as_table)
        .unwrap_or_else(|| panic!("[{table_name}] is written: {text}"));
    assert_eq!(written[&kebab(&election[0].0)].as_bool(), Some(false));
    let keys = written[&kebab(&election[1].0)].as_array().unwrap();
    assert_eq!(keys.len(), 2, "{text}");
    let pairs: Vec<(String, Vec<String>)> = keys
        .iter()
        .map(|k| {
            let k = k.as_table().unwrap();
            let mut names: Vec<&str> = k.keys().map(String::as_str).collect();
            names.sort_unstable();
            let mut want = [kebab(&entry[0].0), kebab(&entry[1].0)];
            want.sort_unstable();
            assert_eq!(names, want, "an entry's members: {text}");
            (
                k[&kebab(&entry[0].0)].as_str().unwrap().to_owned(),
                k[&kebab(&entry[1].0)]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| p.as_str().unwrap().to_owned())
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        pairs,
        [
            (
                "message.user".to_owned(),
                vec!["content".to_owned(), "content.0.text".to_owned()]
            ),
            ("turn.closed".to_owned(), Vec::new()),
        ],
        "{text}"
    );

    // Each member of a present table is required, refused naming it.
    for (member, at) in [
        (&election[0].0, "state_election.all_kinds"),
        (&election[1].0, "state_election.keys"),
    ] {
        let mut v = whole();
        v["state_election"] = json!({"all_kinds": true, "keys": []});
        v["state_election"].as_object_mut().unwrap().remove(member);
        let refused = Document::parse(&v)
            .err()
            .unwrap_or_else(|| panic!("an election lacking {member} was admitted"));
        assert_eq!((refused.kind, refused.field.as_str()), (Kind::Missing, at));
    }
    for (member, at) in [
        (&entry[0].0, "state_election.keys[0].kind"),
        (&entry[1].0, "state_election.keys[0].paths"),
    ] {
        let mut v = whole();
        v["state_election"] =
            json!({"all_kinds": true, "keys": [{"kind": "message.user", "paths": []}]});
        v["state_election"]["keys"][0]
            .as_object_mut()
            .unwrap()
            .remove(member);
        let refused = Document::parse(&v)
            .err()
            .unwrap_or_else(|| panic!("an entry lacking {member} was admitted"));
        assert_eq!((refused.kind, refused.field.as_str()), (Kind::Missing, at));
    }

    // Absent, the table is not written: its meaning is said.
    let (text, table) = file_of(&whole());
    assert!(!table.contains_key(&table_name), "{text}");
    assert!(
        text.contains(&format!(
            "# [{table_name}]: not declared on this row; admin resolves its absence to the default election, the envelope of every kind."
        )),
        "the absence is said: {text}"
    );

    // Admin refuses a present table beside the store `none`, the
    // default's spelling among them: so does the screen.
    let inventory = code(passage(
        "crates/weaver-admin/src/inventory.rs",
        "292 to 301",
    ));
    let at = inventory
        .iter()
        .position(|l| *l == "StoreEngine::None if config.state_election.is_some() => {")
        .expect("admin judges a present election beside none");
    assert_eq!(
        inventory[at + 1],
        format!("return Err(store_invalid(\"{table_name}\"));"),
        "admin refuses it, naming the table"
    );
    let mut v = whole();
    v["store"] = json!("none");
    v["state_election"] = json!({"all_kinds": true, "keys": []});
    let refused = Document::parse(&v).expect_err("an election beside the store none was admitted");
    assert_eq!(
        (refused.kind, refused.field.as_str()),
        (Kind::Declined, "state_election")
    );
    assert!(
        READ.lines()
            .next()
            .is_some_and(|title| title.contains(STATE_ELECTION_READ_AT)),
        "the copy names the commit it was read at"
    );
}

/// **The pin moves only with a reread**: the election was read at the
/// commit the build pins.
#[test]
fn the_state_election_was_read_at_the_builds_pin() {
    assert_eq!(
        STATE_ELECTION_READ_AT, CORPUS_COMMIT,
        "the build's pin moved: reread the six passages at the new commit, \
         refresh state-election-<commit>.md, then move STATE_ELECTION_READ_AT"
    );
}
