//! conforms: web-a-template-is-the-agent-repositorys-set-unchanged
//!
//! **The templates Weaver Web offers** (Spec 6.6): each a named, numbered
//! set that is known to fit, its schema, its loop, its queries and its
//! starting prompt. The files are WeaverAgent's `templates/<name>/<version>/`,
//! copied byte for byte with the commit they were read at and carried in the
//! binary. The set's own list, `template.toml`, names every other file by its
//! SHA-256, so the list's digest names the whole set.
//!
//! **Nothing stores which template an agent was made from.** The schema laid
//! says it, since a schema is laid once and each template has its own; the
//! Loop step and what the agent starts with are filled in from there.
//!
//! **The commit and every digest stand here alone**, so a newer reading of
//! the files is one change. A template enters by its files, one entry of
//! [`TEMPLATES`], one of [`crate::loop_library::LOOPS`] and a migration that
//! saves its schema.

use serde_json::{Map, Value};

/// **One template.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Template {
    /// Its name and number, as every page says them.
    pub name: &'static str,
    /// What an agent made from it does, in one line.
    pub said: &'static str,
    /// The saved schema version its schema is (migration 0087).
    pub version_id: &'static str,
    /// Its loop's word in [`crate::loop_library::LOOPS`].
    pub loop_key: &'static str,
    /// The context it is made for, in tokens.
    pub context: i64,
    /// WeaverAgent's folder of it, and the commit it was read at.
    pub folder: &'static str,
    pub commit: &'static str,
    /// The SHA-256 of the list, which names the set.
    pub sha256: &'static str,
    /// The SHA-256 of its loop, by which an install knows it.
    pub loop_sha256: &'static str,
    /// Its files' whole texts.
    pub list: &'static str,
    pub schema: &'static str,
    pub queries: &'static str,
    pub loop_text: &'static str,
    pub prompt: &'static str,
}

/// **The list**, in the order it is offered.
pub const TEMPLATES: [Template; 1] = [Template {
    name: "Chat 1",
    said: "A person talks with the agent, and can ask it to search what it remembers. Its loop, its queries and its starting prompt come with it.",
    version_id: "sv-0000000000000003",
    loop_key: "chat",
    context: 32_768,
    folder: "templates/chat/1",
    commit: "e2398e3faff25d3de2cdc5dd669ba3fe6cc20f4c",
    sha256: "18441bf435fad58bda9ab38624f443999968de78fcfb5f1c5ee10990908fc211",
    loop_sha256: "1f73f2ba26efa69f95d8a6ef34364a57079b3a3810a8fbd6744460799f27be58",
    list: include_str!("template_library/chat/1/template.toml"),
    schema: include_str!("template_library/chat/1/schema.toml"),
    queries: include_str!("template_library/chat/1/queries.toml"),
    loop_text: include_str!("template_library/chat/1/loop.py"),
    prompt: include_str!("template_library/chat/1/prompt.md"),
}];

/// The template whose schema is the saved version `version_id`.
pub fn of_schema(version_id: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.version_id == version_id)
}

impl Template {
    /// **Its queries as rows of the table `queries`**, in the file's order,
    /// each with the file's members and no approval, which a person gives.
    pub fn rows(&self) -> anyhow::Result<Vec<Map<String, Value>>> {
        #[derive(serde::Deserialize)]
        struct Queries {
            query: Vec<Map<String, Value>>,
        }
        Ok(toml::from_str::<Queries>(self.queries)?.query)
    }
}

#[cfg(test)]
mod tests;
