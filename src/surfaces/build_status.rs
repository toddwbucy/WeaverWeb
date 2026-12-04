//! conforms: web-build-status-stands-behind-a-switch-off-by-default
//!
//! **The build-status switch** (Spec 2.8; the operator's design of
//! 2026-11-29, its grammar item 2, ratified the same day and revising the
//! ruling of 2026-11-16 that every pane carries its backing, healthy states
//! included). A pane's backing (`built`, `partly`, `unbuilt`) and each
//! stage's on the agent page's step bar stay in the page's text, but they
//! show only where the browser has turned the masthead's "Show build
//! status" switch on. Off is the default: a page drawn for a browser
//! without the cookie carries no attribute on its root, and the stylesheet
//! hides every backing mark under a root without it.
//!
//! **The server draws it**, as it draws the theme ([`super::theme`]): the
//! same layer reads the cookie and sets `data-build-status="shown"` on the
//! root and the switch's box checked before the page leaves, so no page is
//! drawn one way and then repainted. **No script of its own**: the box
//! posts through htmx on change and the answer reloads the page; without
//! htmx the form's button, drawn in `noscript`, posts the same.

use axum::Form;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

/// The cookie that keeps a browser's choice: `__Host-`, `Secure`,
/// `HttpOnly` and `SameSite=Strict` as the theme's, naming no person and
/// carrying nothing but [`SHOWN`].
pub const COOKIE: &str = "__Host-weaver_build_status";

/// The one value the cookie carries.
pub const SHOWN: &str = "shown";

const ATTRIBUTES: &str = "Secure; HttpOnly; SameSite=Strict; Path=/";
const KEPT_SECS: u64 = 365 * 24 * 60 * 60;

/// **Whether the browser has build status shown**: its cookie holding
/// [`SHOWN`], and anything else, or none, reads as off.
pub fn shown(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
        .any(|value| value == SHOWN)
}

/// **The choice set on a page's text**: where shown, the attribute on the
/// root and the switch's box checked. Off leaves the text as it is. A text
/// without either is left as it is.
pub fn apply(page: &str, shown: bool) -> String {
    const ROOT: &str = r#"<html lang="en""#;
    const BOX: &str = r#"<input type="checkbox" name="show" value="on""#;
    if !shown {
        return page.to_owned();
    }
    let out = page.replacen(ROOT, &format!(r#"{ROOT} data-build-status="{SHOWN}""#), 1);
    out.replacen(BOX, &format!("{BOX} checked"), 1)
}

/// The switch's post: `show=on` where the box is checked, nothing where it
/// is not.
#[derive(Deserialize)]
pub struct BuildStatusAsk {
    show: Option<String>,
}

/// **`POST /build-status`**: `show=on` keeps the choice in the browser's
/// cookie, and a post without `show` clears it, for whoever asks, with a
/// session or without, since it writes nothing but the browser's own
/// cookie. It passes the `Origin` check as every post does. From htmx it
/// answers 204 with `HX-Refresh`; from the form alone, a redirect to `/`.
/// Any other value is refused, 400, and nothing is kept.
pub async fn set(headers: HeaderMap, Form(ask): Form<BuildStatusAsk>) -> Response {
    let cookie = match ask.show.as_deref() {
        None => format!("{COOKIE}=; {ATTRIBUTES}; Max-Age=0"),
        Some("on") => format!("{COOKIE}={SHOWN}; {ATTRIBUTES}; Max-Age={KEPT_SECS}"),
        Some(_) => {
            return (
                StatusCode::BAD_REQUEST,
                "build status is shown with show=on, or hidden with no show",
            )
                .into_response();
        }
    };
    let cookie = HeaderValue::from_str(&cookie).expect("the switch's cookie is ASCII");
    let mut answer = if headers.contains_key("hx-request") {
        let mut answer = StatusCode::NO_CONTENT.into_response();
        answer
            .headers_mut()
            .insert("hx-refresh", HeaderValue::from_static("true"));
        answer
    } else {
        Redirect::to("/").into_response()
    };
    answer.headers_mut().insert(header::SET_COOKIE, cookie);
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(cookie: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, HeaderValue::from_str(cookie).unwrap());
        headers
    }

    /// **The choice is read from its cookie alone**, and anything but
    /// `shown` reads as off.
    #[test]
    fn build_status_is_read_from_its_cookie_and_anything_else_is_off() {
        assert!(!shown(&HeaderMap::new()));
        assert!(shown(&headers(
            "__Host-weaver_theme=light; __Host-weaver_build_status=shown"
        )));
        for odd in [
            "__Host-weaver_build_status=Shown",
            "__Host-weaver_build_status=on",
            "__Host-weaver_build_status=",
            "__Host-weaver_build_statusx=shown",
            "weaver_build_status=shown",
        ] {
            assert!(!shown(&headers(odd)), "{odd}");
        }
    }

    /// **Shown sets the root's attribute and checks the box, composed
    /// with a theme**; off leaves the page as it came.
    #[test]
    fn shown_marks_the_root_and_the_box_and_off_leaves_the_page() {
        let page = r#"<html lang="en" data-theme="light"><body><input type="checkbox" name="show" value="on" hx-post="/build-status"></body>"#;
        assert_eq!(apply(page, false), page);
        let drawn = apply(page, true);
        assert!(
            drawn.starts_with(r#"<html lang="en" data-build-status="shown" data-theme="light">"#),
            "{drawn}"
        );
        assert!(
            drawn.contains(r#"<input type="checkbox" name="show" value="on" checked hx-post"#),
            "{drawn}"
        );
    }
}
