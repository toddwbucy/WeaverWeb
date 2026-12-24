//! conforms: web-the-move-is-asked-from-the-schemas-page
//!
//! **The move on the schema's page** (Spec 6.4, 7.9; the operator contract's
//! section 8.16, version 8): two buttons in the Move pane, each the
//! person's alone, offered only where every condition holds and each
//! refusal said in its first failing condition.
//!
//! - **Lay schema** sends the staged version's file as saved, once every
//!   named query proves, as one held ask (`Act::LaySchema`), and keeps the
//!   answer beside the lay's record: the latest lay answered `schema_laid`
//!   names the version laid on the agent. Another version laid already is
//!   refused before it is sent, since a changed schema is a new agent.
//! - **Install state** sends the system prompt, every live entry's head and
//!   each table of the version laid with its live rows, as one held ask
//!   (`Act::InstallState`), and keeps the answer's save point. **Every row
//!   is judged against the version laid before anything is sent**
//!   (`link::state_install`), and a refused row is said with its table and
//!   key. **It is switched off on this server unless the config's
//!   `install_state` turns it on** (the Planner's word of 2026-12-15, until
//!   the operator says): the pane says so, and the route answers 403 with
//!   no record.
//!
//! No path from Claude Code reaches either: each route is a person's form
//! under the session gate, and weaver-claude's asks carry neither.

use std::collections::{BTreeMap, BTreeSet};

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::link::listener::{Act, Listener};
use crate::link::state_install::{InstallUnfit, LayUnfit, SchemaLay, StateInstall, row_said};
use crate::state_value::SEED_FRAME_BOUND;
use crate::store::audit::SavePointOf;
use crate::store::{AgentId, Store};
use crate::surfaces::loop_install::{Admitted, admitted};
use crate::surfaces::prompt_box::{WRITE_PENDING, unfit_said, written as said_of};
use crate::surfaces::reading::{Seams, fault, live_ceiling};

/// Lay schema's address.
pub const LAY_PATH: &str = "/agents/{agent}/prepare/schema/lay";
/// Install state's address.
pub const INSTALL_PATH: &str = "/agents/{agent}/prepare/schema/install";
/// The action a lay's refusal record names where the person holds no
/// grant on the agent.
pub const LAY_ACTION: &str = "schema lay";
/// The action an install's refusal record names where the person holds no
/// grant on the agent.
pub const INSTALL_ACTION: &str = "state install";
/// The lay form refused.
pub const NOT_THE_LAY_FORM: &str =
    "The form is not Lay schema's: it names the staged version and the file's digest, once each.";
/// The install form refused.
pub const NOT_THE_INSTALL_FORM: &str =
    "The form is not Install state's: it names the version laid and the frame's digest, once each.";
/// The staged version moved since the page was read.
pub const LAY_STALE: &str = "The staged version changed since the page was read; read the page again and lay what it shows.";
/// The prompt, an entry, a row or the laid version moved since the read.
pub const INSTALL_STALE: &str = "The system prompt, an entry, a row or the schema laid changed since the page was read; read the page again and install what it shows.";
/// A lay sent and not answered.
pub const LAY_NOT_CONFIRMED: &str =
    "The lay was not confirmed: admin may have laid the schema with no answer of it read here";
/// An install sent and not answered.
pub const INSTALL_NOT_CONFIRMED: &str = "The install was not confirmed: admin may have installed the state with no answer of it read here";
/// What Install state does.
pub const INSTALL_REPLACES: &str = "Install state replaces all of the agent's state: the system prompt, every entry and every table of the schema laid, each table's rows judged against that schema before anything is sent.";
/// What Lay schema does.
pub const LAY_ONCE: &str = "Lay schema hands the staged version's file to the agent once. A changed schema is a new agent: no lay replaces a schema laid.";

/// **The two buttons' reasons, the first condition that fails**, each
/// short enough to stand beside its button.
pub mod why {
    pub use crate::surfaces::prepare::seed_why::{HELD, MISFIT, NO_PROMPT, NO_VALUE};
    pub use crate::surfaces::prompt_box::why::{
        IN_TRANSITION, NOT_CONNECTED, NOT_READ, NOT_UNLOADED,
    };
    /// The grant lacks `lay-schema`.
    pub const LAY_NOT_GRANTED: &str = "Your grants lack lay-schema.";
    /// The grant lacks `install-state`.
    pub const INSTALL_NOT_GRANTED: &str = "Your grants lack install-state.";
    /// admin-con's service speaks no version 8.
    pub const BEFORE_EIGHT: &str = "The appliance's admin is older.";
    /// The ceiling lacks `lay-schema`.
    pub const LAY_NOT_CEILING: &str = "The ceiling lacks lay-schema.";
    /// The ceiling lacks `install-state`.
    pub const INSTALL_NOT_CEILING: &str = "The ceiling lacks install-state.";
    /// No version is staged.
    pub const NONE_STAGED: &str = "No schema version is staged.";
    /// A named query does not prove.
    pub const UNPROVED: &str = "A named query does not prove.";
    /// The file is refused by the frame's rule.
    pub const LAY_REFUSED: &str = "The schema's frame is refused.";
    /// Another version is laid already.
    pub const LAID_OTHER: &str = "Another version is laid: a changed schema is a new agent.";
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
    /// A row of routes, supervisory or tools is not approved.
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

/// **Whether the agent's connection carries the move's line `line`, or
/// why not** (Spec 7.9): the grant carrying it, admin-con connected and
/// having stated `move` (`None` where it is not connected), its ceiling
/// carrying the line, and the agent unloaded and not in transition.
/// Presentation alone: the ask checks everything again, and the agent
/// judges last.
pub fn carried(
    line: &str,
    granted: &BTreeSet<String>,
    takes: Option<bool>,
    ceiling: &[String],
    load_state: Option<&str>,
    in_transition: bool,
) -> Option<&'static str> {
    let lay = line == "lay-schema";
    if !granted.contains(line) {
        Some(if lay {
            why::LAY_NOT_GRANTED
        } else {
            why::INSTALL_NOT_GRANTED
        })
    } else if takes.is_none() {
        Some(why::NOT_CONNECTED)
    } else if takes == Some(false) {
        Some(why::BEFORE_EIGHT)
    } else if !ceiling.iter().any(|c| c == line) {
        Some(if lay {
            why::LAY_NOT_CEILING
        } else {
            why::INSTALL_NOT_CEILING
        })
    } else {
        match load_state {
            None => Some(why::NOT_READ),
            Some("unloaded") if in_transition => Some(why::IN_TRANSITION),
            Some("unloaded") => None,
            Some(_) => Some(why::NOT_UNLOADED),
        }
    }
}

/// **The lay the store holds now, or why none can be sent**: a version
/// staged, no other version laid, every named query proved, and the file
/// within the frame's rule. The reason is the page's sentence and, where a
/// query fails, the query's.
pub(crate) async fn lay_prepared(
    store: &Store,
    id: &AgentId,
) -> anyhow::Result<Result<(SchemaLay, String), (&'static str, Option<String>)>> {
    let Some(staged) = store.staged_schema(id).await? else {
        return Ok(Err((why::NONE_STAGED, None)));
    };
    if let Some(laid) = store.schema_laid(id).await?
        && laid.version_id != staged.version.version_id
    {
        return Ok(Err((why::LAID_OTHER, None)));
    }
    let named = format!("{} v{}", staged.schema_name, staged.version.version);
    Ok(lay_of(
        &staged.version.version_id,
        staged.version.version,
        &staged.version.text,
    )
    .map(|lay| (lay, named)))
}

/// The lay of one version, or why not.
#[cfg(feature = "schema")]
fn lay_of(
    version_id: &str,
    version: i64,
    text: &str,
) -> Result<SchemaLay, (&'static str, Option<String>)> {
    SchemaLay::new(version_id, version, text).map_err(|unfit| match unfit {
        LayUnfit::Unproved(name, why) => (
            why::UNPROVED,
            Some(format!("The query {name} does not prove: {why}.")),
        ),
        LayUnfit::Refused(why) => (why::LAY_REFUSED, Some(format!("{why}."))),
    })
}

/// No lay without the proof (the connectors' build).
#[cfg(not(feature = "schema"))]
fn lay_of(
    _version_id: &str,
    _version: i64,
    _text: &str,
) -> Result<SchemaLay, (&'static str, Option<String>)> {
    let _ = LayUnfit::Refused(String::new());
    Err((why::UNPROVED, None))
}

/// **The tables of the version laid on the agent** (Spec 7.9), or none
/// where no lay is answered: Seed refuses a keyed entry named as one of
/// them, or as a part of one, as Install state does. A laid version the
/// store no longer parses names no table, since it was proved before it
/// was sent.
pub(crate) async fn laid_tables(
    store: &Store,
    id: &AgentId,
) -> anyhow::Result<Option<Vec<String>>> {
    let Some(laid) = store.schema_laid(id).await? else {
        return Ok(None);
    };
    let Some(version) = store.schema_version(&laid.version_id).await? else {
        return Ok(Some(Vec::new()));
    };
    Ok(Some(
        crate::schema_file::parse_saved(version.text.as_bytes())
            .map(|file| file.tables.into_iter().map(|t| t.name).collect())
            .unwrap_or_default(),
    ))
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

/// **The install the store holds now, or why none can be sent**: a version
/// laid and staged, the prompt and every head as a seed reads them, and
/// each table of the version laid with its live rows, every row judged
/// against it; then the frame, within its bound.
pub(crate) async fn install_prepared(
    store: &Store,
    id: &AgentId,
) -> anyhow::Result<Result<StateInstall, (&'static str, Option<String>)>> {
    let Gathered {
        laid_version_id,
        file,
        rows,
    } = match gathered(store, id).await? {
        Ok(g) => g,
        Err(why) => return Ok(Err(why)),
    };
    let (prompt, heads) = match crate::surfaces::prepare::seed_heads(store, id).await? {
        Ok(read) => read,
        Err(why) => return Ok(Err((why, None))),
    };
    Ok(StateInstall::new(
        &laid_version_id,
        &file,
        prompt.version,
        &prompt.text,
        &heads,
        &rows,
    )
    .map_err(unfit_why))
}

/// **One of the pane's two buttons as it draws.**
pub(crate) struct MoveButton {
    pub(crate) offered: bool,
    pub(crate) why: &'static str,
    /// What the button sends now, or none where nothing can be made.
    pub(crate) total: Option<String>,
    /// Where nothing can be made, the sentence naming what fails.
    pub(crate) detail: Option<String>,
    /// The form's fields: the version read and the digest shown.
    pub(crate) read: String,
    pub(crate) digest: String,
}

impl MoveButton {
    /// A button of a closed pane, read nothing.
    fn closed() -> Self {
        MoveButton {
            offered: false,
            why: "",
            total: None,
            detail: None,
            read: String::new(),
            digest: String::new(),
        }
    }
}

/// **The Move pane as it draws.**
pub(crate) struct MoveView {
    pub(crate) agent_id: String,
    /// **Whether the pane is open** (Spec 7.9): the queries proved and the
    /// rows judged only where the person opens it or asks a move, never on
    /// every draw of the schema page. Closed, it names the version laid
    /// and a link that opens it.
    pub(crate) open: bool,
    pub(crate) lay_once: &'static str,
    pub(crate) replaces: &'static str,
    /// The version laid, said, or none.
    pub(crate) laid: Option<String>,
    pub(crate) lay: MoveButton,
    pub(crate) install: MoveButton,
    pub(crate) outcome: Option<String>,
}

/// **The pane read** for `person`, with an ask's `outcome` where one was
/// asked; `install_on` is the server's switch, and `open` whether the pane
/// is read whole.
pub(crate) async fn move_view(
    store: &Store,
    listener: &Listener,
    person: &str,
    id: &AgentId,
    install_on: bool,
    open: bool,
    outcome: Option<String>,
) -> anyhow::Result<MoveView> {
    let laid = match store.schema_laid(id).await? {
        Some(laid) => match store.schema_version(&laid.version_id).await? {
            Some(v) => Some(format!(
                "Laid: version {} ({}), digest {}.",
                v.version, laid.version_id, laid.sha256
            )),
            None => Some(format!("Laid: {}.", laid.version_id)),
        },
        None => None,
    };
    if !open {
        return Ok(MoveView {
            agent_id: id.as_str().to_owned(),
            open,
            lay_once: LAY_ONCE,
            replaces: INSTALL_REPLACES,
            laid,
            lay: MoveButton::closed(),
            install: MoveButton::closed(),
            outcome,
        });
    }
    let granted = store.verbs_on(person, id).await?;
    let row = store.agent(id).await?;
    let takes = listener.takes_moves(id);
    let carried_by = |line: &str| match &row {
        Some(row) => carried(
            line,
            &granted,
            takes,
            &live_ceiling(row),
            row.load_state.as_deref(),
            row.in_transition_at.is_some(),
        ),
        None => Some(why::NOT_READ),
    };
    let lay = match lay_prepared(store, id).await? {
        Ok((lay, named)) => MoveButton {
            offered: false,
            why: "",
            total: Some(format!(
                "Lay schema sends {named} ({}), {} of 65,536 bytes, every named query proved.",
                lay.version_id(),
                thousands(lay.size())
            )),
            detail: None,
            read: lay.version_id().to_owned(),
            digest: lay.sha256().to_owned(),
        },
        Err((why, detail)) => MoveButton {
            offered: false,
            why,
            total: None,
            detail,
            read: String::new(),
            digest: String::new(),
        },
    };
    let lay_why = carried_by("lay-schema").or((!lay.why.is_empty()).then_some(lay.why));
    let lay = MoveButton {
        offered: lay_why.is_none(),
        why: lay_why.unwrap_or(""),
        ..lay
    };
    let install = match install_prepared(store, id).await? {
        Ok(install) => MoveButton {
            offered: false,
            why: "",
            total: Some(format!(
                "Install state sends the system prompt's version {} and {} {}, {} of {} bytes.",
                install.prompt().0,
                install.entries().len(),
                if install.entries().len() == 1 {
                    "entry"
                } else {
                    "entries"
                },
                thousands(install.size()),
                thousands(SEED_FRAME_BOUND)
            )),
            detail: None,
            read: install.laid_version_id().to_owned(),
            digest: install.sha256().to_owned(),
        },
        Err((why, detail)) => MoveButton {
            offered: false,
            why,
            total: None,
            detail,
            read: String::new(),
            digest: String::new(),
        },
    };
    let install_why = (!install_on)
        .then_some(why::SWITCHED_OFF)
        .or(carried_by("install-state"))
        .or((!install.why.is_empty()).then_some(install.why));
    let install = MoveButton {
        offered: install_why.is_none(),
        why: install_why.unwrap_or(""),
        ..install
    };
    Ok(MoveView {
        agent_id: id.as_str().to_owned(),
        open,
        lay_once: LAY_ONCE,
        replaces: INSTALL_REPLACES,
        laid,
        lay,
        install,
        outcome,
    })
}

/// A count with its thousands marked by commas.
pub(crate) fn thousands(n: usize) -> String {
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

/// **A lay refused before admin answered it.**
pub(crate) enum LayRefused {
    /// An answer drawn as it stands: an identity or a form not of its
    /// shape, no session, no grant at all, the admission, a fault.
    Answer(Response),
    /// A refusal in a sentence, at its status, which each page draws its
    /// own way: the grant of `lay-schema` (403), the lay the store holds
    /// that cannot be made (422), or one that is not the page's (409).
    Said(StatusCode, String),
}

/// **A lay asked**: what came of it, in the page's words, and admin's
/// answer as it came where admin answered.
pub(crate) struct LayAnswered {
    pub(crate) status: StatusCode,
    pub(crate) came: super::prompt_box::Came,
    pub(crate) said: String,
    /// **admin's object, verbatim** (Spec 6.5, act c), where admin
    /// answered: the object as the verb's own page draws it, or the text
    /// admin sent where that was no object.
    pub(crate) raw: Option<String>,
}

/// **Lay schema's steps and its ask** (Spec 6.4, 7.9), for the Schema tab
/// and the data cycle alike: the form parsed (400); the
/// session, the admission and any grant on the agent (none answered as an
/// unknown agent, one refusal record naming [`LAY_ACTION`]); then the grant
/// of `lay-schema` (403, one refusal record naming it, before the store's
/// lay is read); then the lay the store holds now, refused before any record where it cannot be made
/// (422, its sentence: none staged, another laid, a query unproved), or
/// where it is not the version and file the page showed (409); then the
/// person's `lay_schema` through the held ask, whose grant, ceiling and
/// capability are checked under its hold, and the answer kept beside the
/// lay's record.
pub(crate) async fn lay_asked(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    body: &[u8],
) -> Result<LayAnswered, LayRefused> {
    if !crate::store::identity::is_agent_id(agent) {
        return Err(LayRefused::Answer(
            (
                StatusCode::BAD_REQUEST,
                "the agent asked for is not of its identity's shape",
            )
                .into_response(),
        ));
    }
    let (read, digest) = match parse_move(body, "staged", NOT_THE_LAY_FORM) {
        Ok(read) => read,
        Err(why) => {
            return Err(LayRefused::Answer(
                (StatusCode::BAD_REQUEST, why).into_response(),
            ));
        }
    };
    let Admitted {
        id,
        asker,
        admission,
        ..
    } = match admitted(store, seams, headers, agent, LAY_ACTION).await {
        Ok(a) => a,
        Err(answer) => return Err(LayRefused::Answer(answer)),
    };
    // **The grant of `lay-schema` before any store fact** (#489): a person
    // holding some role on the agent but not the line learns nothing of
    // what the store holds; 403, one refusal record naming it.
    match super::loop_install::carried(
        store,
        &asker,
        &id,
        "lay-schema",
        LAY_ACTION,
        why::LAY_NOT_GRANTED,
    )
    .await
    {
        Ok(None) => {}
        Ok(Some(why)) => return Err(LayRefused::Said(StatusCode::FORBIDDEN, why.to_owned())),
        Err(answer) => return Err(LayRefused::Answer(answer)),
    }
    let (lay, named) = match lay_prepared(store, &id).await {
        Ok(Ok(lay)) => lay,
        Ok(Err((why, detail))) => {
            return Err(LayRefused::Said(
                StatusCode::UNPROCESSABLE_ENTITY,
                detail.unwrap_or_else(|| why.to_owned()),
            ));
        }
        Err(e) => return Err(LayRefused::Answer(fault(e))),
    };
    if lay.version_id() != read || lay.sha256() != digest {
        return Err(LayRefused::Said(StatusCode::CONFLICT, LAY_STALE.to_owned()));
    }
    let queries = lay.queries().to_vec();
    let (listener, task_store, task_asker, task_id) = (
        seams.asker.clone(),
        store.clone(),
        asker.clone(),
        id.clone(),
    );
    // **The ask and its answer's record in a task the request cannot cut**:
    // the lay's answer is kept beside its record once admin answers
    // `schema_laid`, whatever became of the request; an answer that cannot
    // be kept is said on the page, since the page names the version laid
    // from it alone.
    let unkept = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let task_unkept = unkept.clone();
    let task = tokio::spawn(async move {
        let (_admission, asked) = listener
            .ask_under(admission, &task_asker, &task_id, Act::LaySchema(lay))
            .await;
        let enqueued = asked?;
        let first = enqueued.first.clone();
        let answer = enqueued.answer().await;
        if let Ok(outcome) = &answer
            && outcome.exit_code == Some(0)
            && let Some(again) = outcome
                .answer
                .as_ref()
                .and_then(|a| a.get("again"))
                .and_then(|a| a.as_bool())
            && let Err(e) = task_store.schema_lay_answered(&first, again).await
        {
            task_unkept.store(true, std::sync::atomic::Ordering::SeqCst);
            tracing::error!(
                "{task_id}: a lay's answer could not be kept beside its record {first}: {e:#}"
            );
        }
        answer
    });
    let asked = tokio::time::timeout(seams.asker.silence(), task).await;
    // admin's object as it came, for the page that draws it verbatim.
    let raw = match &asked {
        Ok(Ok(Ok(outcome))) => outcome
            .answer
            .as_ref()
            .map(|a| serde_json::to_string_pretty(a).unwrap_or_default())
            .or_else(|| outcome.raw_stdout.clone()),
        _ => None,
    };
    match said_of(
        asked,
        |outcome| {
            let again = outcome
                .answer
                .as_ref()
                .and_then(|a| a.get("again"))
                .and_then(|a| a.as_bool())
                == Some(true);
            let said = if again {
                format!("Laid already: {named} stood as laid, and nothing was written.")
            } else {
                format!("Laid: {named}.")
            };
            if unkept.load(std::sync::atomic::Ordering::SeqCst) {
                format!("{said} {LAY_UNKEPT}")
            } else {
                said
            }
        },
        |outcome| crate::surfaces::tables_refused::lay_refusal_said(outcome, &queries),
        LAY_NOT_CONFIRMED,
        WRITE_PENDING,
    ) {
        Ok((status, came, said)) => Ok(LayAnswered {
            status,
            came,
            said,
            raw,
        }),
        Err(answer) => Err(LayRefused::Answer(*answer)),
    }
}

/// **Lay schema** (`POST`, Spec 6.4, 7.9), on the Schema tab:
/// [`lay_asked`], a refusal before the ask answered in its sentence at its
/// status, and what came of the ask said in the Move pane.
pub async fn lay(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: axum::body::Bytes,
) -> Response {
    match lay_asked(&store, seams, &headers, &agent, &body).await {
        Ok(answered) => {
            super::prepare_schema::move_answered(
                &store,
                seams,
                &headers,
                &agent,
                answered.status,
                answered.said,
            )
            .await
        }
        Err(LayRefused::Answer(answer)) => answer,
        Err(LayRefused::Said(status, why)) => (status, why).into_response(),
    }
}

/// A lay's answer this server could not keep (Spec 7.9).
pub const LAY_UNKEPT: &str = "This server could not keep admin's answer, so the page names no version laid: lay the same version again, and admin answers that it stands.";
/// An install's save point this server could not keep.
pub const INSTALL_UNKEPT: &str =
    "This server could not keep the save point beside the install's record.";
/// An install whose kept save point this server could not read back, so
/// whether it stands is not known (CodeRabbit on #469).
pub const INSTALL_UNCHECKED: &str =
    "This server could not check whether the save point was kept beside the install's record.";

/// **Install state** (`POST`, Spec 6.4, 7.9): switched off, 403 with no
/// record; else the form parsed (400); the session, the admission and any
/// grant on the agent (none answered as an unknown agent, one refusal
/// record naming [`INSTALL_ACTION`]); then the grant of `install-state`
/// (403, one refusal record naming it, before the store's install is read);
/// then the install the store holds now,
/// refused before any record where it cannot be made (422, its sentence:
/// none laid, the staged version not the one laid, a row that does not
/// fit, a table past its bound), where a change is held (409), or where it
/// is not the one the page showed (409); then the person's `install_state`
/// through the held ask, and the answer's save point kept beside the
/// install's record.
pub async fn install(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: axum::body::Bytes,
) -> Response {
    if !seams.cfg.install_state {
        return (StatusCode::FORBIDDEN, why::SWITCHED_OFF).into_response();
    }
    if !crate::store::identity::is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let (read, digest) = match parse_move(&body, "laid", NOT_THE_INSTALL_FORM) {
        Ok(read) => read,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let Admitted {
        id,
        asker,
        admission,
        ..
    } = match admitted(&store, seams, &headers, &agent, INSTALL_ACTION).await {
        Ok(a) => a,
        Err(answer) => return answer,
    };
    match super::loop_install::carried(
        &store,
        &asker,
        &id,
        "install-state",
        INSTALL_ACTION,
        why::INSTALL_NOT_GRANTED,
    )
    .await
    {
        Ok(None) => {}
        Ok(Some(why)) => return (StatusCode::FORBIDDEN, why).into_response(),
        Err(answer) => return answer,
    }
    let install = match install_prepared(&store, &id).await {
        Ok(Ok(install)) => install,
        Ok(Err((why, _))) if why == why::HELD => {
            return (StatusCode::CONFLICT, why).into_response();
        }
        Ok(Err((why, detail))) => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                detail.unwrap_or_else(|| why.to_owned()),
            )
                .into_response();
        }
        Err(e) => return fault(e),
    };
    if install.laid_version_id() != read || install.sha256() != digest {
        return (StatusCode::CONFLICT, INSTALL_STALE).into_response();
    }
    let (version, entries) = (install.prompt().0, install.entries().len());
    let keys = install.row_keys().clone();
    let (listener, task_store, task_asker, task_id) = (
        seams.asker.clone(),
        store.clone(),
        asker.clone(),
        id.clone(),
    );
    // **The ask and its answer in a task the request cannot cut**, as a
    // seed's. The save point is kept with the `ok` outcome by the
    // connection that took the answer (#472); the page reads what was
    // kept, and says a save point that was not, or one it could not read.
    let unkept = std::sync::Arc::new(std::sync::OnceLock::<&'static str>::new());
    let task_unkept = unkept.clone();
    let task = tokio::spawn(async move {
        let (_admission, asked) = listener
            .ask_under(admission, &task_asker, &task_id, Act::InstallState(install))
            .await;
        let enqueued = asked?;
        let first = enqueued.first.clone();
        let answer = enqueued.answer().await;
        if let Ok(outcome) = &answer
            && outcome.exit_code == Some(0)
        {
            match task_store
                .save_point_kept(SavePointOf::StateInstall, &first)
                .await
            {
                Ok(Some(_)) => {}
                Ok(None) => {
                    let _ = task_unkept.set(INSTALL_UNKEPT);
                }
                Err(e) => {
                    tracing::error!(
                        "{task_id}: whether the save point stands beside the install's record {first} could not be read: {e:#}"
                    );
                    let _ = task_unkept.set(INSTALL_UNCHECKED);
                }
            }
        }
        answer
    });
    let asked = tokio::time::timeout(seams.asker.silence(), task).await;
    let (status, _, outcome) = match said_of(
        asked,
        |outcome| {
            let said = format!(
                "Installed: the system prompt's version {version} and {entries} {}, save point {}.",
                if entries == 1 { "entry" } else { "entries" },
                outcome
                    .answer
                    .as_ref()
                    .and_then(|a| a.get("save_point"))
                    .and_then(|s| s.as_str())
                    .unwrap_or("not named")
            );
            match unkept.get() {
                Some(why) => format!("{said} {why}"),
                None => said,
            }
        },
        |outcome| crate::surfaces::tables_refused::install_refusal_said(outcome, &keys),
        INSTALL_NOT_CONFIRMED,
        WRITE_PENDING,
    ) {
        Ok(said) => said,
        Err(answer) => return *answer,
    };
    super::prepare_schema::move_answered(&store, seams, &headers, &agent, status, outcome).await
}
