//! conforms: web-the-workbenchs-state-step-stages-and-then-lays-one-schema
//!
//! **State lays the schema** (Spec 6.6): a list of the schemas offered,
//! [`CHOICES`], and one press that stages the one picked where it is not
//! the one staged and then lays it, by the shared schema steps and the Move
//! pane's (Spec 6.4, 7.9), each with its own record. A staging refused asks
//! no lay.

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use super::Go;
use crate::store::schema::{StageWrote, TEMPLATE_1_V2_VERSION};
use crate::store::state::WRITE_LINE;
use crate::store::{AgentId, Store};
use crate::surfaces::ask::Came;
use crate::surfaces::prepare_move::{self, LayRefused, lay_asked};
use crate::surfaces::schema_edit::{GONE, stage_asked, stage_said};
use crate::template_library::{TEMPLATES, of_schema};

/// **One schema the State step offers.** A second enters the list by one
/// entry of [`CHOICES`].
pub(super) struct Choice {
    /// The saved version laid: one Weaver Web's own migration made, so a
    /// person's save of the same template never changes what the name lays.
    pub(super) version_id: &'static str,
    pub(super) name: &'static str,
    pub(super) said: &'static str,
}

/// **The schemas offered**, the first chosen already: each template's, which
/// the later steps are filled in from, then the basic one.
pub(super) const CHOICES: [Choice; 2] = [
    Choice {
        version_id: TEMPLATES[0].version_id,
        name: TEMPLATES[0].name,
        said: TEMPLATES[0].said,
    },
    Choice {
        version_id: TEMPLATE_1_V2_VERSION,
        name: "Basic",
        said: "One table of notes the agent keeps, each under its own name, and the table every schema holds.",
    },
];

/// The name the list gives a saved version, where it offers it.
pub(super) fn choice_name(version_id: &str) -> Option<&'static str> {
    CHOICES
        .iter()
        .find(|c| c.version_id == version_id)
        .map(|c| c.name)
}

/// The step's button.
pub(super) const LAY: &str = "Lay this schema";

/// **The State step as it draws.**
pub(super) struct StateStage {
    pub(super) offers: Vec<Offered>,
    /// The version staged as the page read it, empty where none is.
    pub(super) staged: String,
    /// Why some of `offers` are held, where the button is not.
    pub(super) held: Option<&'static str>,
}

pub(super) struct Offered {
    /// `<version>@<sha256>`, what the press names.
    pub(super) value: String,
    pub(super) name: &'static str,
    pub(super) said: &'static str,
    pub(super) digest: String,
    pub(super) chosen: bool,
    /// Whether the person may not pick it: it is not the one staged, and
    /// their roles carry no staging.
    pub(super) held: bool,
    /// Where the agent's context is under the one a template is made for.
    pub(super) short: Option<String>,
}

/// The name of a laid version: its entry's in [`CHOICES`], else the
/// template's and its number.
pub(super) async fn laid_name(store: &Store, agent: &AgentId) -> anyhow::Result<Option<String>> {
    let Some(laid) = store.schema_laid(agent).await? else {
        return Ok(None);
    };
    if let Some(name) = choice_name(&laid.version_id) {
        return Ok(Some(name.to_owned()));
    }
    let Some(version) = store.schema_version(&laid.version_id).await? else {
        return Ok(Some(laid.version_id));
    };
    let named = store
        .schema_templates()
        .await?
        .into_iter()
        .find(|t| t.schema_id == version.schema_id)
        .map_or_else(|| laid.version_id.clone(), |t| t.name);
    Ok(Some(format!("{named} v{}", version.version)))
}

/// **The step read**: what is offered, and the button, held with its reason
/// where the lay could not be asked now. Presentation alone: the ask checks
/// everything again.
pub(super) async fn stage(
    store: &Store,
    reading: Option<&crate::surfaces::reading::Seams>,
    person: &str,
    agent: &AgentId,
    context: Option<i64>,
) -> anyhow::Result<(StateStage, Go)> {
    let staged = store
        .staged_schema(agent)
        .await?
        .map(|s| s.version.version_id)
        .unwrap_or_default();
    let granted = store.verbs_on(person, agent).await?;
    // **A schema not staged yet is staged first**, which takes a grant of its
    // own. A person without it may lay the one that stands staged.
    let stages = granted.contains(WRITE_LINE);
    let stands = CHOICES.iter().any(|c| c.version_id == staged);
    let mut offers = Vec::new();
    for (i, choice) in CHOICES.iter().enumerate() {
        let Some(version) = store.schema_version(choice.version_id).await? else {
            continue;
        };
        let digest = crate::link::admin_service::sha256_hex(version.text.as_bytes());
        offers.push(Offered {
            value: format!("{}@{digest}", choice.version_id),
            name: choice.name,
            said: choice.said,
            digest,
            chosen: match stages || !stands {
                true => i == 0,
                false => choice.version_id == staged,
            },
            held: !stages && stands && choice.version_id != staged,
            short: of_schema(choice.version_id)
                .zip(context)
                .filter(|(t, context)| *context < t.context)
                .map(|(t, context)| {
                    format!(
                        "It is made for a context of {} tokens, and this agent has {context}. It will hold less of a long talk at once.",
                        t.context
                    )
                }),
        });
    }
    let held = match (reading, store.agent(agent).await?) {
        (None, _) => Some("This build of Weaver Web asks agents nothing."),
        (_, None) => Some(prepare_move::why::NOT_READ),
        (Some(seams), Some(row)) => prepare_move::carried(
            "lay-schema",
            &granted,
            seams.asker.takes_moves(agent),
            &crate::surfaces::reading::live_ceiling(&row),
            row.load_state.as_deref(),
            row.in_transition_at.is_some(),
        )
        .or((!stages && !stands).then_some(NO_STAGING)),
    };
    let go = match held {
        Some(why) => Go::Held {
            words: LAY,
            why: why.to_owned(),
        },
        None => Go::Submit(LAY),
    };
    // Said only where that one can be laid: a held button says its own.
    let held = (!stages && stands && matches!(go, Go::Submit(_))).then_some(STAGED_ALONE);
    Ok((
        StateStage {
            offers,
            staged,
            held,
        },
        go,
    ))
}

/// Why the button is held where the lay is carried and the staging is not.
const NO_STAGING: &str = "Your roles on this agent do not carry seed, which staging a schema takes. Another admin can add it on the Grants page.";

/// Why the others are held where the one staged can be laid.
const STAGED_ALONE: &str = "Your roles on this agent do not carry seed, which staging another schema takes. You can lay the one that is staged. Another admin can add seed on the Grants page.";

/// The answer to a post that is not the step's form.
const NOT_THE_FORM: &str = "Pick a schema from the list first.";

/// **The press**: the schema picked staged where it is not the one staged,
/// then laid. The answer is `None` where the schema stands laid, else the
/// refusal at its status.
pub(super) async fn lay(
    store: &Store,
    seams: &crate::surfaces::reading::Seams,
    headers: &HeaderMap,
    agent: &AgentId,
    fields: &[(String, String)],
) -> Option<Response> {
    let one = |name: &str| {
        let mut all = fields.iter().filter(|(n, _)| n == name).map(|(_, v)| v);
        all.next().filter(|_| all.next().is_none())
    };
    let picked = one("schema").and_then(|v| v.split_once('@'));
    let (Some((version, digest)), Some(staged)) = (picked, one("staged")) else {
        return Some((StatusCode::BAD_REQUEST, NOT_THE_FORM).into_response());
    };
    if !CHOICES.iter().any(|c| c.version_id == version)
        || !crate::link::admin_service::is_sha256(digest)
    {
        return Some((StatusCode::BAD_REQUEST, NOT_THE_FORM).into_response());
    }
    // The one staged now is read again: a page a refused lay left as it was
    // still names the one before, and nothing is staged twice.
    let now = match store.staged_schema(agent).await {
        Ok(now) => now.map(|s| s.version.version_id),
        Err(e) => return Some(crate::surfaces::reading::fault(e)),
    };
    if now.as_deref() != Some(version) {
        let read = Some(staged.as_str()).filter(|s| !s.is_empty());
        let wrote = match stage_asked(store, seams, headers, agent, version, read).await {
            Ok(Ok(wrote)) => wrote,
            Ok(Err(said)) => return Some((StatusCode::CONFLICT, said).into_response()),
            Err(answer) => return Some(answer),
        };
        match wrote {
            // Staged by this press, or by another window's since.
            StageWrote::Done(_) | StageWrote::Unchanged => {}
            StageWrote::Stale(Some(now)) if now == version => {}
            StageWrote::AuthorityGone => {
                return Some((StatusCode::FORBIDDEN, GONE).into_response());
            }
            other => {
                return Some(match stage_said(store, agent, &other).await {
                    Some((status, said)) => (status, said).into_response(),
                    None => (StatusCode::NOT_FOUND, NOT_THE_FORM).into_response(),
                });
            }
        }
    }
    let body = format!("staged={version}&digest={digest}");
    match lay_asked(store, seams, headers, agent.as_str(), body.as_bytes()).await {
        // Laid, and the step would open again with no word why: the answer
        // could not be kept, which these words say, with what to do.
        Ok(answered) if answered.said.contains(prepare_move::LAY_UNKEPT) => {
            Some((StatusCode::INTERNAL_SERVER_ERROR, answered.said).into_response())
        }
        Ok(answered) if answered.came == Came::Landed => None,
        Ok(answered) => {
            let status = if answered.status.is_client_error() || answered.status.is_server_error() {
                answered.status
            } else if answered.came == Came::Unanswered {
                StatusCode::GATEWAY_TIMEOUT
            } else {
                StatusCode::CONFLICT
            };
            Some((status, answered.said).into_response())
        }
        Err(LayRefused::Answer(answer)) => Some(answer),
        Err(LayRefused::Said(status, why)) => Some((status, why).into_response()),
    }
}
