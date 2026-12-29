//! conforms: web-the-tables-are-installed-restoring-then-clearing
//! conforms: web-the-move-is-asked-from-the-schemas-page
//!
//! **What an install of the tables gathers and says** (Spec 6.5, act d;
//! Spec 7.9): the version laid with each table's live rows ([`gathered`]),
//! why an install cannot be made, said ([`unfit_why`], [`why`]), the form
//! that names the version laid and the digest the page showed
//! ([`parse_move`]), and what the answer page says of a form gone stale or
//! a save point not kept. The State lane's "Install the tables"
//! (`surfaces::cycle_tables`) reads them, and so does the schema page's
//! Install state (`surfaces::prepare_move`) while that page stands: the
//! tables' install sends the rows Install state sends (the operator's
//! ruling Q3 of 2026-12-18).
//!
//! These stood in `surfaces::prepare_move` until the three old views began
//! to retire (the operator's ruling of 2026-12-18). What they still read
//! of the Database view's own files (a prompt's refusal said, two of the
//! rows pane's sentences, the form's fields and a version's identity)
//! stays there until editing in place gives those a home (Spec 6.5, act
//! c).

use std::collections::BTreeMap;

use crate::link::state_install::{InstallUnfit, row_said};
use crate::store::{AgentId, Store};
use crate::surfaces::prompt_box::unfit_said;

/// The prompt, an entry, a row or the laid version moved since the read.
pub const INSTALL_STALE: &str = "The system prompt, an entry, a row or the schema laid changed since the page was read; read the page again and install what it shows.";
/// An install's save point this server could not keep.
pub const INSTALL_UNKEPT: &str =
    "This server could not keep the save point beside the install's record.";
/// An install whose kept save point this server could not read back, so
/// whether it stands is not known (CodeRabbit on #469).
pub const INSTALL_UNCHECKED: &str =
    "This server could not check whether the save point was kept beside the install's record.";

/// **Why an install cannot be made, the first condition that fails**,
/// each short enough to stand beside its button. The schema page's Move
/// pane lists them with its own (`prepare_move::why`).
pub mod why {
    /// No version is laid.
    pub const NOT_LAID: &str = "No schema is laid yet.";
    /// The staged version is not the one laid.
    pub const STAGED_NOT_LAID: &str = "The staged version is not the one laid.";
    /// Install state is switched off on this server.
    pub const SWITCHED_OFF: &str = "Install state is switched off on this server.";
    /// A keyed entry's key is a table's name.
    pub const ENTRY_NAMES_TABLE: &str = "An entry's key names a table of the schema.";
    /// A table passes an entry's bound.
    pub const TABLE_PAST_BOUND: &str = "A table passes 61,440 bytes; it waits for parts.";
    /// A row does not fit the schema laid.
    pub const ROW_MISFIT: &str = "A row does not fit the schema laid.";
    /// More entries than an install carries.
    pub const TOO_MANY: &str = "The install passes 32 entries.";
    /// A row of routes, supervisory, tools or queries is not approved.
    pub const NOT_APPROVED: &str = "A row is not approved.";
    /// The schema laid declares routes and it holds no row.
    pub const ROUTES_EMPTY: &str = "The table routes holds no row.";
    /// A behaviour row chains to a pair no state_output row holds.
    pub const UNCHAINED: &str = "A row chains to a pair no state_output row holds.";
    /// The frame passes its bound.
    pub const PAST_BOUND: &str = "The install passes 262,144 bytes.";
    /// The frame read back is refused.
    pub const REFUSED: &str = "The install's frame is refused.";
}

/// **What an install gathers from the store** (the operator's ruling Q3 of
/// 2026-12-18: the tables' install sends the rows Install state sends): the
/// version laid, which must be the one staged, its file, and each table it
/// declares with its live rows.
pub(crate) struct Gathered {
    pub(crate) laid_version_id: String,
    pub(crate) file: crate::schema_file::SchemaFile,
    pub(crate) rows: BTreeMap<String, Vec<crate::store::state_row::StateRow>>,
}

/// **The version laid and its rows, or why none can be gathered**, for
/// Install state and the tables' install alike.
pub(crate) async fn gathered(
    store: &Store,
    id: &AgentId,
) -> anyhow::Result<Result<Gathered, (&'static str, Option<String>)>> {
    let Some(laid) = store.schema_laid(id).await? else {
        return Ok(Err((why::NOT_LAID, None)));
    };
    let staged = store.staged_schema(id).await?;
    if staged.as_ref().map(|s| s.version.version_id.as_str()) != Some(laid.version_id.as_str()) {
        return Ok(Err((why::STAGED_NOT_LAID, None)));
    }
    let Some(version) = store.schema_version(&laid.version_id).await? else {
        return Ok(Err((why::NOT_LAID, None)));
    };
    let file = match crate::schema_file::parse_saved(version.text.as_bytes()) {
        Ok(file) => file,
        Err(refused) => {
            return Ok(Err((
                why::REFUSED,
                Some(format!("The schema laid is refused: {refused}.")),
            )));
        }
    };
    let mut rows = BTreeMap::new();
    for table in &file.tables {
        rows.insert(table.name.clone(), store.state_rows(id, &table.name).await?);
    }
    Ok(Ok(Gathered {
        laid_version_id: laid.version_id,
        file,
        rows,
    }))
}

/// **Why an install cannot be made, said**, for Install state and the
/// tables' install alike.
pub(crate) fn unfit_why(unfit: InstallUnfit) -> (&'static str, Option<String>) {
    match unfit {
        InstallUnfit::Prompt(unfit) => (unfit_said(&unfit), None),
        InstallUnfit::EntryNamesTable(key) => (
            why::ENTRY_NAMES_TABLE,
            Some(format!(
                "The entry {key} names a table of the schema laid, or a part of one; rename or retire it."
            )),
        ),
        InstallUnfit::Row { table, key, why } => {
            (why::ROW_MISFIT, Some(row_said(&table, &key, &why)))
        }
        InstallUnfit::NotApproved { table, key } => (
            why::NOT_APPROVED,
            Some(format!(
                "The table {table}'s row {} is not approved; approve it on its rows pane.",
                key.chars().take(60).collect::<String>()
            )),
        ),
        InstallUnfit::RoutesEmpty => (
            why::ROUTES_EMPTY,
            Some(super::prepare_rows::ROUTES_EMPTY.to_owned()),
        ),
        InstallUnfit::Unchained(u) => (
            why::UNCHAINED,
            Some(super::prepare_rows::unchained_said(&u)),
        ),
        InstallUnfit::TablePastBound(table, bytes) => (
            why::TABLE_PAST_BOUND,
            Some(format!(
                "The table {table} is {} bytes, past 61,440; it waits for parts.",
                thousands(bytes)
            )),
        ),
        InstallUnfit::TooMany(_) => (why::TOO_MANY, None),
        InstallUnfit::PastBound(_) => (why::PAST_BOUND, None),
        InstallUnfit::Frame(_) => (why::REFUSED, None),
    }
}

/// A count with its thousands marked by commas.
pub(super) fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// **A move's form**: the version the page read (`version`, Lay schema's
/// `staged` and Install state's `laid`) and the digest it showed
/// (`digest`), each once; the version of the `sv-` shape and the digest 64
/// lowercase hex.
pub fn parse_move(
    body: &[u8],
    version: &str,
    refused: &'static str,
) -> Result<(String, String), &'static str> {
    match super::prepare::fields(body, [version, "digest"]) {
        Some([Some(read), Some(digest)])
            if super::prepare_schema::is_version_id(&read)
                && crate::link::admin_service::is_sha256(&digest) =>
        {
            Ok((read, digest))
        }
        _ => Err(refused),
    }
}
