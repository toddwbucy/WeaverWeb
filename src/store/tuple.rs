//! conforms: web-the-deployment-tuple-refuses-any-update-or-delete-and-a-setup-is-confirmed-once
//! conforms: web-the-members-the-box-is-laid-from-are-the-confirmed-tuples-and-none-stand-before-confirm
//! conforms: web-a-setup-with-no-adapters-pick-confirms-a-tuple-with-none
//! conforms: web-a-tuples-adapter-members-are-all-present-or-all-absent
//! conforms: web-the-person-who-confirms-an-agent-holds-operator-on-it
//! conforms: web-a-base-outside-the-closed-list-is-refused-at-confirm-naming-its-file-type-and-the-list
//! conforms: web-the-laying-carries-the-decoders-sha-256-and-its-file-type-one-parts-digest-a-string-and-a-splits-a-list-in-split-order
//! conforms: web-a-tuple-confirmed-before-the-precision-was-declared-stays-as-it-is-its-laying-carrying-no-file-type-and-every-tuple-written-from-migration-0065-names-one-of-the-list
//!
//! **The deployment tuple** (Spec 6.2, migration `0029`): every member the
//! box is laid from, each read from its source, and Confirm, which writes
//! them once. `members_on` reads each member or says why it is not read,
//! for the confirm page and again inside Confirm's transaction, so the
//! tuple holds what the sources held at its commit. The laying members are
//! read from the tuple alone, so none stands before Confirm. **The adapter
//! is optional** (migration `0032`): a setup with no adapter's pick reads
//! it as none, never as a member unread, and its tuple and laying hold none.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Postgres, Row, Transaction};

use crate::box_report::{BoxMembers, BoxReports, Card};
use crate::gguf::Header;
use crate::hugging_face::RepoId;
use crate::hugging_face::cache::snapshot_path;
use crate::store::admin::{Refusal, grant_authorized};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::base_identity::KeptFileType;
use crate::store::commit::commit_with_outcome;
use crate::store::identity;
use crate::store::setup::{MAX_TOKENS_PER_TURN, scale_refused};
use crate::store::{AgentId, Store};

/// **A part as the tuple names it**: its path under the models mount, in
/// Hugging Face's layout, its blob, its SHA-256 and its bytes, from the
/// pull's record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub path: String,
    pub blob: String,
    pub sha256: String,
    pub bytes: i64,
}

/// **The base's file type, of the closed list the serving decode binding
/// admits** (Spec 6.2; WeaverAgent #750, `weaver-types-Spec`'s
/// `FileType`): llama.cpp's file types 32, 1 and 7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileType {
    #[serde(rename = "bf16")]
    Bf16,
    #[serde(rename = "f16")]
    F16,
    #[serde(rename = "q8_0")]
    Q8_0,
}

impl FileType {
    /// Every member, in the order the list is named.
    pub const ALL: [FileType; 3] = [FileType::Bf16, FileType::F16, FileType::Q8_0];

    /// The member a header's `general.file_type` names, where it is one.
    pub fn of_llama(file_type: u64) -> Option<FileType> {
        FileType::ALL.into_iter().find(|t| t.llama() == file_type)
    }

    /// llama.cpp's number for it.
    pub fn llama(self) -> u64 {
        match self {
            FileType::Bf16 => 32,
            FileType::F16 => 1,
            FileType::Q8_0 => 7,
        }
    }

    /// Its word, as the declaration and the tuple's column spell it.
    pub fn word(self) -> &'static str {
        match self {
            FileType::Bf16 => "bf16",
            FileType::F16 => "f16",
            FileType::Q8_0 => "q8_0",
        }
    }

    /// The member a word names, where it is one.
    pub fn parse(word: &str) -> Option<FileType> {
        FileType::ALL.into_iter().find(|t| t.word() == word)
    }

    /// The list in words, for a refusal: "bf16, f16 and q8_0".
    pub fn list() -> String {
        "bf16, f16 and q8_0".to_owned()
    }
}

/// **A model as the tuple names it**: its repository, commit and choice,
/// the verified pull that fetched it, and its parts in split order.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub repository: String,
    pub commit: String,
    pub choice: String,
    pub pull_id: String,
    pub parts: Vec<Part>,
}

/// **The tuple's adapter**, held whole (Spec 6.2, migration `0032`): the
/// model and its scale.
#[derive(Debug, Clone, PartialEq)]
pub struct Adapter {
    pub model: Model,
    pub scale: f64,
}

/// **The tuple's members** (Spec 6.2), every one read.
#[derive(Debug, Clone, PartialEq)]
pub struct Tuple {
    pub decoder: Model,
    /// The adapter where one was picked, and none where the agent loads its
    /// base alone (the operator's ruling of 2026-11-18).
    pub adapter: Option<Adapter>,
    pub base_blake3: String,
    /// **The base's file type**, read from the verified pull's own header
    /// (Spec 6.2, migration `0065`); `None` on a tuple confirmed before the
    /// precision was declared, and on such a tuple alone.
    pub file_type: Option<FileType>,
    pub context_length: i64,
    /// The box's max-tokens-per-turn the context length was bounded by.
    pub max_tokens_per_turn: i64,
    pub turn_context: String,
    pub virtual_machine: bool,
    pub devices: Vec<i32>,
    pub box_members: BoxMembers,
}

/// **A confirmed tuple**: its identity, who confirmed it and when, and its
/// members.
#[derive(Debug, Clone, PartialEq)]
pub struct Confirmed {
    pub tuple_id: String,
    /// The name of the person who confirmed.
    pub confirmed_by: String,
    pub confirmed_at: DateTime<Utc>,
    pub tuple: Tuple,
}

/// **The members the box is laid from** (Spec 6.2): the decoder's artifact
/// (its first part), each of its parts' SHA-256 in split order, its file
/// type, the devices, the context length and the turn context, and the
/// adapter's where the tuple holds one.
#[derive(Debug, Clone, PartialEq)]
pub struct Laying {
    pub decoder_artifact: String,
    /// Each part's SHA-256 in split order, one for a model of one part.
    pub decoder_sha256: Vec<String>,
    /// `None` on a tuple confirmed before the precision was declared.
    pub file_type: Option<FileType>,
    pub adapter: Option<LayingAdapter>,
    pub devices: Vec<i32>,
    pub context_length: i64,
    pub turn_context: String,
}

/// **The adapter's members of the laying**: its artifact, SHA-256 and
/// scale, with the base's identity it binds to, which the box checks only
/// against an adapter (the adapter binding's ADP-1).
#[derive(Debug, Clone, PartialEq)]
pub struct LayingAdapter {
    pub artifact: String,
    pub sha256: String,
    pub scale: f64,
    pub base_blake3: String,
}

/// **Each member read, or why it is not**, in words that follow "not
/// read:".
#[derive(Debug, Clone)]
pub struct Members {
    pub decoder: Result<Model, String>,
    /// The adapter where one is picked, and `Ok(None)` where none is.
    pub adapter: Result<Option<Model>, String>,
    /// Its scale likewise.
    pub adapter_scale: Result<Option<f64>, String>,
    pub base_blake3: Result<String, String>,
    /// The base's file type, of the closed list, or why not: owed, refused
    /// by its header, or another type (Spec 6.2).
    pub file_type: Result<FileType, String>,
    pub context_length: Result<i64, String>,
    /// The box's max-tokens-per-turn, the context length's floor.
    pub max_tokens_per_turn: i64,
    pub turn_context: Result<String, String>,
    pub virtual_machine: bool,
    pub devices: Result<Vec<i32>, String>,
    pub box_members: Result<BoxMembers, String>,
}

impl Members {
    /// The tuple, where every member is read, or why each unread one is
    /// not.
    pub fn tuple(self) -> Result<Tuple, Vec<String>> {
        let unread: Vec<String> = [
            self.decoder.as_ref().err(),
            self.adapter.as_ref().err(),
            self.adapter_scale.as_ref().err(),
            self.base_blake3.as_ref().err(),
            self.file_type.as_ref().err(),
            self.context_length.as_ref().err(),
            self.turn_context.as_ref().err(),
            self.devices.as_ref().err(),
            self.box_members.as_ref().err(),
        ]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
        match self {
            Members {
                decoder: Ok(decoder),
                adapter: Ok(adapter),
                adapter_scale: Ok(scale),
                base_blake3: Ok(base_blake3),
                file_type: Ok(file_type),
                context_length: Ok(context_length),
                max_tokens_per_turn,
                turn_context: Ok(turn_context),
                virtual_machine,
                devices: Ok(devices),
                box_members: Ok(box_members),
            } => {
                let adapter = match (adapter, scale) {
                    (Some(model), Some(scale)) => Some(Adapter { model, scale }),
                    (None, None) => None,
                    _ => return Err(vec!["the adapter's pick and its scale disagree".to_owned()]),
                };
                Ok(Tuple {
                    decoder,
                    adapter,
                    base_blake3,
                    file_type: Some(file_type),
                    context_length,
                    max_tokens_per_turn,
                    turn_context,
                    virtual_machine,
                    devices,
                    box_members,
                })
            }
            _ => Err(unread),
        }
    }
}

/// The setup's fields the members read.
struct Fields {
    virtual_machine: bool,
    context_length: Option<i64>,
    turn_context: Option<String>,
    devices: Option<Vec<i32>>,
}

/// A role's row and its pull's state.
struct RoleRow {
    repository: String,
    commit: String,
    choice: String,
    pull_id: String,
    pull_state: String,
    /// Why the pull failed, where it did.
    pull_reason: Option<String>,
    /// Whether a queued pull's check stage has ended (migration `0037`).
    pull_checked: bool,
    scale: Option<f64>,
    header: serde_json::Value,
}

/// **A role's model as its pull recorded it**, where the pull is verified.
async fn model_of(
    conn: &mut PgConnection,
    role: &str,
    row: &RoleRow,
) -> anyhow::Result<Result<Model, String>> {
    // **Confirm waits for every queued and running pull** and says so in
    // words, and a failed check is named with its reason, which names the
    // part (the operator's ruling of 2026-11-29).
    let pull = &row.pull_id;
    match row.pull_state.as_str() {
        "verified" => {}
        "queued" if row.pull_checked => {
            return Ok(Err(format!(
                "the {role}'s download {pull} waits in the queue, and the build waits for it"
            )));
        }
        // A queued pull still in its check stage, which takes no download
        // slot (Spec 2.15), is named as the running one is.
        "queued" | "running" => {
            return Ok(Err(format!(
                "the {role}'s files are still being downloaded or checked ({pull}), and the build waits until every check has passed"
            )));
        }
        "failed" => {
            let reason = row
                .pull_reason
                .as_deref()
                .unwrap_or("no reason was recorded");
            return Ok(Err(format!("the {role}'s pull {pull} failed: {reason}")));
        }
        state => return Ok(Err(format!("the {role}'s pull {pull} is {state}"))),
    }
    let Some(repo) = RepoId::parse(&row.repository) else {
        anyhow::bail!(
            "the {role}'s repository {} is out of its shape",
            row.repository
        );
    };
    let rows = sqlx::query(
        "SELECT path, size, blob_id, lfs, sha256 FROM model_pull_file WHERE pull_id = $1 ORDER BY ordinal",
    )
    .bind(&row.pull_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut parts = Vec::with_capacity(rows.len());
    for r in &rows {
        let path: String = r.get("path");
        let file = crate::hugging_face::RepoFile {
            path: path.clone(),
            size: u64::try_from(r.get::<i64, _>("size"))?,
            blob_id: r.get("blob_id"),
            sha256: r.get("sha256"),
            lfs: r.get("lfs"),
        };
        let Some(sha256) = file.sha256.clone() else {
            return Ok(Err(format!(
                "the {role}'s pull holds no SHA-256 for {path}"
            )));
        };
        parts.push(Part {
            path: snapshot_path(&repo, &row.commit, &path)?,
            // The blob's name, Hugging Face's rule, read from the file's
            // `lfs` flag (#138).
            blob: file.blob().to_owned(),
            sha256,
            bytes: r.get("size"),
        });
    }
    if parts.is_empty() {
        return Ok(Err(format!("the {role}'s pull records no part")));
    }
    Ok(Ok(Model {
        repository: row.repository.clone(),
        commit: row.commit.clone(),
        choice: row.choice.clone(),
        pull_id: row.pull_id.clone(),
        parts,
    }))
}

/// **Each member of the setup's tuple, read from its source or not**, on
/// `conn`: the role rows and their pulls' records, the base's identity, the
/// setup's fields, and what the box reports (Spec 6.2): the cards and the
/// box's members, both the report's, so one tuple
/// stands on one report, or why Confirm holds.
async fn members_on(
    conn: &mut PgConnection,
    setup_id: &str,
    fields: &Fields,
    survey: Result<Vec<Card>, String>,
    reported: Result<BoxMembers, String>,
) -> anyhow::Result<Members> {
    let rows = sqlx::query(
        "SELECT m.role, m.repository, m.commit_id, m.choice, m.pull_id, mp.state AS pull_state, \
         mp.reason AS pull_reason, mp.checked AS pull_checked, m.scale, m.header FROM agent_setup_model m JOIN model_pull mp ON mp.pull_id = m.pull_id \
         WHERE m.setup_id = $1",
    )
    .bind(setup_id)
    .fetch_all(&mut *conn)
    .await?;
    let role = |name: &str| {
        rows.iter()
            .find(|r| r.get::<String, _>("role") == name)
            .map(|r| RoleRow {
                repository: r.get("repository"),
                commit: r.get("commit_id"),
                choice: r.get("choice"),
                pull_id: r.get("pull_id"),
                pull_state: r.get("pull_state"),
                pull_reason: r.get("pull_reason"),
                pull_checked: r.get("pull_checked"),
                scale: r.get("scale"),
                header: r.get("header"),
            })
    };
    let (decoder_row, adapter_row) = (role("decoder"), role("adapter"));
    let decoder = match &decoder_row {
        Some(row) => model_of(conn, "decoder", row).await?,
        None => Err("no decoder is picked".to_owned()),
    };
    // **No adapter's pick is none**, never a member unread (Spec 6.2).
    let adapter = match &adapter_row {
        Some(row) => model_of(conn, "adapter", row).await?.map(Some),
        None => Ok(None),
    };
    let adapter_scale = match &adapter_row {
        Some(row) => row
            .scale
            .ok_or_else(|| "the adapter's pick holds no scale".to_owned())
            // **A pick saved before the form refused it** is held here, so
            // the tuple never carries a scale the appliance refuses.
            .and_then(|scale| scale_refused(scale).map_or(Ok(Some(scale)), Err)),
        None => Ok(None),
    };
    let base_blake3 = match &decoder_row {
        None => Err("no decoder is picked".to_owned()),
        Some(row) => {
            let blake3: Option<String> = sqlx::query_scalar(
                "SELECT blake3 FROM base_identity WHERE repository = $1 AND commit_id = $2 AND choice = $3",
            )
            .bind(&row.repository)
            .bind(&row.commit)
            .bind(&row.choice)
            .fetch_optional(&mut *conn)
            .await?;
            blake3.ok_or_else(|| {
                if row.pull_state == "verified" {
                    "the base's identity is owed, and its hash runs".to_owned()
                } else {
                    format!(
                        "the base's identity waits on the decoder's pull, which is {}",
                        row.pull_state
                    )
                }
            })
        }
    };
    // **The base's file type, of the closed list** (Spec 6.2): read from the
    // verified pull's own header and kept (migration `0065`); another type
    // is refused here, naming it and the list, so Confirm writes nothing.
    let file_type = match &decoder_row {
        None => Err("no decoder is picked".to_owned()),
        Some(row) => match crate::store::base_identity::base_file_type_on(
            conn,
            &row.repository,
            &row.commit,
            &row.choice,
        )
        .await?
        {
            None if row.pull_state == "verified" => {
                Err("the base's file type is owed, and its read runs".to_owned())
            }
            None => Err(format!(
                "the base's file type waits on the decoder's pull, which is {}",
                row.pull_state
            )),
            Some(KeptFileType::Refused(why)) => {
                Err(format!("the base's file type was not read: {why}"))
            }
            Some(KeptFileType::Read(n)) => FileType::of_llama(n).ok_or_else(|| {
                format!(
                    "the base's file type is {} (file type {n}), which the serving decode binding does not admit: it admits {}",
                    crate::gguf::precision(n),
                    FileType::list()
                )
            }),
        },
    };
    let maximum = decoder_row.as_ref().map(|row| {
        serde_json::from_value::<Header>(row.header.clone())
            .ok()
            .and_then(|h| h.context_length)
    });
    let context_length = match (fields.context_length, maximum) {
        (None, _) => Err("no context length is kept".to_owned()),
        (Some(_), None) => {
            Err("no decoder is picked, so the context length has no bound".to_owned())
        }
        (Some(_), Some(None)) => Err("the decoder's maximum context was not read".to_owned()),
        (Some(n), Some(Some(_))) if n < MAX_TOKENS_PER_TURN => Err(format!(
            "the context length {n} is below the box's max-tokens-per-turn of {MAX_TOKENS_PER_TURN}"
        )),
        (Some(n), Some(Some(max))) if u64::try_from(n).is_ok_and(|n| n > max) => Err(format!(
            "the context length {n} is above the decoder's maximum of {max}"
        )),
        (Some(n), Some(Some(_))) => Ok(n),
    };
    let turn_context = fields
        .turn_context
        .clone()
        .ok_or_else(|| "no turn context is kept".to_owned());
    let devices = match (&fields.devices, survey) {
        (None, _) => Err("no devices are chosen".to_owned()),
        (Some(_), Err(why)) => Err(why),
        (Some(devices), Ok(cards)) => match devices
            .iter()
            .find(|d| !cards.iter().any(|c| c.ordinal == **d))
        {
            Some(lacking) => Err(format!("card {lacking} is not among the survey's cards")),
            None => Ok(devices.clone()),
        },
    };
    let box_members = reported;
    Ok(Members {
        decoder,
        adapter,
        adapter_scale,
        base_blake3,
        file_type,
        context_length,
        max_tokens_per_turn: MAX_TOKENS_PER_TURN,
        turn_context,
        virtual_machine: fields.virtual_machine,
        devices,
        box_members,
    })
}

/// The parts as the tuple's row holds them.
fn parts_json(parts: &[Part]) -> anyhow::Result<serde_json::Value> {
    Ok(serde_json::to_value(parts)?)
}

fn parts_of(value: serde_json::Value) -> anyhow::Result<Vec<Part>> {
    Ok(serde_json::from_value(value)?)
}

impl Store {
    /// **Each member of the setup's tuple, read or not**, for the confirm
    /// page.
    pub async fn members(
        &self,
        setup: &crate::store::setup::Setup,
        boxes: &dyn BoxReports,
    ) -> anyhow::Result<Members> {
        let mut conn = self.pool.acquire().await?;
        let reports = boxes.reports(&mut conn, &setup.setup_id).await?;
        let fields = Fields {
            virtual_machine: setup.virtual_machine,
            context_length: setup.context_length,
            turn_context: setup.turn_context.clone(),
            devices: setup.devices.clone(),
        };
        members_on(
            &mut conn,
            &setup.setup_id,
            &fields,
            reports.cards_or_why(),
            reports.members(),
        )
        .await
    }

    /// **Confirm** (Spec 6.2), over the open setup read at `version`, in one
    /// transaction under the identity exclusion: the setup moved to
    /// `confirmed`, every member read again inside it, the box's reports
    /// among them, read through `boxes` once the update holds the setup's
    /// row, and the tuple written with the identity `tuple_id`. Stale where
    /// the setup is not what the page read, and refused, writing nothing,
    /// where a member is not read. **Written once the transfer's end is
    /// landed**, it re-checks the admin's live grant and that they are
    /// enabled, and not their session (Spec 6.2, this document's election of
    /// 2026-11-29): the post that asked the transfer checked the session.
    /// **The same transaction grants the confirming person `operator` on
    /// the paired agent** where they hold no such grant (Spec 6.2).
    pub async fn confirm(
        &self,
        admin: &str,
        first: &str,
        setup_id: &str,
        version: i64,
        tuple_id: &str,
        boxes: &dyn BoxReports,
    ) -> anyhow::Result<Result<(), Refusal>> {
        let mut tx = self.identity_transaction().await?;
        if let Err(refusal) = grant_authorized(&mut tx, admin).await? {
            return Ok(Err(refusal));
        }
        let Some(row) = sqlx::query(
            "UPDATE agent_setup SET state = 'confirmed', version = version + 1 \
             WHERE setup_id = $1 AND version = $2 AND state = 'open' \
             RETURNING virtual_machine, context_length, turn_context, devices, agent_id",
        )
        .bind(setup_id)
        .bind(version)
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Ok(Err(Refusal::Stale));
        };
        let fields = Fields {
            virtual_machine: row.get("virtual_machine"),
            context_length: row.get("context_length"),
            turn_context: row.get("turn_context"),
            devices: row.get("devices"),
        };
        let reports = boxes.reports(&mut tx, setup_id).await?;
        let members = members_on(
            &mut tx,
            setup_id,
            &fields,
            reports.cards_or_why(),
            reports.members(),
        )
        .await?;
        let tuple = match members.tuple() {
            Ok(tuple) => tuple,
            Err(unread) => return Ok(Err(Refusal::Unconfirmable(unread.join(", ")))),
        };
        // The adapter's six members, or none of them (migration `0032`).
        let adapter = tuple.adapter.as_ref();
        sqlx::query(
            "INSERT INTO deployment_tuple (tuple_id, setup_id, confirmed_by, \
             decoder_pull, decoder_repository, decoder_commit, decoder_choice, decoder_parts, \
             adapter_pull, adapter_repository, adapter_commit, adapter_choice, adapter_parts, \
             adapter_scale, base_blake3, context_length, max_tokens_per_turn, turn_context, \
             virtual_machine, devices, box_members, decoder_file_type) VALUES ($1, $2, $3, $4, \
             $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22)",
        )
        .bind(tuple_id)
        .bind(setup_id)
        .bind(admin)
        .bind(&tuple.decoder.pull_id)
        .bind(&tuple.decoder.repository)
        .bind(&tuple.decoder.commit)
        .bind(&tuple.decoder.choice)
        .bind(parts_json(&tuple.decoder.parts)?)
        .bind(adapter.map(|a| &a.model.pull_id))
        .bind(adapter.map(|a| &a.model.repository))
        .bind(adapter.map(|a| &a.model.commit))
        .bind(adapter.map(|a| &a.model.choice))
        .bind(adapter.map(|a| parts_json(&a.model.parts)).transpose()?)
        .bind(adapter.map(|a| a.scale))
        .bind(&tuple.base_blake3)
        .bind(tuple.context_length)
        .bind(tuple.max_tokens_per_turn)
        .bind(&tuple.turn_context)
        .bind(tuple.virtual_machine)
        .bind(&tuple.devices)
        .bind(serde_json::to_value(&tuple.box_members)?)
        .bind(tuple.file_type.map(FileType::word))
        .execute(&mut *tx)
        .await?;
        // **The confirming person holds `operator` on the paired agent**
        // (Spec 6.2), from this commit: the setup pages are the server-wide
        // admin's, and the agent's pages answer a grant on the agent alone,
        // so without it the person who confirmed the agent could not open
        // it. Written here, in the tuple's transaction under the identity
        // exclusion, so a refused tuple grants nothing and a grant held is
        // read where no other write can land beside it.
        let agent: Option<String> = row.get("agent_id");
        if let Some(agent) = agent.as_deref() {
            operator_on_confirm(&mut tx, admin, agent).await?;
        }
        commit_with_outcome(tx, "setup confirm", self, first).await?;
        Ok(Ok(()))
    }

    /// **Who confirmed the agent's parts, and when** (#704): of its latest
    /// confirmed setup, or none where the agent has none.
    pub async fn parts_confirmed(
        &self,
        agent: &AgentId,
    ) -> anyhow::Result<Option<(String, DateTime<Utc>)>> {
        Ok(sqlx::query_as(
            "SELECT p.name, t.confirmed_at FROM agent_setup s \
             JOIN deployment_tuple t ON t.setup_id = s.setup_id \
             JOIN person p ON p.person_id = t.confirmed_by \
             WHERE s.agent_id = $1 ORDER BY t.confirmed_at DESC, t.tuple_id DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?)
    }

    /// **The setup's confirmed tuple**, read from its row, or none before
    /// Confirm.
    pub async fn deployment_tuple(&self, setup_id: &str) -> anyhow::Result<Option<Confirmed>> {
        let mut conn = self.pool.acquire().await?;
        Self::deployment_tuple_on(&mut conn, setup_id).await
    }

    /// The same read on a connection the caller holds, so it can share a
    /// transaction's snapshot.
    pub(crate) async fn deployment_tuple_on(
        conn: &mut sqlx::PgConnection,
        setup_id: &str,
    ) -> anyhow::Result<Option<Confirmed>> {
        let Some(r) = sqlx::query(
            "SELECT t.*, p.name AS confirmed_by_name FROM deployment_tuple t \
             JOIN person p ON p.person_id = t.confirmed_by WHERE t.setup_id = $1",
        )
        .bind(setup_id)
        .fetch_optional(&mut *conn)
        .await?
        else {
            return Ok(None);
        };
        let model = |prefix: &str| -> anyhow::Result<Model> {
            Ok(Model {
                repository: r.try_get(format!("{prefix}_repository").as_str())?,
                commit: r.try_get(format!("{prefix}_commit").as_str())?,
                choice: r.try_get(format!("{prefix}_choice").as_str())?,
                pull_id: r.try_get(format!("{prefix}_pull").as_str())?,
                parts: parts_of(r.try_get(format!("{prefix}_parts").as_str())?)?,
            })
        };
        // The adapter's members stand together or not at all (`0032`).
        let adapter = match r.try_get::<Option<String>, _>("adapter_pull")? {
            None => None,
            Some(_) => Some(Adapter {
                model: model("adapter")?,
                scale: r.try_get("adapter_scale")?,
            }),
        };
        Ok(Some(Confirmed {
            tuple_id: r.get("tuple_id"),
            confirmed_by: r.get("confirmed_by_name"),
            confirmed_at: r.get("confirmed_at"),
            tuple: Tuple {
                decoder: model("decoder")?,
                adapter,
                base_blake3: r.get("base_blake3"),
                file_type: match r.try_get::<Option<String>, _>("decoder_file_type")? {
                    None => None,
                    Some(word) => Some(FileType::parse(&word).ok_or_else(|| {
                        anyhow::anyhow!("the tuple's file type {word:?} is not of the list")
                    })?),
                },
                context_length: r.get("context_length"),
                max_tokens_per_turn: r.get("max_tokens_per_turn"),
                turn_context: r.get("turn_context"),
                virtual_machine: r.get("virtual_machine"),
                devices: r.get("devices"),
                box_members: serde_json::from_value(r.get("box_members"))?,
            },
        }))
    }

    /// **The members the box is laid from** (Spec 6.2), read from the
    /// confirmed tuple alone, so none stands before Confirm.
    pub async fn laying(&self, setup_id: &str) -> anyhow::Result<Option<Laying>> {
        let Some(confirmed) = self.deployment_tuple(setup_id).await? else {
            return Ok(None);
        };
        Laying::of(&confirmed).map(Some)
    }
}

/// The role Confirm grants the confirming person on the paired agent.
pub const CONFIRM_GRANTS: &str = "operator";

/// **`operator` on the agent for the person whose Confirm writes the
/// tuple** (Spec 6.2), inside the tuple's transaction: where they hold a
/// live grant of it on the agent already, nothing is written; otherwise
/// the grant, authored by them, between its own first record and its `ok`
/// outcome, as every grant is audited (`grant add`, the grant its target,
/// the person by the session that asked the Confirm), all three committing
/// with the tuple or not at all. The grant's identity, where one was
/// written.
async fn operator_on_confirm(
    tx: &mut Transaction<'_, Postgres>,
    person: &str,
    agent: &str,
) -> anyhow::Result<Option<String>> {
    let held: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM role_grant WHERE person_id = $1 AND role = $2 \
         AND agent_id = $3 AND revoked_at IS NULL)",
    )
    .bind(person)
    .bind(CONFIRM_GRANTS)
    .bind(agent)
    .fetch_one(&mut **tx)
    .await?;
    if held {
        return Ok(None);
    }
    let grant: String = sqlx::query_scalar("SELECT weaver_key('gr')")
        .fetch_one(&mut **tx)
        .await?;
    let first = Store::audit_first_in(
        tx,
        Principal::Person {
            person_id: person,
            method: PersonMethod::Session,
        },
        Target::Grant(&grant),
        "grant add",
    )
    .await?;
    identity::insert_grant(
        tx,
        &grant,
        person,
        CONFIRM_GRANTS,
        Some(agent),
        Some(person),
    )
    .await?;
    Store::audit_outcome_in(tx, &first).await?;
    Ok(Some(grant))
}

impl Laying {
    /// **The members a confirmed tuple lays the box from** (Spec 6.2), one
    /// rule for the pages and for `setup describe`.
    pub fn of(confirmed: &Confirmed) -> anyhow::Result<Laying> {
        let t = &confirmed.tuple;
        let unparted = || {
            anyhow::anyhow!(
                "the tuple {} names a model without a part",
                confirmed.tuple_id
            )
        };
        let decoder = t.decoder.parts.first().ok_or_else(unparted)?;
        // **The adapter only where the tuple holds one**, with the base's
        // identity it binds to: a laying with none is a base-only load.
        let adapter = match &t.adapter {
            None => None,
            Some(adapter) => {
                let part = adapter.model.parts.first().ok_or_else(unparted)?;
                Some(LayingAdapter {
                    artifact: part.path.clone(),
                    sha256: part.sha256.clone(),
                    scale: adapter.scale,
                    base_blake3: t.base_blake3.clone(),
                })
            }
        };
        Ok(Laying {
            decoder_artifact: decoder.path.clone(),
            decoder_sha256: t.decoder.parts.iter().map(|p| p.sha256.clone()).collect(),
            file_type: t.file_type,
            adapter,
            devices: t.devices.clone(),
            context_length: t.context_length,
            turn_context: t.turn_context.clone(),
        })
    }
}

#[cfg(test)]
mod file_type_tests {
    use super::FileType;
    use crate::link::frames::Digests;

    /// **The closed list is #750's three, by llama.cpp's numbers and by
    /// their words** (Spec 6.2; WeaverAgent #750, `weaver-types-Spec`'s
    /// `FileType`): `bf16` is 32, `f16` 1 and `q8_0` 7; every other number
    /// is no member, Q4_K_M's 15 and F32's 0 among them; each word reads
    /// back to its member and serializes as itself.
    ///
    /// Perturbation (measured 2026-12-10): map `q8_0` to 8, and its row is
    /// red.
    #[test]
    fn the_closed_list_is_three_by_number_and_word() {
        for (t, n, word) in [
            (FileType::Bf16, 32, "bf16"),
            (FileType::F16, 1, "f16"),
            (FileType::Q8_0, 7, "q8_0"),
        ] {
            assert_eq!(t.llama(), n);
            assert_eq!(FileType::of_llama(n), Some(t));
            assert_eq!(t.word(), word);
            assert_eq!(FileType::parse(word), Some(t));
            assert_eq!(serde_json::to_value(t).unwrap(), serde_json::json!(word));
        }
        for other in [0, 2, 8, 15, 18, 31, 33] {
            assert_eq!(FileType::of_llama(other), None, "{other}");
        }
        assert_eq!(FileType::parse("BF16"), None);
    }

    /// **One part's digest is a string and a split's a list** (Spec 8.3;
    /// WeaverAgent #750, `BaseDigest`), in split order, and each reads back.
    ///
    /// Perturbation (measured 2026-12-10): send a list always, and the one
    /// part's row is red.
    #[test]
    fn one_parts_digest_is_a_string_and_a_splits_a_list() {
        let one = Digests::of(vec!["a".repeat(64)]);
        assert_eq!(
            serde_json::to_value(&one).unwrap(),
            serde_json::json!("a".repeat(64))
        );
        let split = Digests::of(vec!["a".repeat(64), "b".repeat(64)]);
        assert_eq!(
            serde_json::to_value(&split).unwrap(),
            serde_json::json!(["a".repeat(64), "b".repeat(64)])
        );
        for d in [one, split] {
            let back: Digests = serde_json::from_value(serde_json::to_value(&d).unwrap()).unwrap();
            assert_eq!(back, d);
        }
    }
}
