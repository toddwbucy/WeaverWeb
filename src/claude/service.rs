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
use super::run::{Bounds, Runner};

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

    /// **One ask answered.**
    pub async fn answer(&self, ask: Ask) -> Answer {
        let answered = match ask {
            Ask::Send { message, context } => self
                .runner
                .send(&message, &context)
                .map(|run| Answer::Sent { run }),
            Ask::Run { run } => self.runner.record(&run),
            Ask::Read { path } => self.runner.read(path).await,
            Ask::Missing => self.runner.missing().await,
            Ask::Stop { run } => self.runner.stop(&run).await,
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
                    tokio::spawn(async move { connection(stream, service).await });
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
async fn connection(mut stream: UnixStream, service: Arc<Service>) {
    let uid = match stream.peer_cred() {
        Ok(cred) => cred.uid(),
        Err(e) => {
            tracing::warn!("a connection's peer could not be read, so it is closed: {e}");
            return;
        }
    };
    if uid != service.cfg.server_uid {
        tracing::warn!(
            uid,
            "a connection from a uid that is not the server's was refused"
        );
        let refused = Refusal::new("not_admitted", "this service answers the server alone");
        write_answer(&mut stream, &refused.into()).await;
        return;
    }
    let Ok(_slot) = Arc::clone(&service.slots).try_acquire_owned() else {
        let busy = Refusal::new("busy", "the service holds as many connections as it serves");
        write_answer(&mut stream, &busy.into()).await;
        return;
    };
    let answer = match read_ask(&mut stream).await {
        Ok(ask) => {
            tracing::info!(ask = ask.word(), "an ask");
            service.answer(ask).await
        }
        Err(refusal) => refusal.into(),
    };
    write_answer(&mut stream, &answer).await;
}

/// **One ask line**, within its length and its time. A line not of the
/// ask's shape is `malformed`, its message naming the place and never what
/// was there, since a credential may be what was sent.
async fn read_ask(stream: &mut UnixStream) -> Result<Ask, Refusal> {
    let mut line = Vec::new();
    let mut reader = BufReader::new(stream).take(REQUEST_BOUND as u64 + 1);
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
    if line.len() > REQUEST_BOUND {
        return Err(Refusal::new(
            "too_large",
            format!("an ask's line is at most {REQUEST_BOUND} bytes"),
        ));
    }
    serde_json::from_slice::<Ask>(&line).map_err(|e| {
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
async fn write_answer(stream: &mut UnixStream, answer: &Answer) {
    let Ok(mut line) = serde_json::to_vec(answer) else {
        return;
    };
    line.push(b'\n');
    let _ = tokio::time::timeout(WRITE_ANSWER_BOUND, stream.write_all(&line)).await;
}
