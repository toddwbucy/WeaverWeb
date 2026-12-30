//! conforms: web-the-loop-pages-columns-are-kept-in-one-cookie-the-server-draws
//! conforms: web-the-loop-pages-bands-count-the-gaps
//!
//! **The Prepare state page's Claude Code panel's width, kept between
//! visits** (Spec 6.3, 6.4). The panel resizes by the gap beside it and
//! never folds. Its width is kept per browser in one cookie of its own,
//! `q<px>`, and **the server draws it**: `GET /loop/columns.css` answers the
//! cookie as `--claude-w` on `.prepare-grid`, which the page links after the
//! stylesheet. The templates carry no `style` attribute, so a width reaches
//! the page as a stylesheet's rule, never as markup. A cookie written while
//! the Board stood holds its columns' members too, which are passed over.
//!
//! **One write**, `POST /loop/columns`: a width or a reset, clamped or
//! refused here, so the cookie only ever holds what this module would draw.
//! `columns.js` posts it through htmx after a drag or a key. Like the
//! theme's, it names no person and writes nothing but the browser's own
//! cookie, and it passes the `Origin` check as every post does.

use axum::Form;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

/// The cookie that keeps a browser's columns: `__Host-`, `Secure`,
/// `HttpOnly` (no script reads it; the script posts) and `SameSite=Strict`.
pub const COOKIE: &str = "__Host-weaver_columns";

/// The cookie's attributes; a year, since a layout is a standing preference.
const ATTRIBUTES: &str = "Secure; HttpOnly; SameSite=Strict; Path=/";
const KEPT_SECS: u64 = 365 * 24 * 60 * 60;

/// **The panel's floor and ceiling**, in px: below 892px its 80 characters
/// break, and the ceiling keeps a stored width sane.
pub const CLAUDE: (u32, u32) = (892, 1600);

/// **A browser's columns**: the stored width, or none for the default.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Columns {
    /// The Prepare state page's Claude Code panel's width.
    pub prepare_claude: Option<u32>,
}

/// A width held to the panel's floor and ceiling.
fn clamped(width: u32) -> u32 {
    width.clamp(CLAUDE.0, CLAUDE.1)
}

impl Columns {
    /// **The cookie's value read**: dot-separated members, the width as
    /// `q<px>`, held to its bounds. Every other member is passed over, the
    /// Board's letters among them, so a browser's old cookie still reads and
    /// a hand edited one draws nothing this module would not.
    pub fn read(value: &str) -> Self {
        Self {
            prepare_claude: value
                .split('.')
                .filter_map(|member| member.strip_prefix('q')?.parse::<u32>().ok())
                .map(clamped)
                .next_back(),
        }
    }

    /// The cookie's value written, empty where nothing is kept.
    pub fn written(&self) -> String {
        self.prepare_claude
            .map(|w| format!("q{w}"))
            .unwrap_or_default()
    }

    /// **The custom property** on the page's grid, where a width is stored;
    /// else the stylesheet's own default stands.
    pub fn stylesheet(&self) -> String {
        let mut rule =
            String::from("/* The columns as this browser keeps them (surfaces::columns). */\n");
        if let Some(w) = self.prepare_claude {
            rule.push_str(&format!(
                "/* The Prepare state page's Claude Code panel. */\n.prepare-grid {{ --claude-w: {w}px; }}\n"
            ));
        }
        rule
    }
}

/// **The browser's columns**, from its cookie, the default where it holds
/// none.
pub fn kept(headers: &HeaderMap) -> Columns {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
        .map(Columns::read)
        .unwrap_or_default()
}

/// **`GET /loop/columns.css`**: the browser's columns as one rule, never
/// cached, since it follows the cookie.
pub async fn stylesheet(headers: HeaderMap) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        kept(&headers).stylesheet(),
    )
        .into_response()
}

/// The write's form: a width or a reset, and the page to go back to.
#[derive(Deserialize, Default)]
pub struct ColumnsAsk {
    /// The Prepare state page's Claude Code panel's width.
    #[serde(default, rename = "prepare-claude")]
    prepare_claude: Option<String>,
    #[serde(default)]
    reset: Option<String>,
    #[serde(default)]
    back: Option<String>,
}

/// What the write refuses, in words.
pub const REFUSED: &str = "a column's write is a width in px, or reset prepare-claude";

/// **The page a form goes back to**: the Prepare state page, at the
/// database's address or its own.
const PAGES: [&str; 2] = ["/loop", "/prepare"];

/// **The page a form goes back to**: `/agents/<ag->/loop` or
/// `/agents/<ag->/prepare` with an optional query of plain members, else
/// `/agents`, so the write never sends a browser elsewhere.
pub fn back_to(back: Option<&str>) -> String {
    let Some(back) = back else {
        return super::FIRST_PAGE.to_owned();
    };
    let (path, query) = back.split_once('?').unwrap_or((back, ""));
    let agent = path
        .strip_prefix("/agents/")
        .and_then(|rest| PAGES.iter().find_map(|page| rest.strip_suffix(page)));
    let plain = query
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"=&-_".contains(&b));
    match agent {
        Some(agent) if crate::store::identity::is_agent_id(agent) && plain => back.to_owned(),
        _ => super::FIRST_PAGE.to_owned(),
    }
}

/// The change one write asks, applied to the kept columns, or `None` where
/// any member is not one this module takes.
pub fn applied(mut columns: Columns, ask: &ColumnsAsk) -> Option<Columns> {
    match ask.prepare_claude.as_deref() {
        None | Some("") => {}
        Some(v) => columns.prepare_claude = Some(clamped(v.parse::<u32>().ok()?)),
    }
    match ask.reset.as_deref() {
        None | Some("") => {}
        Some("prepare-claude") => columns.prepare_claude = None,
        Some(_) => return None,
    }
    Some(columns)
}

/// **`POST /loop/columns`**: the change applied to the browser's kept
/// columns and the cookie written, cleared where nothing is kept. From
/// htmx (`columns.js`) it answers 204, the page already drawn as dragged;
/// from a form, 303 to the page it names. Anything else is refused,
/// 400, and nothing is kept.
pub async fn set(headers: HeaderMap, Form(ask): Form<ColumnsAsk>) -> Response {
    let Some(columns) = applied(kept(&headers), &ask) else {
        return (StatusCode::BAD_REQUEST, REFUSED).into_response();
    };
    let value = columns.written();
    let cookie = if value.is_empty() {
        format!("{COOKIE}=; {ATTRIBUTES}; Max-Age=0")
    } else {
        format!("{COOKIE}={value}; {ATTRIBUTES}; Max-Age={KEPT_SECS}")
    };
    let cookie = HeaderValue::from_str(&cookie).expect("the columns' cookie is ASCII");
    let mut answer = if headers.contains_key("hx-request") {
        StatusCode::NO_CONTENT.into_response()
    } else {
        Redirect::to(&back_to(ask.back.as_deref())).into_response()
    };
    answer.headers_mut().insert(header::SET_COOKIE, cookie);
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A form's pairs as the write's ask, no member escaped.
    fn asked(pairs: &str) -> ColumnsAsk {
        let mut ask = ColumnsAsk::default();
        for pair in pairs.split('&') {
            let (name, value) = pair.split_once('=').expect("a pair");
            let value = Some(value.to_owned());
            match name {
                "prepare-claude" => ask.prepare_claude = value,
                "reset" => ask.reset = value,
                "back" => ask.back = value,
                _ => panic!("{name}"),
            }
        }
        ask
    }

    fn headers(cookie: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, HeaderValue::from_str(cookie).unwrap());
        headers
    }

    /// **The cookie is read member by member and held to the bounds**: a
    /// width under its floor reads as the floor, one over its ceiling as the
    /// ceiling; the members a cookie kept while the Board stood, and any
    /// other it does not know, are passed over; and what it reads it writes
    /// back as it read it.
    ///
    /// Perturbation: read a width as given, and `q10` draws a panel of 10px.
    #[test]
    fn the_cookie_is_read_within_the_panels_bounds() {
        let c = kept(&headers(&format!(
            "other=1; {COOKIE}=l10.p500.d2000.c900.q1000.fl.fp.fd.o5.fo.x5.qz; more=2"
        )));
        assert_eq!(c.prepare_claude, Some(1000));
        assert_eq!(c.written(), "q1000");
        assert_eq!(Columns::read(&c.written()), c);
        assert_eq!(Columns::read("q10").prepare_claude, Some(CLAUDE.0));
        assert_eq!(Columns::read("q5000").prepare_claude, Some(CLAUDE.1));
        assert_eq!(Columns::read("c900.fp"), Columns::default());
        assert_eq!(kept(&headers("other=1")), Columns::default());
        assert!(
            c.stylesheet()
                .ends_with(".prepare-grid { --claude-w: 1000px; }\n")
        );
        assert!(!Columns::default().stylesheet().contains('{'));
    }

    /// **A write applies one change and refuses any other**: a width
    /// clamped, a reset; a width that is no number, or a reset of any other
    /// column, is refused. A form goes back to the agent's Prepare state
    /// page or its database's address, and nowhere else.
    ///
    /// Perturbation: take any word as a reset, and `reset=claude` is kept.
    #[test]
    fn a_write_applies_one_change_and_refuses_any_other() {
        let base = Columns::default();
        let c = applied(base.clone(), &asked("prepare-claude=5000")).unwrap();
        assert_eq!(c.prepare_claude, Some(CLAUDE.1));
        assert_eq!(applied(c, &asked("reset=prepare-claude")).unwrap(), base);
        for refused in ["prepare-claude=wide", "reset=claude", "reset=all"] {
            assert!(
                applied(base.clone(), &asked(refused)).is_none(),
                "{refused}"
            );
        }
        for page in [
            "/agents/ag-0123456789abcdef/prepare",
            "/agents/ag-0123456789abcdef/loop?database=open",
        ] {
            assert_eq!(back_to(Some(page)), page);
        }
        for elsewhere in [
            "/agents/ag-0123456789abcdef/prepare/entries",
            "//elsewhere/agents/ag-0123456789abcdef/loop",
            "/agents/x/loop",
            "/agents/ag-0123456789abcdef/loop?a=<b>",
        ] {
            assert_eq!(back_to(Some(elsewhere)), super::super::FIRST_PAGE);
        }
    }

    /// A rule: the at-rule it stands in, its selector, its declarations.
    type Rule = (String, String, Vec<(String, String)>);

    /// The stylesheet's rules, each with the at-rule it stands in (empty at
    /// the top level): its selector and its declarations, comments
    /// removed. The stylesheet nests one level, an at-rule's rules.
    fn rules(css: &str) -> Vec<Rule> {
        let mut text = String::new();
        let mut rest = css;
        while let Some(at) = rest.find("/*") {
            text.push_str(&rest[..at]);
            rest = rest[at..]
                .find("*/")
                .map_or("", |end| &rest[at + end + 2..]);
        }
        text.push_str(rest);
        let mut out = Vec::new();
        let mut context = String::new();
        let mut head = String::new();
        let mut depth = 0;
        let mut body = String::new();
        for c in text.chars() {
            match c {
                '{' => {
                    if head.trim_start().starts_with('@') && depth == 0 {
                        context = head.trim().to_string();
                        head.clear();
                    } else {
                        body.clear();
                    }
                    depth += 1;
                }
                '}' => {
                    depth -= 1;
                    let inner = depth == 1 || (depth == 0 && context.is_empty());
                    if !head.trim().is_empty() && inner {
                        let decls = body
                            .split(';')
                            .filter_map(|d| d.split_once(':'))
                            .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
                            .collect();
                        out.push((context.clone(), head.trim().to_string(), decls));
                    }
                    head.clear();
                    body.clear();
                    if depth == 0 {
                        context.clear();
                    }
                }
                _ if depth == 0 || (depth == 1 && !context.is_empty()) => head.push(c),
                _ => body.push(c),
            }
        }
        out
    }

    /// A length token's px from `tokens.css`.
    fn token(name: &str) -> u32 {
        let tokens = include_str!("../../docs/design/system/tokens.css");
        let at = tokens
            .find(&format!("  {name}: "))
            .unwrap_or_else(|| panic!("{name}"));
        let rest = &tokens[at + name.len() + 4..];
        rest[..rest.find("px;").expect("px")].parse().expect("a px")
    }

    /// **The panel's band counts the gap, and the floors are one set**: the
    /// page's grid takes its second column where the panes' floor, the gap
    /// and the panel's floor fit; the stylesheet's query names that width,
    /// its floor is this module's, and `columns.js` holds the same floor and
    /// ceiling, the panes' floor and the 16px step.
    ///
    /// Perturbation: start the second column at 2096px, and the stylesheet
    /// names no band at 2108px.
    #[test]
    fn the_band_counts_the_gap_and_the_floors_are_one_set() {
        let css = include_str!("../../docs/design/system/components/bundle.css");
        let script = include_str!("../../assets/surfaces/columns.js");
        let (claude, panes, gap) = (
            token("--claude-floor"),
            token("--board-floor"),
            token("--gap-w"),
        );
        assert_eq!(claude, CLAUDE.0);
        let band = panes + gap + claude;
        assert_eq!(band, 2108);
        assert!(css.contains(&format!("@container prepare (min-width: {band}px) {{")));
        assert!(rules(css).iter().any(|(context, selector, _)| {
            context.starts_with("@container prepare") && selector == ".prepare-claude"
        }));
        let line = format!("floor: {}, ceiling: {},", CLAUDE.0, CLAUDE.1);
        assert!(script.contains(&line), "{line}");
        assert!(script.contains(&format!("const PANES_FLOOR = {panes};")));
        assert!(script.contains(&format!("const STEP = {gap};")));
    }

    /// **`columns.js` has one write and asks nothing else**: its one request
    /// is htmx posting to `POST /loop/columns`; it opens no other channel and
    /// stores nothing in the browser; it draws a width as the grid's custom
    /// property; a double-click and Home reset; the arrows move the gap a
    /// step.
    ///
    /// Perturbation: post by `fetch`, and it fails.
    #[test]
    fn the_columns_module_has_one_write() {
        let script = include_str!("../../assets/surfaces/columns.js");
        assert_eq!(script.matches("window.htmx.ajax(").count(), 1);
        assert!(script.contains(
            "window.htmx.ajax(\"POST\", \"/loop/columns\", { values, swap: \"none\" });"
        ));
        for absent in [
            "fetch(",
            "XMLHttpRequest",
            "WebSocket",
            "EventSource",
            "localStorage",
            "sessionStorage",
            "document.cookie",
            "indexedDB",
            "sendBeacon",
            "eval(",
            ".submit(",
            "innerHTML",
        ] {
            assert!(!script.contains(absent), "{absent}");
        }
        for line in [
            "grid.style.setProperty(column.prop, `${width}px`);",
            "gap.addEventListener(\"dblclick\", (event) => {",
            "if (event.key === \"Home\") {",
            "if (event.key !== \"ArrowLeft\" && event.key !== \"ArrowRight\") return;",
        ] {
            assert!(script.contains(line), "{line}");
        }
        // **A reset draws the page root's default and supersedes a key's
        // pending write** (#339's review, 2026-12-05), and a drag supersedes
        // it too, so a reset is never undone by a write still waiting.
        let reset = &script[script.find("const reset = () => {").expect("reset")..];
        let reset = &reset[..reset.find("};").expect("its end")];
        for line in [
            "cancelKeep();",
            "getComputedStyle(document.documentElement).getPropertyValue(column.prop).trim();",
            "grid.style.setProperty(column.prop, fallback);",
            "keep({ reset: name });",
        ] {
            assert!(reset.contains(line), "reset: {line}");
        }
        assert!(reset.find("cancelKeep();") < reset.find("keep({ reset: name });"));
        let down = &script[script
            .find("gap.addEventListener(\"pointerdown\"")
            .expect("down")..];
        assert!(down[..down.find("held = {").expect("held")].contains("cancelKeep();"));
    }

    /// **The panel's log scrolls in its own box**: the log takes its room
    /// and scrolls, a file read beside it scrolls in its own, and the gap
    /// shows nothing at rest.
    ///
    /// Perturbation: take the log's `overflow-y`, and it fails.
    #[test]
    fn the_panels_log_scrolls_in_its_own_box() {
        let css = include_str!("../../docs/design/system/components/bundle.css");
        let all = rules(css);
        let top = |selector: &str, key: &str| -> Option<String> {
            all.iter()
                .filter(|(c, s, _)| c.is_empty() && s.trim() == selector)
                .filter_map(|(_, _, d)| {
                    d.iter()
                        .rev()
                        .find(|(k, _)| k == key)
                        .map(|(_, v)| v.clone())
                })
                .next_back()
        };
        assert_eq!(top(".strip-log", "overflow-y").as_deref(), Some("auto"));
        assert_eq!(top(".strip-log", "min-height").as_deref(), Some("0"));
        assert_eq!(top(".strip-log", "flex").as_deref(), Some("1"));
        assert_eq!(
            top(
                ".prepare-claude > #read-answer, .prepare-claude > #run-answer",
                "overflow-y"
            )
            .as_deref(),
            Some("auto")
        );
        assert_eq!(
            top(".loop-gap::before", "background").as_deref(),
            Some("transparent")
        );
    }

    /// **The write answers as its caller asks**: htmx 204 with the cookie,
    /// a form 303 to its page with the cookie, nothing kept clearing it,
    /// and a refused write 400 with no cookie.
    #[tokio::test]
    async fn the_write_answers_as_its_caller_asks() {
        let form = |pairs: &str| Form(asked(pairs));
        let mut hx = headers(&format!("{COOKIE}=l400"));
        hx.insert("hx-request", HeaderValue::from_static("true"));
        let answer = set(hx, form("prepare-claude=1000")).await;
        assert_eq!(answer.status(), StatusCode::NO_CONTENT);
        let cookie = answer.headers()[header::SET_COOKIE].to_str().unwrap();
        assert!(
            cookie.starts_with(&format!(
                "{COOKIE}=q1000; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age="
            )),
            "{cookie}"
        );

        let page = "/agents/ag-0123456789abcdef/prepare";
        let answer = set(
            headers(&format!("{COOKIE}=q1000.fl")),
            form(&format!("reset=prepare-claude&back={page}")),
        )
        .await;
        assert_eq!(answer.status(), StatusCode::SEE_OTHER);
        assert_eq!(answer.headers()[header::LOCATION], page);
        let cookie = answer.headers()[header::SET_COOKIE].to_str().unwrap();
        assert!(
            cookie.ends_with("Max-Age=0") && cookie.starts_with(&format!("{COOKIE}=;")),
            "{cookie}"
        );

        let answer = set(HeaderMap::new(), form("reset=claude")).await;
        assert_eq!(answer.status(), StatusCode::BAD_REQUEST);
        assert!(!answer.headers().contains_key(header::SET_COOKIE));
    }
}
