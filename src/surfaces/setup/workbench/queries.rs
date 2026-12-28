//! conforms: web-the-press-approves-the-queries-it-showed
//!
//! **The queries an agent starts with** (Spec 6.6): the rows of its table
//! `queries`, shown beside the first route and approved by the same press.
//! Where the schema laid is a template's, its queries stand on the screen
//! before they are written, so a person reads what they approve. A row the
//! person changed on the older page is shown as changed, one they added is
//! shown too, and one they removed or renamed stays out.

use serde_json::{Map, Value};

use crate::schema_file::fixed::QUERIES;
use crate::store::state_row::StateRow;
use crate::store::{AgentId, Store};
use crate::template_library::{Template, of_schema};

/// **One query as the screen shows it**: its values without an approval,
/// and the row that holds them, none where the press writes it first.
pub(super) struct Shown {
    pub(super) object: Map<String, Value>,
    pub(super) row: Option<StateRow>,
}

impl Shown {
    pub(super) fn text(&self, column: &str) -> &str {
        self.object
            .get(column)
            .and_then(Value::as_str)
            .unwrap_or("")
    }

    /// What a loop hands it, in words: each parameter's name.
    pub(super) fn takes(&self) -> String {
        let named = |p: &Value| p.get("name")?.as_str().map(str::to_owned);
        let names: Vec<String> = self
            .object
            .get("parameters")
            .and_then(Value::as_array)
            .map(|all| all.iter().filter_map(named).collect())
            .unwrap_or_default();
        if names.is_empty() {
            "nothing".to_owned()
        } else {
            names.join(", ")
        }
    }

    pub(super) fn most(&self) -> i64 {
        self.object
            .get("most_rows")
            .and_then(Value::as_i64)
            .unwrap_or(0)
    }
}

/// **The agent's queries as they would be installed**: a template's in its
/// own order, each as the live row of its name holds it, then every other
/// live row by name.
pub(super) async fn shown(
    store: &Store,
    agent: &AgentId,
    laid: Option<&str>,
) -> anyhow::Result<Vec<Shown>> {
    let mut live = Vec::new();
    for row in store.state_rows(agent, QUERIES).await? {
        let object = super::start::unapproved(&row)
            .ok_or_else(|| anyhow::anyhow!("a row of queries does not read"))?;
        live.push(Shown {
            object,
            row: Some(row),
        });
    }
    let gone = store.state_keys_gone(agent, QUERIES).await?;
    let mut all = Vec::new();
    for object in laid
        .and_then(of_schema)
        .map_or_else(|| Ok(Vec::new()), Template::rows)?
    {
        let name = object.get("name").and_then(Value::as_str).unwrap_or("");
        match live.iter().position(|s| s.text("name") == name) {
            Some(at) => all.push(live.remove(at)),
            // A row's key is its compact JSON spelling.
            None if gone.contains(&Value::from(name).to_string()) => {}
            None => all.push(Shown { object, row: None }),
        }
    }
    all.append(&mut live);
    Ok(all)
}

/// **What the screen showed, as the press names it**: the digest of every
/// query's values in their order.
pub(super) fn digest(all: &[Shown]) -> anyhow::Result<String> {
    let values: Vec<&Map<String, Value>> = all.iter().map(|s| &s.object).collect();
    Ok(crate::link::admin_service::sha256_hex(&serde_json::to_vec(
        &values,
    )?))
}

/// **The template the agent is made from, as it stands**: its name where
/// every part is the template's still, with "changed" where a person
/// changed one, and none where the schema laid is no template's. A part not
/// saved yet is the template's.
pub(super) async fn template_said(
    store: &Store,
    agent: &AgentId,
    laid: Option<&str>,
) -> anyhow::Result<Option<String>> {
    let Some(template) = laid.and_then(of_schema) else {
        return Ok(None);
    };
    let looped = super::loops::talks(store, agent).await?;
    let same_loop = looped.is_none_or(|(name, sha256, cap)| {
        crate::loop_library::named(template.loop_key).is_some_and(|l| {
            l.sha256 == sha256 && l.laid_as == name && i64::from(cap) == l.cap as i64
        })
    });
    let prompt = store.system_prompt_latest(agent).await?;
    let same_prompt = prompt.is_none_or(|p| p.text == template.prompt);
    let held: Vec<Map<String, Value>> = shown(store, agent, laid)
        .await?
        .into_iter()
        .map(|s| s.object)
        .collect();
    let same = same_loop && same_prompt && held == template.rows()?;
    Ok(Some(if same {
        template.name.to_owned()
    } else {
        format!("{}, changed", template.name)
    }))
}
