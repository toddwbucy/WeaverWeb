//! The server: HTTP for browsers, the store, the register of agents and
//! the link listener the two connectors connect to (Spec sections 2.12 and
//! 8), and the register verbs the operator runs on it. Holds everything
//! that is not box-bound and reaches no agent: the connectors are the one
//! party that does, and they are clients of this process.

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use weaver_web::config::ServerConfig;
use weaver_web::link::{Authority, Listener, Plane, verbs};
use weaver_web::{host, store};

#[derive(Parser)]
#[command(
    name = "weaver-web",
    about = "The WeaverTools suite's frontend server, and its register verbs."
)]
struct Args {
    /// Path to the server's TOML configuration file.
    #[arg(long, default_value = "/etc/weaver-web/config.toml")]
    config: PathBuf,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Serve: load the authority, connect the store, start the listener
    /// and the HTTP surfaces. The default when no verb is given.
    Serve,
    /// The server's authority.
    Authority {
        #[command(subcommand)]
        verb: AuthorityVerb,
    },
    /// Register an agent: its row, two credentials, two client configs.
    Register {
        /// The box the agent reports from, as the operator names it.
        r#box: String,
        /// The agent's name, the one admin knows it by on its box.
        name: String,
        /// Where the two client configs are written.
        #[arg(long)]
        out: PathBuf,
        /// Who is registering, for the row's author member.
        #[arg(long)]
        author: Option<String>,
    },
    /// Revoke one credential; its live connection closes in this act.
    Revoke {
        /// The agent as ag-<sixteen hex> or box/name.
        agent: String,
        /// gate or admin.
        plane: Plane,
        #[arg(long)]
        author: Option<String>,
    },
    /// Rotate both credentials of an agent registered by hand; both planes
    /// drop until the new configs are installed. A paired agent is refused.
    Rotate {
        /// The agent as ag-<sixteen hex> or box/name.
        agent: String,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        author: Option<String>,
    },
    /// The register as it stands, presence derived on each row.
    Agents,
    /// The host's identity commands on a person (Spec 2.13).
    Person {
        #[command(subcommand)]
        verb: PersonVerb,
    },
    /// The host's grants of a role to a person.
    Grant {
        #[command(subcommand)]
        verb: GrantVerb,
    },
    /// The host's writes of a per-agent role's verbs.
    Role {
        #[command(subcommand)]
        verb: RoleVerb,
    },
}

#[derive(Subcommand)]
enum PersonVerb {
    /// A person, their server-wide admin grant and an enrollment token,
    /// printed once.
    Bootstrap {
        name: String,
        /// The token's lifetime in hours; the config's where unset, never
        /// past seven days.
        #[arg(long)]
        hours: Option<u32>,
        #[arg(long)]
        author: Option<String>,
    },
    /// An enrollment token for a person holding no passkey, printed once.
    Token {
        /// The person as pe-<sixteen hex> or by name.
        person: String,
        #[arg(long)]
        hours: Option<u32>,
        #[arg(long)]
        author: Option<String>,
    },
    /// Clear a person's passkeys and issue a token, printed once.
    Reset {
        person: String,
        #[arg(long)]
        hours: Option<u32>,
        #[arg(long)]
        author: Option<String>,
    },
    /// A sign-in token for an enabled person, printed once, where the
    /// config's sign_in names token.
    SignInToken {
        /// The person as pe-<sixteen hex> or by name.
        person: String,
        /// The token's lifetime in minutes; ten where unset, never past 60.
        #[arg(long)]
        minutes: Option<u32>,
        #[arg(long)]
        author: Option<String>,
    },
    /// End every open session of a person; they sign in again.
    EndSessions {
        /// The person as pe-<sixteen hex> or by name.
        person: String,
        #[arg(long)]
        author: Option<String>,
    },
}

#[derive(Subcommand)]
enum GrantVerb {
    /// Grant a role to a person: admin server-wide, any other on --agent.
    Add {
        person: String,
        role: String,
        /// The agent as ag-<sixteen hex> or box/name.
        #[arg(long)]
        agent: Option<String>,
        #[arg(long)]
        author: Option<String>,
    },
    /// Revoke a person's role; the last enabled admin's grant is refused.
    Remove {
        person: String,
        role: String,
        #[arg(long)]
        agent: Option<String>,
        #[arg(long)]
        author: Option<String>,
    },
}

#[derive(Subcommand)]
enum RoleVerb {
    /// Set a per-agent role's verbs, within show, validate, load, unload,
    /// stop and turn; admin is fixed.
    Set {
        role: String,
        verbs: Vec<String>,
        #[arg(long)]
        author: Option<String>,
    },
}

#[derive(Subcommand)]
enum AuthorityVerb {
    /// Create the authority once; refuses to overwrite one that stands.
    /// Needs the store, where its audit record is written first.
    Init {
        /// Further names or addresses the server's certificate carries,
        /// beside the config's server_name.
        #[arg(long)]
        san: Vec<String>,
        #[arg(long)]
        author: Option<String>,
    },
    /// Replace the authority, which revokes every credential.
    Rotate {
        #[arg(long)]
        san: Vec<String>,
        #[arg(long)]
        author: Option<String>,
    },
    /// Write the Hugging Face token's seal key beside an authority made
    /// before `init` wrote one. Refuses to overwrite one that stands.
    SealKey {
        #[arg(long)]
        author: Option<String>,
    },
}

/// **The runtime is ended within its bound** (#476): `#[tokio::main]`'s
/// runtime, dropped plainly, waits for every blocking task, a hash of a
/// large file among them, however long it runs.
fn main() -> anyhow::Result<()> {
    weaver_web::listen::run_bounded(run(), weaver_web::listen::BLOCKING_BOUND)?
}

async fn run() -> anyhow::Result<()> {
    let args = Args::parse();
    let cfg = Arc::new(ServerConfig::load(&args.config)?);
    match args.command.unwrap_or(Command::Serve) {
        Command::Serve => serve(cfg).await,
        command => {
            let answer = run_verb(&cfg, command).await;
            println!("{}", serde_json::to_string_pretty(&answer.value)?);
            if answer.ok {
                Ok(())
            } else {
                std::process::exit(1)
            }
        }
    }
}

async fn run_verb(cfg: &ServerConfig, command: Command) -> verbs::Answer {
    match command {
        Command::Serve => unreachable!("serve is not a verb"),
        Command::Authority {
            verb: AuthorityVerb::Init { san, author },
        } => match store::Store::connect(&cfg.database).await {
            Ok(store) => verbs::authority_init(&store, cfg, &san, author.as_deref()).await,
            Err(e) => verbs::Answer {
                value: serde_json::json!({
                    "verb": "authority init",
                    "ok": false,
                    "error": format!("the store could not be reached, so nothing was done: {e:#}"),
                }),
                ok: false,
            },
        },
        Command::Authority {
            verb: AuthorityVerb::SealKey { author },
        } => match store::Store::connect(&cfg.database).await {
            Ok(store) => verbs::authority_seal_key(&store, cfg, author.as_deref()).await,
            Err(e) => verbs::Answer {
                value: serde_json::json!({ "verb": "authority seal-key", "ok": false, "error": format!("the store could not be reached, so nothing was done: {e:#}") }),
                ok: false,
            },
        },
        Command::Authority {
            verb: AuthorityVerb::Rotate { san, author },
        } => match store::Store::connect(&cfg.database).await {
            Ok(store) => verbs::authority_rotate(&store, cfg, &san, author.as_deref()).await,
            Err(e) => verbs::Answer {
                value: serde_json::json!({ "verb": "authority rotate", "ok": false, "error": format!("{e:#}") }),
                ok: false,
            },
        },
        Command::Register {
            r#box,
            name,
            out,
            author,
        } => {
            with_store_and_authority(cfg, "register", |store, authority| async move {
                verbs::register(
                    &store,
                    cfg,
                    &authority,
                    &r#box,
                    &name,
                    &out,
                    author.as_deref(),
                )
                .await
            })
            .await
        }
        Command::Revoke {
            agent,
            plane,
            author,
        } => match store::Store::connect(&cfg.database).await {
            Ok(store) => verbs::revoke(&store, &agent, plane, author.as_deref()).await,
            Err(e) => verbs::Answer {
                value: serde_json::json!({ "verb": "revoke", "ok": false, "error": format!("{e:#}") }),
                ok: false,
            },
        },
        Command::Rotate { agent, out, author } => {
            with_store_and_authority(cfg, "rotate", |store, authority| async move {
                verbs::rotate(&store, cfg, &authority, &agent, &out, author.as_deref()).await
            })
            .await
        }
        Command::Agents => match store::Store::connect(&cfg.database).await {
            Ok(store) => verbs::agents(&store).await,
            Err(e) => verbs::Answer {
                value: serde_json::json!({ "verb": "agents", "ok": false, "error": format!("{e:#}") }),
                ok: false,
            },
        },
        Command::Person { verb } => {
            let name = match &verb {
                PersonVerb::Bootstrap { .. } => "person bootstrap",
                PersonVerb::Token { .. } => "person token",
                PersonVerb::Reset { .. } => "person reset",
                PersonVerb::SignInToken { .. } => "person sign-in-token",
                PersonVerb::EndSessions { .. } => "person end-sessions",
            };
            let store = match store::Store::connect(&cfg.database).await {
                Ok(store) => store,
                Err(e) => return unreached(name, e),
            };
            match verb {
                PersonVerb::Bootstrap {
                    name,
                    hours,
                    author,
                } => host::bootstrap(&store, cfg, &name, hours, author.as_deref()).await,
                PersonVerb::Token {
                    person,
                    hours,
                    author,
                } => host::token(&store, cfg, &person, hours, author.as_deref()).await,
                PersonVerb::Reset {
                    person,
                    hours,
                    author,
                } => host::reset(&store, cfg, &person, hours, author.as_deref()).await,
                PersonVerb::SignInToken {
                    person,
                    minutes,
                    author,
                } => host::sign_in_token(&store, cfg, &person, minutes, author.as_deref()).await,
                PersonVerb::EndSessions { person, author } => {
                    host::end_sessions(&store, &person, author.as_deref()).await
                }
            }
        }
        Command::Grant { verb } => {
            let name = match &verb {
                GrantVerb::Add { .. } => "grant add",
                GrantVerb::Remove { .. } => "grant remove",
            };
            let store = match store::Store::connect(&cfg.database).await {
                Ok(store) => store,
                Err(e) => return unreached(name, e),
            };
            match verb {
                GrantVerb::Add {
                    person,
                    role,
                    agent,
                    author,
                } => {
                    host::grant_add(&store, &person, &role, agent.as_deref(), author.as_deref())
                        .await
                }
                GrantVerb::Remove {
                    person,
                    role,
                    agent,
                    author,
                } => {
                    host::grant_remove(&store, &person, &role, agent.as_deref(), author.as_deref())
                        .await
                }
            }
        }
        Command::Role {
            verb:
                RoleVerb::Set {
                    role,
                    verbs,
                    author,
                },
        } => match store::Store::connect(&cfg.database).await {
            Ok(store) => host::role_set(&store, &role, &verbs, author.as_deref()).await,
            Err(e) => unreached("role set", e),
        },
    }
}

/// A command refused because the store could not be reached, before it
/// wrote anything.
fn unreached(verb: &str, e: anyhow::Error) -> verbs::Answer {
    verbs::Answer {
        value: serde_json::json!({
            "verb": verb,
            "ok": false,
            "error": format!("the store could not be reached, so nothing was done: {e:#}"),
        }),
        ok: false,
    }
}

async fn with_store_and_authority<F, Fut>(cfg: &ServerConfig, verb: &str, f: F) -> verbs::Answer
where
    F: FnOnce(store::Store, Authority) -> Fut,
    Fut: std::future::Future<Output = verbs::Answer>,
{
    let authority = match Authority::load(&cfg.authority_dir) {
        Ok(a) => a,
        Err(e) => {
            return verbs::Answer {
                value: serde_json::json!({ "verb": verb, "ok": false, "error": format!("{e:#}") }),
                ok: false,
            };
        }
    };
    if let Err(e) = verbs::name_agrees(cfg, &authority) {
        return verbs::Answer {
            value: serde_json::json!({ "verb": verb, "ok": false, "error": format!("{e:#}") }),
            ok: false,
        };
    }
    match store::Store::connect(&cfg.database).await {
        Ok(store) => f(store, authority).await,
        Err(e) => verbs::Answer {
            value: serde_json::json!({ "verb": verb, "ok": false, "error": format!("{e:#}") }),
            ok: false,
        },
    }
}

async fn serve(cfg: Arc<ServerConfig>) -> anyhow::Result<()> {
    weaver_web::journal::init("weaver_web=info,weaver_link=info,sqlx=warn");

    // **The authority is loaded before anything listens, and never
    // minted here** (Spec section 8): absent, the server refuses to start.
    let authority = Arc::new(Authority::load(&cfg.authority_dir)?);
    if authority.server_name() != cfg.server_name {
        anyhow::bail!(
            "the config's server_name is {} but the authority was minted for {}; the connectors verify the latter, so the config is changed back or the authority rotated",
            cfg.server_name,
            authority.server_name()
        );
    }
    tracing::info!(
        "authority loaded, fingerprint {}",
        &authority.fingerprint()[..12]
    );

    // **The browser listener's start refusals, before anything listens**
    // (design section 3): the origin's form and scheme, and the certificate
    // and key where configured.
    let browser_tls = weaver_web::listen::browser_tls(&cfg, time::OffsetDateTime::now_utc())?;
    if let Some((_, warnings)) = &browser_tls {
        for warning in warnings {
            tracing::warn!("{warning}");
        }
    }

    // And the relying party's, where passkeys are on (design section 3).
    weaver_web::listen::relying_party(&cfg)?;

    // **The operations log** (Spec 2.14): named by the config, with no
    // default, and appendable, or the server does not start.
    let Some(operations_log) = cfg.operations_log.clone() else {
        anyhow::bail!(
            "operations_log is not configured: the server writes each failure's reason there, and the install names it"
        );
    };
    weaver_web::alerting::appendable(&operations_log)?;

    // **The model cache and the trace store** (Spec 2.15, 7.11; the
    // operator's ruling of 2026-12-22): each the config's path or its
    // default under /var/lib/weaver, with no "off", and each a directory the
    // server can create a file in, or the server does not start. Nothing
    // here reads or asks about a backup.
    let (model_cache, trace_store) = cfg.storage()?;

    let store = store::Store::connect(&cfg.database).await?;
    tracing::info!("store connected, migrations applied");

    // **The trace's catch is open before the link listener accepts** (Spec
    // 7.11): the start binds the doors, opens the catch over the trace
    // store, and only then accepts, so no admin-con is admitted to a
    // listener that can name it no next line. **Pulls are served from the
    // model cache** (Spec 8.3), the listener's from its start: what
    // `admin-con setup pull` takes to the appliance, read by blob from the
    // store's row and never written by a box.
    let link = Listener::start_catching(
        store.clone(),
        &authority,
        &cfg.link_listen,
        cfg.data_door(),
        Duration::from_secs(cfg.silence_bound_secs),
        Some(operations_log),
        model_cache.clone(),
        trace_store,
    )
    .await?;
    tracing::info!("the trace's catch opened over its store, before the link's doors accepted");
    // **The work behind the packs of old traces** (Spec 7.13), which neither
    // the start nor the stop waits for.
    let packs = weaver_web::pack_job::Job {
        store: store.clone(),
        dir: cfg.trace_store.clone(),
        keeper: Box::new(link.clone()),
        alerts: link.alerts().clone(),
        stopping: link.windows().stopping(),
        silent: Default::default(),
        vain: Default::default(),
        stuck: Default::default(),
    };
    tokio::spawn(packs.run());

    // **The instrument's surfaces are mounted on the store alone**, per
    // Spec section 6: a surface that renders what is kept reads the store
    // and nothing else. A surface that needs a seam takes it as its own
    // argument, keeping record reads independent of the link.
    // **No sign-in, for development** (the config's `no_sign_in_as`): the
    // policy carries the standing person, and every browser request it
    // gates is served as them.
    let policy = weaver_web::surfaces::gate::Policy::from_config(&cfg);
    // The Analysis tab and a drop share who may write a marks file.
    let analysis = weaver_web::surfaces::analysis::Seams::new(
        policy.clone(),
        weaver_web::analysis::Program::beside()?,
        cfg.trace_store.clone(),
        weaver_web::marks::Marks::at(cfg.marks_dir.clone()),
    )
    .with_map(cfg.herobench_map.as_deref())?;
    if let Some(standing) = &policy.standing {
        standing.ready(&store).await?;
        tracing::warn!(
            "sign-in is off (no_sign_in_as): every browser request is served as {}",
            standing.name()
        );
    }
    // **Enrollment by token** where passkeys are on (design section 7): the
    // relying party from `rp_id` and `origin`, checked above.
    let passkeys = weaver_web::passkeys::Passkeys::from_config(&cfg)?;
    // **The puller** (Spec 2.15): a dispatcher that resumes the pulls the
    // last stop interrupted, checks each asked pull's found parts, and
    // downloads up to `model_pulls_at_once` pulls at once.
    let hugging_face = weaver_web::hugging_face::Client::new()?;
    let puller = weaver_web::hugging_face::pull::Puller::start(
        store.clone(),
        hugging_face.clone(),
        model_cache,
        cfg.authority_dir.clone(),
        weaver_web::hugging_face::pull::Settings {
            at_once: cfg.model_pulls_at_once,
            ..weaver_web::hugging_face::pull::Settings::default()
        },
    );
    // **The base's identity** (Spec 6.2): one task, which hashes each
    // verified decoder's pull with no identity row, at start and at each
    // pull the puller verifies, and stops when `main` returns.
    let _identities = weaver_web::hugging_face::base_identity::BaseIdentities::start(
        store.clone(),
        puller.cache().clone(),
        puller.verified(),
    );
    let instrument = weaver_web::surfaces::routes(policy.clone())
        .merge(weaver_web::surfaces::script_policy(
            weaver_web::surfaces::enroll::routes(policy.clone(), passkeys.clone()),
        ))
        .merge(weaver_web::surfaces::script_policy(
            weaver_web::surfaces::sign_in::routes(policy.clone(), passkeys.clone(), &cfg.sign_in),
        ))
        // **An admin's writes to persons** (Spec 2.13), each re-checking
        // its admin's grant in its own transaction.
        .merge(weaver_web::surfaces::script_policy(
            weaver_web::surfaces::admin::routes(policy.clone(), cfg.enrollment_token_hours),
        ))
        // **Reading an agent** (Spec 2.13, design section 9): what a person
        // holding a grant on it may see, and the live view of the
        // listener's windows, re-checked every fifteen seconds.
        .merge(weaver_web::surfaces::script_policy(
            weaver_web::surfaces::reading::routes(
                weaver_web::surfaces::reading::Seams {
                    policy: policy.clone(),
                    windows: link.windows().clone(),
                    recheck: weaver_web::surfaces::reading::RECHECK,
                    asker: link.clone(),
                    authority: authority.clone(),
                    cfg: cfg.clone(),
                },
                analysis.clone(),
            ),
        ))
        // **The Analysis tab** (Spec 6.7): the past turns, as the analysis
        // program beside this binary reads them from the trace's catch.
        .merge(weaver_web::surfaces::script_policy(
            weaver_web::surfaces::analysis::routes(analysis, link.clone()),
        ))
        // **The Hugging Face account and the model cache** (Spec 2.15): a
        // console setting, the client fixed at `https://huggingface.co`,
        // the seal key read from the authority's directory where it is
        // used, and the pulls the puller runs.
        .merge(weaver_web::surfaces::script_policy(
            weaver_web::surfaces::hugging_face::routes(weaver_web::surfaces::hugging_face::Seams {
                policy: policy.clone(),
                client: hugging_face.clone(),
                authority_dir: cfg.authority_dir.clone(),
                puller: puller.clone(),
            }),
        ))
        // **The Pair step and the setup pages** (Spec 6.2, 8.2): an admin's. That
        // step's entry asks the link listener's waiting connections, each a
        // box that dialed this server, and runs the pairing's exchange over
        // the chosen one. The other pages are drawn from the store and the
        // config alone, reaching no agent and no box.
        .merge(weaver_web::surfaces::script_policy(
            weaver_web::surfaces::setup::routes(weaver_web::surfaces::setup::Seams {
                policy: policy.clone(),
                cfg: cfg.clone(),
                client: hugging_face.clone(),
                puller,
                authority_dir: cfg.authority_dir.clone(),
                headers: weaver_web::hugging_face::headers::Headers::new(),
                // No box reports until the enrollment's act builds the
                // source, so the devices and the box's members are held.
                boxes: std::sync::Arc::new(weaver_web::box_report::Kept),
                // **The enrollment** (Spec 8.2): the boxes waiting at the
                // link port, and the authority the server loaded, which
                // signs at an exchange.
                enrollment: Some(weaver_web::surfaces::setup::Enrollment {
                    listener: link.clone(),
                    authority: authority.clone(),
                }),
                // **Confirm's transfer** (Spec 6.2, 8.3), asked of the
                // agent's admin connection the listener holds.
                transfers: std::sync::Arc::new(link.clone()),
                // **The model's check** (Spec 6.2, 7.6), asked of the same
                // connection as the person's own `check-model`.
                checks: std::sync::Arc::new(link.clone()),
                checking: weaver_web::link::checks::Checking::new(),
                // **The Workbench** (Spec 6.6): its builds, and the agent
                // pages' seams its later steps ask through.
                builds: weaver_web::surfaces::setup::Builds::new(),
                reading: Some(weaver_web::surfaces::reading::Seams {
                    policy: policy.clone(),
                    windows: link.windows().clone(),
                    recheck: weaver_web::surfaces::reading::RECHECK,
                    asker: link.clone(),
                    authority: authority.clone(),
                    cfg: cfg.clone(),
                }),
            }),
        ))
        // **The register of agents through the server** (Spec 2.13): the
        // two client configs a write mints wait in this process's memory
        // alone, so a restart drops any not taken.
        .merge(weaver_web::surfaces::script_policy(
            weaver_web::surfaces::agents::routes(weaver_web::surfaces::agents::Seams {
                policy: policy.clone(),
                cfg: cfg.clone(),
                authority: authority.clone(),
                handover: weaver_web::surfaces::agents::Handover::default(),
            }),
        ));
    // **Claude Code beside the console** (Spec 2.16): its column mounted
    // only where the config's `claude_code` is on, the drafts' paths
    // wherever both sockets are named; with neither, every path of the
    // section answers 404 and the server never dials either socket.
    let instrument = match weaver_web::surfaces::claude_code::routes_for(&cfg, policy.clone())? {
        // **The drafts' paths alone** (the operator's ruling 2 of
        // 2026-12-12): a person works a draft by hand with the column off.
        Some(drafts) if !cfg.claude_code => {
            tracing::info!("the drafts' paths are mounted, Claude Code's column off");
            instrument.merge(weaver_web::surfaces::script_policy(drafts))
        }
        Some(claude_code) => {
            tracing::info!("Claude Code beside the console is on (claude_code)");
            weaver_web::surfaces::claude_code::mark_mounted();
            // **Every turn with no end is followed again** (Spec 2.16), from
            // its events already copied.
            if let Some((claude, wire_test)) = cfg.claude_code_sockets()? {
                let client = weaver_web::claude::client::Client::new(claude, wire_test);
                let taken = weaver_web::claude::follow::resume(
                    &store,
                    &client,
                    weaver_web::claude::follow::FOLLOW_EVERY,
                )
                .await?;
                if taken > 0 {
                    tracing::info!("{taken} of Claude Code's turns with no end are followed again");
                }
            }
            instrument.merge(weaver_web::surfaces::script_policy(claude_code))
        }
        None => {
            if cfg.claude_socket.is_some() || cfg.wire_test_socket.is_some() {
                tracing::warn!(
                    "a drafts socket is named, but not both of them absolute: the drafts' paths are not mounted"
                );
            }
            instrument
        }
    };
    // **Each agent's folder set from the path the store holds** (Spec 2.17,
    // #511), since a stop in the middle of a switch leaves it otherwise. What
    // cannot be set is said on the page and asked again, and never keeps the
    // server from starting.
    if let Some((claude, wire_test)) = cfg.drafts_sockets()? {
        use weaver_web::surfaces::agent_path;
        let client = weaver_web::claude::client::Client::new(claude, wire_test);
        drop(agent_path::folders_at_start(store.clone(), client).await);
    }
    // **The hooks' door** (Spec 2.17): where the config names its socket, one
    // AF_UNIX socket in a folder of the server's own account alone, its
    // listener a task of its own that ends with the server. The services'
    // uids are read by a dial first, and again until both have answered,
    // since the door admits no one until it knows whom it refuses.
    let _hooks_stop = match cfg.hooks_socket.as_deref() {
        Some(socket) => {
            // The agent page's seams, as the reading surfaces hold them:
            // the asks through admin-con are a person's asks.
            let seams = weaver_web::surfaces::reading::Seams {
                policy: policy.clone(),
                windows: link.windows().clone(),
                recheck: weaver_web::surfaces::reading::RECHECK,
                asker: link.clone(),
                authority: authority.clone(),
                cfg: cfg.clone(),
            };
            Some(open_the_hooks_door(&cfg, socket, &store, seams).await?)
        }
        None => None,
    };
    // **A person's own passkeys** (design section 7), where passkeys are on.
    let instrument = match passkeys {
        Some(passkeys) => instrument.merge(weaver_web::surfaces::script_policy(
            weaver_web::surfaces::keys::routes(policy.clone(), passkeys),
        )),
        None => instrument,
    }
    .with_state(store.clone());

    let listener = tokio::net::TcpListener::bind(&cfg.listen).await?;
    // **The `Origin` check over the whole app** (design section 6), so no
    // route that changes state stands outside it.
    //
    // **The programs' door stands outside it** (Spec 2.18): no browser asks
    // there, and it reads no cookie, so nothing of a person's session can be
    // spent by another site.
    use weaver_web::surfaces::program_door;
    let programs = program_door::Door::new(link.clone(), cfg.trace_store.clone());
    tokio::spawn(program_door::tell_lost(store.clone(), programs.clone()));
    let steps = policy.steps.clone();
    let app = program_door::beside(
        program_door::routes(programs).with_state(store.clone()),
        weaver_web::surfaces::gate::guard(instrument, policy),
    );
    // **A stop within its bounds** (#476, Spec 2.14): at the signal every
    // live view closes, what is still open at the bound is dropped, and the
    // link stops after the pages. The listener halting itself (its lock
    // session lost) ends the process, so the operator's supervisor restarts
    // it into a clean start.
    let bound = weaver_web::listen::STOP_BOUND;
    // **With a certificate and key, TLS only**: no plain listener stands
    // beside it.
    match browser_tls {
        Some((tls, _)) => {
            tracing::info!("listening on {} with TLS", cfg.listen);
            let listener = weaver_web::listen::TlsListener::new(listener, tls)?;
            weaver_web::listen::serve_then_stop(
                listener,
                app,
                shutdown_signal(),
                link,
                steps,
                bound,
            )
            .await
        }
        None => {
            tracing::info!("listening on {}", cfg.listen);
            weaver_web::listen::serve_then_stop(
                listener,
                app,
                shutdown_signal(),
                link,
                steps,
                bound,
            )
            .await
        }
    }
}

/// **The hooks' door opened** (Spec 2.17): the server's own uid refused in
/// `hooks_people`, the socket's folder one only the server's account
/// writes, the services' uids read, and the listener spawned. Answers the
/// sender whose drop stops it.
async fn open_the_hooks_door(
    cfg: &weaver_web::config::ServerConfig,
    socket: &std::path::Path,
    store: &store::Store,
    seams: weaver_web::surfaces::reading::Seams,
) -> anyhow::Result<tokio::sync::watch::Sender<bool>> {
    use weaver_web::hooks::door;
    // SAFETY: `geteuid` reads this process's effective uid and cannot fail.
    let own = unsafe { libc::geteuid() };
    weaver_web::hooks::refuses_own_uid(&cfg.hooks_people, own)?;
    weaver_web::hooks::socket_folder_held(socket, own)?;
    let Some((claude, wire_test)) = cfg.drafts_sockets()? else {
        anyhow::bail!("hooks_socket is named and the drafts sockets are not");
    };
    let Some(drafts) = cfg.hooks_drafts.clone() else {
        anyhow::bail!("hooks_socket is named and hooks_drafts is not");
    };
    let client = weaver_web::claude::client::Client::new(claude, wire_test);
    client.probe().await;
    let door = door::Door::new(
        store.clone(),
        client.clone(),
        seams,
        &cfg.hooks_people,
        drafts,
    );
    let listener = door::bind(socket)?;
    let (stop, stopped) = tokio::sync::watch::channel(false);
    tokio::spawn(door::serve(listener, door, stopped));
    tokio::spawn(async move {
        while !weaver_web::claude::client::service_uids().known() {
            tokio::time::sleep(Duration::from_secs(5)).await;
            client.probe().await;
        }
    });
    if weaver_web::claude::client::service_uids().known() {
        tracing::info!("the hooks' door is open");
    } else {
        tracing::warn!(
            "the hooks' door stands and admits no one until both drafts services answer a dial"
        );
    }
    Ok(stop)
}

/// SIGTERM or ctrl-c stops accepting requests and lets in-flight ones
/// finish, within `listen::STOP_BOUND`.
async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate()).expect("SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
    tracing::info!("shutdown signal received, stopping");
}
