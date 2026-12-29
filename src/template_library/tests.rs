//! conforms: web-a-template-is-the-agent-repositorys-set-unchanged

use super::{TEMPLATES, of_schema};
use crate::link::admin_service::sha256_hex;

/// **A template is WeaverAgent's set, unchanged** (Spec 6.6): the list has
/// the digest its entry names and names every other file by its own; the
/// loop's entry, its name and its cap are the list's; the context is; and
/// no file holds a character that does not show.
///
/// Perturbation (measured 2026-12-28): change one character of `queries.toml`,
/// and its digest is not the list's.
#[test]
fn a_template_is_the_agent_repositorys_set_unchanged() {
    for t in &TEMPLATES {
        assert_eq!(sha256_hex(t.list.as_bytes()), t.sha256, "{}", t.folder);
        let list: toml::Table = toml::from_str(t.list).unwrap();
        let chat = crate::loop_library::named(t.loop_key).expect("its loop is in the library");
        for (file, text) in [
            ("schema.toml", t.schema),
            ("queries.toml", t.queries),
            ("loop.py", chat.text),
            ("prompt.md", t.prompt),
        ] {
            assert_eq!(
                list["files"][file].as_str(),
                Some(sha256_hex(text.as_bytes()).as_str()),
                "{file}"
            );
            let shows = |c: char| c == '\n' || c == ' ' || c.is_ascii_graphic();
            assert!(text.chars().all(shows), "{file}");
        }
        assert_eq!(list["files"].as_table().unwrap().len(), 4);
        assert_eq!(list["loop"]["name"].as_str(), Some(chat.laid_as));
        assert_eq!(
            list["loop"]["max-decodes"].as_integer(),
            i64::try_from(chat.cap).ok()
        );
        assert_eq!(
            list["settings"]["context-capacity"].as_integer(),
            Some(t.context)
        );
        let numbered = format!("{} {}", list["name"], list["version"]).replace('"', "");
        assert_eq!(t.name.to_lowercase(), numbered);
        assert_eq!(chat.schema, Some(t.version_id));
        assert_eq!(
            (chat.commit, chat.file),
            (t.commit, format!("{}/loop.py", t.folder).as_str())
        );
        assert_eq!(of_schema(t.version_id), Some(t));
    }
}

/// **Every query a template holds as a row proves on its schema** as the
/// schema's own do, so the first load meets none it refuses.
///
/// Perturbation (measured 2026-12-28): name a table the schema does not
/// declare in one query's text, and that query is refused.
#[cfg(feature = "schema")]
#[test]
fn a_templates_queries_prove_on_its_schema() {
    use crate::schema_file;
    use serde_json::Value;

    let t = &TEMPLATES[0];
    let mut file = schema_file::parse(t.schema.as_bytes()).unwrap();
    let text = |q: &serde_json::Map<String, Value>, c: &str| q[c].as_str().unwrap().to_owned();
    for q in t.rows().unwrap() {
        file.queries.push(schema_file::Query {
            name: text(&q, "name"),
            about: Some(text(&q, "purpose")),
            sql: text(&q, "sql"),
            parameters: q["parameters"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| schema_file::Parameter {
                    name: p["name"].as_str().unwrap().to_owned(),
                    parameter_type: schema_file::ParameterType::parse(p["type"].as_str().unwrap())
                        .unwrap(),
                })
                .collect(),
            translate_returns: q["translate_returns"].as_bool().unwrap(),
        });
    }
    let verdicts = schema_file::prove::prove(&file).unwrap();
    assert_eq!(verdicts.len(), 13);
    for v in &verdicts {
        assert_eq!(v.refused, None, "{}", v.name);
    }
}

/// **The saved schema version a template names is its file, byte for byte**
/// (migration 0087), as State lays it.
///
/// Perturbation (measured 2026-12-28): change one character of the file, and
/// the stored text is not its bytes.
#[tokio::test]
async fn a_templates_saved_schema_is_its_file() {
    let Some(fresh) = crate::store::read::tests::fresh_store().await else {
        return;
    };
    let store = &fresh.store;
    for t in &TEMPLATES {
        let saved = store.schema_version(t.version_id).await.unwrap().unwrap();
        assert_eq!(saved.text, t.schema);
        assert_eq!(saved.sha256, sha256_hex(t.schema.as_bytes()));
    }
}
