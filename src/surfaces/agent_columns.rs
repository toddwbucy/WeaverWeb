//! conforms: web-a-columns-place-and-width-are-kept-per-person
//!
//! **The agent page's columns, kept per person** (Spec 6.3, act 3a; the
//! Planner's rulings of 2026-12-15, and the floorplan-weaver hub's columns,
//! the operator's word of 2026-12-15). The ring keeps the middle at the
//! full width, never folds and takes the difference; its three side
//! columns, the tables column, the Details column (act 3b, where the
//! selected row's form opens) and the agent's chat, each stand left or
//! right of it, in an order kept per person. Each side column folds to a 44 px rail and
//! is as wide as the person last made it, by the gap beside it; on a window
//! too narrow for them, the side columns give way, the least recently
//! opened first, which the module (`agent_columns.js`) works out from the
//! order kept here.
//!
//! **The store keeps the layout** (`store::page_columns`, migrations
//! `0074` and `0075`): each change is one row and the person's latest row
//! is drawn; a row kept before `0075` names three columns and is read with
//! the Details column just after the tables column. A
//! browser keeps the same layout in a cookie of its own,
//! `__Host-weaver_agent_columns`, written at every change, which is read
//! only where the person has kept no row: a first visit's fallback. The
//! board's one cookie (`surfaces::columns`) is the board's and stands until
//! act 7; this one is apart from it, since the board's write drops a member
//! it does not know.
//!
//! **The server draws the layout**: `GET /agent-page/columns.css` answers
//! each column's place and each kept width as custom properties, which the
//! stylesheet's full-width rule reads (the order and the flex basis), and
//! which the agent page links after the stylesheet; and
//! the page itself is drawn with the folds' classes and each column's
//! move and fold forms. The templates carry no `style` attribute.
//!
//! **One write**, `POST /agent-page/columns`: a move one place left or
//! right, an order a drag dropped, a width, a fold, an opening or a reset,
//! each checked here, so a row only ever holds what this module draws. The
//! column's forms post it without script, answered 303 to the agent page
//! they came from, and through htmx with it, answered 204, the module
//! (`agent_columns.js`) having drawn the change. It names no agent in the
//! row: a layout is the person's, on every agent's page. It passes the
//! `Origin` check as every post does.

use axum::Form;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

use crate::store::Store;
use crate::store::page_columns::{AGENT_PAGE, StoredLayout};
use crate::surfaces::gate::{self, Policy};
use crate::surfaces::reading::fault;
use crate::surfaces::record::NoSession;

/// The browser's copy of the layout, read only where the person has kept
/// no row: `__Host-`, `Secure`, `HttpOnly` (no script reads it) and
/// `SameSite=Strict`.
pub const COOKIE: &str = "__Host-weaver_agent_columns";
const ATTRIBUTES: &str = "Secure; HttpOnly; SameSite=Strict; Path=/";
const KEPT_SECS: u64 = 365 * 24 * 60 * 60;

/// The write's address.
pub const WRITE_PATH: &str = "/agent-page/columns";
/// The layout's stylesheet's address.
pub const STYLESHEET_PATH: &str = "/agent-page/columns.css";

/// **A side column's floor and ceiling**, in px, the store's CHECK's own.
/// Under the floor a width asked folds the column, as the hub's does; the
/// ceiling is past any screen, the module holding a widening to what the
/// ring has above its floor.
pub const WIDTH: (u32, u32) = (320, 4096);
/// The tables column's default width, the stylesheet's 26rem.
pub const TABLES_DEFAULT: u32 = 416;
/// The chat's default width, the stylesheet's 24rem.
pub const CHAT_DEFAULT: u32 = 384;
/// The Details column's default width, the stylesheet's 26rem: a row's form
/// one field to a line (act 3b).
pub const DETAILS_DEFAULT: u32 = 416;

/// **The ring's floor**, in px: the width under which its drawing stops
/// reading, which the side columns give way to keep (the stylesheet's
/// `--ring-floor`, the module's `RING_FLOOR`).
pub const RING_FLOOR: u32 = 640;

/// What the agent page says where a change to its columns was not kept.
pub const UNKEPT: &str =
    "A change to these columns was not kept. Draw the page again to see the layout kept.";

/// What the write answers where its ask is none it knows.
pub const REFUSED: &str = "not a change to the agent page's columns";

/// **One of the page's four columns.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Col {
    Ring,
    Tables,
    Details,
    Chat,
}

/// **The side columns**, in the order their widths and folds are kept.
pub const SIDES: [Col; 3] = [Col::Tables, Col::Details, Col::Chat];

/// **The side columns never opened give way in this order** (the hub's
/// give-way, `agent_columns.js`'s `GIVE_WAY`): the chat, then the list, the
/// selected row's form last.
pub const GIVE_WAY: [Col; 3] = [Col::Chat, Col::Tables, Col::Details];

impl Col {
    /// The column's word, in a stored order and a form.
    pub fn word(self) -> &'static str {
        match self {
            Col::Ring => "ring",
            Col::Tables => "tables",
            Col::Details => "details",
            Col::Chat => "chat",
        }
    }

    fn of(word: &str) -> Option<Col> {
        match word {
            "ring" => Some(Col::Ring),
            "tables" => Some(Col::Tables),
            "details" => Some(Col::Details),
            "chat" => Some(Col::Chat),
            _ => None,
        }
    }

    /// A side column named by a form, never the ring.
    fn side(word: &str) -> Option<Col> {
        Col::of(word).filter(|c| *c != Col::Ring)
    }

    fn letter(self) -> char {
        match self {
            Col::Ring => 'r',
            Col::Tables => 't',
            Col::Details => 'd',
            Col::Chat => 'c',
        }
    }

    fn of_letter(letter: char) -> Option<Col> {
        match letter {
            'r' => Some(Col::Ring),
            't' => Some(Col::Tables),
            'd' => Some(Col::Details),
            'c' => Some(Col::Chat),
            _ => None,
        }
    }

    /// The column's element's class, which the stylesheet orders.
    fn class(self) -> &'static str {
        match self {
            Col::Ring => ".ring-drawing",
            Col::Tables => ".ring-tables",
            Col::Details => ".ring-details",
            Col::Chat => ".ring-chat",
        }
    }

    /// A side column's place among [`SIDES`], where its width and fold are
    /// kept; the ring has none.
    fn index(self) -> Option<usize> {
        SIDES.iter().position(|c| *c == self)
    }
}

/// **A person's layout of the agent page**: the four columns in their
/// order, left to right, each side column's width where it has one and
/// whether it is folded, by its place in [`SIDES`], and the side columns in
/// the order last opened, the most recent last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub order: [Col; 4],
    pub widths: [Option<u32>; 3],
    pub folds: [bool; 3],
    pub opened: Vec<Col>,
}

impl Default for Layout {
    /// The ring in the middle by its place first: the ring, then the
    /// tables column at its right (the operator's pick of 2026-12-15), the
    /// Details column beside it, where the selected row's form opens (act
    /// 3b), and the chat at the far right, none folded, each its default
    /// width.
    fn default() -> Self {
        Layout {
            order: [Col::Ring, Col::Tables, Col::Details, Col::Chat],
            widths: [None; 3],
            folds: [false; 3],
            opened: Vec::new(),
        }
    }
}

/// The side columns last opened, each once, from their words, empty for
/// none.
fn opened_of(words: &str) -> Option<Vec<Col>> {
    if words.is_empty() {
        return Some(Vec::new());
    }
    let cols: Vec<Col> = words.split(',').map(Col::side).collect::<Option<_>>()?;
    let once = cols.iter().enumerate().all(|(i, c)| !cols[..i].contains(c));
    (cols.len() <= SIDES.len() && once).then_some(cols)
}

/// **An order of the four columns, each once, from its words.**
fn order_of(words: &str) -> Option<[Col; 4]> {
    let cols: Vec<Col> = words.split(',').map(Col::of).collect::<Option<_>>()?;
    distinct(&cols)
}

/// **A stored order**: the four, or the three a row kept before `0075`
/// names, read with the Details column just after the tables column.
fn stored_order_of(words: &str) -> Option<[Col; 4]> {
    let mut cols: Vec<Col> = words.split(',').map(Col::of).collect::<Option<_>>()?;
    if cols.len() == 3 && !cols.contains(&Col::Details) {
        let at = cols.iter().position(|c| *c == Col::Tables)? + 1;
        cols.insert(at, Col::Details);
    }
    distinct(&cols)
}

fn distinct(cols: &[Col]) -> Option<[Col; 4]> {
    let order: [Col; 4] = cols.try_into().ok()?;
    let all = [Col::Ring, Col::Tables, Col::Details, Col::Chat];
    all.iter().all(|c| order.contains(c)).then_some(order)
}

/// A stored or written width, within the bounds, or none.
fn width_within(width: Option<i64>) -> Option<Option<u32>> {
    match width {
        None => Some(None),
        Some(w) => u32::try_from(w)
            .ok()
            .filter(|w| (WIDTH.0..=WIDTH.1).contains(w))
            .map(Some),
    }
}

impl Layout {
    /// The order's words, comma-joined, as the store keeps it.
    pub fn arrangement(&self) -> String {
        self.order.map(Col::word).join(",")
    }

    /// **The side column that stands open beside the ring below the full
    /// width** (act 3c), where the row has room for the ring and one side
    /// column: the Details column while an entry or a row is open in it,
    /// whatever its kept fold, since the selection asked for it; else the
    /// column opened last that is not folded, then the columns never
    /// opened, the one that gives way last first; none where every one is
    /// folded. The Details column, holding nothing, never stands. The
    /// others stand as their rails, each opening as a drawer. Giving way is
    /// drawn and never kept.
    pub fn standing(&self, details_open: bool) -> Option<Col> {
        if details_open {
            return Some(Col::Details);
        }
        let never = GIVE_WAY.iter().rev().filter(|c| !self.opened.contains(c));
        self.opened
            .iter()
            .rev()
            .chain(never)
            .copied()
            .find(|c| *c != Col::Details && !self.folded(*c))
    }

    /// The side columns last opened, comma-joined, as the store keeps it.
    pub fn opened_words(&self) -> String {
        self.opened
            .iter()
            .map(|c| c.word())
            .collect::<Vec<_>>()
            .join(",")
    }

    /// **A side column marked as the one opened last**, as the hub marks
    /// a column opened, resized or reset.
    fn mark_opened(&mut self, col: Col) {
        self.opened.retain(|c| *c != col);
        self.opened.push(col);
    }

    /// The column's place, 0 at the left.
    pub fn place(&self, col: Col) -> usize {
        self.order.iter().position(|c| *c == col).unwrap_or(0)
    }

    /// A side column's kept width.
    pub fn width(&self, col: Col) -> Option<u32> {
        col.index().and_then(|i| self.widths[i])
    }

    /// Whether a side column is folded.
    pub fn folded(&self, col: Col) -> bool {
        col.index().is_some_and(|i| self.folds[i])
    }

    /// A side column's width and fold, to change; never asked of the ring.
    fn side_mut(&mut self, col: Col) -> (&mut Option<u32>, &mut bool) {
        let i = col.index().unwrap_or(0);
        (&mut self.widths[i], &mut self.folds[i])
    }

    /// **A move one place**: the column changes places with its neighbour
    /// on that side, the ring included, so a move past the ring puts the
    /// column on the ring's other side. At the edge it stands.
    pub fn moved(&self, col: Col, left: bool) -> Layout {
        let mut next = self.clone();
        let at = self.place(col);
        let to = if left {
            at.checked_sub(1)
        } else {
            Some(at + 1).filter(|t| *t < self.order.len())
        };
        if let Some(to) = to {
            next.order.swap(at, to);
        }
        next
    }

    /// **The row this layout is kept as.**
    pub fn stored(&self) -> StoredLayout {
        let w = |c: Col| self.width(c).map(|w| w as i32);
        StoredLayout {
            arrangement: self.arrangement(),
            tables_width: w(Col::Tables),
            chat_width: w(Col::Chat),
            details_width: w(Col::Details),
            tables_folded: self.folded(Col::Tables),
            chat_folded: self.folded(Col::Chat),
            details_folded: self.folded(Col::Details),
            opened: self.opened_words(),
        }
    }

    /// **A stored row read by this module's rule**: an order or a width
    /// the rule refuses reads as no row, so the page draws the default
    /// rather than a layout it would not write. A row kept before `0075`
    /// names three columns and holds no Details width or fold: it is read
    /// with the Details column just after the tables column, open, at its
    /// default width.
    pub fn from_stored(row: &StoredLayout) -> Option<Layout> {
        let w = |w: Option<i32>| width_within(w.map(i64::from));
        Some(Layout {
            order: stored_order_of(&row.arrangement)?,
            widths: [
                w(row.tables_width)?,
                w(row.details_width)?,
                w(row.chat_width)?,
            ],
            folds: [row.tables_folded, row.details_folded, row.chat_folded],
            opened: opened_of(&row.opened)?,
        })
    }

    /// **The cookie's value**: the order's letters, each side column's
    /// width or `-` in the order of [`SIDES`], the folded columns' letters
    /// or `-`, and the side columns last opened, the most recent last, or
    /// `-`, dot-separated, as `rtdc.-.-.400.c.tc`.
    pub fn cookie(&self) -> String {
        let width = |w: Option<u32>| w.map_or("-".to_owned(), |w| w.to_string());
        let mut folds: String = SIDES
            .iter()
            .filter(|c| self.folded(**c))
            .map(|c| c.letter())
            .collect();
        if folds.is_empty() {
            folds.push('-');
        }
        let letters: String = self.order.iter().map(|c| c.letter()).collect();
        let mut opened: String = self.opened.iter().map(|c| c.letter()).collect();
        if opened.is_empty() {
            opened.push('-');
        }
        let widths: Vec<String> = SIDES.iter().map(|c| width(self.width(*c))).collect();
        format!("{letters}.{}.{folds}.{opened}", widths.join("."))
    }

    /// **The cookie's value read**, or none where any part of it is not
    /// what [`Layout::cookie`] writes. A copy of act 3a's three columns
    /// reads as none, the first visit's fallback the default.
    pub fn read_cookie(value: &str) -> Option<Layout> {
        let parts: Vec<&str> = value.split('.').collect();
        let [letters, tables, details, chat, folds, opened] = parts.as_slice() else {
            return None;
        };
        let cols: Vec<Col> = letters.chars().map(Col::of_letter).collect::<Option<_>>()?;
        if cols.len() != 4 {
            return None;
        }
        let width = |w: &str| -> Option<Option<u32>> {
            if w == "-" {
                return Some(None);
            }
            if w.is_empty() || !w.bytes().all(|b| b.is_ascii_digit()) || w.len() > 4 {
                return None;
            }
            width_within(w.parse::<i64>().ok())
        };
        let mut layout_folds = [false; 3];
        if *folds != "-" {
            let mut last = None;
            for letter in folds.chars() {
                let i = Col::of_letter(letter).and_then(Col::index)?;
                // In the order of the sides, each once.
                if last.is_some_and(|l| l >= i) {
                    return None;
                }
                last = Some(i);
                layout_folds[i] = true;
            }
        }
        let opened = match *opened {
            "-" => String::new(),
            letters => letters
                .chars()
                .map(|l| Col::of_letter(l).map(Col::word))
                .collect::<Option<Vec<_>>>()?
                .join(","),
        };
        Some(Layout {
            order: distinct(&cols)?,
            widths: [width(tables)?, width(details)?, width(chat)?],
            folds: layout_folds,
            opened: opened_of(&opened)?,
        })
    }

    /// **The layout as custom properties**: each column's place,
    /// `--ring-order`, and each side column's kept width, `--ring-col-w`,
    /// which the stylesheet's full-width rule reads as the order and the
    /// flex basis. Below the full width they draw nothing.
    pub fn stylesheet(&self) -> String {
        let mut rules = String::from(
            "/* The agent page's columns as this person keeps them (Spec 6.3, act 3a). */\n",
        );
        for (place, col) in self.order.iter().enumerate() {
            rules.push_str(&format!("{} {{ --ring-order: {place};", col.class()));
            if let Some(w) = self.width(*col) {
                rules.push_str(&format!(" --ring-col-w: {w}px;"));
            }
            rules.push_str(" }\n");
        }
        rules
    }
}

/// **The browser's copy**, read from its cookie, or none.
pub fn cookie_kept(headers: &HeaderMap) -> Option<Layout> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
        .and_then(Layout::read_cookie)
}

/// **The layout a person's page is drawn with**: their latest row, else
/// the browser's copy, else the default.
pub async fn drawn(store: &Store, person: &str, headers: &HeaderMap) -> anyhow::Result<Layout> {
    let row = store.page_columns(person, AGENT_PAGE).await?;
    Ok(row
        .as_ref()
        .and_then(Layout::from_stored)
        .or_else(|| cookie_kept(headers))
        .unwrap_or_default())
}

/// **`GET /agent-page/columns.css`**: the signed-in person's layout as its
/// custom properties, never cached; the browser's copy where no session
/// reads, the default where it holds none. Reading it is not the person's
/// use, so the session's last use is left as it was.
pub async fn stylesheet(store: Store, policy: Policy, headers: HeaderMap) -> Response {
    let layout = match gate::session_in_background(&store, &policy, &headers).await {
        Ok(Some(session)) => match drawn(&store, &session.person_id, &headers).await {
            Ok(layout) => layout,
            Err(e) => return fault(e),
        },
        Ok(None) => cookie_kept(&headers).unwrap_or_default(),
        Err(e) => return fault(e),
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        layout.stylesheet(),
    )
        .into_response()
}

/// **The write's form**: what changes, and the agent page to go back to,
/// its agent and the query it was read at.
#[derive(Deserialize, Default, Debug)]
pub struct ColumnsAsk {
    #[serde(default)]
    pub act: String,
    #[serde(default)]
    pub column: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub px: Option<String>,
    #[serde(default)]
    pub order: Option<String>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
}

/// **The change applied**, or none where the ask is not one this module
/// writes. As in the hub: an opening, a width and a return to the default
/// width (`home`) each mark the column opened last; a width under the
/// floor folds the column and keeps its width, and one past the ceiling is
/// held at it.
pub fn applied(from: &Layout, ask: &ColumnsAsk) -> Option<Layout> {
    let side = || ask.column.as_deref().and_then(Col::side);
    let mut next = from.clone();
    match ask.act.as_str() {
        "move" => {
            let left = match ask.to.as_deref()? {
                "left" => true,
                "right" => false,
                _ => return None,
            };
            return Some(from.moved(side()?, left));
        }
        "arrange" => next.order = order_of(ask.order.as_deref()?)?,
        "fold" => *next.side_mut(side()?).1 = true,
        "open" => {
            let col = side()?;
            *next.side_mut(col).1 = false;
            next.mark_opened(col);
        }
        "home" => {
            let col = side()?;
            let (width, folded) = next.side_mut(col);
            *folded = false;
            *width = None;
            next.mark_opened(col);
        }
        "width" => {
            let col = side()?;
            let px = ask.px.as_deref()?;
            if px.is_empty() || px.len() > 5 || !px.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let px: u32 = px.parse().ok()?;
            let (width, folded) = next.side_mut(col);
            if px < WIDTH.0 {
                *folded = true;
            } else {
                *width = Some(px.min(WIDTH.1));
                *folded = false;
                next.mark_opened(col);
            }
        }
        "reset" => next = Layout::default(),
        _ => return None,
    }
    Some(next)
}

/// **A raw query kept on the way back**, where every byte is one a page's
/// own selection carries; any other is dropped, never echoed.
pub fn kept_query(query: Option<&str>) -> String {
    query
        .filter(|q| {
            q.len() <= 256
                && q.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"=&%._-".contains(&b))
        })
        .unwrap_or("")
        .to_owned()
}

/// **The agent page the write goes back to**: the agent named where it is
/// an agent's identity by its shape, with the query kept, else the Agents
/// list. Nothing else from the form reaches the `Location`.
pub fn back_to(ask: &ColumnsAsk) -> String {
    match ask.agent.as_deref() {
        Some(agent) if crate::store::identity::is_agent_id(agent) => {
            let query = kept_query(ask.query.as_deref());
            if query.is_empty() {
                format!("/agents/{agent}/loop")
            } else {
                format!("/agents/{agent}/loop?{query}")
            }
        }
        _ => "/agents".to_owned(),
    }
}

/// **What a write did.**
enum Wrote {
    /// The layout changed and its row was kept.
    Kept(Layout),
    /// The change asked leaves the layout as it stands: no row.
    Same(Layout),
    /// Not a change this module writes: no row.
    Refused,
}

/// **`POST /agent-page/columns`**: the change applied to the person's
/// layout, kept as a new row and in the browser's copy, the latest row read
/// and the new one written under one lock of the person's, so two changes
/// at once are both kept. A change that leaves the layout as it stands (a
/// move at the edge, a fold of a folded column, the same width) keeps no
/// row (the Planner's review of #454). From htmx it answers 204, the page
/// already drawn as changed; from a form, 303 to the agent page it names. A
/// request with no session is refused as every surface refuses one, and an
/// ask this module does not write is refused, 400, with no row.
pub async fn set(
    store: Store,
    policy: Policy,
    headers: HeaderMap,
    Form(ask): Form<ColumnsAsk>,
) -> Response {
    let session = match gate::session(&store, &policy, &headers).await {
        Ok(Some(session)) => session,
        Ok(None) => return NoSession.into_response(),
        Err(e) => return fault(e),
    };
    let browsers = cookie_kept(&headers);
    let mut wrote = Wrote::Refused;
    let change = |row: Option<StoredLayout>| {
        let from = row
            .as_ref()
            .and_then(Layout::from_stored)
            .or(browsers)
            .unwrap_or_default();
        match applied(&from, &ask) {
            None => None,
            Some(next) if next == from => {
                wrote = Wrote::Same(from);
                None
            }
            Some(next) => {
                let row = next.stored();
                wrote = Wrote::Kept(next);
                Some(row)
            }
        }
    };
    if let Err(e) = store
        .change_page_columns(&session.person_id, AGENT_PAGE, change)
        .await
    {
        return fault(e);
    }
    let layout = match wrote {
        Wrote::Kept(layout) | Wrote::Same(layout) => layout,
        Wrote::Refused => return (StatusCode::BAD_REQUEST, REFUSED).into_response(),
    };
    let cookie = format!(
        "{COOKIE}={}; {ATTRIBUTES}; Max-Age={KEPT_SECS}",
        layout.cookie()
    );
    let cookie = HeaderValue::from_str(&cookie).expect("the layout's cookie is ASCII");
    let mut answer = if headers.contains_key("hx-request") {
        StatusCode::NO_CONTENT.into_response()
    } else {
        Redirect::to(&back_to(&ask)).into_response()
    };
    answer.headers_mut().insert(header::SET_COOKIE, cookie);
    answer
}

/// **What the page draws of a side column's controls**: its word and name,
/// whether it is folded, whether it may move left or right, and its width
/// now, for the separator.
pub struct SideView {
    pub word: &'static str,
    pub name: &'static str,
    /// Which side of the ring it stands on, `left` or `right`: its gap is
    /// the edge toward the ring.
    pub side: &'static str,
    pub folded: bool,
    pub can_left: bool,
    pub can_right: bool,
    pub width: u32,
    /// Its default width, which Home puts back.
    pub default: u32,
    /// The element the column is, by its identity.
    pub element: &'static str,
    /// It opens as a drawer over the drawing below the full width (the
    /// tables column and the chat; the Details column takes the middle
    /// instead).
    pub drawer: bool,
    /// It stands open beside the ring below the full width
    /// ([`Layout::standing`]).
    pub stands: bool,
    /// **What its door and its rail say beside its name**: the chat's
    /// "turn held" while a hold stands as the page is drawn (Spec 6.3).
    pub note: Option<&'static str>,
}

/// **The page's columns**: each side column's controls, and the agent and
/// query each form goes back to.
pub struct ColumnsView {
    /// The order now, as the store keeps it, for the module.
    pub order: String,
    /// The side columns last opened, as the store keeps it, for the
    /// module's give-way.
    pub opened: String,
    pub tables: SideView,
    pub details: SideView,
    pub chat: SideView,
    pub agent: String,
    pub query: String,
    pub write: &'static str,
    pub floor: u32,
    pub ceiling: u32,
    pub ring_floor: u32,
    pub unkept: &'static str,
    /// An entry or a row is open in the Details column.
    pub details_open: bool,
}

impl ColumnsView {
    pub fn of(
        layout: &Layout,
        agent: &str,
        query: Option<&str>,
        details_open: bool,
    ) -> ColumnsView {
        let standing = layout.standing(details_open);
        let side = |col: Col, name: &'static str, default: u32, element: &'static str| SideView {
            word: col.word(),
            name,
            side: if layout.place(col) < layout.place(Col::Ring) {
                "left"
            } else {
                "right"
            },
            folded: layout.folded(col),
            can_left: layout.place(col) > 0,
            can_right: layout.place(col) + 1 < layout.order.len(),
            width: layout.width(col).unwrap_or(default),
            default,
            element,
            drawer: col != Col::Details,
            stands: standing == Some(col),
            note: None,
        };
        ColumnsView {
            order: layout.arrangement(),
            opened: layout.opened_words(),
            tables: side(
                Col::Tables,
                "the tables column",
                TABLES_DEFAULT,
                "ring-tables",
            ),
            details: side(
                Col::Details,
                "the Details column",
                DETAILS_DEFAULT,
                "ring-details",
            ),
            chat: side(Col::Chat, "the chat", CHAT_DEFAULT, "chat"),
            agent: agent.to_owned(),
            query: kept_query(query),
            write: WRITE_PATH,
            floor: WIDTH.0,
            ceiling: WIDTH.1,
            ring_floor: RING_FLOOR,
            unkept: UNKEPT,
            details_open,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(act: &str, column: Option<&str>, extra: &[(&str, &str)]) -> ColumnsAsk {
        let mut a = ColumnsAsk {
            act: act.to_owned(),
            column: column.map(str::to_owned),
            ..ColumnsAsk::default()
        };
        for (k, v) in extra {
            let v = Some((*v).to_owned());
            match *k {
                "to" => a.to = v,
                "px" => a.px = v,
                "order" => a.order = v,
                "agent" => a.agent = v,
                "query" => a.query = v,
                _ => panic!("{k}"),
            }
        }
        a
    }

    /// **A move is one place, past the ring to its other side, and stands
    /// at the edge**; every other change is what it names, and anything
    /// else is refused.
    ///
    /// Perturbation (measured 2026-12-15): let a move skip the ring, and
    /// the chat moved left from the far right lands at the left edge.
    #[test]
    fn a_move_is_one_place_and_every_change_is_what_it_names() {
        let d = Layout::default();
        assert_eq!(d.arrangement(), "ring,tables,details,chat");
        let left = applied(&d, &ask("move", Some("chat"), &[("to", "left")])).unwrap();
        assert_eq!(left.arrangement(), "ring,tables,chat,details");
        let past = applied(&d, &ask("move", Some("tables"), &[("to", "left")])).unwrap();
        assert_eq!(
            past.arrangement(),
            "tables,ring,details,chat",
            "past the ring"
        );
        let edge = applied(&d, &ask("move", Some("chat"), &[("to", "right")])).unwrap();
        assert_eq!(edge, d, "at the edge it stands");
        let arranged = applied(
            &d,
            &ask("arrange", None, &[("order", "chat,details,ring,tables")]),
        )
        .unwrap();
        assert_eq!(arranged.arrangement(), "chat,details,ring,tables");
        let folded = applied(&d, &ask("fold", Some("tables"), &[])).unwrap();
        assert!(folded.folded(Col::Tables) && !folded.folded(Col::Chat));
        let opened = applied(&folded, &ask("open", Some("tables"), &[])).unwrap();
        assert!(!opened.folded(Col::Tables));
        assert_eq!(opened.opened, vec![Col::Tables], "an opening is marked");
        let wide = applied(&opened, &ask("width", Some("chat"), &[("px", "5000")])).unwrap();
        assert_eq!(wide.width(Col::Chat), Some(WIDTH.1), "held at the ceiling");
        assert_eq!(wide.opened, vec![Col::Tables, Col::Chat], "the latest last");
        let again = applied(&wide, &ask("open", Some("tables"), &[])).unwrap();
        assert_eq!(again.opened, vec![Col::Chat, Col::Tables], "each once");
        let details = applied(&again, &ask("width", Some("details"), &[("px", "600")])).unwrap();
        assert_eq!(details.width(Col::Details), Some(600));
        assert_eq!(details.opened, vec![Col::Chat, Col::Tables, Col::Details]);
        let set = applied(&d, &ask("width", Some("tables"), &[("px", "500")])).unwrap();
        let narrow = applied(&set, &ask("width", Some("tables"), &[("px", "10")])).unwrap();
        assert!(narrow.folded(Col::Tables), "under the floor it folds");
        assert_eq!(narrow.width(Col::Tables), Some(500), "and keeps its width");
        let back = applied(&narrow, &ask("width", Some("tables"), &[("px", "320")])).unwrap();
        assert!(
            !back.folded(Col::Tables) && back.width(Col::Tables) == Some(320),
            "at the floor it opens"
        );
        let home = applied(&narrow, &ask("home", Some("tables"), &[])).unwrap();
        assert!(
            !home.folded(Col::Tables) && home.width(Col::Tables).is_none(),
            "Home: open, default"
        );
        assert_eq!(home.opened, vec![Col::Tables]);
        assert_eq!(applied(&arranged, &ask("reset", None, &[])).unwrap(), d);
        for refused in [
            ask("move", Some("ring"), &[("to", "left")]),
            ask("move", Some("chat"), &[("to", "up")]),
            ask("move", Some("nope"), &[("to", "left")]),
            ask("arrange", None, &[("order", "ring,ring,chat,details")]),
            ask("arrange", None, &[("order", "ring,tables")]),
            ask("arrange", None, &[("order", "ring,details,chat")]),
            ask("arrange", None, &[("order", "ring,tables,chat")]),
            ask("width", Some("chat"), &[("px", "-1")]),
            ask("width", Some("chat"), &[("px", "4e2")]),
            ask("fold", Some("ring"), &[]),
            ask("home", Some("ring"), &[]),
            ask("drop", None, &[]),
        ] {
            assert!(applied(&d, &refused).is_none(), "{refused:?}");
        }
    }

    /// **The cookie and the row read back what was written**, and a value
    /// not of their shape reads as none. A row kept before `0075` names
    /// three columns and reads with the Details column after the tables
    /// column; a cookie of act 3a's shape reads as none.
    #[test]
    fn the_cookie_and_the_row_read_back_what_was_written() {
        let layout = Layout {
            order: [Col::Chat, Col::Ring, Col::Tables, Col::Details],
            widths: [Some(500), None, None],
            folds: [false, true, true],
            opened: vec![Col::Chat, Col::Tables],
        };
        assert_eq!(layout.cookie(), "crtd.500.-.-.dc.ct");
        assert_eq!(Layout::read_cookie(&layout.cookie()), Some(layout.clone()));
        assert_eq!(Layout::from_stored(&layout.stored()), Some(layout.clone()));
        assert_eq!(
            Layout::read_cookie(&Layout::default().cookie()),
            Some(Layout::default())
        );
        for bad in [
            "",
            "rtdc",
            "rrdc.-.-.-.-.-",
            "rtdc.-.-.-.x.-",
            "rtdc.100.-.-.-.-",
            "rtdc.99999.-.-.-.-",
            "rtdc.-.-.-.-",
            "rtdc.-.-.-.-.r",
            "rtdc.-.-.-.-.tt",
            "rtdc.-.-.-.ct.-",
            "rtdc.-.-.-.tt.-",
            "rtdc.-.-.-.-.-.-",
            "rtc.-.-.-.-",
            "rtc.-.-.-.-.-",
        ] {
            assert_eq!(Layout::read_cookie(bad), None, "{bad}");
        }
        let kept_before = StoredLayout {
            arrangement: "chat,tables,ring".to_owned(),
            tables_width: Some(500),
            chat_width: None,
            details_width: None,
            tables_folded: false,
            chat_folded: true,
            details_folded: false,
            opened: "tables,chat".to_owned(),
        };
        let read = Layout::from_stored(&kept_before).unwrap();
        assert_eq!(read.arrangement(), "chat,tables,details,ring");
        assert_eq!(read.width(Col::Tables), Some(500));
        assert!(read.folded(Col::Chat) && !read.folded(Col::Details));
        let mut stored = layout.stored();
        stored.arrangement = "ring,tables".to_owned();
        assert_eq!(Layout::from_stored(&stored), None, "a row the rule refuses");
        let mut stored = layout.stored();
        stored.opened = "ring".to_owned();
        assert_eq!(Layout::from_stored(&stored), None, "an opening of the ring");
    }

    /// **The stylesheet places the four and widens only what is kept.**
    #[test]
    fn the_stylesheet_places_the_four_and_widens_only_what_is_kept() {
        let layout = Layout {
            order: [Col::Tables, Col::Ring, Col::Details, Col::Chat],
            widths: [None, None, Some(400)],
            ..Layout::default()
        };
        let css = layout.stylesheet();
        assert!(css.contains(".ring-tables { --ring-order: 0; }"), "{css}");
        assert!(css.contains(".ring-drawing { --ring-order: 1; }"), "{css}");
        assert!(css.contains(".ring-details { --ring-order: 2; }"), "{css}");
        assert!(
            css.contains(".ring-chat { --ring-order: 3; --ring-col-w: 400px; }"),
            "{css}"
        );
    }

    /// **The way back names the agent page alone**: an agent's identity by
    /// its shape and a query of a selection's bytes; anything else goes to
    /// the Agents list or is dropped.
    #[test]
    fn the_way_back_names_the_agent_page_alone() {
        let a = |agent: &str, query: &str| {
            back_to(&ask("reset", None, &[("agent", agent), ("query", query)]))
        };
        assert_eq!(
            a("ag-0123456789abcdef", "step=classin"),
            "/agents/ag-0123456789abcdef/loop?step=classin"
        );
        assert_eq!(
            a("ag-0123456789abcdef", ""),
            "/agents/ag-0123456789abcdef/loop"
        );
        assert_eq!(
            a("ag-0123456789abcdef", "a=<b>"),
            "/agents/ag-0123456789abcdef/loop"
        );
        assert_eq!(a("//evil.example", "x"), "/agents");
        assert_eq!(a("ag-0123456789abcdef/../x", ""), "/agents");
    }

    /// **The column standing beside the ring below the full width** (act
    /// 3c): the Details column while it holds something, whatever its fold;
    /// else the one opened last and not folded, then those never opened,
    /// the one giving way last first; the Details column holding nothing
    /// never; none where every other is folded.
    #[test]
    fn one_column_stands_beside_the_ring_below_the_full_width() {
        let mut l = Layout::default();
        assert_eq!(l.standing(false), Some(Col::Tables));
        assert_eq!(l.standing(true), Some(Col::Details));
        l.opened = vec![Col::Tables, Col::Chat];
        assert_eq!(l.standing(false), Some(Col::Chat));
        l.opened = vec![Col::Chat, Col::Details];
        assert_eq!(l.standing(false), Some(Col::Chat));
        *l.side_mut(Col::Chat).1 = true;
        assert_eq!(l.standing(false), Some(Col::Tables));
        *l.side_mut(Col::Details).1 = true;
        assert_eq!(l.standing(true), Some(Col::Details));
        *l.side_mut(Col::Tables).1 = true;
        assert_eq!(l.standing(false), None);
    }
}
