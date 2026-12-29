//! conforms: web-the-move-is-asked-from-the-schemas-page
//!
//! **The move's two frames, as the server sends them** (Spec 6.4, 7.9; the
//! operator contract's section 8.16, version 8, as WeaverAgent's #783 merged
//! it, main `d9cb3b35`).
//!
//! - **A lay** carries the staged version's file as saved, its number and
//!   its identity as the origin, made only once every named query proves
//!   (`schema_file::prove`, the producer's proof the contract names) and the
//!   file passes the rule admin-con checks before it sends
//!   (`admin_service::check_schema`).
//! - **An install** is a seed whose entries carry the laid schema's tables:
//!   the system prompt, every live keyed entry's head in the order first
//!   declared, then each table of the laid version in the file's order, its
//!   live rows in the order of their keys as one entry under the table's
//!   name. **A table a rule names is left out, empty or not**
//!   (`SchemaFile::ruled`): only the rules write it, and the root program
//!   refuses any entry of it, an empty one included. **Every row is judged
//!   against the version laid before anything
//!   is sent** (`schema_file::row::judge_row`, the rule the root program
//!   judges again): only the table's columns, the key and every required
//!   column present, an `integer` within -2^63 to 2^63 - 1, and no key held
//!   twice. A table whose entry passes 61,440 bytes is refused naming it:
//!   it waits for the parts, a later act. Two of the agent's checks are run
//!   here on rows stored before them: a row of a table some named append
//!   names holds `origin` `operator`, which the save writes and the install
//!   never does, and `routes` holds at most 16 `group` rows, the 17th in
//!   the order sent refused (`schema_file::fixed_rows`).
//!
//! **The bytes go into the frame alone**, never a record, a log line or an
//! error: the records keep digests and lengths, and each `Debug` names
//! sizes alone.

use crate::link::admin_service::{self, PromptUnfit};
use crate::schema_file::{ENTRY_BOUND, SchemaFile, fixed, fixed_rows, row::judge_row};
use crate::state_value::{ENTRIES_MOST, SEED_FRAME_BOUND, seed_frame_bytes, written};
use crate::store::state::{Draft, Entry};
use crate::store::state_row::StateRow;

/// **A lay ready to send**: the staged version's file, its digest, and the
/// number and origin the frame names.
pub struct SchemaLay {
    pub(super) version_id: String,
    pub(super) version: u64,
    pub(super) sha256: String,
    pub(super) bytes: Vec<u8>,
    /// The file's named queries, in its order, by name.
    queries: Vec<String>,
}

/// **Why a lay may not be sent**, each said on the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayUnfit {
    /// A named query does not prove: its name and why.
    Unproved(String, String),
    /// The file, its number or its origin is refused by the rule admin-con
    /// checks: the rule's sentence.
    Refused(String),
}

impl SchemaLay {
    /// **The lay of the version `version_id`, number `version`, of
    /// `text`**, or why not: a file declaring no `routes`, which the agent's
    /// lay refuses naming `routes`; a query that does not prove; or the
    /// frame's rule refusing it. The origin is the version's identity.
    #[cfg(feature = "schema")]
    pub fn new(version_id: &str, version: i64, text: &str) -> Result<Self, LayUnfit> {
        let version =
            u64::try_from(version).map_err(|_| LayUnfit::Refused("its version".into()))?;
        let file = crate::schema_file::parse(text.as_bytes()).map_err(|refused| {
            LayUnfit::Refused(format!("the schema file is refused: {refused}"))
        })?;
        if !file.declares_routes() {
            return Err(LayUnfit::Refused(
                "the schema file declares no routes table: every laid schema declares routes, and the agent refuses one without it, so save a version that adds it (template 1's second version does)".to_owned(),
            ));
        }
        let verdicts = crate::schema_file::prove::prove(&file).map_err(LayUnfit::Refused)?;
        if let Some(v) = verdicts.iter().find(|v| v.refused.is_some()) {
            return Err(LayUnfit::Unproved(
                v.name.clone(),
                v.refused.clone().unwrap_or_default(),
            ));
        }
        admin_service::check_schema(text.as_bytes(), version, version_id)
            .map_err(LayUnfit::Refused)?;
        Ok(Self {
            version_id: version_id.to_owned(),
            version,
            sha256: admin_service::sha256_hex(text.as_bytes()),
            bytes: text.as_bytes().to_vec(),
            queries: file.queries.iter().map(|q| q.name.clone()).collect(),
        })
    }

    /// **The file's named queries by name, in its order**, whose place a
    /// lay's refusal naming `query.<n>` counts from 0.
    pub fn queries(&self) -> &[String] {
        &self.queries
    }

    /// The version laid, which is the frame's origin.
    pub fn version_id(&self) -> &str {
        &self.version_id
    }

    /// The version's number, as the frame names it.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// The file's digest.
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    /// The file's length in bytes.
    pub fn size(&self) -> usize {
        self.bytes.len()
    }
}

impl std::fmt::Debug for SchemaLay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "SchemaLay({}, version {}, {}, {} bytes)",
            self.version_id,
            self.version,
            self.sha256,
            self.bytes.len()
        )
    }
}

/// **One entry an install sends**: a keyed entry's identity and versions,
/// or a table's count of rows; its key, and its value's digest and length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallEntry {
    pub key: String,
    /// `(entry_id, entry_version, draft_version)` for a keyed entry.
    pub entry: Option<(String, i64, i64)>,
    /// The count of rows, for a table.
    pub table_rows: Option<i32>,
    /// For a table, each row sent, in its place: its identity and version
    /// (migration 0078's `state_install_row`).
    pub rows: Vec<(String, i64)>,
    pub sha256: String,
    pub bytes: i32,
}

/// **An install ready to send**: its frame and digest, the version laid
/// it was judged against, and what its record keeps.
pub struct StateInstall {
    pub(super) sha256: String,
    pub(super) bytes: Vec<u8>,
    laid_version_id: String,
    prompt_version: i64,
    prompt_sha256: String,
    prompt_bytes: i32,
    entries: Vec<InstallEntry>,
    /// The tables left out since a rule fills them, in the file's order.
    left_out: Vec<String>,
    /// Each table's rows sent, by key, in their places.
    row_keys: std::collections::BTreeMap<String, Vec<String>>,
}

/// **Why an install may not be sent**, each said on the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallUnfit {
    /// The prompt is refused by the install's rule.
    Prompt(PromptUnfit),
    /// A keyed entry's key is a table's name in the laid schema.
    EntryNamesTable(String),
    /// A row is refused by its table in the version laid: the table, the
    /// row's key as stored, and why.
    Row {
        table: String,
        key: String,
        why: String,
    },
    /// A row of a table that takes an approval ([`fixed_rows::APPROVING`])
    /// whose approval does not stand: the table and the row's key as stored.
    NotApproved { table: String, key: String },
    /// The schema laid declares `routes` and it holds no row.
    RoutesEmpty,
    /// A behaviour row chains to a pair no `state_output` row holds.
    Unchained(crate::schema_file::fixed_rows::Unchained),
    /// A table's entry passes 61,440 bytes: the table and its length.
    TablePastBound(String, usize),
    /// More entries than an install carries.
    TooMany(usize),
    /// The frame passes its bound: its length in bytes.
    PastBound(usize),
    /// The frame read back is refused, or a value's spelling is not the
    /// one sent: the rule's sentence, never a value.
    Frame(String),
}

/// **Whether an entry's key is a laid table's, or a part's of one**
/// (the operator contract's section 8.16): a table's name, or that name, a
/// `.` and one or more digits, which the root program judges as a part of
/// the table's rows whatever follows the `.`. Install state sends each
/// table itself, and Seed sends no table's rows, so a keyed entry of
/// either shape is refused on both.
pub fn names_a_table<'a>(key: &str, tables: impl IntoIterator<Item = &'a str>) -> bool {
    tables.into_iter().any(|table| {
        key == table
            || key
                .strip_prefix(table)
                .and_then(|rest| rest.strip_prefix('.'))
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// **A row refused on the page**: the table, the key as stored and why,
/// never a value.
pub fn row_said(table: &str, key: &str, why: &str) -> String {
    let key: String = key.chars().take(60).collect();
    format!("The table {table}'s row {key} does not fit the schema laid: {why}.")
}

/// **Each table's rows, judged against the version laid and spelled** as
/// one list per table, for an install of the state or of the tables alone
/// (the operator contract's sections 8.16 and 8.18): `(name, spelling,
/// count)` per table in the order given, each table's rows sent in their
/// places, and each table's row keys.
struct JudgedTables {
    tables: Vec<(String, String, i32)>,
    sent: Vec<Vec<(String, i64)>>,
    row_keys: std::collections::BTreeMap<String, Vec<String>>,
}

/// The tables `which` of `laid`, each judged with its live rows (`rows`,
/// by table name; a table absent holds none), or the first reason one may
/// not be sent.
fn judge_tables<'a>(
    laid: &'a SchemaFile,
    which: impl ExactSizeIterator<Item = &'a crate::schema_file::Table>,
    rows: &std::collections::BTreeMap<String, Vec<StateRow>>,
) -> Result<JudgedTables, InstallUnfit> {
    // **Each table's rows judged against the version laid**, in the
    // order of their keys, then spelled as one list.
    // A fixed table's rows are judged too by its checks, and
    // its approval where it carries one (`schema_file::fixed_rows`).
    let mut tables: Vec<(String, String, i32)> = Vec::with_capacity(which.len());
    let mut sent: Vec<Vec<(String, i64)>> = Vec::with_capacity(which.len());
    let mut objects = std::collections::BTreeMap::new();
    let mut row_keys = std::collections::BTreeMap::new();
    for table in which {
        let live: &[StateRow] = rows.get(&table.name).map(Vec::as_slice).unwrap_or(&[]);
        let fixed = fixed::shape(&table.name).is_some();
        let appended = laid.marks_origin(&table.name);
        let mut groups = 0usize;
        let mut keys = std::collections::BTreeSet::new();
        let mut spellings: Vec<String> = Vec::with_capacity(live.len());
        let mut placed: Vec<(String, i64)> = Vec::with_capacity(live.len());
        let mut named: Vec<String> = Vec::with_capacity(live.len());
        let mut read: Vec<(String, serde_json::Map<String, serde_json::Value>)> = Vec::new();
        for row in live {
            let refused = |why: String| InstallUnfit::Row {
                table: table.name.clone(),
                key: row.key.clone(),
                why,
            };
            let Some(value) = row.value.as_deref() else {
                continue;
            };
            let judged = judge_row(table, value).map_err(|r| refused(r.to_string()))?;
            if !keys.insert(judged.key().to_owned()) {
                return Err(refused("another row holds its key".into()));
            }
            // **The agent's two checks a row stored before them can
            // fail** (Spec 6.4): `origin` `operator` in a table an
            // append or a prepared write names, and at most 16 `group` routes in the order
            // sent, which is the agent's order, counted in `routes`
            // alone: another table's `caller_kind` is its own column.
            if appended || table.name == fixed::ROUTES {
                let object: serde_json::Map<String, serde_json::Value> =
                    serde_json::from_str(judged.spelling()).map_err(|e| refused(e.to_string()))?;
                if appended {
                    fixed_rows::judge_origin(&object).map_err(|r| refused(r.to_string()))?;
                }
                if table.name == fixed::ROUTES && fixed_rows::is_group_route(&object) {
                    groups += 1;
                    if groups > fixed_rows::GROUP_ROUTES_BOUND {
                        return Err(refused(format!(
                            "caller_kind: {}",
                            fixed_rows::GROUP_ROUTES_SAID
                        )));
                    }
                }
            }
            if fixed {
                let object: serde_json::Map<String, serde_json::Value> =
                    serde_json::from_str(judged.spelling()).map_err(|e| refused(e.to_string()))?;
                fixed_rows::judge_values(&table.name, &object)
                    .map_err(|r| refused(r.to_string()))?;
                if fixed_rows::approves(&table.name) && !row.approval_stands() {
                    return Err(InstallUnfit::NotApproved {
                        table: table.name.clone(),
                        key: row.key.clone(),
                    });
                }
                read.push((row.key.clone(), object));
            }
            spellings.push(judged.spelling().to_owned());
            placed.push((row.row_id.clone(), row.version));
            named.push(row.key.clone());
        }
        row_keys.insert(table.name.clone(), named);
        if fixed {
            if table.name == fixed::ROUTES && placed.is_empty() {
                return Err(InstallUnfit::RoutesEmpty);
            }
            objects.insert(table.name.clone(), read);
        }
        sent.push(placed);
        let list = format!("[{}]", spellings.join(","));
        if list.len() > ENTRY_BOUND {
            return Err(InstallUnfit::TablePastBound(table.name.clone(), list.len()));
        }
        let list = written(&list)
            .map_err(|why| InstallUnfit::Frame(format!("the table {}: {why}", table.name)))?;
        let n = i32::try_from(spellings.len())
            .map_err(|_| InstallUnfit::Frame("a table's count of rows".into()))?;
        tables.push((table.name.clone(), list.spelling().to_owned(), n));
    }
    if let Some(queries) = objects.get(fixed::QUERIES)
        && let Some((at, r)) =
            fixed_rows::query_misplaced(queries.iter().map(|(_, o)| o), &laid.queries)
    {
        return Err(InstallUnfit::Row {
            table: fixed::QUERIES.to_owned(),
            key: queries[at].0.clone(),
            why: r.to_string(),
        });
    }
    if let Some(u) = fixed_rows::unchained(&objects).into_iter().next() {
        return Err(InstallUnfit::Unchained(u));
    }
    Ok(JudgedTables {
        tables,
        sent,
        row_keys,
    })
}

impl StateInstall {
    /// **The install of the prompt `prompt`, saved as `prompt_version`,
    /// each keyed entry with its head, and each table of `laid` no rule
    /// fills with its live rows** (`rows`, by table name; a table absent
    /// holds none), or why it may not be sent. A keyed entry named as any
    /// table of `laid`, a rule's among them, is refused.
    pub fn new(
        laid_version_id: &str,
        laid: &SchemaFile,
        prompt_version: i64,
        prompt: &str,
        heads: &[(Entry, Draft)],
        rows: &std::collections::BTreeMap<String, Vec<StateRow>>,
    ) -> Result<Self, InstallUnfit> {
        admin_service::check_prompt(prompt).map_err(InstallUnfit::Prompt)?;
        if let Some((entry, _)) = heads
            .iter()
            .find(|(e, _)| names_a_table(&e.key, laid.tables.iter().map(|t| t.name.as_str())))
        {
            return Err(InstallUnfit::EntryNamesTable(entry.key.clone()));
        }
        let (ruled, which): (Vec<_>, Vec<_>) =
            laid.tables.iter().partition(|t| laid.ruled(&t.name));
        let count = heads.len() + which.len();
        if count > ENTRIES_MOST {
            return Err(InstallUnfit::TooMany(count));
        }
        let JudgedTables {
            tables,
            sent,
            row_keys,
        } = judge_tables(laid, which.into_iter(), rows)?;
        let bytes = seed_frame_bytes(
            prompt,
            heads
                .iter()
                .map(|(entry, draft)| (entry.key.as_str(), draft.value.as_str()))
                .chain(tables.iter().map(|(k, v, _)| (k.as_str(), v.as_str()))),
        );
        if bytes.len() > SEED_FRAME_BOUND {
            return Err(InstallUnfit::PastBound(bytes.len()));
        }
        // **Read back as admin-con reads it**, so nothing is sent that it
        // would refuse, and each value is carried in the spelling given.
        let frame = admin_service::check_seed(&bytes).map_err(InstallUnfit::Frame)?;
        let given = heads
            .iter()
            .map(|(entry, draft)| (entry.key.as_str(), draft.value.as_str()))
            .chain(tables.iter().map(|(k, v, _)| (k.as_str(), v.as_str())));
        let mut entries = Vec::with_capacity(count);
        for (i, ((key, spelling), (read_key, value))) in given.zip(&frame.entries).enumerate() {
            if key != read_key || value.spelling() != spelling {
                return Err(InstallUnfit::Frame(format!(
                    "the value of {key:?} read back is not the spelling sent"
                )));
            }
            let length = i32::try_from(spelling.len())
                .map_err(|_| InstallUnfit::Frame("a value's length".into()))?;
            let (entry, table_rows, rows) = match heads.get(i) {
                Some((entry, draft)) => (
                    Some((entry.entry_id.clone(), entry.version, draft.version)),
                    None,
                    Vec::new(),
                ),
                None => (
                    None,
                    Some(tables[i - heads.len()].2),
                    sent[i - heads.len()].clone(),
                ),
            };
            entries.push(InstallEntry {
                key: key.to_owned(),
                entry,
                table_rows,
                rows,
                sha256: value.sha256(),
                bytes: length,
            });
        }
        if entries.len() != count {
            return Err(InstallUnfit::Frame(
                "the frame read back holds another count".into(),
            ));
        }
        let prompt_bytes = i32::try_from(prompt.len())
            .map_err(|_| InstallUnfit::Frame("the prompt's length".into()))?;
        Ok(Self {
            sha256: admin_service::sha256_hex(&bytes),
            bytes,
            laid_version_id: laid_version_id.to_owned(),
            prompt_version,
            prompt_sha256: admin_service::sha256_hex(prompt.as_bytes()),
            prompt_bytes,
            entries,
            left_out: ruled.iter().map(|t| t.name.clone()).collect(),
            row_keys,
        })
    }

    /// **Each table's rows sent, by key, in their places** counted from 0,
    /// the agent's `row` in a `tables_refused` answer (the operator
    /// contract's section 8.16), since each table is sent as one entry.
    pub fn row_keys(&self) -> &std::collections::BTreeMap<String, Vec<String>> {
        &self.row_keys
    }

    /// The frame's digest, over the bytes sent.
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    /// The frame's length in bytes, as sent.
    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    /// The version laid the rows were judged against.
    pub fn laid_version_id(&self) -> &str {
        &self.laid_version_id
    }

    /// The prompt's saved version, digest and length in bytes.
    pub fn prompt(&self) -> (i64, &str, i32) {
        (self.prompt_version, &self.prompt_sha256, self.prompt_bytes)
    }

    /// Each entry sent, in the order sent.
    pub fn entries(&self) -> &[InstallEntry] {
        &self.entries
    }

    /// The tables left out since a rule fills them, in the file's order.
    pub fn left_out(&self) -> &[String] {
        &self.left_out
    }
}

impl std::fmt::Debug for StateInstall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "StateInstall({}, {} bytes, {} entries, laid {})",
            self.sha256,
            self.bytes.len(),
            self.entries.len(),
            self.laid_version_id
        )
    }
}

/// **One table the tables' install sends** (the operator contract's
/// section 8.18; migration `0079`'s `tables_install_entry`): its name, the
/// count of its rows, each row sent in its place, and its list's digest and
/// length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TablesEntry {
    pub table: String,
    pub table_rows: i32,
    pub rows: Vec<(String, i64)>,
    pub sha256: String,
    pub bytes: i32,
}

/// **The tables installed alone, ready to send** (the operator contract's
/// section 8.18, version 9): one JSON object of one member, `entries`,
/// each fixed table the version laid declares under its name with
/// its rows, judged as Install state judges them (the operator's ruling of
/// 2026-12-18, Q3), an empty list for a table with no row. No prompt and no
/// keyed entry.
pub struct TablesInstall {
    pub(super) sha256: String,
    pub(super) bytes: Vec<u8>,
    laid_version_id: String,
    entries: Vec<TablesEntry>,
    row_keys: std::collections::BTreeMap<String, Vec<String>>,
}

/// The laid schema declares no `routes`, which the tables' install needs
/// (the contract's section 8.18: the root program refuses it
/// `config_invalid`).
pub const TABLES_NEED_ROUTES: &str = "the schema laid declares no routes table";

impl TablesInstall {
    /// **The install of each fixed table `laid` declares, with its
    /// live rows** (`rows`, by table name; a table absent holds none), or
    /// why it may not be sent.
    pub fn new(
        laid_version_id: &str,
        laid: &SchemaFile,
        rows: &std::collections::BTreeMap<String, Vec<StateRow>>,
    ) -> Result<Self, InstallUnfit> {
        let fixed: Vec<&crate::schema_file::Table> = laid
            .tables
            .iter()
            .filter(|t| fixed::shape(&t.name).is_some())
            .collect();
        if !fixed.iter().any(|t| t.name == fixed::ROUTES) {
            return Err(InstallUnfit::Frame(TABLES_NEED_ROUTES.into()));
        }
        let JudgedTables {
            tables,
            sent,
            row_keys,
        } = judge_tables(laid, fixed.into_iter(), rows)?;
        let mut out = String::from("{\"entries\":[");
        for (i, (name, spelling, _)) in tables.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("{\"key\":");
            out.push_str(
                &serde_json::to_string(name)
                    .map_err(|_| InstallUnfit::Frame("a table's name".into()))?,
            );
            out.push_str(",\"value\":");
            out.push_str(spelling);
            out.push('}');
        }
        out.push_str("]}");
        let bytes = out.into_bytes();
        if bytes.len() > admin_service::TABLES_BOUND {
            return Err(InstallUnfit::PastBound(bytes.len()));
        }
        // **Read back as admin-con reads it**, so nothing is sent that it
        // would refuse.
        admin_service::check_tables(&bytes).map_err(InstallUnfit::Frame)?;
        let mut entries = Vec::with_capacity(tables.len());
        for ((name, spelling, count), rows) in tables.into_iter().zip(sent) {
            let length = i32::try_from(spelling.len())
                .map_err(|_| InstallUnfit::Frame("a table's length".into()))?;
            entries.push(TablesEntry {
                table: name,
                table_rows: count,
                rows,
                sha256: admin_service::sha256_hex(spelling.as_bytes()),
                bytes: length,
            });
        }
        Ok(Self {
            sha256: admin_service::sha256_hex(&bytes),
            bytes,
            laid_version_id: laid_version_id.to_owned(),
            entries,
            row_keys,
        })
    }

    /// **Each table's rows sent, by key, in their places** counted from 0,
    /// the agent's `row` in a `tables_refused` answer naming `check`.
    pub fn row_keys(&self) -> &std::collections::BTreeMap<String, Vec<String>> {
        &self.row_keys
    }

    /// The frame's digest, over the bytes sent.
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    /// The frame's length in bytes, as sent.
    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    /// The version laid the rows were judged against.
    pub fn laid_version_id(&self) -> &str {
        &self.laid_version_id
    }

    /// Each table sent, in the order sent.
    pub fn entries(&self) -> &[TablesEntry] {
        &self.entries
    }
}

impl std::fmt::Debug for TablesInstall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "TablesInstall({}, {} bytes, {} tables, laid {})",
            self.sha256,
            self.bytes.len(),
            self.entries.len(),
            self.laid_version_id
        )
    }
}

#[cfg(test)]
pub(super) mod tests;
