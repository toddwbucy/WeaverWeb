//! conforms: web-the-servers-stop-ends-within-its-bound
//!
//! **The server's stop within its bound** (#476): served over a real
//! socket, an open live view closes with its reason at the stop's signal
//! and does not hold the stop; a connection that never ends no longer
//! holds it past the bound, and is counted as abandoned; a blocking task
//! does not hold the runtime's end past its bound; an act in flight is an
//! alert before the stop ends; and the unit's stop timeout covers every
//! bound. No test reaches an agent.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

#[cfg(feature = "passkeys")]
use crate::alerts_tests::alerts;
#[cfg(feature = "passkeys")]
use crate::listen::serve_then_stop;
use crate::listen::{
    BLOCKING_BOUND, LINK_STOP_BOUND, STOP_BOUND, UNIT_STOP_SECS, run_bounded, serve_until_stopped,
};
#[cfg(feature = "passkeys")]
use crate::surfaces::reading::SERVER_STOPPING;
use crate::traceview::TraceViews;
#[cfg(feature = "passkeys")]
use crate::verbs_tests::{ask, operated, take_verb};

/// What the test waits for a stop to end: far under the bound the live
/// view's test gives, so a view that holds the stop fails here.
const ENDS_WITHIN: Duration = Duration::from_secs(5);

/// **A GET over `addr`**, its response read to the end of its headers:
/// the connection, and the head as read.
async fn opened(
    addr: std::net::SocketAddr,
    path: &str,
    session: Option<&str>,
) -> (TcpStream, String) {
    let mut socket = TcpStream::connect(addr).await.unwrap();
    let cookie = session
        .map(|s| format!("Cookie: __Host-weaver_session={s}\r\n"))
        .unwrap_or_default();
    socket
        .write_all(format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n{cookie}\r\n").as_bytes())
        .await
        .unwrap();
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        let read = tokio::time::timeout(ENDS_WITHIN, socket.read(&mut byte))
            .await
            .expect("the response's head came within its bound")
            .unwrap();
        assert_eq!(read, 1, "the connection closed before its head: {head:?}");
        head.push(byte[0]);
    }
    (socket, String::from_utf8(head).unwrap())
}

/// **An open live view does not hold the stop** (#476): the agent's live
/// view is open over a socket when the stop's signal comes; the view
/// closes with its reason, the stop ends well inside its bound, and the
/// tab reads why.
///
/// Perturbation (measured 2026-12-18): leave the windows unstopped at the
/// signal, and the stop waits for the view until its bound.
#[cfg(feature = "passkeys")]
#[tokio::test]
async fn an_open_live_view_does_not_hold_the_stop() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = tcp.local_addr().unwrap();
    let (signal, signalled) = tokio::sync::oneshot::channel::<()>();
    let served = tokio::spawn(serve_until_stopped(
        tcp,
        o.rig.app.clone(),
        async move {
            let _ = signalled.await;
        },
        o.rig.listener.windows().clone(),
        Default::default(),
        Duration::from_secs(60),
    ));

    let (mut view, head) = opened(
        addr,
        &format!("/agents/{}/trace", o.karl),
        Some(&o.bea_session),
    )
    .await;
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(head.contains("text/event-stream"), "{head}");

    signal.send(()).unwrap();
    let stopped = tokio::time::timeout(ENDS_WITHIN, served)
        .await
        .expect("the stop ended inside the test's wait, the live view closed");
    assert_eq!(stopped.unwrap().unwrap(), 0, "nothing was abandoned");

    let mut rest = Vec::new();
    tokio::time::timeout(ENDS_WITHIN, view.read_to_end(&mut rest))
        .await
        .expect("the view's connection ended")
        .unwrap();
    let rest = String::from_utf8_lossy(&rest);
    assert!(rest.contains("event: closed"), "{rest}");
    assert!(rest.contains(SERVER_STOPPING), "{rest}");
}

/// **An act in flight at the stop is an alert before the stop ends** (Spec
/// 2.14): a person's `load` waits for its answer as the signal comes. Once
/// the stop is over, with nothing waited for after it, the store holds the
/// alert that the outcome is unknown, naming the act's first record. The
/// server's own stop is no lost contact.
#[cfg(feature = "passkeys")]
#[tokio::test]
async fn an_act_in_flight_at_the_stop_is_an_alert_before_the_stop_ends() {
    let Some(mut o) = operated(&["show", "load"]).await else {
        return;
    };
    let asked = ask(&o.rig, &o.bea_session, &o.karl, "load");
    let (_, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "load");

    let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let app = o.rig.app.clone();
    let link = o.rig.listener.clone();
    let stop = serve_then_stop(
        tcp,
        app,
        async {},
        link,
        Default::default(),
        Duration::from_secs(60),
    );
    let ended = tokio::time::timeout(ENDS_WITHIN * 2, stop).await;
    ended
        .expect("the stop ended inside the test's wait")
        .unwrap();

    let raised = alerts(&o.rig, &o.karl).await;
    let [raised] = &raised[..] else {
        panic!("one alert, the act's: {raised:#?}");
    };
    let said = (raised.kind.as_str(), raised.subject.as_str());
    assert_eq!(said, ("unknown", "load"));
    let first = raised.first_record.as_deref();
    assert!(first.is_some_and(|f| f.starts_with("au-")), "{raised:#?}");
    asked.abort();
}

/// **A connection that never ends is abandoned at the bound** (#476): a
/// response whose body never ends holds a graceful stop for ever, so the
/// stop stops waiting for it at its bound, and not before, and counts it
/// as abandoned. Its task is not ended here: it ends with the runtime.
///
/// Perturbation (measured 2026-12-18): wait for the graceful stop with no
/// bound, and the stop never ends.
#[tokio::test]
async fn a_connection_that_never_ends_is_abandoned_at_the_bound() {
    let app = axum::Router::new().route(
        "/held",
        axum::routing::get(|| async {
            axum::body::Body::from_stream(futures::stream::pending::<
                Result<axum::body::Bytes, std::io::Error>,
            >())
        }),
    );
    let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = tcp.local_addr().unwrap();
    let (signal, signalled) = tokio::sync::oneshot::channel::<()>();
    let bound = Duration::from_secs(1);
    let served = tokio::spawn(serve_until_stopped(
        tcp,
        app,
        async move {
            let _ = signalled.await;
        },
        TraceViews::new(),
        Default::default(),
        bound,
    ));
    let (_held, head) = opened(addr, "/held", None).await;
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");

    let at = tokio::time::Instant::now();
    signal.send(()).unwrap();
    let stopped = tokio::time::timeout(ENDS_WITHIN, served)
        .await
        .expect("the stop ended at its bound");
    assert_eq!(
        stopped.unwrap().unwrap(),
        1,
        "the held connection, abandoned"
    );
    assert!(at.elapsed() >= bound, "the stop ended before its bound");
}

/// **A blocking task does not hold the runtime's end past its bound**
/// (#476): a task on the blocking pool that checks no stop, as a hash of a
/// large file does, is left running when the runtime ends at its bound.
///
/// Perturbation (measured 2026-12-18): drop the runtime plainly, and its
/// end waits for the task.
#[test]
fn a_blocking_task_does_not_hold_the_runtimes_end() {
    let at = std::time::Instant::now();
    run_bounded(
        async {
            tokio::task::spawn_blocking(|| std::thread::sleep(Duration::from_secs(30)));
        },
        Duration::from_millis(500),
    )
    .unwrap();
    assert!(
        at.elapsed() < Duration::from_secs(10),
        "the runtime's end waited {:?} for a blocking task",
        at.elapsed()
    );
}

/// **The unit's stop timeout covers the stop** (#476): the server unit's
/// `TimeoutStopSec=` is `UNIT_STOP_SECS`, above the bounds of the pages'
/// stop, the link's and the blocking tasks' together, so the server exits on its own.
#[test]
fn the_units_stop_timeout_covers_the_stop() {
    let unit = include_str!("../install/units/weaver-web.service.in");
    let line = format!("TimeoutStopSec={UNIT_STOP_SECS}");
    assert_eq!(
        unit.lines()
            .filter(|l| l.starts_with("TimeoutStopSec="))
            .collect::<Vec<_>>(),
        [line.as_str()],
        "{unit}"
    );
    assert!(STOP_BOUND + LINK_STOP_BOUND + BLOCKING_BOUND < Duration::from_secs(UNIT_STOP_SECS));
}
