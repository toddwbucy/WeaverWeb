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
    /// What its loop does with earlier conversations, for the one who talks
    /// with an agent that runs it.
    pub remembers: &'static str,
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
    said: "A person talks with the agent, and can ask it to search what it remembers and to keep notes. Its loop, its queries and its starting prompt come with it.",
    remembers: "The agent can look into its earlier conversations. Begin a message with /remember and say what to look for.",
    version_id: "sv-0000000000000003",
    loop_key: "chat",
    context: 32_768,
    folder: "templates/chat/1",
    commit: "8fce43ee896fc108ddc9443e99a531e46defd5e6",
    sha256: "5ca9ccb1fa475f318ca9fc832a96ffef4ba1f7932e16a41139422ef53cb1d110",
    loop_sha256: "c0309688e460e8cd6e82173348928bbedd3ade9036295753b4a50247cfb2d55d",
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

/// The template whose loop's text has this SHA-256.
pub fn of_loop(sha256: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.loop_sha256 == sha256)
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
