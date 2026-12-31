//! conforms: web-a-setup-pages-refusal-is-drawn-on-the-page-it-was-posted-from
//!
//! **A refusal on a setup page stays on the page** (Spec 6.2; the
//! operator's words of 2026-11-29: a refused pick "sent me to a
//! blackscreen", and Back was the way to the page). Every write posted from
//! a setup page, New agent and the Pair page among them, passes its answer
//! through [`on_the_page`]:
//!
//! - **a success**, a redirect, stands as it is, and to an htmx post it is
//!   `HX-Redirect`, so the browser loads the page as before;
//! - **a refusal answered as bare text**, the store's refusal, a malformed
//!   form, the admin gate, the write's bound or a fault, is drawn in the
//!   design system's notice, the `note` the Pair page's own refusals use. To
//!   an htmx post the notice alone is the answer, swapped into the page's
//!   notice region, so the page and its fields stand as they were. To a
//!   plain post the page the form was posted from is drawn again with the
//!   notice in that region, at the refusal's own status;
//! - **an answer that is already a page**, as the Pair page's exchange and
//!   New agent's Finalize draw their own refusals, stands as it is.
//!
//! Where the page cannot be drawn, the notice stands on a page of its own
//! with the way back to it, so no refusal is ever a bare body.

use super::{Page, Seams};
use crate::store::Store;
use crate::surfaces::admin::fault;
use askama::Template;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};

/// **Where a write was posted from**, the page its refusal is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Here {
    Setup(Page),
    /// A setup's Pair page.
    Pair,
    /// New agent, the first page, whose Finalize the enrollment serves.
    #[cfg(feature = "enrollment")]
    NewAgent,
    /// A step of the Workbench (Spec 6.6).
    Workbench(super::workbench::Step),
}

impl Here {
    fn href(self, setup_id: &str) -> String {
        match self {
            Here::Setup(page) => format!("/setup/{setup_id}/{}", page.slug()),
            Here::Pair => format!("/pair/{setup_id}"),
            #[cfg(feature = "enrollment")]
            Here::NewAgent => "/pair".to_owned(),
            Here::Workbench(step) => step.href(setup_id),
        }
    }
}

/// **The page's notice region**, empty as every page that posts a write
/// draws it, which a refusal fills.
pub(super) const REGION: &str = r#"<div id="refusal" class="refusal" aria-live="polite"></div>"#;
const REGION_OPEN: &str = r#"<div id="refusal" class="refusal" aria-live="polite">"#;

/// A bare answer is read to this many bytes.
const WORDS_BOUND: usize = 64 * 1024;
/// A page drawn again is read to this many bytes.
const PAGE_BOUND: usize = 16 << 20;

#[derive(Template)]
#[template(path = "setup_refusal.html")]
struct Notice<'a> {
    label: &'a str,
    words: &'a str,
    sign_in: bool,
}

#[derive(Template)]
#[template(path = "setup_refused_alone.html")]
struct Alone<'a> {
    notice: &'a str,
    back: &'a str,
}

/// Whether the request is htmx's.
pub(super) fn is_htmx(headers: &HeaderMap) -> bool {
    headers
        .get("hx-request")
        .is_some_and(|v| v.as_bytes() == b"true")
}

/// **A write's answer, on the page it was posted from** (this module's
/// doc).
pub(super) async fn on_the_page(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    setup_id: &str,
    here: Here,
    answer: Response,
) -> Response {
    let htmx = is_htmx(&headers);
    let status = answer.status();
    if status.is_redirection() {
        if htmx && let Some(to) = answer.headers().get(header::LOCATION).cloned() {
            return (StatusCode::OK, [("hx-redirect", to)]).into_response();
        }
        return answer;
    }
    if !status.is_client_error() && !status.is_server_error() {
        return answer;
    }
    let a_page = answer
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|t| t.starts_with("text/html"));
    let ended = status == StatusCode::UNAUTHORIZED;
    if a_page && !(htmx && ended) {
        return answer;
    }
    let not_known = crate::fault::not_known(&answer);
    let words = if ended {
        "the session has ended, so nothing was changed:".to_owned()
    } else {
        match axum::body::to_bytes(answer.into_body(), WORDS_BOUND).await {
            Ok(bytes) => String::from_utf8_lossy(&bytes).trim().to_owned(),
            Err(_) => "the answer could not be read, so whether anything changed is not known: draw the page again".to_owned(),
        }
    };
    tracing::warn!(
        setup = setup_id,
        status = status.as_u16(),
        words = ?words,
        "a setup page's write was refused"
    );
    let label = if not_known {
        "not known"
    } else if status.is_server_error() {
        "failed"
    } else {
        "refused"
    };
    let notice = match (Notice {
        label,
        words: &words,
        sign_in: ended,
    })
    .render()
    {
        Ok(notice) => notice,
        Err(e) => return fault(e),
    };
    if htmx {
        return (
            StatusCode::OK,
            [("hx-retarget", "#refusal"), ("hx-reswap", "innerHTML")],
            Html(notice),
        )
            .into_response();
    }
    let drawn = match here {
        Here::Setup(page @ (Page::Models | Page::Adapter)) => {
            super::models::drawn(store, seams, headers, setup_id, page).await
        }
        Here::Setup(Page::Placement) => {
            super::placement::page(store, seams, headers, setup_id).await
        }
        Here::Setup(Page::Confirm) => super::confirm::page(store, seams, headers, setup_id).await,
        Here::Setup(page) => super::page(store, seams, headers, setup_id, page).await,
        Here::Pair => super::pair_box(store, seams, headers, setup_id).await,
        #[cfg(feature = "enrollment")]
        Here::NewAgent => super::first_page(store, seams, headers).await,
        Here::Workbench(step) => {
            super::workbench::drawn(store, seams, headers, setup_id, step).await
        }
    };
    if drawn.status() == StatusCode::OK
        && let Ok(bytes) = axum::body::to_bytes(drawn.into_body(), PAGE_BOUND).await
    {
        let page = String::from_utf8_lossy(&bytes);
        if page.matches(REGION).count() == 1 {
            let filled = format!("{REGION_OPEN}{notice}</div>");
            return (status, Html(page.replacen(REGION, &filled, 1))).into_response();
        }
    }
    let back = here.href(setup_id);
    match (Alone {
        notice: &notice,
        back: &back,
    })
    .render()
    {
        Ok(html) => (status, Html(html)).into_response(),
        Err(e) => fault(e),
    }
}
