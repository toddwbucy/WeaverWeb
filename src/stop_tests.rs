//! conforms: web-the-servers-stop-ends-within-its-bound
//!
//! **The server's stop within its bound** (#476): served over a real
//! socket, an open live view closes with its reason at the stop's signal
//! and does not hold the stop, and a connection that never ends is dropped
//! at the bound. No test reaches an agent.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::listen::serve_until_stopped;
use crate::surfaces::reading::SERVER_STOPPING;
use crate::traceview::TraceViews;
use crate::verbs_tests::operated;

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
    stopped.unwrap().unwrap();

    let mut rest = Vec::new();
    tokio::time::timeout(ENDS_WITHIN, view.read_to_end(&mut rest))
        .await
        .expect("the view's connection ended")
        .unwrap();
    let rest = String::from_utf8_lossy(&rest);
    assert!(rest.contains("event: closed"), "{rest}");
    assert!(rest.contains(SERVER_STOPPING), "{rest}");
}

/// **A connection that never ends is dropped at the bound** (#476): a
/// response whose body never ends holds a graceful stop for ever, so the
/// stop ends at its bound, and not before.
///
/// Perturbation (measured 2026-12-18): wait for the graceful stop with no
/// bound, and the stop never ends.
#[tokio::test]
async fn a_connection_that_never_ends_is_dropped_at_the_bound() {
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
        bound,
    ));
    let (_held, head) = opened(addr, "/held", None).await;
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");

    let at = tokio::time::Instant::now();
    signal.send(()).unwrap();
    let stopped = tokio::time::timeout(ENDS_WITHIN, served)
        .await
        .expect("the stop ended at its bound");
    stopped.unwrap().unwrap();
    assert!(at.elapsed() >= bound, "the stop ended before its bound");
}
