//! conforms: web-check-the-model-waits-on-a-laid-or-admitted-report-naming-the-confirmed-tuple
//! conforms: web-the-deployment-tuple-refuses-any-update-or-delete-and-a-setup-is-confirmed-once
//! conforms: web-the-members-the-box-is-laid-from-are-the-confirmed-tuples-and-none-stand-before-confirm
//! conforms: web-an-admin-write-runs-from-its-first-record-to-its-outcome-in-a-task-the-request-cannot-cancel
//! conforms: web-a-setup-with-no-adapters-pick-confirms-a-tuple-with-none
//! conforms: web-a-base-outside-the-closed-list-is-refused-at-confirm-naming-its-file-type-and-the-list
//! conforms: web-a-tuple-confirmed-before-the-precision-was-declared-stays-as-it-is-its-laying-carrying-no-file-type-and-its-page-saying-so-and-every-tuple-written-from-migration-0065-names-one-of-the-list
//!
//! **The confirm page and Confirm** (Spec 6.2), a child of the setup pages'
//! module. `GET /setup/{setup}/confirm` draws every member of the
//! deployment tuple with its source, read or held, each held one saying
//! what it waits on, and Confirm, which stands only where every member is
//! read. Where no adapter is picked, the adapter's place reads that the
//! agent loads its base alone, and no scale is drawn. Once the setup is
//! confirmed the page draws the tuple from its row
//! alone and offers the build page.
//!
//! **Confirm** (`POST /setup/{setup}/confirm`) takes the admin writes'
//! order (Spec 2.13):
//!
//! 1. The form is parsed to its shape, the setup's version alone.
//! 2. The tuple's identity is minted.
//! 3. The admin gate writes its one refusal record.
//! 4. The setup must stand, open, and every member must be read. A member
//!    unread is refused, naming it and recording nothing. **The agent's
//!    admin connection must take the transfer** (Spec 6.2, step 2): not
//!    live, or taking none, is refused saying so, recording nothing, as is
//!    a post while the setup's transfer runs.
//! 5. In a task the request cannot cut: the first record, the transfer's
//!    row begun `running` (one per setup, step 5), the plan described for
//!    the agent's admin credential, and the transfer asked. The page answers
//!    at once and lands on Confirm, whose pane re-fetches the transfer's
//!    progress.
//! 6. **The tuple is written only once the transfer's end is landed `done`**
//!    (step 4), every file on the models disk and matching: the audited
//!    write reads every member again inside its transaction, under the
//!    version the post named, re-checking the poster's live admin grant and
//!    that they are enabled but not their session (the election of
//!    2026-11-29), and writes the tuple from what it read, granting the
//!    poster `operator` on the paired agent in the same transaction where
//!    they hold none. Any other end writes the first record's
//!    `failed` outcome, and the setup stays open.
//!
//! Once confirmed, the pane's fragment leads to the agent's Loop page.

use askama::Template;
use axum::Router;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;

use super::refusal::{Here, on_the_page};
use super::{
    Frame, MALFORMED_SETUP, Page, Seams, declaration_read, declaration_state, frame, landed, when,
};
use crate::box_report::{BoxMembers, BoxReports, gib};
use crate::link::listener::{TransferAskError, TransferOffer, VerbError};
use crate::link::transfers::{TransferAsk, TransferEnd};
use crate::store::Store;
use crate::store::admin::Refusal;
use crate::store::admin::no_transfer_words;
use crate::store::audit::Target;
use crate::store::identity::is_setup_id;
use crate::store::key::AgentId;
use crate::store::tuple::{Members, Model};
use crate::surfaces::admin::{NOT_AN_ADMIN, fault, first_of, refused, settled, step_four, writer};
use crate::surfaces::gate::Session;

/// Confirm's action, as its audit records name it.
const ACTION: &str = "setup confirm";

pub(super) fn routes(seams: &Seams) -> Router<Store> {
    let page_seams = seams.clone();
    let confirm_seams = seams.clone();
    let transfer_seams = seams.clone();
    let check_seams = seams.clone();
    let check_fragment_seams = seams.clone();
    Router::new()
        .route(
            "/setup/{setup}/confirm/check",
            get(
                move |State(store): State<Store>, headers: HeaderMap, Path(setup): Path<String>| {
                    let seams = check_fragment_seams.clone();
                    async move { check_fragment(store, &seams, headers, &setup).await }
                },
            )
            .post(
                move |State(store): State<Store>, headers: HeaderMap, Path(setup): Path<String>| {
                    let seams = check_seams.clone();
                    async move {
                        let answer = check(store.clone(), &seams, headers.clone(), &setup).await;
                        let here = Here::Setup(Page::Confirm);
                        on_the_page(store, &seams, headers, &setup, here, answer).await
                    }
                },
            ),
        )
        .route(
            "/setup/{setup}/confirm/transfer",
            get(
                move |State(store): State<Store>, headers: HeaderMap, Path(setup): Path<String>| {
                    let seams = transfer_seams.clone();
                    async move { transfer_fragment(store, &seams, headers, &setup).await }
                },
            ),
        )
        .route(
            "/setup/{setup}/confirm",
            get(
                move |State(store): State<Store>, headers: HeaderMap, Path(setup): Path<String>| {
                    let seams = page_seams.clone();
                    async move { page(store, &seams, headers, &setup).await }
                },
            )
            .post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(setup): Path<String>,
                      fields: Result<Form<Vec<(String, String)>>, FormRejection>| {
                    let seams = confirm_seams.clone();
                    async move {
                        let answer = match fields {
                            Ok(Form(fields)) => {
                                confirm(store.clone(), &seams, headers.clone(), &setup, fields)
                                    .await
                            }
                            Err(rejected) => rejected.into_response(),
                        };
                        let here = Here::Setup(Page::Confirm);
                        on_the_page(store, &seams, headers, &setup, here, answer).await
                    }
                },
            ),
        )
}

// ---- the page ----

/// **A member's pane**: its title, its source, its rows where it is read,
/// and where it is not, why and what it waits on.
struct MemberView {
    title: &'static str,
    source: &'static str,
    rows: Vec<(String, String)>,
    why: Option<String>,
    waits: &'static str,
    /// Where the member is changed, where the page offers it: the machine's
    /// kind, on the Pair page, while the setup is open.
    change: Option<String>,
}

/// The title of the machine's kind's member, which the Pair page's
/// checkbox writes.
const MACHINE_KIND: &str = "Virtual machine or host";

fn member<T>(
    title: &'static str,
    source: &'static str,
    waits: &'static str,
    read: &Result<T, String>,
    rows: impl FnOnce(&T) -> Vec<(String, String)>,
) -> MemberView {
    match read {
        Ok(value) => MemberView {
            title,
            source,
            rows: rows(value),
            why: None,
            waits,
            change: None,
        },
        Err(why) => MemberView {
            title,
            source,
            rows: Vec::new(),
            why: Some(why.clone()),
            waits,
            change: None,
        },
    }
}

/// **One hash per part** (the operator's design of 2026-11-29, grammar
/// item 5): a part kept in Git LFS is named in the cache by its SHA-256, so
/// the hash is shown once, its label saying it is the blob's name too; a
/// part whose blob is named otherwise, by Git's blob identity, shows both.
fn model_rows(model: &Model) -> Vec<(String, String)> {
    let mut rows = vec![
        ("Repository".to_owned(), model.repository.clone()),
        ("Commit".to_owned(), model.commit.clone()),
        ("Pull".to_owned(), model.pull_id.clone()),
    ];
    for (at, part) in model.parts.iter().enumerate() {
        let n = at + 1;
        rows.push((
            format!("Part {n}, under the models mount"),
            part.path.clone(),
        ));
        if part.blob == part.sha256 {
            rows.push((
                format!("Part {n}, SHA-256, which is also its blob's name"),
                part.sha256.clone(),
            ));
        } else {
            rows.push((format!("Part {n}, blob"), part.blob.clone()));
            rows.push((format!("Part {n}, SHA-256"), part.sha256.clone()));
        }
        rows.push((format!("Part {n}, bytes"), part.bytes.to_string()));
    }
    rows
}

/// The box's machine as the tuple keeps it (Spec 6.2): the report read, the
/// appliance's version (the survey's `image` members), the driver and CUDA
/// runtime, each card, the guest CPU and the machine.
fn machine_rows(b: &BoxMembers) -> Vec<(String, String)> {
    let mut rows = vec![
        (
            "Report".to_owned(),
            format!(
                "the {} stage's, taken {}",
                b.report.stage,
                b.report.taken.format("%Y-%m-%dT%H:%M:%SZ")
            ),
        ),
        (
            "The appliance's version".to_owned(),
            b.image.version.clone(),
        ),
        (
            "The appliance's manifest SHA-256".to_owned(),
            b.image.manifest_sha256.clone(),
        ),
        ("Driver".to_owned(), b.driver_version.clone()),
        ("CUDA runtime".to_owned(), b.cuda_runtime_version.clone()),
    ];
    for card in &b.cards {
        rows.push((
            format!("Card {}", card.ordinal),
            format!(
                "{}, {}, {}",
                card.model,
                card.pci_address,
                gib(card.memory_bytes)
            ),
        ));
    }
    rows.extend([
        (
            "Guest CPU".to_owned(),
            format!("{}, {}", b.cpu.vendor, b.cpu.model_name),
        ),
        (
            "CPU family, model and stepping".to_owned(),
            format!("{}, {}, {}", b.cpu.family, b.cpu.model, b.cpu.stepping),
        ),
        ("Logical CPUs".to_owned(), b.cpu.logical_cpus.to_string()),
        (
            "CPU flags".to_owned(),
            format!("{}: {}", b.cpu.flags.len(), b.cpu.flags.join(" ")),
        ),
        (
            "Virtualization".to_owned(),
            b.machine.virtualization.clone(),
        ),
        (
            "Machine".to_owned(),
            format!(
                "{}, {}, {}",
                b.machine.vendor, b.machine.product, b.machine.version
            ),
        ),
        ("Memory".to_owned(), gib(b.machine.memory_total_bytes)),
        (
            "Kernel release".to_owned(),
            b.machine.kernel_release.clone(),
        ),
    ]);
    rows
}

/// **Where no adapter is picked**, the adapter's place on the page (Spec
/// 6.2).
const NO_ADAPTER: &str = "none picked: the agent loads its base alone";

/// **The adapter's members as panes**: where none is picked, one pane saying
/// so and no scale's, and where one is, its model and its scale, each read
/// or held (Spec 6.2).
fn adapter_view(m: &Members) -> Vec<MemberView> {
    if matches!((&m.adapter, &m.adapter_scale), (Ok(None), Ok(None))) {
        return vec![MemberView {
            title: "The adapter",
            source: "the setup's picks",
            rows: vec![("Adapter".to_owned(), NO_ADAPTER.to_owned())],
            why: None,
            waits: "an adapter's pick on the Adapter page, where one is wanted",
            change: None,
        }];
    }
    let none_picked = || "no adapter is picked".to_owned();
    let model = m
        .adapter
        .clone()
        .and_then(|adapter| adapter.ok_or_else(none_picked));
    let scale = m
        .adapter_scale
        .clone()
        .and_then(|scale| scale.ok_or_else(none_picked));
    vec![
        member(
            "The adapter",
            "the pull's record, verified",
            "the adapter's pull, verified",
            &model,
            model_rows,
        ),
        member(
            "The adapter's scale",
            "the setup, the adapter's pick",
            "the adapter's pick on the Adapter page",
            &scale,
            |s| vec![("Scale".to_owned(), s.to_string())],
        ),
    ]
}

/// The base's file type's pane's title.
const FILE_TYPE: &str = "The base's file type";

/// **What a tuple confirmed before the precision was declared says** in
/// the file type's place (Spec 6.2; the operator's ruling of 2026-12-10,
/// Q4): it holds none and never will, since a tuple never changes.
pub(crate) const EARLIER: &str = "none: this tuple was confirmed before the precision was declared, so the agent's declaration names no file type; a new setup confirms the agent with its precision";

/// **Every member of the tuple as a pane**, in the Spec's order.
fn members_view(m: &Members) -> Vec<MemberView> {
    let one = |label: &str, value: String| vec![(label.to_owned(), value)];
    let box_waits = "the box's members, from the report";
    let mut views = vec![member(
        "The decoder",
        "the pull's record, verified",
        "the decoder's pull, verified",
        &m.decoder,
        model_rows,
    )];
    views.extend(adapter_view(m));
    views.extend([
        member(
            "The base's identity",
            "the console's hash of the cached parts",
            "the console's hash of the decoder's cached parts",
            &m.base_blake3,
            |b| one("BLAKE3", b.clone()),
        ),
        member(
            FILE_TYPE,
            "the verified pull's own header",
            "the console's read of the decoder's cached header",
            &m.file_type,
            |t| {
                vec![
                    ("File type".to_owned(), t.word().to_owned()),
                    (
                        "llama.cpp's file type".to_owned(),
                        format!("{} ({})", t.llama(), crate::gguf::precision(t.llama())),
                    ),
                ]
            },
        ),
        member(
            "The context length",
            "the setup, bounded by the header",
            "a context length kept on the placement page",
            &m.context_length,
            |n| {
                vec![
                    ("Context length".to_owned(), n.to_string()),
                    (
                        "At least the box's max-tokens-per-turn".to_owned(),
                        m.max_tokens_per_turn.to_string(),
                    ),
                ]
            },
        ),
        member(
            "The turn context",
            "the setup",
            "a turn context kept on the placement page",
            &m.turn_context,
            |t| one("Turn context", t.clone()),
        ),
        member(
            MACHINE_KIND,
            "the setup's checkbox",
            "",
            &Ok::<_, String>(m.virtual_machine),
            |vm| {
                one(
                    "The box",
                    if *vm { "a virtual machine" } else { "a host" }.to_owned(),
                )
            },
        ),
        member(
            "The box's machine",
            "the box's report",
            box_waits,
            &m.box_members,
            machine_rows,
        ),
        member(
            "The drives",
            "the box's report",
            box_waits,
            &m.box_members,
            |b| {
                b.drives
                    .iter()
                    .map(|d| {
                        (
                            format!("The {} drive", d.role),
                            format!(
                                "{}, {}, {}, project quota {}",
                                d.label,
                                d.filesystem,
                                gib(d.bytes),
                                if d.project_quota { "on" } else { "off" }
                            ),
                        )
                    })
                    .collect()
            },
        ),
        member(
            "The devices",
            "the placement page, from the survey's report",
            "the devices chosen on the placement page, from the survey's report",
            &m.devices,
            |d| {
                one(
                    "Cards by ordinal, the shard order",
                    d.iter()
                        .map(|o| o.to_string())
                        .collect::<Vec<_>>()
                        .join(", "),
                )
            },
        ),
    ]);
    views
}

/// The tuple as confirmed, for the Confirm pane.
struct ConfirmedView {
    tuple_id: String,
    confirmed_by: String,
    confirmed_at: String,
    /// Whether a laid report follows it (migration `0071`).
    laid_follows: bool,
}

#[derive(Template)]
#[template(path = "setup_confirm.html")]
struct ConfirmPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: crate::surfaces::Chrome,
    frame: Frame,
    version: i64,
    members: Vec<MemberView>,
    confirmed: Option<ConfirmedView>,
    /// Why Confirm holds, each member unread, where it does.
    unread: Vec<String>,
    /// The setup's latest transfer, where one was asked.
    transfer: Option<TransferView>,
    /// Whether it runs, which holds Confirm's form back.
    transfer_running: bool,
    /// Whether the agent's admin-con takes the transfer, in words, where
    /// it does not.
    offer: Option<String>,
    /// **Check the model**, once the setup is confirmed (Spec 6.2).
    check: Option<CheckView>,
}

/// **The setup's latest transfer as the pane draws it** (Spec 6.2, step
/// 3): one row per file, a bar while it runs and its result once it ended.
struct TransferView {
    setup_id: String,
    /// Whether the pane re-fetches it.
    polls: bool,
    running: bool,
    state: &'static str,
    hue: &'static str,
    reason: Option<String>,
    /// **Why Confirm wrote no tuple after the transfer's `done`**, drawn
    /// with the way back; the pane stops re-fetching once it stands.
    tuple_refused: Option<String>,
    rows: Vec<TransferRow>,
}

/// One file of a transfer.
struct TransferRow {
    name: String,
    size: String,
    /// Its bar, while the transfer runs.
    progress: Option<super::models::Progress>,
    /// `found`, `pulled` or `failed`, once it ended.
    result: Option<String>,
    hue: &'static str,
    reason: Option<String>,
}

/// **How long a `done` transfer of an open setup is re-fetched**, for the
/// tuple's write that follows it: past this, the pane stops and says to
/// Confirm again.
const TUPLE_WAIT_SECS: i64 = 30;

/// **The setup's latest transfer, drawn** (Spec 6.2, step 3): running, each
/// file's progress as admin-con last sent it; ended, each file's row as the
/// store holds it.
async fn transfer_view(
    store: &Store,
    transfers: &dyn TransferAsk,
    setup: &crate::store::setup::Setup,
) -> anyhow::Result<Option<TransferView>> {
    use crate::link::frames::transfer_result;
    let Some(t) = store.transfer_of(&setup.setup_id).await? else {
        return Ok(None);
    };
    let running = t.state == "running";
    let rows = if running {
        let agent = setup
            .paired
            .as_ref()
            .and_then(|(agent, _)| agent.parse::<AgentId>().ok());
        agent
            .and_then(|agent| transfers.progress(&agent))
            .filter(|(transfer, _)| *transfer == t.transfer_id)
            .map(|(_, files)| files)
            .unwrap_or_default()
            .into_iter()
            .map(|f| TransferRow {
                name: format!("blob {}", &f.blob[..f.blob.len().min(16)]),
                size: crate::surfaces::hugging_face::bytes(f.bytes),
                progress: Some(super::models::Progress::of(f.done, f.bytes)),
                result: None,
                hue: "hold",
                reason: None,
            })
            .collect()
    } else {
        t.files
            .iter()
            .map(|f| TransferRow {
                name: f.path.clone(),
                size: crate::surfaces::hugging_face::bytes(f.bytes),
                progress: None,
                result: Some(f.result.clone()),
                hue: if f.result == transfer_result::FAILED {
                    "fail"
                } else {
                    "ok"
                },
                reason: f.reason.clone(),
            })
            .collect()
    };
    let (state, hue) = match t.state.as_str() {
        "running" => ("running", "hold flight"),
        "done" => ("done", "ok"),
        "failed" => ("failed", "fail"),
        _ => ("ended", "fail"),
    };
    let waits_for_tuple = t.state == "done"
        && setup.state == "open"
        && t.tuple_refused.is_none()
        && t.finished_at
            .is_some_and(|at| chrono::Utc::now() - at < chrono::Duration::seconds(TUPLE_WAIT_SECS));
    Ok(Some(TransferView {
        setup_id: setup.setup_id.clone(),
        polls: running || waits_for_tuple,
        running,
        state,
        hue,
        reason: t.reason,
        tuple_refused: t.tuple_refused,
        rows,
    }))
}

#[derive(Template)]
#[template(path = "setup_confirm_transfer.html")]
struct TransferFragment {
    transfer: Option<TransferView>,
}

/// **The transfer's fragment**, re-fetched every 3 seconds while it runs
/// (Spec 6.2, step 3), read without refreshing the session's last use, as
/// the downloads' fragment is. A confirmed setup leads to its agent's Loop
/// page; an ended transfer answers 286, which stops the re-fetch.
async fn transfer_fragment(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup_id: &str,
) -> Response {
    if !is_setup_id(setup_id) {
        return (StatusCode::BAD_REQUEST, MALFORMED_SETUP).into_response();
    }
    let session =
        match crate::surfaces::gate::session_in_background(&store, &seams.policy, &headers).await {
            Ok(Some(session)) => session,
            Ok(None) => return crate::surfaces::record::NoSession.into_response(),
            Err(e) => return fault(e),
        };
    match store.is_admin(&session.person_id).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::FORBIDDEN, NOT_AN_ADMIN).into_response(),
        Err(e) => return fault(e),
    }
    let setup = match store.setup(setup_id).await {
        Ok(Some(setup)) if setup.paired.is_none() => return refused(&Refusal::SetupUnpaired),
        Ok(Some(setup)) => setup,
        Ok(None) => return refused(&Refusal::NoSuchSetup),
        Err(e) => return fault(e),
    };
    // **A confirmed setup draws Check the model in Confirm's own pane**
    // (Spec 6.2; the operator's ruling of 2026-12-10, Q2), so the page is
    // drawn again where the step stands, and no separate link is clicked to
    // reach it (the operator's second walk of 2026-12-03: "we just didnt go
    // strait to the loop page, I had to click a sperate link"); the check
    // once passed leads straight to the agent's Loop page.
    if setup.state == "confirmed" {
        return (
            StatusCode::OK,
            [("HX-Redirect", format!("/setup/{setup_id}/confirm"))],
        )
            .into_response();
    }
    let transfer = match transfer_view(&store, seams.transfers.as_ref(), &setup).await {
        Ok(transfer) => transfer,
        Err(e) => return fault(e),
    };
    let status = if transfer.as_ref().is_some_and(|t| t.polls) {
        StatusCode::OK
    } else {
        StatusCode::from_u16(super::models::POLL_STOPS).expect("286 is a status")
    };
    match (TransferFragment { transfer }).render() {
        Ok(html) => (status, Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

pub(super) async fn page(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup_id: &str,
) -> Response {
    let (session, setup) = match declaration_read(&store, seams, &headers, setup_id).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let chrome = match crate::surfaces::Chrome::for_setup(&store, &session.person_id, &setup).await
    {
        Ok(chrome) => chrome,
        Err(e) => return fault(e),
    };
    // A confirmed setup is drawn from its tuple's row alone.
    let mut earlier = false;
    let (members, confirmed) = if setup.state == "confirmed" {
        match store.deployment_tuple(setup_id).await {
            Ok(Some(c)) => {
                let t = c.tuple;
                earlier = t.file_type.is_none();
                (
                    Members {
                        decoder: Ok(t.decoder),
                        adapter: Ok(t.adapter.as_ref().map(|a| a.model.clone())),
                        adapter_scale: Ok(t.adapter.as_ref().map(|a| a.scale)),
                        base_blake3: Ok(t.base_blake3),
                        file_type: t.file_type.ok_or_else(|| EARLIER.to_owned()),
                        context_length: Ok(t.context_length),
                        max_tokens_per_turn: t.max_tokens_per_turn,
                        turn_context: Ok(t.turn_context),
                        virtual_machine: t.virtual_machine,
                        devices: Ok(t.devices),
                        box_members: Ok(t.box_members),
                    },
                    Some(ConfirmedView {
                        tuple_id: c.tuple_id,
                        confirmed_by: c.confirmed_by,
                        confirmed_at: when(c.confirmed_at),
                        laid_follows: c.laid_follows,
                    }),
                )
            }
            Ok(None) => {
                return fault(anyhow::anyhow!(
                    "the setup {setup_id} is confirmed and holds no tuple"
                ));
            }
            Err(e) => return fault(e),
        }
    } else {
        match store.members(&setup, seams.boxes.as_ref()).await {
            Ok(members) => (members, None),
            Err(e) => return fault(e),
        }
    };
    // A confirmed setup's tuple stands, so nothing on its page is unread.
    let unread = match (&confirmed, members.clone().tuple()) {
        (Some(_), _) | (None, Ok(_)) => Vec::new(),
        (None, Err(unread)) => unread,
    };
    let mut members_shown = members_view(&members);
    // **A tuple confirmed before the precision was declared says so** in
    // the file type's place (Spec 6.2, rule B): it is no member unread.
    if earlier {
        for m in members_shown.iter_mut().filter(|m| m.title == FILE_TYPE) {
            m.why = None;
            m.source = "the tuple, confirmed before the precision was declared";
            m.rows = vec![("File type".to_owned(), EARLIER.to_owned())];
        }
    }
    // **The machine's kind is changed from here, after pairing** (the
    // Planner's ruling of 2026-11-24 on the review): one step to the Pair
    // page, whose checkbox writes it and whose loopback warnings read it.
    if setup.state == "open" {
        for m in members_shown.iter_mut().filter(|m| m.title == MACHINE_KIND) {
            m.change = Some(format!("/pair/{}", setup.setup_id));
        }
    }
    let (transfer, offer) = if setup.state == "open" {
        let transfer = match transfer_view(&store, seams.transfers.as_ref(), &setup).await {
            Ok(transfer) => transfer,
            Err(e) => return fault(e),
        };
        let agent = setup
            .paired
            .as_ref()
            .and_then(|(agent, _)| agent.parse::<AgentId>().ok());
        let offer = agent.and_then(|agent| match seams.transfers.offer(&agent) {
            TransferOffer::Offered => None,
            TransferOffer::NotConnected => Some(
                "The agent's admin link is down: Confirm copies nothing until admin-con is connected."
                    .to_owned(),
            ),
            TransferOffer::NotOffered(word) => Some(format!(
                "The agent's admin-con takes no transfer: {}. Set its models directory and restart it, then Confirm: the transfer finds a file already copied there by hand with admin-con setup pull at the appliance's console and moves no byte of it.",
                no_transfer_words(word.as_deref())
            )),
        });
        (transfer, offer)
    } else {
        (None, None)
    };
    let loop_open = match super::loop_open(&store, &session.person_id, &setup).await {
        Ok(open) => open,
        Err(e) => return fault(e),
    };
    let check = match &confirmed {
        Some(c) => match check_view(
            &store,
            seams,
            &session.person_id,
            &setup,
            &c.tuple_id,
            c.laid_follows,
        )
        .await
        {
            Ok(check) => Some(check),
            Err(e) => return fault(e),
        },
        None => None,
    };
    let rendered = ConfirmPage {
        here: "declarations",
        who: session.name.clone(),
        admin: true,
        chrome,
        frame: frame(&setup, Page::Confirm, loop_open),
        version: setup.version,
        members: members_shown,
        confirmed,
        unread,
        transfer_running: transfer.as_ref().is_some_and(|t| t.running),
        transfer,
        offer,
        check,
    }
    .render();
    match rendered {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

// ---- Confirm ----

/// **Confirm's form parsed to its shape**: the setup's version, alone.
fn confirm_ask(fields: &[(String, String)]) -> Result<i64, String> {
    match fields {
        [(name, version)] if name == "version" => version
            .trim()
            .parse::<i64>()
            .ok()
            .filter(|v| *v >= 1)
            .ok_or_else(|| "a setup's version is 1 at least".to_owned()),
        _ => Err(
            "Confirm takes the setup's version alone: the tuple is read from the members' sources, never from the form"
                .to_owned(),
        ),
    }
}

async fn confirm(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup_id: &str,
    fields: Vec<(String, String)>,
) -> Response {
    if !is_setup_id(setup_id) {
        return (StatusCode::BAD_REQUEST, MALFORMED_SETUP).into_response();
    }
    let version = match confirm_ask(&fields) {
        Ok(version) => version,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let tuple_id = match store.mint_key("dt").await {
        Ok(tuple_id) => tuple_id,
        Err(e) => return fault(e),
    };
    let target = Target::Setup(setup_id);
    let session = match writer(&store, &seams.policy, &headers, target, ACTION).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let setup = match store.setup(setup_id).await {
        Ok(Some(setup)) => match declaration_state(&setup) {
            Ok(()) => setup,
            Err(refusal) => return refused(&refusal),
        },
        Ok(None) => return refused(&Refusal::NoSuchSetup),
        Err(e) => return fault(e),
    };
    // **A stale page asks no transfer** (the fix round of 2026-11-30): the
    // version is checked here, with no record, as a member unread is, so a
    // page read before the setup moved does not run a copy of every file
    // to a refusal at its end. The tuple's write checks it again.
    if setup.version != version {
        return refused(&Refusal::Stale);
    }
    match store.members(&setup, seams.boxes.as_ref()).await {
        Ok(members) => {
            if let Err(unread) = members.tuple() {
                return refused(&Refusal::Unconfirmable(unread.join(", ")));
            }
        }
        Err(e) => return fault(e),
    }
    // **The transfer must be takeable** (Spec 6.2, step 2), refused with no
    // record before the first, as a member unread is.
    let Some(agent) = setup
        .paired
        .as_ref()
        .and_then(|(agent, _)| agent.parse::<AgentId>().ok())
    else {
        return refused(&Refusal::SetupUnpaired);
    };
    match seams.transfers.offer(&agent) {
        TransferOffer::Offered => {}
        TransferOffer::NotConnected => return refused(&Refusal::AdminLinkDown),
        TransferOffer::NotOffered(word) => return refused(&Refusal::TransferNotOffered(word)),
    }
    // **One transfer per setup** (step 5): a post while one runs is refused
    // here with no record; the row's index refuses a post that races it.
    match store.transfer_of(setup_id).await {
        Ok(Some(t)) if t.state == "running" => return refused(&Refusal::TransferRunning),
        Ok(_) => {}
        Err(e) => return fault(e),
    }
    let transfer_id = match store.mint_key("tr").await {
        Ok(transfer_id) => transfer_id,
        Err(e) => return fault(e),
    };
    let (setup_id, boxes, transfers) = (
        setup_id.to_owned(),
        seams.boxes.clone(),
        seams.transfers.clone(),
    );
    step_four(&seams.policy, async move {
        let first = match first_of(&store, &session, Target::Setup(&setup_id), ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let asked = ask(
            &store,
            transfers.as_ref(),
            &session,
            &agent,
            &setup_id,
            &transfer_id,
        )
        .await;
        let end = match asked {
            Ok(Ok(end)) => end,
            Ok(Err(refusal)) => {
                let written: anyhow::Result<Result<(), Refusal>> = Ok(Err(refusal));
                settled(&store, &first, &written).await;
                return landed(written, &setup_id, Page::Confirm);
            }
            Err(e) => {
                let written: anyhow::Result<Result<(), Refusal>> = Err(e);
                settled(&store, &first, &written).await;
                return landed(written, &setup_id, Page::Confirm);
            }
        };
        // **The page answers at once** (step 3); the tuple waits for the
        // transfer's end in a task of its own, which nothing cuts.
        let finishing = Finishing {
            store: store.clone(),
            session,
            first,
            setup_id: setup_id.clone(),
            version,
            tuple_id,
            transfer_id,
            boxes,
        };
        tokio::spawn(finishing.after(end));
        landed(Ok(Ok(())), &setup_id, Page::Confirm)
    })
    .await
}

/// **The transfer begun and asked** (Spec 6.2, step 2), the first record
/// already written: the plan described for the agent's admin credential;
/// the row begun `running`, refused where one runs; the ask. **Every read
/// is made before the row is begun** (#276's review), so a read the store
/// refuses, or a plan that cannot be described, leaves no running row; a
/// transfer begun and not asked is ended, written again until it lands.
async fn ask(
    store: &Store,
    transfers: &dyn TransferAsk,
    session: &Session,
    agent: &AgentId,
    setup_id: &str,
    transfer_id: &str,
) -> anyhow::Result<Result<tokio::sync::oneshot::Receiver<TransferEnd>, Refusal>> {
    let Some(fingerprint) = store.admin_fingerprint(agent).await? else {
        return Ok(Err(Refusal::TransferNotAsked(
            "the agent is not in the register".to_owned(),
        )));
    };
    let described = match store.described(agent, &fingerprint).await? {
        Ok(described) => described,
        Err(refusal) => {
            return Ok(Err(Refusal::TransferNotAsked(format!(
                "the setup could not be described: {}",
                refusal.as_str()
            ))));
        }
    };
    if store
        .begin_transfer(transfer_id, setup_id, &session.person_id)
        .await?
        .is_err()
    {
        return Ok(Err(Refusal::TransferRunning));
    }
    match transfers.ask(agent, setup_id, transfer_id, described) {
        Ok(end) => Ok(Ok(end)),
        Err(e) => {
            let refusal = match e {
                TransferAskError::NotConnected => Refusal::AdminLinkDown,
                TransferAskError::NotOffered(word) => Refusal::TransferNotOffered(word),
                TransferAskError::Running => Refusal::TransferRunning,
            };
            store
                .end_transfer_until_landed(transfer_id, &refusal.to_string())
                .await;
            Ok(Err(refusal))
        }
    }
}

/// **What the tuple's write waits on the transfer's end with.**
struct Finishing {
    store: Store,
    session: Session,
    first: String,
    setup_id: String,
    version: i64,
    tuple_id: String,
    transfer_id: String,
    boxes: std::sync::Arc<dyn BoxReports>,
}

impl Finishing {
    /// **The transfer's end, then the tuple or the refusal** (Spec 6.2,
    /// step 4): the tuple is written only where the transfer's row, as the
    /// end landed it, is `done`; otherwise the first record's outcome is
    /// `failed` and the setup stays open.
    async fn after(self, end: tokio::sync::oneshot::Receiver<TransferEnd>) {
        let store = &self.store;
        let heard = end.await;
        let landed = match heard {
            Ok(_) => match store.transfer_state(&self.transfer_id).await {
                Ok(landed) => landed,
                Err(e) => {
                    tracing::error!("transfer {}: its end was not read: {e:#}", self.transfer_id);
                    None
                }
            },
            Err(_) => {
                let why = "the transfer's waiter was dropped before its end";
                store
                    .end_transfer_until_landed(&self.transfer_id, why)
                    .await;
                None
            }
        };
        let done = landed.as_ref().is_some_and(|l| l.state == "done");
        let written = match landed {
            Some(landed) if landed.state == "done" => {
                store
                    .confirm(
                        &self.session.person_id,
                        &self.first,
                        &self.setup_id,
                        self.version,
                        &self.tuple_id,
                        self.boxes.as_ref(),
                    )
                    .await
            }
            Some(landed) => {
                Ok(Err(Refusal::TransferFailed(landed.reason.unwrap_or_else(
                    || format!("the transfer ended {}", landed.state),
                ))))
            }
            None => Ok(Err(Refusal::TransferFailed(
                "its end could not be read".to_owned(),
            ))),
        };
        if let Ok(Err(refusal)) = &written {
            tracing::info!("setup {}: Confirm wrote no tuple: {refusal}", self.setup_id);
        }
        // **A refusal after `done` reaches the page** (the fix round of
        // 2026-11-30): it is recorded on the transfer's row, which the pane
        // draws with the way back. A failed or ended transfer's row already
        // says why.
        if done
            && let Ok(Err(refusal)) = &written
            && let Err(e) = store
                .refuse_tuple(&self.transfer_id, &refusal.to_string())
                .await
        {
            tracing::error!(
                "transfer {}: the tuple's refusal was not recorded: {e:#}",
                self.transfer_id
            );
        }
        settled(store, &self.first, &written).await;
    }
}

#[cfg(test)]
mod tests {
    use super::confirm_ask;

    /// **Confirm takes the version alone**: any member posted beside it, a
    /// version given twice and a version out of its shape are refused.
    #[test]
    fn confirm_takes_the_version_alone() {
        let f = |pairs: &[(&str, &str)]| {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect::<Vec<_>>()
        };
        assert_eq!(confirm_ask(&f(&[("version", "4")])), Ok(4));
        for refused in [
            f(&[]),
            f(&[("version", "0")]),
            f(&[("version", "x")]),
            f(&[("version", "4"), ("version", "4")]),
            f(&[("version", "4"), ("devices", "0")]),
            f(&[("context_length", "1"), ("version", "4")]),
        ] {
            assert!(confirm_ask(&refused).is_err(), "{refused:?}");
        }
    }
}

// ---- Check the model ----

/// **Check the model, as Confirm's pane draws it once the setup is
/// confirmed** (Spec 6.2; the operator's ruling of 2026-12-10, Q2): the
/// check running, or its latest outcome, or none yet, and the form where
/// it may be asked.
struct CheckView {
    setup_id: String,
    /// When the running check was posted, where one runs; the fragment
    /// polls while it does.
    running: Option<String>,
    /// The tuple's latest check, where one was kept.
    latest: Option<CheckRow>,
    /// Whether the latest check passed: the form is then not offered.
    passed: bool,
    /// Why the form is not offered, where it is not: the admin link down,
    /// or a service that takes no check.
    held: Option<String>,
    /// The agent's Prepare state page, the next on the path (Spec 6.4),
    /// where the check passed and the person holds a role there.
    prepare_href: Option<String>,
    /// The agent's latest confirmed setup, where it is not this one: the
    /// box holds that setup's declaration and the load's gate reads its
    /// tuple, so this pane offers no check and warns of no hold
    /// (CodeRabbit on #400).
    superseded: Option<String>,
    /// **Read the grants again**, rendered, where the connection's ceiling
    /// lacks `check-model` (Spec 7.2).
    grants_again: Option<String>,
    /// **The laying**, as the setup script's reports say it (Spec 6.2).
    laid: LaidView,
}

impl CheckView {
    /// **Whether the pane waits on the laying** (Spec 6.2): a laid report
    /// follows the tuple and none stands for it yet. A superseded setup
    /// waits on nothing, since its pane leads to the later setup's.
    fn awaits_laying(&self) -> bool {
        self.laid.follows && self.laid.standing.is_none() && self.superseded.is_none()
    }
}

/// **Why Check the model waits on the laying** (Spec 6.2).
const LAID_WAIT: &str = "Check the model waits on the laying: the appliance's setup script has not reported this tuple's agent laid or admitted.";

/// **The laying, as Confirm's pane draws it once the setup is confirmed**
/// (Spec 6.2): the report that stands for the tuple's laying, where one
/// does, and every report kept, the latest first, a later refused one shown
/// beside the one that stands (`weaver-laid/1`, section 3).
struct LaidView {
    /// Whether a laid report follows the tuple (migration `0071`): a tuple
    /// confirmed before then was laid at the pairing, and its pane draws
    /// the step only where a report arrived.
    follows: bool,
    standing: Option<LaidRow>,
    rows: Vec<LaidRow>,
}

/// One kept laid report, in words.
struct LaidRow {
    arrived: String,
    /// `laid`, `admitted`, `refused` or `unread`.
    word: &'static str,
    hue: &'static str,
    /// The tuple it names, where it was read.
    tuple: Option<String>,
    /// Whether that tuple is another than the confirmed one.
    another: bool,
    exit: Option<String>,
    directory: Option<String>,
    lines: Vec<String>,
    /// The reader's cause, where it refused the report.
    unread: Option<String>,
}

impl LaidRow {
    fn of(kept: &crate::laid_report::Kept, tuple_id: &str) -> Self {
        use crate::laid_report::Outcome;
        let arrived = when(kept.arrived_at);
        match &kept.read {
            Ok(laid) => LaidRow {
                arrived,
                word: laid.outcome.word(),
                hue: match laid.outcome {
                    Outcome::Laid => "ok",
                    Outcome::Admitted => "hold",
                    Outcome::Refused => "fail",
                },
                another: laid.tuple != tuple_id,
                tuple: Some(laid.tuple.clone()),
                exit: Some(match laid.exit {
                    Some(n) => n.to_string(),
                    None => "none: the setup script refused before create-agent.sh ran".to_owned(),
                }),
                directory: laid.agent_directory.clone(),
                lines: laid.lines.clone(),
                unread: None,
            },
            Err(refused) => LaidRow {
                arrived,
                word: "unread",
                hue: "fail",
                tuple: None,
                another: false,
                exit: None,
                directory: None,
                lines: Vec::new(),
                unread: Some(format!(
                    "refused by {}'s cause {}: {}",
                    crate::laid_report::FORMAT,
                    refused.cause.number(),
                    refused.cause.words()
                )),
            },
        }
    }
}

/// **A kept check's outcome in words** (Spec 6.2, step 4).
struct CheckRow {
    passed: bool,
    headline: String,
    rows: Vec<(String, String)>,
    answered: String,
}

impl CheckRow {
    fn of(check: &crate::store::model_check::ModelCheck) -> Self {
        use crate::store::model_check::CheckOutcome;
        let (passed, headline, rows) = match &check.outcome {
            CheckOutcome::Checked {
                file_type,
                files,
                artifact,
            } => (
                check.passed(),
                format!(
                    "model_checked: the base on the box is the declared one, at {}",
                    file_type.word()
                ),
                vec![
                    ("File type".to_owned(), file_type.word().to_owned()),
                    ("Files read".to_owned(), files.to_string()),
                    ("Artifact".to_owned(), artifact.clone()),
                ],
            ),
            CheckOutcome::Mismatch {
                check: which,
                declared,
                found,
                path,
            } => (
                false,
                format!(
                    "model_mismatch: the {} on the box is not the declared one",
                    if which == "file-type" {
                        "file type"
                    } else {
                        "base's SHA-256"
                    }
                ),
                {
                    let (declared, found) =
                        crate::store::model_check::mismatch_words(which, declared, found);
                    vec![
                        ("Check".to_owned(), which.clone()),
                        ("Declared".to_owned(), declared),
                        ("Found".to_owned(), found),
                        ("Path".to_owned(), path.clone()),
                    ]
                },
            ),
            CheckOutcome::Unread { path, reason } => (
                false,
                "model_unread: the check could not read the base".to_owned(),
                vec![
                    ("Path".to_owned(), path.clone()),
                    (
                        "Reason".to_owned(),
                        crate::store::model_check::reason_words(reason),
                    ),
                ],
            ),
            CheckOutcome::Refused(words) => (false, format!("refused: {words}"), Vec::new()),
            CheckOutcome::Fault(words) => (false, format!("a fault: {words}"), Vec::new()),
            CheckOutcome::Unknown(words) => (
                false,
                format!("its outcome is unknown: {words}"),
                Vec::new(),
            ),
        };
        CheckRow {
            passed,
            headline,
            rows,
            answered: when(check.answered_at),
        }
    }
}

/// The check's view of a confirmed setup, for `person`.
async fn check_view(
    store: &Store,
    seams: &Seams,
    person: &str,
    setup: &crate::store::setup::Setup,
    tuple_id: &str,
    laid_follows: bool,
) -> anyhow::Result<CheckView> {
    // **Whether a check runs is read before its latest row** (CodeRabbit
    // on #400): a check that lands between the two reads is then drawn
    // running, and the next poll draws its row, never neither.
    let running = seams.checking.running(tuple_id).map(when);
    let latest = store.latest_model_check(tuple_id).await?;
    let agent = setup
        .paired
        .as_ref()
        .and_then(|(agent, _)| agent.parse::<AgentId>().ok());
    let kept = store.laid_reports(&setup.setup_id).await?;
    let laid = LaidView {
        follows: laid_follows,
        standing: crate::laid_report::standing(&kept, tuple_id).map(|k| LaidRow::of(k, tuple_id)),
        rows: kept
            .iter()
            .rev()
            .map(|k| LaidRow::of(k, tuple_id))
            .collect(),
    };
    let held = match agent.as_ref().map(|a| seams.checks.takes(a)) {
        // **The laying first** (Spec 6.2): until a `laid` or `admitted`
        // report names the tuple, the declaration the check reads may not
        // stand on the box.
        _ if laid.follows && laid.standing.is_none() => Some(LAID_WAIT.to_owned()),
        None => Some("the setup names no paired agent".to_owned()),
        Some(None) => Some(
            "The agent's admin link is down: the check is asked of its admin-con once it is connected."
                .to_owned(),
        ),
        Some(Some(false)) => Some(
            "The agent's admin service speaks an earlier version of the operator contract, which has no model check: update the appliance, then check the model.".to_owned(),
        ),
        Some(Some(true)) => None,
    };
    // **A ceiling that lacks the check is said, with the way to read it
    // again** (Spec 7.2): the check would be refused outside it.
    let lacks_check = match (&held, agent.as_ref()) {
        (None, Some(agent)) => seams.checks.carries(agent) == Some(false),
        _ => false,
    };
    let held = if lacks_check {
        Some(crate::surfaces::grants_again::CHECK_NOT_CEILING.to_owned())
    } else {
        held
    };
    // **The form only where the person's grants carry the check**, as on
    // every other page the form stands on: a press without one is refused.
    let grants_again = match agent.as_ref() {
        Some(agent)
            if lacks_check && store.verbs_on(person, agent).await?.contains("check-model") =>
        {
            crate::surfaces::grants_again::form(
                agent.as_str(),
                &format!("/setup/{}/confirm", setup.setup_id),
            )
        }
        _ => None,
    };
    let superseded = match agent.as_ref() {
        Some(agent) => match store.agent_tuple(agent.as_str()).await? {
            Some((latest, later)) if latest != tuple_id => Some(later),
            _ => None,
        },
        None => None,
    };
    let passed = latest.as_ref().is_some_and(|c| c.passed());
    let prepare_href = if passed {
        super::prepare_href_for(store, person, setup).await?
    } else {
        None
    };
    Ok(CheckView {
        setup_id: setup.setup_id.clone(),
        running,
        latest: latest.as_ref().map(CheckRow::of),
        passed,
        held,
        prepare_href,
        superseded,
        grants_again,
        laid,
    })
}

#[derive(Template)]
#[template(path = "setup_confirm_check.html")]
struct CheckFragment {
    check: CheckView,
}

/// **How many times a check's row is written** before its failure is
/// logged and the place given up, and the first pause between tries,
/// doubled after each: 1, 2, 4 and 8 seconds, 15 in all.
const KEEP_TRIES: u32 = 5;
const KEEP_PAUSE: std::time::Duration = std::time::Duration::from_secs(1);

/// **Check the model, asked** (Spec 6.2, step 1): the person's own
/// `check-model` through the held ask, once the setup is confirmed. The
/// tuple's place is taken first, so a second post while one runs is refused
/// with nothing asked; the answer is awaited in a task the request cannot
/// cut, which keeps its row and then gives the place up. The post answers
/// at once, to the Confirm page, whose pane draws the check running.
async fn check(store: Store, seams: &Seams, headers: HeaderMap, setup_id: &str) -> Response {
    if !is_setup_id(setup_id) {
        return (StatusCode::BAD_REQUEST, MALFORMED_SETUP).into_response();
    }
    let (session, setup) = match declaration_read(&store, seams, &headers, setup_id).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    if setup.state != "confirmed" {
        return (
            StatusCode::CONFLICT,
            "the model is checked once the setup is confirmed: Confirm first",
        )
            .into_response();
    }
    let (tuple_id, laid_follows) = match store.deployment_tuple(setup_id).await {
        Ok(Some(c)) => (c.tuple_id, c.laid_follows),
        Ok(None) => {
            return fault(anyhow::anyhow!(
                "the setup {setup_id} is confirmed and holds no tuple"
            ));
        }
        Err(e) => return fault(e),
    };
    let Some(agent) = setup
        .paired
        .as_ref()
        .and_then(|(agent, _)| agent.parse::<AgentId>().ok())
    else {
        return fault(anyhow::anyhow!(
            "the setup {setup_id} names no paired agent"
        ));
    };
    // **A check is of the agent's tuple alone** (CodeRabbit on #400): it
    // reads the declaration the box holds now, which the agent's latest
    // confirmed setup laid, so a superseded setup's page asks nothing, as
    // the load's gate reads the latest tuple alone.
    match store.agent_tuple(agent.as_str()).await {
        Ok(Some((latest, _))) if latest == tuple_id => {}
        Ok(_) => {
            return (
                StatusCode::CONFLICT,
                "a later setup of this agent is confirmed, so its declaration on the box is that setup's: check the model from its Confirm page",
            )
                .into_response();
        }
        Err(e) => return fault(e),
    }
    // **The check waits on the laying** (Spec 6.2; the Planner's grade of
    // 2026-12-12): it reads the declaration the laying writes, so a tuple a
    // laid report follows is checked only once a `laid` or `admitted`
    // report names it, and a press before that asks nothing.
    if laid_follows {
        match store.laid_reports(setup_id).await {
            Ok(kept) if crate::laid_report::standing(&kept, &tuple_id).is_some() => {}
            Ok(_) => {
                return (StatusCode::CONFLICT, LAID_WAIT).into_response();
            }
            Err(e) => return fault(e),
        }
    }
    let Some(place) = seams.checking.start(&tuple_id) else {
        return (
            StatusCode::CONFLICT,
            "a check of this tuple runs: its outcome is drawn here when it lands",
        )
            .into_response();
    };
    let asker = crate::link::listener::Asker {
        session_id: session.session_id,
        person_id: session.person_id.clone(),
    };
    // **The ask and its answer's keeping are one task a dropped request
    // cannot cut** (Spec 2.13; CodeRabbit on #400): the request waits for
    // the ask's enqueue alone, and a client gone before it is answered
    // still has its check's row kept and the place given up.
    let (enqueued, admitted) = tokio::sync::oneshot::channel();
    let checks = seams.checks.clone();
    let person = session.person_id.clone();
    tokio::spawn(async move {
        let asked = match checks.ask(asker, agent.clone()).await {
            Ok(asked) => asked,
            Err(refusal) => {
                drop(place);
                let _ = enqueued.send(Err(refusal));
                return;
            }
        };
        let _ = enqueued.send(Ok(()));
        let (first, at) = (asked.first, asked.at);
        let answer = asked.answer.await;
        let (exit, outcome) = crate::store::model_check::CheckOutcome::of(&answer);
        // **The row's write is tried again** (CodeRabbit on #400): it is
        // keyed by the ask's first record, so a write that landed is never
        // written twice, and a store that comes back within the tries keeps
        // the answer rather than leaving an older row standing. The place
        // is held through them, so the pane draws the check running.
        let mut tries = 0u32;
        loop {
            match store
                .keep_model_check(
                    &first,
                    &tuple_id,
                    agent.as_str(),
                    &person,
                    at,
                    exit,
                    &outcome,
                )
                .await
            {
                Ok(()) => break,
                Err(e) if tries + 1 < KEEP_TRIES => {
                    tries += 1;
                    tracing::warn!(
                        "{agent}: the check {first} answered and its row was not kept, try {tries}: {e:#}"
                    );
                    tokio::time::sleep(KEEP_PAUSE * 2u32.pow(tries - 1)).await;
                }
                Err(e) => {
                    tracing::error!(
                        "{agent}: the check {first} answered and its row was not kept after {KEEP_TRIES} tries: {e:#}"
                    );
                    break;
                }
            }
        }
        drop(place);
    });
    match admitted.await {
        Ok(Ok(())) => {}
        Ok(Err(refusal)) => {
            return match refusal {
                // **Shed before anything was sent** (CodeRabbit on #400):
                // the server holds as many asks as it takes, or the
                // person's share of them, as a verb's post answers it.
                VerbError::Shed => (
                    StatusCode::SERVICE_UNAVAILABLE,
                    format!("the check was not asked: {refusal}; ask it again shortly"),
                )
                    .into_response(),
                refusal => match crate::surfaces::reading::refusal_status(&refusal) {
                    StatusCode::NOT_FOUND => (
                        StatusCode::FORBIDDEN,
                        "you hold no role on the agent, so the check was not asked",
                    )
                        .into_response(),
                    StatusCode::INTERNAL_SERVER_ERROR => fault(anyhow::Error::new(refusal)),
                    status => {
                        (status, format!("the check was not asked: {refusal}")).into_response()
                    }
                },
            };
        }
        Err(_) => return fault(anyhow::anyhow!("the check's task ended before its ask")),
    }
    (
        StatusCode::SEE_OTHER,
        [(
            axum::http::header::LOCATION,
            format!("/setup/{setup_id}/confirm"),
        )],
    )
        .into_response()
}

/// **The check's fragment, re-fetched every 3 s while it runs** (Spec 6.2,
/// step 2), and every 15 s while the pane waits on the laying: the check
/// running or the laying awaited, 200, which keeps the poll; once it
/// passed, straight to the agent's Loop page; otherwise its outcome,
/// answered 286, which stops the poll.
async fn check_fragment(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup_id: &str,
) -> Response {
    if !is_setup_id(setup_id) {
        return (StatusCode::BAD_REQUEST, MALFORMED_SETUP).into_response();
    }
    // **Read without refreshing the session's last use**, as the
    // transfer's fragment is: a poll is not the person's use.
    let session =
        match crate::surfaces::gate::session_in_background(&store, &seams.policy, &headers).await {
            Ok(Some(session)) => session,
            Ok(None) => return crate::surfaces::record::NoSession.into_response(),
            Err(e) => return fault(e),
        };
    match store.is_admin(&session.person_id).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::FORBIDDEN, NOT_AN_ADMIN).into_response(),
        Err(e) => return fault(e),
    }
    let setup = match store.setup(setup_id).await {
        Ok(Some(setup)) => setup,
        Ok(None) => return refused(&Refusal::NoSuchSetup),
        Err(e) => return fault(e),
    };
    let (tuple_id, laid_follows) = match store.deployment_tuple(setup_id).await {
        Ok(Some(c)) => (c.tuple_id, c.laid_follows),
        Ok(None) => {
            return (StatusCode::CONFLICT, "the setup is not confirmed").into_response();
        }
        Err(e) => return fault(e),
    };
    let check = match check_view(
        &store,
        seams,
        &session.person_id,
        &setup,
        &tuple_id,
        laid_follows,
    )
    .await
    {
        Ok(check) => check,
        Err(e) => return fault(e),
    };
    // **A check passed leads on** (Spec 6.2, 6.4): to the next page on the
    // path, the agent's Prepare state page for a person holding a role on
    // it, else to the setup's Prepare state step, since the agent's page
    // answers such a person 404 (CodeRabbit on #400). **A
    // superseded setup leads nowhere** though its own check passed: its
    // pane names the later setup's Confirm page, whose check the gate
    // reads (CodeRabbit on #400).
    if check.running.is_none() && check.passed && check.superseded.is_none() {
        let next = check
            .prepare_href
            .clone()
            .unwrap_or_else(|| format!("/setup/{setup_id}/prepare"));
        return (StatusCode::OK, [("HX-Redirect", next)]).into_response();
    }
    // **The pane keeps asking while it waits on the laying** (Spec 6.2),
    // every 15 s, and stops once a report names the tuple laid or admitted.
    let status = if check.running.is_some() || check.awaits_laying() {
        StatusCode::OK
    } else {
        StatusCode::from_u16(super::models::POLL_STOPS).expect("286 is a status")
    };
    match (CheckFragment { check }).render() {
        Ok(html) => (status, Html(html)).into_response(),
        Err(e) => fault(e),
    }
}
