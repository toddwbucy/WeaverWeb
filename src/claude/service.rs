//! **The service's socket** (Spec 2.16): a local stream socket, each
//! connection admitted by the peer's uid as the kernel read it at connect
//! and refused `not_admitted` for any uid but the server's, then one ask
//! line read within its bounds and one answer line written. At most
//! [`CONNECTIONS`] are served at once; one past them is answered `busy`.

use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Semaphore, watch};

use super::asks::{Answer, Ask, Refusal};
use super::config::ClaudeConfig;
use super::run::{Bounds, Runner, Turn};

/// The longest ask line: a message, its context, and their JSON.
pub const REQUEST_BOUND: usize = 2 << 20;
/// An ask's line read within this.
pub const READ_ASK_BOUND: Duration = Duration::from_secs(10);
/// An answer's line written within this.
pub const WRITE_ANSWER_BOUND: Duration = Duration::from_secs(10);
/// Connections served at once.
pub const CONNECTIONS: usize = 8;

/// **The service**: its config, its runner and its connection slots.
pub struct Service {
    cfg: Arc<ClaudeConfig>,
    runner: Arc<Runner>,
    slots: Arc<Semaphore>,
}

impl Service {
    pub fn new(cfg: ClaudeConfig, bounds: Bounds) -> Arc<Service> {
        let cfg = Arc::new(cfg);
        Arc::new(Service {
            runner: Arc::new(Runner::new(Arc::clone(&cfg), bounds)),
            cfg,
            slots: Arc::new(Semaphore::new(CONNECTIONS)),
        })
    }

    /// **One ask answered**, ordered as if its connection were accepted now.
    pub async fn answer(&self, ask: Ask) -> Answer {
        let ordinal = self.runner.accepted();
        self.answer_at(ask, ordinal).await
    }

    /// **One ask answered**, `ordinal` its connection's place in the order
    /// the service accepted them, by which a folder's open and close are
    /// ordered (CodeRabbit and the Planner's review of #507).
    pub async fn answer_at(&self, ask: Ask, ordinal: u64) -> Answer {
        let answered = match ask {
            Ask::Send {
                message,
                context,
                agent,
                session,
                continues,
                app_prompt,
                mode,
            } => self
                .runner
                .send(Turn {
                    message: &message,
                    context: &context,
                    agent: agent.as_deref(),
                    session: session.as_deref(),
                    continues,
                    app_prompt: app_prompt.as_deref(),
                    mode,
                })
                .map(|(run, provenance)| Answer::Sent {
                    run,
                    provenance: Some(crate::claude::asks::ProvenanceAnswer::Read(provenance)),
                }),
            Ask::Run { run, since } => self.runner.record(&run, since),
            Ask::Read { path, agent } => self.runner.read(path, agent.as_deref()).await,
            Ask::Write {
                agent,
                path,
                text,
                expected,
            } => self.runner.write(&agent, path, text, &expected).await,
            Ask::Missing { agent } => self.runner.missing(agent.as_deref()).await,
            Ask::Memory { agent } => self.runner.memory(agent.as_deref()).await,
            Ask::Stop { run } => self.runner.stop(&run).await,
            Ask::LayState { agent, live, heads } => self.runner.lay_state(&agent, &live, &heads),
            Ask::List { agent } => match self.runner.hooks_dir(&agent, false) {
                // **A listing hashes up to its bound**, so it is read on a
                // thread of its own and never holds the service's.
                Ok(dir) => tokio::task::spawn_blocking(move || {
                    crate::claude::hooks_folder::list(&dir).map(Answer::Listed)
                })
                .await
                .unwrap_or_else(|_| {
                    Err(Refusal::new(
                        "unreadable",
                        "the agent's folder's listing ended before its answer",
                    ))
                }),
                Err(refusal) => Err(refusal),
            },
            Ask::LayReference { agent, name, text } => {
                self.runner.lay_reference_file(&agent, &name, &text)
            }
            Ask::HooksOpen { agent, services } => {
                self.runner.hooks_open(&agent, &services, ordinal)
            }
            Ask::HooksClose { agent } => self.runner.hooks_close(&agent, ordinal),
            Ask::HooksForceClose { agent } => self.runner.hooks_force_close(&agent, ordinal),
            Ask::CredentialSet { kind, value } => self.runner.set(kind, value).await,
            Ask::CredentialCheck => self.runner.check().await,
            Ask::CredentialClear => self.runner.clear().await,
            Ask::CredentialStatus => Ok(self.runner.status()),
        };
        answered.unwrap_or_else(Answer::from)
    }
}

/// **The socket bound at `path`**: a socket left by an earlier start is
/// removed first, anything else standing there is refused, and the socket
/// is set 0660 so the server's group may connect, the peer's uid deciding.
pub fn bind(path: &Path) -> anyhow::Result<UnixListener> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_socket() => std::fs::remove_file(path)?,
        Ok(_) => anyhow::bail!("something other than a socket stands at the socket's path"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o660))?;
    Ok(listener)
}

/// **Connections served until `stop`**, then the run in flight stopped.
pub async fn serve(listener: UnixListener, service: Arc<Service>, mut stop: watch::Receiver<bool>) {
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => {
                    let service = Arc::clone(&service);
                    let ordinal = service.runner.accepted();
                    tokio::spawn(async move { connection(stream, service, ordinal).await });
                }
                Err(e) => {
                    tracing::warn!("an accept failed: {e}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
            _ = stop.changed() => break,
        }
    }
    service.runner.stop_all().await;
}

/// One connection: admitted, one ask read, one answer written.
async fn connection(mut stream: UnixStream, service: Arc<Service>, ordinal: u64) {
    let Some(_slot) = admit(&mut stream, service.cfg.server_uid, &service.slots).await else {
        return;
    };
    let answer = match read_ask::<Ask>(&mut stream, REQUEST_BOUND).await {
        Ok(ask) => {
            tracing::info!(ask = ask.word(), "an ask");
            service.answer_at(ask, ordinal).await
        }
        Err(refusal) => refusal.into(),
    };
    write_answer(&mut stream, &answer).await;
}

/// **A connection admitted**: the peer's uid, read from the socket, must be
/// `server_uid`, and a slot must be free; otherwise it is answered
/// `not_admitted` or `busy` and closed. The slot is held while it is kept.
pub(crate) async fn admit(
    stream: &mut UnixStream,
    server_uid: u32,
    slots: &Arc<Semaphore>,
) -> Option<tokio::sync::OwnedSemaphorePermit> {
    let uid = match stream.peer_cred() {
        Ok(cred) => cred.uid(),
        Err(e) => {
            tracing::warn!("a connection's peer could not be read, so it is closed: {e}");
            return None;
        }
    };
    if uid != server_uid {
        tracing::warn!(
            uid,
            "a connection from a uid that is not the server's was refused"
        );
        let refused = Refusal::new("not_admitted", "this service answers the server alone");
        write_answer(stream, &Answer::from(refused)).await;
        return None;
    }
    let Ok(slot) = Arc::clone(slots).try_acquire_owned() else {
        let busy = Refusal::new("busy", "the service holds as many connections as it serves");
        write_answer(stream, &Answer::from(busy)).await;
        return None;
    };
    Some(slot)
}

/// **One ask line** of the ask type `T`, within `limit` bytes and its time.
/// A line not of the ask's shape is `malformed`, its message naming the
/// place and never what was there, since a credential may be what was sent.
pub(crate) async fn read_ask<T: serde::de::DeserializeOwned>(
    stream: &mut UnixStream,
    limit: usize,
) -> Result<T, Refusal> {
    let mut line = Vec::new();
    let mut reader = BufReader::new(stream).take(limit as u64 + 1);
    match tokio::time::timeout(READ_ASK_BOUND, reader.read_until(b'\n', &mut line)).await {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => {
            return Err(Refusal::new(
                "malformed",
                format!("the ask could not be read: {}", e.kind()),
            ));
        }
        Err(_) => {
            return Err(Refusal::new(
                "malformed",
                format!("no whole ask line came within {READ_ASK_BOUND:?}"),
            ));
        }
    }
    if line.len() > limit {
        return Err(Refusal::new(
            "too_large",
            format!("an ask's line is at most {limit} bytes"),
        ));
    }
    // **A line is whole only at its newline**, as the client reads an
    // answer: an ask cut before it, its writer gone at end of stream, was
    // never sent whole, and its client records it as not sent, so it is
    // refused here and never done.
    if line.last() != Some(&b'\n') {
        return Err(Refusal::new(
            "malformed",
            "the ask's line ended before its newline",
        ));
    }
    serde_json::from_slice::<T>(&line).map_err(|e| {
        Refusal::new(
            "malformed",
            format!(
                "the ask is not of its shape (line {}, column {})",
                e.line(),
                e.column()
            ),
        )
    })
}

/// One answer line written within its bound; a peer gone is let go.
pub(crate) async fn write_answer(stream: &mut UnixStream, answer: &impl serde::Serialize) {
    let Ok(mut line) = serde_json::to_vec(answer) else {
        return;
    };
    line.push(b'\n');
    let _ = tokio::time::timeout(WRITE_ANSWER_BOUND, stream.write_all(&line)).await;
}
