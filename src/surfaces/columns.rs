//! conforms: web-the-loop-pages-columns-are-kept-in-one-cookie-the-server-draws
//! conforms: web-the-loop-pages-bands-count-the-gaps
//! conforms: web-an-open-side-column-fills-its-track
//!
//! **The Loop page's columns, kept between visits** (Spec 6.3; the unified
//! design's LoopWide, child 3 of 2026-12-04). Each side column, Build,
//! Contract and Details (the operator's walk 3 of 2026-12-08), folds whole
//! to its rail and resizes by the gap beside it, and
//! the Claude column resizes and never folds. Their widths and folds are
//! kept per browser in one cookie of their own, and **the server draws
//! them**: `GET /loop/columns.css` answers the cookie as four custom
//! properties on the layout grid, `--loop-left-w`, `--loop-contract-w`,
//! `--loop-details-w` and `--claude-w`, which the Loop page
//! links after the stylesheet, and the page itself is drawn with the folds'
//! classes. **The Prepare state page's Claude Code panel keeps a width of
//! its own** (the operator's answer of 2026-12-11), `q<px>` in the same
//! cookie, drawn as `--claude-w` on `.prepare-grid`, so resizing the panel
//! on one page leaves the other's as it was. The templates carry no `style` attribute, so a width reaches the
//! page as a stylesheet's rule, never as markup.
//!
//! **One write**, `POST /loop/columns`: a width, a fold, an opening or a
//! reset, each clamped or refused here, so the cookie only ever holds what
//! this module would draw. `columns.js` posts it through htmx after a drag
//! or a key, and the page's fold and open forms post it without script,
//! answered 303 to the Loop page they came from. Like the theme's, it names
//! no person and writes nothing but the browser's own cookie, and it passes
//! the `Origin` check as every post does.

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

/// **Each resizable column's floor and ceiling**, in px. The floors are the
/// design's: Build at least 360px, Contract 480px (the panel's floor, the
/// Planner's note of 2026-12-04 after Todd's walk; Contract took the objects
/// column's and the panel's place on his walk of 2026-12-07), Details 360px
/// (the operator's walk 3 of 2026-12-08, its default too), and the Claude column
/// 892px, below which its 80 characters break. The ceilings keep a stored
/// width sane; a text column's lines stay under 760px whatever its width,
/// the rest becoming margin.
pub const LEFT: (u32, u32) = (360, 960);
pub const CONTRACT: (u32, u32) = (480, 1200);
pub const DETAILS: (u32, u32) = (360, 960);
pub const CLAUDE: (u32, u32) = (892, 1600);

/// **The side columns**, each folding whole to its rail (Todd's walk of
/// 2026-12-04, "the columns themselves are supposed to fold"): the word a
/// write names it by and its fold's cookie member. The board and the
/// Claude column never fold. **Contract keeps the panel's member**, `fp`,
/// and its width the panel's letter, `p`, so a browser's kept panel reads
/// as Contract; the objects column's `fo` and `o<px>`, from before Contract,
/// are passed over as any member this module does not know. **Details**,
/// the third, is `fd` and its width `d<px>`.
pub const SIDES: [(&str, &str); 3] = [("left", "fl"), ("contract", "fp"), ("details", "fd")];

/// Details' place in [`SIDES`].
const DETAILS_AT: usize = 2;

/// **A browser's columns**: each stored width, or none for the default,
/// and whether each side column is folded to its rail, in [`SIDES`]' order.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Columns {
    pub left: Option<u32>,
    pub contract: Option<u32>,
    pub details: Option<u32>,
    pub claude: Option<u32>,
    /// The Prepare state page's Claude Code panel's width.
    pub prepare_claude: Option<u32>,
    pub folds: [bool; 3],
}

/// A width held to its column's floor and ceiling.
fn clamped(width: u32, (floor, ceiling): (u32, u32)) -> u32 {
    width.clamp(floor, ceiling)
}

/// The side column a word names, by its place in [`SIDES`]: `objects` and
/// `panel`, the two columns Contract replaced, name Contract, so a page or a
/// script from before it folds and opens Contract.
fn side(word: &str) -> Option<usize> {
    let word = match word {
        "objects" | "panel" => "contract",
        word => word,
    };
    SIDES.iter().position(|(name, _)| *name == word)
}

/// A width's cookie letter, its custom property, its bounds and its kept
/// value.
type Width = (char, &'static str, (u32, u32), Option<u32>);

impl Columns {
    /// Each Loop page width's cookie letter, custom property, bounds and
    /// value.
    fn widths(&self) -> [Width; 4] {
        [
            ('l', "--loop-left-w", LEFT, self.left),
            ('p', "--loop-contract-w", CONTRACT, self.contract),
            ('d', "--loop-details-w", DETAILS, self.details),
            ('c', "--claude-w", CLAUDE, self.claude),
        ]
    }

    /// Every width's, the Prepare state page's panel's last.
    fn every_width(&self) -> [Width; 5] {
        let [l, p, d, c] = self.widths();
        [l, p, d, c, ('q', "--claude-w", CLAUDE, self.prepare_claude)]
    }

    /// The stored width a cookie letter names.
    fn width_mut(&mut self, letter: char) -> &mut Option<u32> {
        match letter {
            'l' => &mut self.left,
            'p' => &mut self.contract,
            'd' => &mut self.details,
            'q' => &mut self.prepare_claude,
            _ => &mut self.claude,
        }
    }

    /// **The cookie's value read**: dot-separated members, a width each as
    /// `l<px>`, `p<px>`, `d<px>` or `c<px>`, and a fold each as `fl`, `fp`
    /// or `fd` (the objects column's `o<px>` and `fo` passed over). A member it does not know is passed over, and a width is
    /// held to its column's bounds, so a hand edited cookie draws nothing
    /// this module would not.
    pub fn read(value: &str) -> Self {
        let mut columns = Self::default();
        for member in value.split('.') {
            if let Some(at) = SIDES.iter().position(|(_, m)| *m == member) {
                columns.folds[at] = true;
                continue;
            }
            let mut chars = member.chars();
            let (Some(letter), Ok(w)) = (chars.next(), chars.as_str().parse::<u32>()) else {
                continue;
            };
            if let Some((_, _, bounds, _)) = columns
                .every_width()
                .into_iter()
                .find(|(l, ..)| *l == letter)
            {
                *columns.width_mut(letter) = Some(clamped(w, bounds));
            }
        }
        columns
    }

    /// The cookie's value written, empty where nothing is kept.
    pub fn written(&self) -> String {
        let mut members: Vec<String> = self
            .every_width()
            .into_iter()
            .filter_map(|(letter, _, _, w)| w.map(|w| format!("{letter}{w}")))
            .collect();
        for (at, (_, member)) in SIDES.iter().enumerate() {
            if self.folds[at] {
                members.push((*member).to_owned());
            }
        }
        members.join(".")
    }

    /// **The four custom properties** on the layout grid, a stored width
    /// each, a default where none is stored left to the stylesheet's own.
    pub fn stylesheet(&self) -> String {
        let mut rule = String::from(
            "/* The Loop page's columns as this browser keeps them (surfaces::columns). */\n.loop-grid {",
        );
        for (_, name, _, width) in self.widths() {
            if let Some(w) = width {
                rule.push_str(&format!(" {name}: {w}px;"));
            }
        }
        rule.push_str(" }\n");
        if let Some(w) = self.prepare_claude {
            rule.push_str(&format!(
                "/* The Prepare state page's Claude Code panel. */\n.prepare-grid {{ --claude-w: {w}px; }}\n"
            ));
        }
        rule
    }

    /// **The folds' classes as the page draws them** (the Planner's answer
    /// of 2026-12-08): Details stands folded where the selection has
    /// nothing to set, whatever is kept, and the kept fold and width stand
    /// for the next selection that has something.
    pub fn drawn(&self, nothing_to_set: bool) -> String {
        let mut drawn = self.clone();
        drawn.folds[DETAILS_AT] |= nothing_to_set;
        drawn.classes()
    }

    /// The folds' classes on the layout grid, each with its leading space.
    pub fn classes(&self) -> String {
        SIDES
            .iter()
            .enumerate()
            .filter(|(at, _)| self.folds[*at])
            .map(|(_, (name, _))| format!(" fold-{name}"))
            .collect()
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

/// The write's form: any of a width, a fold, an opening or a reset, and
/// the Loop page to go back to.
#[derive(Deserialize, Default)]
pub struct ColumnsAsk {
    #[serde(default)]
    left: Option<String>,
    #[serde(default)]
    contract: Option<String>,
    #[serde(default)]
    details: Option<String>,
    #[serde(default)]
    objects: Option<String>,
    #[serde(default)]
    panel: Option<String>,
    #[serde(default)]
    claude: Option<String>,
    /// The Prepare state page's Claude Code panel's width.
    #[serde(default, rename = "prepare-claude")]
    prepare_claude: Option<String>,
    #[serde(default)]
    fold: Option<String>,
    #[serde(default)]
    open: Option<String>,
    #[serde(default)]
    reset: Option<String>,
    #[serde(default)]
    back: Option<String>,
}

/// What the write refuses, in words.
pub const REFUSED: &str = "a column's write is a width in px, fold or open left, contract or details, or reset a column or all";

/// **The page a form goes back to**: the Loop page, or the Prepare state
/// page, whose Claude Code panel resizes too.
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
    // A width named `panel`, the column Contract replaced at the same
    // floor, is Contract's; one named `objects`, whose floor Contract does not
    // share, is passed over where it is a number, so a script from before
    // Contract is not refused for it, and refused where it is not, as any
    // width.
    if !matches!(ask.objects.as_deref(), None | Some("")) {
        ask.objects.as_deref()?.parse::<u32>().ok()?;
    }
    for (value, letter, bounds) in [
        (&ask.left, 'l', LEFT),
        (&ask.panel, 'p', CONTRACT),
        (&ask.contract, 'p', CONTRACT),
        (&ask.details, 'd', DETAILS),
        (&ask.claude, 'c', CLAUDE),
        (&ask.prepare_claude, 'q', CLAUDE),
    ] {
        match value.as_deref() {
            None | Some("") => {}
            Some(v) => *columns.width_mut(letter) = Some(clamped(v.parse::<u32>().ok()?, bounds)),
        }
    }
    for (value, folded) in [(&ask.fold, true), (&ask.open, false)] {
        match value.as_deref() {
            None | Some("") => {}
            Some(word) => columns.folds[side(word)?] = folded,
        }
    }
    match ask.reset.as_deref() {
        None | Some("") => {}
        Some("all") => columns = Columns::default(),
        Some(word) => {
            let letter = match word {
                "left" => 'l',
                "contract" | "objects" | "panel" => 'p',
                "details" => 'd',
                "claude" => 'c',
                "prepare-claude" => 'q',
                _ => return None,
            };
            *columns.width_mut(letter) = None;
        }
    }
    Some(columns)
}

/// **`POST /loop/columns`**: the change applied to the browser's kept
/// columns and the cookie written, cleared where nothing is kept. From
/// htmx (`columns.js`) it answers 204, the page already drawn as dragged;
/// from a form, 303 to the Loop page it names. Anything else is refused,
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
                "left" => ask.left = value,
                "contract" => ask.contract = value,
                "details" => ask.details = value,
                "objects" => ask.objects = value,
                "panel" => ask.panel = value,
                "claude" => ask.claude = value,
                "prepare-claude" => ask.prepare_claude = value,
                "fold" => ask.fold = value,
                "open" => ask.open = value,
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
    /// width under its floor reads as the floor, one over its ceiling as
    /// the ceiling, a member it does not know is passed over, and what it
    /// reads it writes back as it read it.
    ///
    /// Perturbation: read a width as given, and `l10` draws a left column
    /// of 10px.
    #[test]
    fn the_cookie_is_read_within_each_columns_bounds() {
        let c = kept(&headers(&format!(
            "other=1; {COOKIE}=l10.p500.d2000.c900.fp.fd.x5.lz.fr; more=2"
        )));
        assert_eq!(
            c,
            Columns {
                left: Some(LEFT.0),
                contract: Some(500),
                details: Some(DETAILS.1),
                claude: Some(900),
                prepare_claude: None,
                folds: [false, true, true],
            }
        );
        assert_eq!(c.written(), "l360.p500.d960.c900.fp.fd");
        assert_eq!(Columns::read(&c.written()), c);
        assert_eq!(kept(&headers("other=1")), Columns::default());
        assert_eq!(c.classes(), " fold-contract fold-details");
        assert_eq!(
            c.stylesheet(),
            "/* The Loop page's columns as this browser keeps them (surfaces::columns). */\n.loop-grid { --loop-left-w: 360px; --loop-contract-w: 500px; --loop-details-w: 960px; --claude-w: 900px; }\n"
        );
        assert_eq!(
            Columns::default().stylesheet().lines().nth(1),
            Some(".loop-grid { }")
        );
    }

    /// **Details stands folded where the selection has nothing to set**
    /// (the Planner's answer of 2026-12-08): the page draws Details folded
    /// with nothing to set whatever is kept, and as kept where something is;
    /// the kept columns themselves are not changed, so the kept fold and
    /// width stand for the next selection that has something.
    ///
    /// Perturbation: draw the kept folds alone, and a page with nothing to
    /// set draws Details open.
    #[test]
    fn details_stands_folded_where_nothing_is_set() {
        let open = Columns {
            details: Some(500),
            ..Columns::default()
        };
        assert_eq!(open.drawn(true), " fold-details");
        assert_eq!(open.drawn(false), "");
        assert_eq!(open.written(), "d500", "nothing kept is changed");
        let folded = Columns::read("fp.fd");
        assert_eq!(folded.drawn(false), " fold-contract fold-details");
        assert_eq!(folded.drawn(true), " fold-contract fold-details");
    }

    /// **A write applies one change and refuses any other**: a width
    /// clamped, a fold and an opening of each side column, a reset of one
    /// column or all; a width that is no number, or a fold of the Claude
    /// column, which never folds, is refused.
    ///
    /// Perturbation: take any word as a fold, and `fold=claude` is kept.
    #[test]
    fn a_write_applies_one_change_and_refuses_any_other() {
        let ask = asked;
        let base = Columns::default();
        let c = applied(
            base.clone(),
            &ask("left=500&contract=2000&details=100&claude="),
        )
        .unwrap();
        assert_eq!(
            (c.left, c.contract, c.details, c.claude),
            (Some(500), Some(1200), Some(360), None)
        );
        let c = applied(c, &ask("fold=left")).unwrap();
        assert_eq!(c.folds, [true, false, false]);
        let c = applied(c, &ask("open=left&fold=contract")).unwrap();
        assert_eq!(c.folds, [false, true, false]);
        assert_eq!(c.classes(), " fold-contract");
        let c = applied(c, &ask("fold=details")).unwrap();
        assert_eq!(c.classes(), " fold-contract fold-details");
        let c = applied(c, &ask("open=details")).unwrap();
        assert_eq!(c.folds, [false, true, false]);
        let c = applied(c, &ask("reset=left")).unwrap();
        assert_eq!(c.left, None);
        let c = applied(c, &ask("reset=contract")).unwrap();
        assert_eq!(c.contract, None);
        let c = applied(c, &ask("reset=details")).unwrap();
        assert_eq!(c.details, None);
        assert_eq!(applied(c, &ask("reset=all")).unwrap(), base);
        for refused in [
            "left=wide",
            "fold=claude",
            "fold=right",
            "open=middle",
            "reset=board",
        ] {
            assert!(applied(base.clone(), &ask(refused)).is_none(), "{refused}");
        }
    }

    /// **A browser's columns from before Contract still read** (Todd's walk
    /// of 2026-12-07, the objects column and the panel became one column,
    /// named Contract since the operator's walk 3 of 2026-12-08): a
    /// kept panel's width and fold are Contract's, a kept objects column's
    /// width and fold are passed over, and a write from a page or a script
    /// from before Contract folds, opens or resets Contract by either word,
    /// and resizes it by `panel`; a width named `objects` leaves Contract as
    /// it was where it is a number and is refused where it is not.
    ///
    /// Perturbation: drop the two old words from `side`, and `fold=panel` is
    /// refused.
    #[test]
    fn a_browsers_columns_from_before_details_still_read() {
        let c = Columns::read("l400.o700.p600.c900.fo.fp");
        assert_eq!(
            c,
            Columns {
                left: Some(400),
                contract: Some(600),
                details: None,
                claude: Some(900),
                prepare_claude: None,
                folds: [false, true, false],
            }
        );
        assert_eq!(c.written(), "l400.p600.c900.fp");
        assert_eq!(Columns::read("fo").folds, [false, false, false]);
        let ask = asked;
        let base = Columns::default();
        assert_eq!(
            applied(base.clone(), &ask("fold=panel")).unwrap().folds,
            [false, true, false]
        );
        assert_eq!(
            applied(base.clone(), &ask("fold=objects")).unwrap().folds,
            [false, true, false]
        );
        let folded = applied(base.clone(), &ask("fold=contract")).unwrap();
        assert_eq!(
            applied(folded.clone(), &ask("open=objects")).unwrap().folds,
            [false, false, false]
        );
        assert_eq!(
            applied(folded, &ask("open=panel")).unwrap().folds,
            [false, false, false]
        );
        assert_eq!(
            applied(base.clone(), &ask("panel=700")).unwrap().contract,
            Some(700)
        );
        assert_eq!(applied(base.clone(), &ask("objects=700")).unwrap(), base);
        let kept = applied(base.clone(), &ask("contract=700")).unwrap();
        assert_eq!(applied(kept, &ask("reset=objects")).unwrap(), base);
        assert!(applied(base, &ask("objects=wide")).is_none());
    }

    /// **A form goes back to a Loop page alone**: an agent's Loop page,
    /// with a plain query, is kept; any other address, another host among
    /// them, sends the browser to the Agents list.
    ///
    /// Perturbation: keep any address, and `//elsewhere` is kept.
    #[test]
    fn a_form_goes_back_to_a_loop_page_alone() {
        let page = "/agents/ag-0123456789abcdef/loop";
        assert_eq!(back_to(Some(page)), page);
        let selected = format!("{page}?object=ob-0123456789abcdef&strip=talk");
        assert_eq!(back_to(Some(&selected)), selected);
        for elsewhere in [
            "//elsewhere/agents/ag-0123456789abcdef/loop",
            "/agents/ag-0123456789abcdef/loop/panes",
            "/agents/x/loop",
            "/agents/ag-0123456789abcdef/loop?a=<b>",
            "https://elsewhere/",
        ] {
            assert_eq!(
                back_to(Some(elsewhere)),
                super::super::FIRST_PAGE,
                "{elsewhere}"
            );
        }
        assert_eq!(back_to(None), super::super::FIRST_PAGE);
    }

    /// **The Prepare state page's panel keeps a width of its own** (the
    /// operator's answer of 2026-12-11): `prepare-claude` is written as
    /// `q`, within Claude Code's bounds, and read back; it is drawn as
    /// `--claude-w` on `.prepare-grid` alone, so the Loop page's rule and
    /// its `c` are as before; `reset=prepare-claude` drops it alone; and
    /// a form goes back to the agent's Prepare state page too.
    ///
    /// Perturbation (measured 2026-12-11): keep the Prepare page's width in
    /// `c`, and resizing it moves the Loop page's.
    #[test]
    fn the_prepare_pages_panel_keeps_a_width_of_its_own() {
        let ask = asked;
        let loop_kept = Columns {
            claude: Some(900),
            ..Columns::default()
        };
        let both = applied(loop_kept.clone(), &ask("prepare-claude=1000")).unwrap();
        assert_eq!((both.claude, both.prepare_claude), (Some(900), Some(1000)));
        assert_eq!(both.written(), "c900.q1000");
        assert_eq!(Columns::read(&both.written()), both);
        assert_eq!(
            applied(Columns::default(), &ask("prepare-claude=5000"))
                .unwrap()
                .prepare_claude,
            Some(CLAUDE.1)
        );
        let css = both.stylesheet();
        assert!(css.contains(".loop-grid { --claude-w: 900px; }\n"), "{css}");
        assert!(
            css.ends_with(".prepare-grid { --claude-w: 1000px; }\n"),
            "{css}"
        );
        assert_eq!(
            loop_kept.stylesheet(),
            "/* The Loop page's columns as this browser keeps them (surfaces::columns). */\n.loop-grid { --claude-w: 900px; }\n"
        );
        assert_eq!(
            applied(both, &ask("reset=prepare-claude")).unwrap(),
            loop_kept
        );
        let page = "/agents/ag-0123456789abcdef/prepare";
        assert_eq!(back_to(Some(page)), page);
        assert_eq!(
            back_to(Some("/agents/ag-0123456789abcdef/prepare/entries")),
            super::super::FIRST_PAGE
        );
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

    /// Whether a selector's list names the element of class `class` itself,
    /// as the last compound of one of its selectors, and not a descendant.
    fn targets(selector: &str, class: &str) -> bool {
        selector.split(',').any(|one| {
            let last = one.rsplit([' ', '>']).find(|p| !p.is_empty()).unwrap_or("");
            last.split(['.', ':'])
                .skip(1)
                .any(|name| name == &class[1..])
        })
    }

    /// **An open side column fills its track** (the Planner's browser
    /// reading of release 98a29e0c, 2026-12-04: the panel stood 123px wide
    /// inside its 480px track, its facts one word a line, since the
    /// drawer's `justify-self: end` stayed on it with its width `auto`).
    /// Wherever a block of the stylesheet places a side column in its own
    /// track (`grid-area` its own name), the same block draws it at
    /// `justify-self: stretch` and `width: auto`, so it is its track's
    /// width and never its content's. **Any other `justify-self` on a side
    /// column is the drawer's**: at the top level, over the board's area,
    /// in a rule that gives it its own width, so it cannot shrink to its
    /// content either. A fold sets nothing on a column; its rail is its
    /// own element.
    ///
    /// Perturbation: take `justify-self: stretch` out of the wide grid's
    /// rule for Details, and Details in the 3072px band is named.
    #[test]
    fn an_open_side_column_fills_its_track() {
        let css = include_str!("../../docs/design/system/components/bundle.css");
        let all = rules(css);
        assert!(all.len() > 100, "{} rules read", all.len());
        let value = |decls: &[(String, String)], key: &str| {
            decls
                .iter()
                .rev()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
        };
        let mut placed = 0;
        for (class, track) in [
            (".loop-left", "left"),
            (".loop-contract", "contract"),
            (".loop-details", "details"),
        ] {
            for (context, selector, decls) in &all {
                if !targets(selector, class) {
                    continue;
                }
                if value(decls, "grid-area").as_deref() == Some(track) {
                    placed += 1;
                    let mine = all
                        .iter()
                        .filter(|(c, s, _)| c == context && targets(s, class));
                    let (mut stretch, mut auto) = (false, false);
                    for (_, _, d) in mine {
                        stretch |= value(d, "justify-self").as_deref() == Some("stretch");
                        auto |= value(d, "width").as_deref() == Some("auto");
                    }
                    assert!(
                        stretch && auto,
                        "{class} in its track under `{context}` is not stretched to it \
                         (justify-self stretch {stretch}, width auto {auto})"
                    );
                }
                if let Some(justify) = value(decls, "justify-self")
                    && justify != "stretch"
                {
                    let width = value(decls, "width").unwrap_or_default();
                    assert!(
                        context.is_empty() && width.starts_with("min("),
                        "{class}: justify-self {justify} under `{context}` with width `{width}` \
                         is not the drawer's"
                    );
                }
            }
        }
        // Build in its band, Contract and Details in theirs, and all three
        // at 760px.
        assert_eq!(placed, 6, "the side columns placed in their own tracks");
    }

    /// **A folded column's open control fills its rail** (#339's review,
    /// 2026-12-05): the rail's button takes `height: auto`, so the global
    /// button height does not hold it short inside the row-direction form
    /// that shows it, and its name, count and padding stand inside it.
    ///
    /// Perturbation (measured 2026-12-05): drop `height: auto` from the
    /// rail's rule, and the button keeps the global height.
    #[test]
    fn a_folded_columns_open_control_fills_its_rail() {
        let css = include_str!("../../docs/design/system/components/bundle.css");
        let heights: Vec<String> = rules(css)
            .into_iter()
            .filter(|(_, selector, _)| {
                selector
                    .split(',')
                    .any(|one| one.trim() == ".loop-rail button")
            })
            .filter_map(|(_, _, decls)| {
                decls
                    .into_iter()
                    .rev()
                    .find(|(k, _)| k == "height")
                    .map(|(_, v)| v)
            })
            .collect();
        assert_eq!(
            heights.last().map(String::as_str),
            Some("auto"),
            "{heights:?}"
        );
    }

    /// **The page's floor keeps the board's row** (the review of
    /// 2026-12-05: at 1366 x 700 the grid stood at its old 560px floor,
    /// the head, a timeline at its 240px cap and the 260px strip left the
    /// board's row 6px, and the drawers opened over it no taller). In the
    /// laptop pattern the floor is the head, the board's row at its least,
    /// the strip and the window's two 16px edge rows; in the wide band,
    /// where the strip is a column, the head, the board's row and the two
    /// edge rows. No timeline row stands: the One turn box left the board
    /// on the operator's walk 3 of 2026-12-08. With the head at its least,
    /// the board's row keeps 240px at the floor.
    ///
    /// Perturbation (measured 2026-12-05): put back `min-height: 560px`,
    /// and the board's row at the floor is 4px with the head at its least.
    /// Perturbation (child 4 of the board as the harness, 2026-12-08): put
    /// the timeline's row back in the grid's rows, and the grid holds a row
    /// the floor does not count.
    #[test]
    fn the_pages_floor_keeps_the_boards_row() {
        let css = include_str!("../../docs/design/system/components/bundle.css");
        let all = rules(css);
        let decl = |context: &str, key: &str| -> Vec<String> {
            all.iter()
                .filter(|(c, s, _)| c == context && s.trim() == ".loop-grid")
                .filter_map(|(_, _, d)| {
                    d.iter()
                        .rev()
                        .find(|(k, _)| k == key)
                        .map(|(_, v)| v.clone())
                })
                .collect()
        };
        let px = |name: &str| -> u32 {
            decl("", name)
                .last()
                .unwrap_or_else(|| panic!("{name}"))
                .strip_suffix("px")
                .expect("px")
                .parse()
                .expect("a px")
        };
        let (head, row) = (px("--head-least"), px("--board-row-least"));
        let strip = token("--loop-strip-h");
        let floor = |v: &str| -> u32 {
            if let Some(n) = v.strip_suffix("px").and_then(|n| n.parse().ok()) {
                return n;
            }
            v.strip_prefix("calc(")
                .and_then(|v| v.strip_suffix(')'))
                .unwrap_or_else(|| panic!("{v}"))
                .split(" + ")
                .map(|term| match term {
                    "var(--head-least)" => head,
                    "var(--board-row-least)" => row,
                    "var(--loop-strip-h)" => strip,
                    "var(--gap-w)" => token("--gap-w"),
                    other => panic!("{other}"),
                })
                .sum()
        };
        let laptop = floor(decl("", "min-height").last().expect("the laptop floor"));
        assert!(row >= 240, "{row}");
        // The window's edge rows, under the head and at the foot (the
        // look's walk of 2026-12-07).
        let edges = 2 * token("--gap-w");
        assert_eq!(
            laptop - head - strip - edges,
            row,
            "the board's row at the laptop floor"
        );
        let wide = floor(
            decl("@container fit (min-width: 3072px)", "min-height")
                .last()
                .expect("the wide floor"),
        );
        assert_eq!(
            wide - head - edges,
            row,
            "the board's row at the wide floor"
        );
        // **No timeline row stands** (child 4 of the board as the harness):
        // the grid's rows are the head, its edge, the board's, the strip's
        // and the foot's, each the floor counts.
        assert_eq!(
            decl("", "grid-template-rows").last().map(String::as_str),
            Some("auto var(--gap-w) minmax(0, 1fr) auto var(--gap-w)")
        );
        assert_eq!(
            decl("@container fit (min-width: 3072px)", "grid-template-rows")
                .last()
                .map(String::as_str),
            Some("auto var(--gap-w) minmax(0, 1fr) 0px var(--gap-w)")
        );
        assert!(!css.contains("timeline\""), "no grid area named timeline");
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

    /// **The bands count the gaps, and the floors are one set** (the
    /// Planner's notes of 2026-12-04): the wide grid starts where Build's
    /// rail, the board's floor, Contract's, Details' and the Claude
    /// column's fit with the four 16px gaps and the window's two 16px edges
    /// (the look's walks of 2026-12-07; Details by the operator's walk 3 of
    /// 2026-12-08), and Build stands as a column where its floor fits in
    /// its rail's place; both are measured against the page's width and
    /// what a folded Contract and a folded or empty Details (each its floor
    /// less the rail) give back, so a fold lowers each band by what it gave.
    /// The stylesheet's queries name exactly those widths, its floors are
    /// this module's, each column's default width is its floor, and
    /// `columns.js` holds the same floors and ceilings, the board's floor
    /// and the 16px step.
    ///
    /// Perturbation: start the wide grid at 2696px, as before Details, and
    /// the stylesheet names no band at 3072px.
    #[test]
    fn the_bands_count_the_gaps_and_the_floors_are_one_set() {
        let css = include_str!("../../docs/design/system/components/bundle.css");
        let script = include_str!("../../assets/surfaces/columns.js");
        let (left, contract, details, claude, board) = (
            token("--loop-left-floor"),
            token("--loop-contract-floor"),
            token("--loop-details-floor"),
            token("--claude-floor"),
            token("--board-floor"),
        );
        let (rail, gap) = (token("--rail-w"), token("--gap-w"));
        assert_eq!(
            (left, contract, details, claude),
            (LEFT.0, CONTRACT.0, DETAILS.0, CLAUDE.0)
        );
        assert_eq!(
            (
                token("--loop-left-w"),
                token("--loop-contract-w"),
                token("--loop-details-w"),
                token("--claude-w")
            ),
            (left, contract, details, claude),
            "each default its floor"
        );
        assert_eq!((rail, gap), (44, 16));
        let wide = rail + board + contract + details + claude + 4 * gap + 2 * gap;
        let build = wide - rail + left;
        assert_eq!((wide, build), (3072, 3388));
        for query in [wide, build] {
            assert!(
                css.contains(&format!("@container fit (min-width: {query}px) {{")),
                "{query}"
            );
        }
        for given in [
            ".loop-page.fold-contract { --given-contract: calc(var(--loop-contract-floor) - var(--rail-w)); }",
            ".loop-page.fold-details { --given-details: calc(var(--loop-details-floor) - var(--rail-w)); }",
            ".loop-fit { container: fit / inline-size; width: calc(100% + var(--given-contract) + var(--given-details)); }",
            "width: calc(100% - var(--given-contract) - var(--given-details));",
        ] {
            assert!(css.contains(given), "{given}");
        }
        // **The wide grid with Details folded or empty, and with Contract
        // folded too**, as Spec 6.3 names them; at 2560px with every side
        // column folded, a 1440px board.
        assert_eq!(wide - (details - rail), 2756);
        assert_eq!(wide - (details - rail) - (contract - rail), 2320);
        assert_eq!(2560 - (3 * rail + claude + 4 * gap + 2 * gap), 1440);
        for (name, (floor, ceiling), folds) in [
            ("left", LEFT, true),
            ("contract", CONTRACT, true),
            ("details", DETAILS, true),
            ("claude", CLAUDE, false),
        ] {
            let line = format!("floor: {floor}, ceiling: {ceiling}, folds: {folds},");
            assert!(
                script.lines().any(
                    |l| l.trim_start().starts_with(&format!("{name}: {{")) && l.contains(&line)
                ),
                "{name}: {line}"
            );
        }
        assert!(script.contains(&format!("const BOARD_FLOOR = {board};")));
        assert!(script.contains(&format!("const STEP = {gap};")));
    }

    /// **No rule stands between columns, and each column is one pane**
    /// (the look's walk of 2026-12-07): every block that draws a side column
    /// or the wide Claude column draws a border all round, never on one side
    /// alone, and the side columns and the wide Claude column take the
    /// floating panel's corner; a gap draws nothing at rest; the grid's
    /// first and last tracks are the window's 16px edges.
    ///
    /// Perturbation: give Contract `border-left: 1px solid var(--line)`, and
    /// it fails.
    #[test]
    fn no_rule_stands_between_columns_and_each_column_is_one_pane() {
        let css = include_str!("../../docs/design/system/components/bundle.css");
        let all = rules(css);
        let value = |decls: &[(String, String)], key: &str| {
            decls
                .iter()
                .rev()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
        };
        for class in [
            ".loop-left",
            ".loop-contract",
            ".loop-details",
            ".loop-strip",
        ] {
            for (context, selector, decls) in &all {
                if !targets(selector, class) {
                    continue;
                }
                for side in ["border-left", "border-right", "border-top", "border-bottom"] {
                    if let Some(v) = value(decls, side) {
                        assert!(
                            class == ".loop-strip" && context.is_empty() && side == "border-top",
                            "{class} under `{context}` draws {side}: {v}, a rule between columns"
                        );
                    }
                }
            }
        }
        let pane = all
            .iter()
            .find(|(c, s, _)| {
                c.is_empty() && s.trim() == ".loop-left, .loop-contract, .loop-details"
            })
            .map(|(_, _, d)| d.clone())
            .expect("the side columns' rule");
        assert_eq!(
            value(&pane, "border").as_deref(),
            Some("1px solid var(--line)")
        );
        assert_eq!(
            value(&pane, "border-radius").as_deref(),
            Some("var(--r-panel)")
        );
        let claude = all
            .iter()
            .find(|(c, s, _)| {
                c == "@container fit (min-width: 3072px)" && s.trim() == ".loop-strip"
            })
            .map(|(_, _, d)| d.clone())
            .expect("the wide Claude column's rule");
        assert_eq!(
            value(&claude, "border").as_deref(),
            Some("1px solid var(--line)")
        );
        assert_eq!(
            value(&claude, "border-radius").as_deref(),
            Some("var(--r-panel)")
        );
        let gap = all
            .iter()
            .find(|(c, s, _)| c.is_empty() && s.trim() == ".loop-gap::before")
            .map(|(_, _, d)| d.clone())
            .expect("the gap's line");
        assert_eq!(value(&gap, "background").as_deref(), Some("transparent"));
        let grid = all
            .iter()
            .filter(|(c, s, _)| c.is_empty() && s.trim() == ".loop-grid")
            .find_map(|(_, _, d)| value(d, "grid-template-columns"))
            .expect("the grid's tracks");
        let tracks: Vec<&str> = grid.split_whitespace().collect();
        assert_eq!(
            (tracks.first().copied(), tracks.last().copied()),
            (Some("var(--gap-w)"), Some("var(--gap-w)")),
            "{grid}"
        );
    }

    /// **Every panel scrolls its own body** (Todd's walk of release
    /// bdbde0ca, 2026-12-07: "the pieces column has no vertical scrolling so
    /// when all the cards are expanded we loose content"). Each link of the
    /// chain is pinned: the grid's height is the window's, its children may
    /// shrink below their content, a side panel is its header over a body
    /// in `auto minmax(0, 1fr)` and clips, and its body scrolls; the Claude
    /// column is a flex column whose log takes the rest and scrolls. At
    /// 760px alone the page scrolls instead and every body stands at its
    /// full height. So with every card open, at any window height, the
    /// foot of each panel is reached by its own scroll.
    ///
    /// A body's rows are as tall as their cards (walk 2, 2026-12-07: the
    /// Build column still clipped every open card). A card clips, which
    /// makes it a scroll container, and a grid item that is one has an
    /// automatic least height of 0: in `auto` rows the body's own height
    /// squeezed the cards, each clipped its foot, and the body never
    /// overflowed, so its scroll had nothing to scroll. Both side columns
    /// hold their cards in a `.column-body`, and no band sizes its rows
    /// otherwise.
    ///
    /// Perturbation: take `overflow-y: auto` off `.column-body`, and it
    /// fails; take `grid-auto-rows: max-content` off it, and it fails.
    #[test]
    fn every_panel_scrolls_its_own_body() {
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
        assert!(
            top(".loop-grid", "height").is_some_and(|h| h.starts_with("calc(100dvh")),
            "the grid's height is the window's"
        );
        assert_eq!(top(".loop-grid > *", "min-height").as_deref(), Some("0"));
        let pane = ".loop-left, .loop-contract, .loop-details";
        assert_eq!(
            top(pane, "grid-template-rows").as_deref(),
            Some("auto minmax(0, 1fr)")
        );
        assert_eq!(top(pane, "overflow").as_deref(), Some("hidden"));
        assert_eq!(top(".column-body", "overflow-y").as_deref(), Some("auto"));
        assert_eq!(top(".column-body", "min-height").as_deref(), Some("0"));
        let card = top(".loop-box", "overflow");
        let squeezable = !matches!(card.as_deref(), None | Some("visible") | Some("clip"));
        assert!(
            !squeezable || top(".column-body", "grid-auto-rows").as_deref() == Some("max-content"),
            "a card with overflow {card:?} squeezes in `auto` rows: the body's rows are max-content"
        );
        let page = include_str!("templates/agent_board.html");
        for side in [
            "<aside class=\"loop-left\"",
            "<aside class=\"loop-contract\"",
            "<aside class=\"loop-details\"",
        ] {
            let at = page.find(side).expect(side);
            let aside = &page[at..at + page[at..].find("</aside>").expect("its end")];
            assert!(
                aside.contains("<div class=\"column-body\">"),
                "{side} holds a body"
            );
        }
        assert_eq!(top(".loop-strip", "display").as_deref(), Some("flex"));
        assert_eq!(
            top(".loop-strip", "flex-direction").as_deref(),
            Some("column")
        );
        assert_eq!(top(".strip-log", "overflow-y").as_deref(), Some("auto"));
        assert_eq!(top(".strip-log", "min-height").as_deref(), Some("0"));
        assert_eq!(top(".strip-log", "flex").as_deref(), Some("1"));
        // No band takes a body's scroll or a pane's bound away, but the
        // 760px column, where the page scrolls.
        for (context, selector, decls) in &all {
            for (key, value) in decls {
                let lifts = (key == "overflow-y" || key == "overflow")
                    && value == "visible"
                    && (selector.contains("column-body")
                        || targets(selector, ".loop-left")
                        || targets(selector, ".loop-contract")
                        || targets(selector, ".loop-details"));
                let rows = (key == "grid-auto-rows" || key == "grid-template-rows")
                    && selector.contains("column-body");
                assert!(
                    !rows || value == "max-content",
                    "`{selector}` in `{context}` sets {key}: {value}"
                );
                let unbounds = key == "height"
                    && value == "auto"
                    && targets(selector, ".loop-grid")
                    && selector.trim() == ".loop-grid";
                if lifts || unbounds {
                    assert_eq!(
                        context, "@container loop (max-width: 760px)",
                        "`{selector}` sets {key}: {value}"
                    );
                }
            }
        }
    }

    /// **`columns.js` has one write and asks nothing else** (child 3): its
    /// one request is htmx posting to `POST /loop/columns`; it opens no
    /// other channel and stores nothing in the browser; it draws a width as
    /// the grid's custom property and a fold as its class; a double-click
    /// and Home reset; the arrows move a gap a step; a drag under a floor
    /// folds only a column that folds.
    ///
    /// Perturbation: let the Claude column fold, and its line is missing.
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
            "const fold = (name) => page.classList.add(`fold-${name}`);",
            "gap.addEventListener(\"dblclick\", (event) => {",
            "if (event.key === \"Home\") {",
            "if (event.key !== \"ArrowLeft\" && event.key !== \"ArrowRight\") return;",
            "if (column.folds && wanted < column.floor - FOLD_UNDER) {",
            "claude: { prop: \"--claude-w\", floor: 892, ceiling: 1600, folds: false,",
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

    /// **The write answers as its caller asks**: htmx 204 with the cookie,
    /// a form 303 to its page with the cookie, nothing kept clearing it,
    /// and a refused write 400 with no cookie.
    #[tokio::test]
    async fn the_write_answers_as_its_caller_asks() {
        let form = |pairs: &str| Form(asked(pairs));
        let mut hx = headers(&format!("{COOKIE}=l400"));
        hx.insert("hx-request", HeaderValue::from_static("true"));
        let answer = set(hx, form("contract=600&details=400")).await;
        assert_eq!(answer.status(), StatusCode::NO_CONTENT);
        let cookie = answer.headers()[header::SET_COOKIE].to_str().unwrap();
        assert!(
            cookie.starts_with(&format!(
                "{COOKIE}=l400.p600.d400; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age="
            )),
            "{cookie}"
        );

        let page = "/agents/ag-0123456789abcdef/loop";
        let answer = set(
            headers(&format!("{COOKIE}=fl")),
            form(&format!("open=left&back={page}")),
        )
        .await;
        assert_eq!(answer.status(), StatusCode::SEE_OTHER);
        assert_eq!(answer.headers()[header::LOCATION], page);
        let cookie = answer.headers()[header::SET_COOKIE].to_str().unwrap();
        assert!(
            cookie.ends_with("Max-Age=0") && cookie.starts_with(&format!("{COOKIE}=;")),
            "{cookie}"
        );

        let answer = set(HeaderMap::new(), form("fold=board")).await;
        assert_eq!(answer.status(), StatusCode::BAD_REQUEST);
        assert!(!answer.headers().contains_key(header::SET_COOKIE));
    }
}
