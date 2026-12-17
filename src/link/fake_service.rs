//! **A fake weaver-admin service for tests**, written from
//! `weaver-admin-operator-contract` section 8 alone (its section 8.10): a Unix
//! socket in a temporary directory, admitting the test's own uid in place of
//! the connector account's, judging each opening line, and serving the three
//! purposes as the contract states them. It reaches no agent and no
//! privileged program: a verb's answer is scripted, and a trace connection is
//! spliced to a `FakeRelay` serving a temporary file.
//!
//! What it can do, the contract's list:
//! - refuse an opening with any word, or a malformed one by its own judging,
//!   and delay its answer;
//! - answer the grants with a list, refuse them `grants_unread`, or stay
//!   silent;
//! - answer a verb with `started` and a scripted final line, or from a state
//!   it holds (a `show` `in_transition` for a set count), refuse it with
//!   any word of section 8.4, end it as a `fault`, or hold its final line;
//! - refuse `busy` by its machine A, and `not_granted` a verb that a grants
//!   answer listed;
//! - drop a control connection before `started` or while a verb runs, hold a
//!   run unstarted, and answer a later `run` with it standing or ended;
//! - forget its runs as a restart does, drawing a new `instance`, while a
//!   scripted run goes on;
//! - run a hook before it takes its state and one after, which write the
//!   trace file, and record each verb it ran with its principal;
//! - on a trace connection, refuse `relay_unreachable`, splice to the relay,
//!   close before the header as a relay that died (refusing the next opening
//!   `relay_unreachable`) or as one whose window passed (admitting the next);
//! - on a log connection, send scripted messages, `log_behind`, or close, the
//!   newest log connection replacing the older;
//! - speak version 5 (the model's check at pairing, section 8.13), version
//!   4 (the prompt and a previous state, section 8.12), version 3 (gate-con's enrollment, section 8.11), version 2 (the loop
//!   in and out, section 8.9) or version 1 alone, refusing a later opening
//!   `version_unknown` with the versions it speaks;
//! - at version 2, take an `install_loop` and its bytes within its wait,
//!   judge the digest as the root program does, and lay the loop; answer a
//!   `loop` with the laid loop and its header, with none, or with raw bytes
//!   a test scripts, a header that disagrees with what follows it included;
//! - at version 3, answer a `gate_request` by making a key and its request
//!   with this repository's own `request` in a temporary folder, and a
//!   `gate_adopt` and its bytes by this repository's own `adopt` against
//!   the request it kept, laying the config with a `gate_socket` line, so a
//!   test drives the console's answer through the command that reads it on
//!   the box. It answers `gate_enrolled` once a config stands and
//!   `gate_not_requested` with no request, as the root lines do;
//! - at version 4, take an `install_prompt` and its bytes within its wait,
//!   judge the digest and the text as the root program does, and keep the
//!   prompt under a new save point (`prompt_seeded`, or `prompt_refused`
//!   naming `digest` or `encoding`); answer a `prompt` with the prompt kept
//!   and its bytes, `none`, `unkept` or `unknown` as it holds, or with raw
//!   bytes a test scripts; answer `save_points` with the listing it holds;
//!   and take a `restore_named`, recording the name, naming a listed and
//!   loadable save point (`restore_named`) or refusing `restore_unnamed`;
//! - at version 5, take a `check_model`, counting it, and answer it with
//!   `started` and a configured object, `model_checked` or a refusal such as
//!   `model_mismatch` or `model_unread`, at its configured exit, or refuse
//!   it `not_granted` or `busy` as any verb (WeaverAgent #750, merged, main
//!   `29021b0f`);
//! - at version 6, take a `seed_state` and its bytes within its wait,
//!   keeping them, and judge the digest and the frame as the root program
//!   does: exit 0 `state_seeded` naming the prompt's digest and length, a
//!   save point and each entry's key, digest and length in the order sent,
//!   the prompt kept for the next load, or exit 1 `prompt_refused` naming
//!   `digest` or `entries` (WeaverAgent #762, merged, main `8d4b9556`);
//! - at version 9, take a `held_turn`, recording the line it ran and the
//!   run and turn it carried, and answer it with `started` and
//!   `turn_released` or `turn_refused` naming them, or a refusal a test
//!   scripts by the line (`not_held` among them), refusing one whose `turn`
//!   is not a string `ask_malformed`; and take an `install_tables` and its
//!   bytes within its wait, keeping them, judging the digest as the root
//!   program does: exit 0 `tables_installed` naming the digest, the length
//!   and the save point published, or exit 1 `tables_refused` naming
//!   `digest` (WeaverAgent #809, merged, main `f459becb`);
//! - mirror two of the laying's refusals as WeaverAgent's act S15-B states
//!   them at its act-branch commit `ea274ae2` (section 8.16, B4 #830 and B8
//!   #829): a `lay_schema` asked on a connection of version 9 of a file
//!   declaring no `routes` exits 1 `schema_refused` naming `routes`, as the
//!   line's `"routes":"required"` asks; and against the schema laid, at
//!   every version, a `seed_state` or `install_state` whose appended
//!   table's row holds an `origin` other than `operator`, or whose `routes`
//!   holds a 17th `group` row, exits 1 `tables_refused` naming `check`, the
//!   table, the row and the check (`origin` with its column). Every other
//!   check, and a lay's `query.<n>`, is a script's.
//!
//! **It serves one agent**: the name its first opening names, judged by the
//! rule; an opening naming another is refused `name_refused`. Its runs, its
//! log connection and its scripts are that one agent's, as the contract
//! counts them by agent. A restart, and the fake's drop, close every
//! connection that stands, as a real service's process ending does.

use crate::link::admin_service::{
    self, Final, Purpose, Ran, Refused, Standing, VERBS, read_line, to_line, word,
};
use crate::link::frames::Principal;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::unix::OwnedWriteHalf;
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Notify, mpsc, watch};
use tokio::task::JoinHandle;

/// How the fake answers a grants ask.
#[derive(Clone)]
pub(crate) enum Grants {
    List(Vec<String>),
    Unread,
    Silent,
}

/// What a scripted verb comes to.
pub(crate) enum Act {
    /// Exit 0 with the state the fake holds, taken as the root program
    /// starts: `{"kind":"state",...}`, or for a `show` `in_transition`
    /// while its count lasts. What an unscripted verb answers.
    State,
    /// Exit 0 or 1 with one object: `ran`.
    Answer {
        exit_code: i32,
        answer: serde_json::Value,
        stderr: String,
        stderr_cut: bool,
    },
    /// Ended any other way: `fault`, with its detail.
    Fault(String),
    /// The loop's install, the bytes and the digest its ask named: exit 0
    /// `loop_installed` where they agree, the loop laid, and exit 1
    /// `loop_refused` naming `digest` where not. What an unscripted
    /// `install-loop` answers.
    Install { bytes: Vec<u8>, sha256: String },
    /// The loop read back: the laid loop's header and bytes, or none. What
    /// an unscripted `read-loop` answers.
    ReadLoop,
    /// A `read-loop` whose final is these bytes, as they stand, and then the
    /// close: a header and bytes that disagree with it.
    LoopRaw(Vec<u8>),
    /// The prompt's install, the bytes and the digest its ask named: what an
    /// unscripted `seed` answers.
    Seed { bytes: Vec<u8>, sha256: String },
    /// The prompt read back as the fake holds it: what an unscripted
    /// `read-prompt` answers.
    ReadPrompt,
    /// A `read-prompt` whose final is these bytes, as they stand, and then
    /// the close.
    PromptRaw(Vec<u8>),
    /// The listing the fake holds: what an unscripted `list-save-points`
    /// answers.
    SavePoints,
    /// A save point named for the next load: what an unscripted
    /// `restore_named` answers.
    RestoreNamed { save_point: String },
    /// The model's check: the configured exit and object
    /// ([`State::check`]). What an unscripted `check-model` answers.
    CheckModel,
    /// The state's seed, the frame and the digest its ask named: what an
    /// unscripted `seed_state` or `install_state` answers.
    SeedState { bytes: Vec<u8>, sha256: String },
    /// **A held turn's answer** (section 8.17): exit 0 `turn_released` or
    /// `turn_refused` naming the run and the turn, by the answer. What an
    /// unscripted `held_turn` answers; a test scripts `not_held`,
    /// `unanswered` or any other refusal by the line.
    HeldTurn {
        answer: admin_service::HeldAnswer,
        run: String,
        turn: String,
    },
    /// **The eight tables' install** (section 8.18), the bytes and the
    /// digest its ask named: exit 0 `tables_installed` naming the digest,
    /// the length and the save point published where they agree, and exit 1
    /// `tables_refused` naming `digest` where not. What an unscripted
    /// `install_tables` answers.
    InstallTables { bytes: Vec<u8>, sha256: String },
    /// The schema's lay, the bytes and the frame's members: what an
    /// unscripted `lay_schema` answers.
    LaySchema {
        bytes: Vec<u8>,
        sha256: String,
        version: u64,
        origin: String,
        /// The frame's line asks for `routes`: the ask came on a connection
        /// of version 9 (section 8.16).
        routes_required: bool,
    },
    /// Gate-con's key and request made, as `gate-request` makes them: what
    /// an unscripted `gate-request` answers.
    GateRequest,
    /// The console's answer adopted, as `gate-adopt` adopts it: what an
    /// unscripted `gate-adopt` answers.
    GateAdopt { bytes: Vec<u8>, sha256: String },
    /// Refused before machine A, with a word of section 8.4 such as
    /// `grant_unread`: nothing ran.
    Refuse(Refused),
    /// Granted and admitted, and the root program could not be started.
    StartFails,
    /// The connection closes before the grant's read answers: nothing is
    /// taken, so nothing stands and nothing ends.
    Vanish,
    /// Admitted, then this refusal on the connection before `started` and
    /// a close, while the run goes on as `State` to its end: a later
    /// service refusing with a word after taking a run.
    RefuseTaken(Refused),
    /// As `RefuseTaken`, the refusal sent after `started`.
    RefuseAfterStart(Refused),
}

/// Where a scripted verb drops its control connection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cut {
    Never,
    /// Once the run stands from its grant, while it is held before its
    /// start: `started_ms` is null, and nothing has been sent.
    Unstarted,
    /// Once the run stands, before `started` is sent.
    BeforeStarted,
    /// Once `started` is sent, while the run goes on.
    WhileRunning,
}

/// **One scripted invocation**, taken by the next verb ask it matches.
pub(crate) struct Script {
    /// The verb it answers; `None` answers any verb.
    pub(crate) verb: Option<String>,
    pub(crate) act: Act,
    /// Run as the root program starts, before the fake takes its state: a
    /// test writes the trace file here, as admin writes it just ahead.
    pub(crate) before: Option<Box<dyn FnOnce() + Send>>,
    /// Run once the state is taken, as admin writes while the verb runs.
    pub(crate) after: Option<Box<dyn FnOnce() + Send>>,
    /// The state the fake holds from then on.
    pub(crate) then_state: Option<String>,
    /// How long the root program runs before its final line.
    pub(crate) delay: Duration,
    /// Held after the run stands and before its root program starts, until
    /// notified: `started_ms` is null meanwhile.
    pub(crate) hold_start: Option<Arc<Notify>>,
    /// Held before the final line, until notified.
    pub(crate) release: Option<Arc<Notify>>,
    pub(crate) cut: Cut,
}

impl Script {
    /// A verb that exits 0 with the given object.
    pub(crate) fn answer(verb: Option<&str>, answer: serde_json::Value) -> Self {
        Self::of(
            verb,
            Act::Answer {
                exit_code: 0,
                answer,
                stderr: String::new(),
                stderr_cut: false,
            },
        )
    }

    pub(crate) fn of(verb: Option<&str>, act: Act) -> Self {
        Self {
            verb: verb.map(str::to_owned),
            act,
            before: None,
            after: None,
            then_state: None,
            delay: Duration::ZERO,
            hold_start: None,
            release: None,
            cut: Cut::Never,
        }
    }
}

/// A message the test sends down the log connection standing.
enum LogOut {
    Line(Vec<u8>),
    Behind,
    Close,
}

/// **What the fake holds**, which a test reads and sets through
/// `FakeService::with`.
pub(crate) struct State {
    pub(crate) instance: String,
    /// Refuse every opening of the purpose (`None`: of any purpose) with
    /// this refusal, after `answer_delay`; `full` is sent before the
    /// opening line is read, as the contract places it.
    pub(crate) refuse: Option<(Option<Purpose>, Refused)>,
    pub(crate) answer_delay: Duration,
    /// Sent in place of the answer, as it stands, and the connection closed.
    pub(crate) raw_answer: Option<Vec<u8>>,
    /// How long the fake waits for the opening line: the service's 10 s.
    pub(crate) opening_wait: Duration,
    pub(crate) grants: Grants,
    /// The verbs whose grant reads granted at the verb; `None` reads the
    /// grants answer's list.
    pub(crate) granted: Option<Vec<String>>,
    scripts: VecDeque<Script>,
    /// The state `show` answers.
    pub(crate) show_state: String,
    /// How many `show` runs answer `in_transition` before one answers the
    /// state.
    pub(crate) in_transition: usize,
    /// A delay added to every run of one verb, whatever its order.
    pub(crate) slow: Option<(String, Duration)>,
    /// A verb whose every run ends as a `fault`, no script taken.
    pub(crate) fails: Option<String>,
    /// The runs machine A holds, a `show` never among them.
    pub(crate) held: Vec<Standing>,
    ended: Option<Final>,
    /// Every verb whose root program started, with its principal.
    pub(crate) ran: Vec<(String, Principal)>,
    /// `start <verb>` as each root program starts and `end <verb>` as its
    /// final line is sent, in order.
    pub(crate) runs: Vec<String>,
    /// The one agent the fake serves, named by its first opening.
    pub(crate) agent: Option<String>,
    /// The relay's socket a trace connection is spliced to.
    pub(crate) relay: Option<PathBuf>,
    pub(crate) relay_died: bool,
    pub(crate) die_next: bool,
    pub(crate) window_next: bool,
    pub(crate) stall_next: bool,
    /// Every log opening is admitted and closed at once, nothing sent.
    pub(crate) log_closes_at_once: bool,
    log: Option<(u64, mpsc::UnboundedSender<LogOut>)>,
    log_seq: u64,
    /// **Gate-con's folder on the fake's box**: its key, its kept request
    /// and its config, as `gate_request` and `gate_adopt` lay them.
    pub(crate) gate_dir: Option<tempfile::TempDir>,
    /// The bytes of every `gate_adopt` whose bytes all arrived, in order.
    pub(crate) adopts: Vec<Vec<u8>>,
    /// Every opening the fake answered `open`, by purpose.
    pub(crate) opened: Vec<Purpose>,
    /// The highest version the fake speaks: 9 by default, 8 for a service
    /// with no held turn's answer and no tables' install, 7 for a service
    /// with no schema lay and no state install, 6 for one whose final lines
    /// carry no run's time, 5 for a service
    /// with no state seed, 4 for one with no model's check, 3 for one with
    /// no prompt, 2 for a service of
    /// the loop and no enrollment, or 1 for one of the eight verbs alone.
    pub(crate) speaks: u64,
    /// Every version an opening asked, in order, refused or not.
    pub(crate) asked: Vec<u64>,
    /// How long an install's bytes may take after its line: the service's
    /// 10 seconds.
    pub(crate) bytes_wait: Duration,
    /// The loop laid: its bytes, its digest and when it was laid.
    pub(crate) laid: Option<(Vec<u8>, String, String)>,
    /// The bytes of every install whose bytes all arrived, in order.
    pub(crate) installs: Vec<Vec<u8>>,
    /// **The prompt the next load seats**, as a `prompt` reads it back.
    pub(crate) prompt: FakePrompt,
    /// The bytes of every `install_prompt` whose bytes all arrived, in order.
    pub(crate) prompts: Vec<Vec<u8>>,
    /// The `save_points` object `list-save-points` answers.
    pub(crate) save_points: serde_json::Value,
    /// Every save point a `restore_named` named, in order.
    pub(crate) restores: Vec<String>,
    /// **What a `check_model` answers** (section 8.13): the root program's
    /// exit and its object. By default exit 0 and `model_checked` naming
    /// `bf16`, one file and [`FAKE_ARTIFACT`].
    pub(crate) check: (i32, serde_json::Value),
    /// How many `check_model` asks the fake took.
    pub(crate) checks: u64,
    /// The bytes of every `seed_state` and `install_state` whose bytes all
    /// arrived, in order.
    pub(crate) seeds: Vec<Vec<u8>>,
    /// The line each of [`State::seeds`] ran: `seed` for a `seed_state`,
    /// `install-state` for an `install_state` (section 8.16).
    pub(crate) seed_lines: Vec<&'static str>,
    /// The bytes of every `lay_schema` whose bytes all arrived, in order.
    pub(crate) lays: Vec<Vec<u8>>,
    /// **The schema laid**: its bytes, digest, version and origin, as a
    /// `lay_schema` that passed laid them.
    pub(crate) schema: Option<(Vec<u8>, String, u64, String)>,
    /// **Every `held_turn` the fake took** (section 8.17): the line it ran,
    /// and the run and turn it carried, in order.
    pub(crate) holds: Vec<(&'static str, String, String)>,
    /// The bytes of every `install_tables` whose bytes all arrived, in
    /// order (section 8.18).
    pub(crate) tables: Vec<Vec<u8>>,
}

/// **Two of the root program's checks of a laying, mirrored** (section
/// 8.16 at WeaverAgent's `ea274ae2`): against the schema laid, each entry
/// keyed by a table's name read as its rows; a row of a table some named
/// append names whose `origin` is not `operator` refuses check `origin`
/// naming its column, the tables in the file's order, and then a 17th
/// `group` row of `routes` refuses check `group_routes`. Every other check
/// is a script's. The fake sends no parts, so a row's place is its index.
/// At every connection version, as the root program judges them.
fn laying_refused(s: &State, frame: &crate::state_value::SeedFrame) -> Option<serde_json::Value> {
    use crate::schema_file::fixed_rows;
    let (bytes, ..) = s.schema.as_ref()?;
    let file = crate::schema_file::parse(bytes).ok()?;
    let rows = |table: &str| -> Vec<serde_json::Map<String, serde_json::Value>> {
        frame
            .entries
            .iter()
            .find(|(key, _)| key == table)
            .and_then(|(_, value)| serde_json::from_str(value.spelling()).ok())
            .unwrap_or_default()
    };
    let refusal = |table: &str, row: usize, check: &str, column: Option<&str>| {
        let mut object = serde_json::json!({
            "kind": "tables_refused",
            "cause": "check",
            "table": table,
            "row": row,
            "check": check,
        });
        if let Some(column) = column {
            object["column"] = column.into();
        }
        object
    };
    for table in file.tables.iter().filter(|t| file.appended(&t.name)) {
        if let Some(row) = rows(&table.name)
            .iter()
            .position(|row| fixed_rows::judge_origin(row).is_err())
        {
            return Some(refusal(&table.name, row, "origin", Some("origin")));
        }
    }
    let routes = rows(crate::schema_file::fixed::ROUTES);
    fixed_rows::group_past_bound(&routes)
        .map(|row| refusal(crate::schema_file::fixed::ROUTES, row, "group_routes", None))
}

/// The artifact the fake's default `model_checked` names.
pub(crate) const FAKE_ARTIFACT: &str =
    "models--fake--base/snapshots/0123456789abcdef0123456789abcdef01234567/base.gguf";

/// **The prompt the fake holds for the next load** (section 8.12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FakePrompt {
    None,
    Kept {
        bytes: Vec<u8>,
        sha256: String,
        save_point: String,
    },
    Unkept {
        sha256: String,
        save_point: String,
    },
    Unknown {
        save_point: String,
    },
}

/// A fresh `instance`: 16 lowercase hex digits from the OS's random source.
fn draw() -> String {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).expect("the OS draws random bytes");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// The fake service.
pub(crate) struct FakeService {
    _dir: tempfile::TempDir,
    pub(crate) socket: PathBuf,
    state: Arc<Mutex<State>>,
    run: JoinHandle<()>,
    /// Bumped at a restart; dropped with the fake. Every connection
    /// closes at either.
    epoch: watch::Sender<u64>,
}

impl FakeService {
    /// A fake service standing at a temporary socket, granting `grants` and
    /// answering `show` with `state`.
    pub(crate) fn start(grants: &[&str], state: &str) -> Self {
        let dir = crate::test_dir::socket_dir().unwrap();
        let socket = dir.path().join(crate::test_dir::SOCKET);
        let state = Arc::new(Mutex::new(State {
            instance: draw(),
            refuse: None,
            answer_delay: Duration::ZERO,
            raw_answer: None,
            opening_wait: Duration::from_secs(10),
            grants: Grants::List(grants.iter().map(|g| (*g).to_owned()).collect()),
            granted: None,
            scripts: VecDeque::new(),
            show_state: state.to_owned(),
            in_transition: 0,
            slow: None,
            fails: None,
            held: Vec::new(),
            ended: None,
            ran: Vec::new(),
            runs: Vec::new(),
            agent: None,
            relay: None,
            relay_died: false,
            die_next: false,
            window_next: false,
            stall_next: false,
            log_closes_at_once: false,
            log: None,
            log_seq: 0,
            opened: Vec::new(),
            speaks: 9,
            gate_dir: Some(crate::test_dir::tempdir().unwrap()),
            adopts: Vec::new(),
            asked: Vec::new(),
            bytes_wait: Duration::from_secs(10),
            laid: None,
            installs: Vec::new(),
            prompt: FakePrompt::None,
            prompts: Vec::new(),
            save_points: serde_json::json!({"kind": "save_points", "lines": []}),
            restores: Vec::new(),
            check: (
                0,
                serde_json::json!({
                    "kind": "model_checked",
                    "file_type": "bf16",
                    "files": 1,
                    "artifact": FAKE_ARTIFACT,
                }),
            ),
            checks: 0,
            seeds: Vec::new(),
            seed_lines: Vec::new(),
            lays: Vec::new(),
            schema: None,
            holds: Vec::new(),
            tables: Vec::new(),
        }));
        let listener = UnixListener::bind(&socket).unwrap();
        let shared = state.clone();
        let (epoch, _) = watch::channel(0u64);
        let epochs = epoch.clone();
        let run = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    return;
                };
                tokio::spawn(serve(stream, shared.clone(), epochs.subscribe()));
            }
        });
        Self {
            _dir: dir,
            socket,
            state,
            run,
            epoch,
        }
    }

    /// Read or set what the fake holds.
    pub(crate) fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.state.lock().unwrap())
    }

    /// Refuse every opening of `purpose` (`None`: any) with `word`.
    pub(crate) fn refuse(&self, purpose: Option<Purpose>, word: &str) {
        self.with(|s| {
            s.refuse = Some((
                purpose,
                Refused::new(word, format!("the fake refuses {word}")),
            ))
        });
    }

    pub(crate) fn script(&self, script: Script) {
        self.with(|s| s.scripts.push_back(script));
    }

    /// **The service restarts**: every connection standing closes, a new
    /// `instance`, no run kept, and a run it started goes on with its end
    /// recorded nowhere and sent to no one.
    pub(crate) fn restart(&self) {
        self.with(|s| {
            s.instance = draw();
            s.held.clear();
            s.ended = None;
        });
        self.epoch.send_modify(|e| *e += 1);
    }

    /// The next trace opening is answered `open` and closed before any
    /// header byte, as a relay that died after the dial; every opening
    /// after it is refused `relay_unreachable`.
    pub(crate) fn relay_dies_next(&self) {
        self.with(|s| s.die_next = true);
    }

    /// The next trace opening is answered `open` and closed before any
    /// header byte, as a relay whose window passed; the next is admitted.
    pub(crate) fn window_passes_next(&self) {
        self.with(|s| s.window_next = true);
    }

    /// The next trace opening is answered `open` and closed before any
    /// header byte, as a relay whose window passed, and the one after it is
    /// answered `open` and sends nothing until the connector closes, as a
    /// relay that took the request late and is slow to answer.
    pub(crate) fn window_passes_then_stalls(&self) {
        self.with(|s| {
            s.window_next = true;
            s.stall_next = true;
        });
    }

    /// Send one message down the log connection standing, if one stands.
    pub(crate) fn log(&self, event: &admin_service::LogEvent) {
        self.send_log(LogOut::Line(event.to_line()));
    }

    /// Send raw bytes down the log connection standing, as they stand.
    pub(crate) fn log_raw(&self, bytes: &[u8]) {
        self.send_log(LogOut::Line(bytes.to_vec()));
    }

    /// `refused` `log_behind`, then the close.
    pub(crate) fn log_behind(&self) {
        self.send_log(LogOut::Behind);
    }

    /// Close the log connection standing, with nothing sent.
    pub(crate) fn log_close(&self) {
        self.send_log(LogOut::Close);
    }

    fn send_log(&self, out: LogOut) {
        if let Some((_, tx)) = &self.state.lock().unwrap().log {
            let _ = tx.send(out);
        }
    }
}

impl Drop for FakeService {
    /// The accept loop ends, and every connection closes as the epoch's
    /// sender goes with the fake.
    fn drop(&mut self) {
        self.run.abort();
        self.epoch.send_modify(|e| *e += 1);
    }
}

/// **The root program's name rule, as the fake judges it**: non-empty ASCII
/// letters, digits, `-` and `_`, and never `admin`.
fn name_judges(name: &str) -> bool {
    !name.is_empty()
        && name != "admin"
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

async fn write(stream: &mut UnixStream, bytes: &[u8]) {
    let _ = stream.write_all(bytes).await;
}

fn refused(refusal: Refused) -> Vec<u8> {
    to_line(&serde_json::json!({ "refused": refusal }))
}

/// **One connection**: admission, the opening line, and its purpose.
async fn serve(mut stream: UnixStream, state: Arc<Mutex<State>>, mut epoch: watch::Receiver<u64>) {
    // **The peer is judged at accept**: the test's own uid alone.
    // SAFETY: geteuid takes nothing and cannot fail.
    let me = unsafe { libc::geteuid() };
    match stream.peer_cred() {
        Ok(cred) if cred.uid() == me => {}
        _ => return,
    }
    let (refuse, delay, raw, wait) = {
        let s = state.lock().unwrap();
        (
            s.refuse.clone(),
            s.answer_delay,
            s.raw_answer.clone(),
            s.opening_wait,
        )
    };
    if let Some((_, refusal)) = refuse.as_ref().filter(|(_, r)| r.word == word::FULL) {
        write(&mut stream, &refused(refusal.clone())).await;
        return;
    }
    let mut reader = BufReader::new(stream);
    let line = match tokio::time::timeout(wait, read_line(&mut reader, 4096)).await {
        Err(_) => {
            write(
                reader.get_mut(),
                &refused(Refused::new(word::OPENING_LATE, "no opening line in time")),
            )
            .await;
            return;
        }
        Ok(Ok(Some(line))) => line,
        Ok(Ok(None)) => return,
        Ok(Err(_)) => {
            write(
                reader.get_mut(),
                &refused(Refused::new(
                    word::OPENING_MALFORMED,
                    "past its bound or cut",
                )),
            )
            .await;
            return;
        }
    };
    let judged = judge(&line).and_then(|(version, purpose, agent)| {
        let mut s = state.lock().unwrap();
        s.asked.push(version);
        if version > s.speaks {
            let mut refusal = Refused::new(word::VERSION_UNKNOWN, "a version above the service's");
            refusal.versions = Some((1..=s.speaks).collect());
            return Err(refusal);
        }
        match &s.agent {
            Some(served) if *served != agent => Err(Refused::new(
                word::NAME_REFUSED,
                "the fake serves one agent, and this is another",
            )),
            Some(_) => Ok((version, purpose)),
            None => {
                s.agent = Some(agent);
                Ok((version, purpose))
            }
        }
    });
    let (version, purpose) = match judged {
        Ok(judged) => judged,
        Err(refusal) => {
            write(reader.get_mut(), &refused(refusal)).await;
            return;
        }
    };
    tokio::time::sleep(delay).await;
    if let Some(raw) = raw {
        write(reader.get_mut(), &raw).await;
        return;
    }
    if let Some((only, refusal)) = refuse
        && only.is_none_or(|only| only == purpose)
    {
        write(reader.get_mut(), &refused(refusal)).await;
        return;
    }
    // **A restart or the fake's drop closes the connection**: the trace
    // and log futures are dropped with their streams; a control connection
    // closes its shared writer itself, since a verb's task holds it.
    match purpose {
        Purpose::Control => control(reader, state, epoch, version).await,
        Purpose::Trace => {
            tokio::select! {
                () = trace(reader, state, version) => {}
                _ = epoch.changed() => {}
            }
        }
        Purpose::Log => {
            tokio::select! {
                () = log(reader, state, version) => {}
                _ = epoch.changed() => {}
            }
        }
    }
}

/// **Judge an opening line** as the contract's table does: its version,
/// judged against what the fake speaks by the caller, its purpose and its
/// agent.
fn judge(line: &[u8]) -> Result<(u64, Purpose, String), Refused> {
    let malformed = |why: &str| Refused::new(word::OPENING_MALFORMED, why);
    let value: serde_json::Value =
        serde_json::from_slice(line).map_err(|_| malformed("does not parse"))?;
    let body = value
        .as_object()
        .filter(|o| o.len() == 1)
        .and_then(|o| o.get("weaver_admin"))
        .and_then(|b| b.as_object())
        .ok_or_else(|| malformed("lacks a member"))?;
    let version = body
        .get("version")
        .and_then(|v| v.as_u64())
        .filter(|v| *v >= 1)
        .ok_or_else(|| malformed("the version is not a positive integer"))?;
    let (Some(purpose), Some(agent)) = (
        body.get("purpose").and_then(|p| p.as_str()),
        body.get("agent").and_then(|a| a.as_str()),
    ) else {
        return Err(malformed("lacks a member"));
    };
    let purpose = match purpose {
        "control" => Purpose::Control,
        "trace" => Purpose::Trace,
        "log" => Purpose::Log,
        _ => {
            let mut refusal = Refused::new(word::PURPOSE_UNKNOWN, "not a purpose of version 1");
            refusal.purposes = Some(vec!["control".into(), "trace".into(), "log".into()]);
            return Err(refusal);
        }
    };
    if !name_judges(agent) {
        return Err(Refused::new(word::NAME_REFUSED, "the name fails the rule"));
    }
    Ok((version, purpose, agent.to_owned()))
}

/// **A principal of exactly its shape** (section 8.4): `{"kind":"server"}`,
/// or `{"kind":"person","person_id":"pe-<16 lowercase hex>"}`, and no
/// other member.
fn principal(value: &serde_json::Value) -> Option<Principal> {
    let o = value.as_object()?;
    match (o.get("kind")?.as_str()?, o.len()) {
        ("server", 1) => Some(Principal::Server),
        ("person", 2) => {
            let id = o.get("person_id")?.as_str()?;
            let hex = id.strip_prefix("pe-")?;
            (hex.len() == 16 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))).then(
                || Principal::Person {
                    person_id: id.to_owned(),
                },
            )
        }
        _ => None,
    }
}

/// The writing half of a control connection, shared by its asks; `None`
/// once the fake has closed it.
type Writer = Arc<tokio::sync::Mutex<Option<OwnedWriteHalf>>>;

async fn say(writer: &Writer, bytes: &[u8]) {
    if let Some(w) = writer.lock().await.as_mut() {
        let _ = w.write_all(bytes).await;
    }
}

/// Close the connection's writing half: the connector reads its end.
async fn close(writer: &Writer) {
    if let Some(mut w) = writer.lock().await.take() {
        let _ = w.shutdown().await;
    }
}

fn open_line(state: &Arc<Mutex<State>>, purpose: Purpose, version: u64) -> Vec<u8> {
    let mut s = state.lock().unwrap();
    s.opened.push(purpose);
    to_line(&serde_json::json!({"open": {"version": version, "instance": s.instance}}))
}

/// **A control connection**: one ask at a time, each answered by a task of
/// its own, so a run goes on when the connection closes.
async fn control(
    reader: BufReader<UnixStream>,
    state: Arc<Mutex<State>>,
    mut epoch: watch::Receiver<u64>,
    version: u64,
) {
    let open = open_line(&state, Purpose::Control, version);
    let (read, mut write_half) = reader.into_inner().into_split();
    let _ = write_half.write_all(&open).await;
    let writer: Writer = Arc::new(tokio::sync::Mutex::new(Some(write_half)));
    let outstanding = Arc::new(AtomicBool::new(false));
    let mut read = BufReader::new(read);
    loop {
        let next = tokio::select! {
            next = read_line(&mut read, 4096) => next,
            _ = epoch.changed() => {
                close(&writer).await;
                return;
            }
        };
        let line = match next {
            Ok(Some(line)) => line,
            Ok(None) => return,
            Err(_) => {
                say(
                    &writer,
                    &refused(Refused::new(word::ASK_MALFORMED, "past its bound")),
                )
                .await;
                close(&writer).await;
                return;
            }
        };
        if outstanding.load(Ordering::SeqCst) {
            say(
                &writer,
                &refused(Refused::new(word::ASK_OUTSTANDING, "one ask at a time")),
            )
            .await;
            close(&writer).await;
            return;
        }
        let malformed = || refused(Refused::new(word::ASK_MALFORMED, "not an ask of its shape"));
        let Some((name, body)) = serde_json::from_slice::<serde_json::Value>(&line)
            .ok()
            .and_then(|v| v.as_object().filter(|o| o.len() == 1).cloned())
            .and_then(|o| o.into_iter().next())
            .filter(|(_, body)| body.is_object())
        else {
            say(&writer, &malformed()).await;
            close(&writer).await;
            return;
        };
        // **An ask naming `length` frames bytes**: at version 2 an
        // `install_loop` alone, at 3 a `gate_adopt` too; anywhere else it is
        // malformed, since what follows can no longer be told from a line
        // (section 8.2).
        let framed = (version >= 2 && name == "install_loop")
            || (version >= 3 && name == "gate_adopt")
            || (version >= 4 && name == "install_prompt")
            || (version >= 6 && name == "seed_state")
            || (version >= 8 && (name == "lay_schema" || name == "install_state"))
            || (version >= 9 && name == "install_tables");
        if body.get("length").is_some() && !framed {
            say(&writer, &malformed()).await;
            close(&writer).await;
            return;
        }
        match name.as_str() {
            "grants" => {
                let grants = state.lock().unwrap().grants.clone();
                match grants {
                    Grants::List(verbs) => {
                        let line = to_line(&serde_json::json!({"grants": {"verbs": verbs}}));
                        say(&writer, &line).await;
                    }
                    Grants::Unread => {
                        say(
                            &writer,
                            &refused(Refused::new(word::GRANTS_UNREAD, "a read failed")),
                        )
                        .await;
                    }
                    Grants::Silent => {
                        outstanding.store(true, Ordering::SeqCst);
                    }
                }
            }
            "run" => {
                let line = {
                    let s = state.lock().unwrap();
                    // **`ended` at the asking connection's version**
                    // (version 7): its time only where that names it.
                    let ended = s.ended.clone().map(|e| at_version(e, version));
                    to_line(&serde_json::json!({"run": {
                        "instance": s.instance,
                        "standing": s.held,
                        "ended": ended,
                    }}))
                };
                say(&writer, &line).await;
            }
            "verb" => {
                let verb = body.get("verb").and_then(|v| v.as_str()).map(str::to_owned);
                let principal = body.get("principal").and_then(principal);
                let (Some(verb), Some(principal)) = (verb, principal) else {
                    say(&writer, &malformed()).await;
                    close(&writer).await;
                    return;
                };
                if !VERBS.contains(&verb.as_str()) {
                    say(
                        &writer,
                        &refused(Refused::new(word::VERB_UNKNOWN, "not one of the eight")),
                    )
                    .await;
                    continue;
                }
                outstanding.store(true, Ordering::SeqCst);
                let (state, writer, outstanding) =
                    (state.clone(), writer.clone(), outstanding.clone());
                tokio::spawn(async move {
                    run(
                        &state,
                        &writer,
                        &outstanding,
                        version,
                        verb,
                        principal,
                        Act::State,
                    )
                    .await;
                });
            }
            "install_loop" if framed => {
                // **The frame, then the bytes within the wait** (section
                // 8.9): a frame of another shape, or bytes late, is refused
                // `ask_malformed` and closes the connection.
                let length = body
                    .get("length")
                    .and_then(|l| l.as_u64())
                    .filter(|l| (1..=admin_service::LOOP_BOUND as u64).contains(l));
                let sha256 = body
                    .get("sha256")
                    .and_then(|d| d.as_str())
                    .filter(|d| admin_service::is_sha256(d))
                    .map(str::to_owned);
                let principal = body.get("principal").and_then(principal);
                let (Some(length), Some(sha256), Some(principal)) = (length, sha256, principal)
                else {
                    say(&writer, &malformed()).await;
                    close(&writer).await;
                    return;
                };
                let wait = state.lock().unwrap().bytes_wait;
                let mut bytes = vec![0u8; length as usize];
                let got = tokio::time::timeout(wait, read.read_exact(&mut bytes)).await;
                if !matches!(got, Ok(Ok(_))) {
                    say(
                        &writer,
                        &refused(Refused::new(
                            word::ASK_MALFORMED,
                            "the bytes came late or short",
                        )),
                    )
                    .await;
                    close(&writer).await;
                    return;
                }
                state.lock().unwrap().installs.push(bytes.clone());
                outstanding.store(true, Ordering::SeqCst);
                let (state, writer, outstanding) =
                    (state.clone(), writer.clone(), outstanding.clone());
                tokio::spawn(async move {
                    let act = Act::Install { bytes, sha256 };
                    run(
                        &state,
                        &writer,
                        &outstanding,
                        version,
                        "install-loop".into(),
                        principal,
                        act,
                    )
                    .await;
                });
            }
            "gate_request" if version >= 3 => {
                let Some(principal) = body.get("principal").and_then(principal) else {
                    say(&writer, &malformed()).await;
                    close(&writer).await;
                    return;
                };
                outstanding.store(true, Ordering::SeqCst);
                let (state, writer, outstanding) =
                    (state.clone(), writer.clone(), outstanding.clone());
                tokio::spawn(async move {
                    run(
                        &state,
                        &writer,
                        &outstanding,
                        version,
                        "gate-request".into(),
                        principal,
                        Act::GateRequest,
                    )
                    .await;
                });
            }
            "gate_adopt" if framed => {
                // **Section 8.9's frame at its own bound** (section 8.11).
                let length = body
                    .get("length")
                    .and_then(|l| l.as_u64())
                    .filter(|l| (1..=admin_service::GATE_ANSWER_BOUND as u64).contains(l));
                let sha256 = body
                    .get("sha256")
                    .and_then(|d| d.as_str())
                    .filter(|d| admin_service::is_sha256(d))
                    .map(str::to_owned);
                let principal = body.get("principal").and_then(principal);
                let (Some(length), Some(sha256), Some(principal)) = (length, sha256, principal)
                else {
                    say(&writer, &malformed()).await;
                    close(&writer).await;
                    return;
                };
                let wait = state.lock().unwrap().bytes_wait;
                let mut bytes = vec![0u8; length as usize];
                let got = tokio::time::timeout(wait, read.read_exact(&mut bytes)).await;
                if !matches!(got, Ok(Ok(_))) {
                    say(
                        &writer,
                        &refused(Refused::new(
                            word::ASK_MALFORMED,
                            "the bytes came late or short",
                        )),
                    )
                    .await;
                    close(&writer).await;
                    return;
                }
                state.lock().unwrap().adopts.push(bytes.clone());
                outstanding.store(true, Ordering::SeqCst);
                let (state, writer, outstanding) =
                    (state.clone(), writer.clone(), outstanding.clone());
                tokio::spawn(async move {
                    let act = Act::GateAdopt { bytes, sha256 };
                    run(
                        &state,
                        &writer,
                        &outstanding,
                        version,
                        "gate-adopt".into(),
                        principal,
                        act,
                    )
                    .await;
                });
            }
            "install_prompt" if framed => {
                // **Section 8.9's frame at the prompt's bound** (section
                // 8.12): a frame of another shape, or bytes late, is refused
                // `ask_malformed` and closes the connection.
                let length = body
                    .get("length")
                    .and_then(|l| l.as_u64())
                    .filter(|l| (1..=admin_service::PROMPT_BOUND as u64).contains(l));
                let sha256 = body
                    .get("sha256")
                    .and_then(|d| d.as_str())
                    .filter(|d| admin_service::is_sha256(d))
                    .map(str::to_owned);
                let principal = body.get("principal").and_then(principal);
                let (Some(length), Some(sha256), Some(principal)) = (length, sha256, principal)
                else {
                    say(&writer, &malformed()).await;
                    close(&writer).await;
                    return;
                };
                let wait = state.lock().unwrap().bytes_wait;
                let mut bytes = vec![0u8; length as usize];
                let got = tokio::time::timeout(wait, read.read_exact(&mut bytes)).await;
                if !matches!(got, Ok(Ok(_))) {
                    say(
                        &writer,
                        &refused(Refused::new(
                            word::ASK_MALFORMED,
                            "the bytes came late or short",
                        )),
                    )
                    .await;
                    close(&writer).await;
                    return;
                }
                state.lock().unwrap().prompts.push(bytes.clone());
                outstanding.store(true, Ordering::SeqCst);
                let (state, writer, outstanding) =
                    (state.clone(), writer.clone(), outstanding.clone());
                tokio::spawn(async move {
                    let act = Act::Seed { bytes, sha256 };
                    run(
                        &state,
                        &writer,
                        &outstanding,
                        version,
                        admin_service::prompt_line(version).into(),
                        principal,
                        act,
                    )
                    .await;
                });
            }
            "seed_state" | "install_state" if framed => {
                // **Section 8.9's frame at the seed's bound** (section
                // 8.14): a frame of another shape, or bytes late, is refused
                // `ask_malformed` and closes the connection.
                let length = body
                    .get("length")
                    .and_then(|l| l.as_u64())
                    .filter(|l| (1..=crate::state_value::SEED_FRAME_BOUND as u64).contains(l));
                let sha256 = body
                    .get("sha256")
                    .and_then(|d| d.as_str())
                    .filter(|d| admin_service::is_sha256(d))
                    .map(str::to_owned);
                let principal = body.get("principal").and_then(principal);
                let (Some(length), Some(sha256), Some(principal)) = (length, sha256, principal)
                else {
                    say(&writer, &malformed()).await;
                    close(&writer).await;
                    return;
                };
                let wait = state.lock().unwrap().bytes_wait;
                let mut bytes = vec![0u8; length as usize];
                let got = tokio::time::timeout(wait, read.read_exact(&mut bytes)).await;
                if !matches!(got, Ok(Ok(_))) {
                    say(
                        &writer,
                        &refused(Refused::new(
                            word::ASK_MALFORMED,
                            "the bytes came late or short",
                        )),
                    )
                    .await;
                    close(&writer).await;
                    return;
                }
                let line = if name == "install_state" {
                    "install-state"
                } else {
                    "seed"
                };
                {
                    let mut s = state.lock().unwrap();
                    s.seeds.push(bytes.clone());
                    s.seed_lines.push(line);
                }
                outstanding.store(true, Ordering::SeqCst);
                let (state, writer, outstanding) =
                    (state.clone(), writer.clone(), outstanding.clone());
                tokio::spawn(async move {
                    let act = Act::SeedState { bytes, sha256 };
                    run(
                        &state,
                        &writer,
                        &outstanding,
                        version,
                        line.into(),
                        principal,
                        act,
                    )
                    .await;
                });
            }
            "lay_schema" if framed => {
                // **Section 8.9's frame at the schema's bound, with its two
                // members** (section 8.16): a frame of another shape, or
                // bytes late, is refused `ask_malformed` and closes the
                // connection.
                let length = body
                    .get("length")
                    .and_then(|l| l.as_u64())
                    .filter(|l| (1..=admin_service::SCHEMA_BOUND as u64).contains(l));
                let sha256 = body
                    .get("sha256")
                    .and_then(|d| d.as_str())
                    .filter(|d| admin_service::is_sha256(d))
                    .map(str::to_owned);
                let schema_version = body
                    .get("version")
                    .and_then(|v| v.as_u64())
                    .filter(|v| (1..=i64::MAX as u64).contains(v));
                let origin = body
                    .get("origin")
                    .and_then(|o| o.as_str())
                    .filter(|o| {
                        (1..=admin_service::ORIGIN_BOUND).contains(&o.len())
                            && o.bytes().all(|b| (0x20..=0x7e).contains(&b))
                    })
                    .map(str::to_owned);
                let principal = body.get("principal").and_then(principal);
                let (
                    Some(length),
                    Some(sha256),
                    Some(schema_version),
                    Some(origin),
                    Some(principal),
                ) = (length, sha256, schema_version, origin, principal)
                else {
                    say(&writer, &malformed()).await;
                    close(&writer).await;
                    return;
                };
                let wait = state.lock().unwrap().bytes_wait;
                let mut bytes = vec![0u8; length as usize];
                let got = tokio::time::timeout(wait, read.read_exact(&mut bytes)).await;
                if !matches!(got, Ok(Ok(_))) {
                    say(
                        &writer,
                        &refused(Refused::new(
                            word::ASK_MALFORMED,
                            "the bytes came late or short",
                        )),
                    )
                    .await;
                    close(&writer).await;
                    return;
                }
                state.lock().unwrap().lays.push(bytes.clone());
                outstanding.store(true, Ordering::SeqCst);
                let (state, writer, outstanding) =
                    (state.clone(), writer.clone(), outstanding.clone());
                tokio::spawn(async move {
                    let act = Act::LaySchema {
                        bytes,
                        sha256,
                        version: schema_version,
                        origin,
                        routes_required: version >= admin_service::HOLD_VERSION,
                    };
                    run(
                        &state,
                        &writer,
                        &outstanding,
                        version,
                        "lay-schema".into(),
                        principal,
                        act,
                    )
                    .await;
                });
            }
            "install_tables" if framed => {
                // **Section 8.9's frame at the tables' bound** (section
                // 8.18): a frame of another shape, or bytes late, is refused
                // `ask_malformed` and closes the connection.
                let length = body
                    .get("length")
                    .and_then(|l| l.as_u64())
                    .filter(|l| (1..=admin_service::TABLES_BOUND as u64).contains(l));
                let sha256 = body
                    .get("sha256")
                    .and_then(|d| d.as_str())
                    .filter(|d| admin_service::is_sha256(d))
                    .map(str::to_owned);
                let principal = body.get("principal").and_then(principal);
                let (Some(length), Some(sha256), Some(principal)) = (length, sha256, principal)
                else {
                    say(&writer, &malformed()).await;
                    close(&writer).await;
                    return;
                };
                let wait = state.lock().unwrap().bytes_wait;
                let mut bytes = vec![0u8; length as usize];
                let got = tokio::time::timeout(wait, read.read_exact(&mut bytes)).await;
                if !matches!(got, Ok(Ok(_))) {
                    say(
                        &writer,
                        &refused(Refused::new(
                            word::ASK_MALFORMED,
                            "the bytes came late or short",
                        )),
                    )
                    .await;
                    close(&writer).await;
                    return;
                }
                state.lock().unwrap().tables.push(bytes.clone());
                outstanding.store(true, Ordering::SeqCst);
                let (state, writer, outstanding) =
                    (state.clone(), writer.clone(), outstanding.clone());
                tokio::spawn(async move {
                    let act = Act::InstallTables { bytes, sha256 };
                    run(
                        &state,
                        &writer,
                        &outstanding,
                        version,
                        "install-tables".into(),
                        principal,
                        act,
                    )
                    .await;
                });
            }
            "held_turn" if version >= 9 => {
                // **The answer, the run and the turn** (section 8.17): an
                // answer of `release` or `refuse`, the run and the turn each
                // a string of 1 to 256 bytes with no control character; a
                // member of another shape is `ask_malformed`.
                let answer = body
                    .get("answer")
                    .and_then(|a| a.as_str())
                    .and_then(|a| match a {
                        "release" => Some(admin_service::HeldAnswer::Release),
                        "refuse" => Some(admin_service::HeldAnswer::Refuse),
                        _ => None,
                    });
                let id = |key: &str| {
                    body.get(key)
                        .and_then(|v| v.as_str())
                        .filter(|v| admin_service::is_held_id(v))
                        .map(str::to_owned)
                };
                let principal = body.get("principal").and_then(principal);
                let (Some(answer), Some(held_run), Some(turn), Some(principal)) =
                    (answer, id("run"), id("turn"), principal)
                else {
                    say(&writer, &malformed()).await;
                    close(&writer).await;
                    return;
                };
                state
                    .lock()
                    .unwrap()
                    .holds
                    .push((answer.line(), held_run.clone(), turn.clone()));
                outstanding.store(true, Ordering::SeqCst);
                let (state, writer, outstanding) =
                    (state.clone(), writer.clone(), outstanding.clone());
                tokio::spawn(async move {
                    let act = Act::HeldTurn {
                        answer,
                        run: held_run,
                        turn,
                    };
                    run(
                        &state,
                        &writer,
                        &outstanding,
                        version,
                        answer.line().into(),
                        principal,
                        act,
                    )
                    .await;
                });
            }
            "prompt" | "save_points" if version >= 4 => {
                let Some(principal) = body.get("principal").and_then(principal) else {
                    say(&writer, &malformed()).await;
                    close(&writer).await;
                    return;
                };
                let (verb, act) = if name == "prompt" {
                    ("read-prompt", Act::ReadPrompt)
                } else {
                    ("list-save-points", Act::SavePoints)
                };
                outstanding.store(true, Ordering::SeqCst);
                let (state, writer, outstanding) =
                    (state.clone(), writer.clone(), outstanding.clone());
                tokio::spawn(async move {
                    run(
                        &state,
                        &writer,
                        &outstanding,
                        version,
                        verb.into(),
                        principal,
                        act,
                    )
                    .await;
                });
            }
            "restore_named" if version >= 4 => {
                let save_point = body
                    .get("save_point")
                    .and_then(|v| v.as_str())
                    .filter(|v| (1..=admin_service::SAVE_POINT_BOUND).contains(&v.len()))
                    .map(str::to_owned);
                let principal = body.get("principal").and_then(principal);
                let (Some(save_point), Some(principal)) = (save_point, principal) else {
                    say(&writer, &malformed()).await;
                    close(&writer).await;
                    return;
                };
                state.lock().unwrap().restores.push(save_point.clone());
                outstanding.store(true, Ordering::SeqCst);
                let (state, writer, outstanding) =
                    (state.clone(), writer.clone(), outstanding.clone());
                tokio::spawn(async move {
                    let act = Act::RestoreNamed { save_point };
                    run(
                        &state,
                        &writer,
                        &outstanding,
                        version,
                        "restore".into(),
                        principal,
                        act,
                    )
                    .await;
                });
            }
            "check_model" if version >= 5 => {
                let Some(principal) = body.get("principal").and_then(principal) else {
                    say(&writer, &malformed()).await;
                    close(&writer).await;
                    return;
                };
                state.lock().unwrap().checks += 1;
                outstanding.store(true, Ordering::SeqCst);
                let (state, writer, outstanding) =
                    (state.clone(), writer.clone(), outstanding.clone());
                tokio::spawn(async move {
                    run(
                        &state,
                        &writer,
                        &outstanding,
                        version,
                        "check-model".into(),
                        principal,
                        Act::CheckModel,
                    )
                    .await;
                });
            }
            "loop" if version >= 2 => {
                let Some(principal) = body.get("principal").and_then(principal) else {
                    say(&writer, &malformed()).await;
                    close(&writer).await;
                    return;
                };
                outstanding.store(true, Ordering::SeqCst);
                let (state, writer, outstanding) =
                    (state.clone(), writer.clone(), outstanding.clone());
                tokio::spawn(async move {
                    run(
                        &state,
                        &writer,
                        &outstanding,
                        version,
                        "read-loop".into(),
                        principal,
                        Act::ReadLoop,
                    )
                    .await;
                });
            }
            _ => {
                say(
                    &writer,
                    &refused(Refused::new(
                        word::ASK_UNKNOWN,
                        format!("not an ask of version {version}"),
                    )),
                )
                .await;
            }
        }
    }
}

/// The answer a verb gives from the state the fake holds, a `show` taking
/// one of its `in_transition` count.
fn state_answer(s: &mut State, show: bool) -> serde_json::Value {
    if show && s.in_transition > 0 {
        s.in_transition -= 1;
        return serde_json::json!({"kind": "in_transition", "constituents": [4100]});
    }
    let load = if s.show_state == "idle" {
        serde_json::json!({"declaration": "sha-show"})
    } else {
        serde_json::Value::Null
    };
    serde_json::json!({"kind": "state", "state": s.show_state, "load": load})
}

/// **One verb ask, to its final line**: the grant read in the request, then
/// machine A, then the run. `unscripted` is what it comes to where no
/// script takes it: the state the fake holds for a verb, and the loop's own
/// for `install-loop` and `read-loop`.
///
/// **The ask's flag is cleared before its last line goes out**, so the
/// connector's next ask, sent as soon as that line arrives, never meets
/// `ask_outstanding`.
async fn run(
    state: &Arc<Mutex<State>>,
    writer: &Writer,
    outstanding: &AtomicBool,
    version: u64,
    verb: String,
    principal: Principal,
    unscripted: Act,
) {
    let last_line = async |bytes: Vec<u8>| {
        outstanding.store(false, Ordering::SeqCst);
        say(writer, &bytes).await;
    };
    // **Never held nor kept as ended**: a `show`, and a `read-loop`, which
    // starts beside any run (section 8.9).
    let show = ["show", "read-loop", "read-prompt", "list-save-points"].contains(&verb.as_str());
    // The script it takes, the grant's read and machine A, under one lock.
    let admitted = {
        let mut s = state.lock().unwrap();
        let script = if s.fails.as_deref() == Some(verb.as_str()) {
            Script::of(None, Act::Fault(format!("{verb} faulted")))
        } else {
            let at = s.scripts.iter().position(|script| match &script.verb {
                Some(v) => *v == verb,
                None => true,
            });
            at.and_then(|at| s.scripts.remove(at))
                .unwrap_or_else(|| Script::of(None, unscripted))
        };
        // **The grant is read first** (section 8.4): a scripted
        // `grant_unread` is that read failing; `not_granted` whatever
        // stands; any other scripted refusal only for a granted verb.
        let scripted = match &script.act {
            Act::Refuse(refusal) => Some(refusal.clone()),
            _ => None,
        };
        let granted = s
            .granted
            .clone()
            .unwrap_or_else(|| match &s.grants {
                Grants::List(verbs) => verbs.clone(),
                _ => Vec::new(),
            })
            .contains(&verb);
        if let Some(refusal) = scripted.clone().filter(|r| r.word == word::GRANT_UNREAD) {
            Err(refusal)
        } else if !granted {
            Err(Refused::new(word::NOT_GRANTED, "the grant's read exited 1"))
        } else if let Some(refusal) = scripted {
            Err(refusal)
        } else {
            let holder = s.held.first().cloned();
            let beside = holder
                .as_ref()
                .is_some_and(|h| verb == "force-unload" && h.verb == "unload" && s.held.len() == 1);
            match holder {
                Some(holder) if !show && !beside => {
                    let mut refusal = Refused::new(word::BUSY, "another run stands");
                    refusal.run = Some(holder.run);
                    Err(refusal)
                }
                _ => {
                    let run = draw();
                    if !show {
                        s.held.push(Standing {
                            run: run.clone(),
                            verb: verb.clone(),
                            started_ms: None,
                        });
                    }
                    Ok((run, s.instance.clone(), script))
                }
            }
        }
    };
    let (run, instance, script) = match admitted {
        Ok(admitted) => admitted,
        Err(refusal) => {
            last_line(refused(refusal)).await;
            return;
        }
    };
    let Script {
        act,
        before,
        after,
        then_state,
        delay,
        hold_start,
        release,
        cut,
        ..
    } = script;
    let act = match act {
        Act::Vanish => {
            state.lock().unwrap().held.retain(|h| h.run != run);
            close(writer).await;
            return;
        }
        Act::RefuseTaken(refusal) => {
            say(writer, &refused(refusal)).await;
            close(writer).await;
            Act::State
        }
        other => other,
    };
    let (act, after_start) = match act {
        Act::RefuseAfterStart(refusal) => (Act::State, Some(refusal)),
        other => (other, None),
    };
    if cut == Cut::Unstarted {
        close(writer).await;
    }
    if let Some(gate) = hold_start {
        gate.notified().await;
    }
    if matches!(act, Act::StartFails) {
        state.lock().unwrap().held.retain(|h| h.run != run);
        last_line(refused(Refused::new(
            word::NOT_STARTED,
            "the root program could not start",
        )))
        .await;
        return;
    }
    // **The root program starts**, and the run's time with it (version 7):
    // one wall-clock reading is the standing run's `started_ms` and the
    // final line's, and `elapsed_ms` runs from it, so a run held before its
    // start counts none of the wait.
    let started_ms = now_ms();
    let began = std::time::Instant::now();
    {
        let mut s = state.lock().unwrap();
        if let Some(held) = s.held.iter_mut().find(|h| h.run == run) {
            held.started_ms = Some(started_ms);
        }
        s.ran.push((verb.clone(), principal));
        s.runs.push(format!("start {verb}"));
    }
    if let Some(hook) = before {
        hook();
    }
    let snapshot = state_answer(&mut state.lock().unwrap(), verb == "show");
    if let Some(hook) = after {
        hook();
    }
    if let Some(then) = then_state {
        state.lock().unwrap().show_state = then;
    }
    if cut == Cut::BeforeStarted {
        close(writer).await;
    }
    say(
        writer,
        &to_line(&serde_json::json!({"started": {"run": run}})),
    )
    .await;
    if let Some(refusal) = after_start {
        say(writer, &refused(refusal)).await;
        close(writer).await;
    }
    if cut == Cut::WhileRunning {
        close(writer).await;
    }
    let slow = state.lock().unwrap().slow.clone();
    let slow = slow
        .filter(|(v, _)| *v == verb)
        .map_or(Duration::ZERO, |(_, d)| d);
    tokio::time::sleep(delay + slow).await;
    if let Some(gate) = release {
        gate.notified().await;
    }
    // **A prompt's read's final is its header and bytes, or a bare
    // answer**, never a run's line, and it is kept nowhere (section 8.12).
    if matches!(act, Act::ReadPrompt | Act::PromptRaw(_)) {
        let raw = matches!(act, Act::PromptRaw(_));
        let out = {
            let mut s = state.lock().unwrap();
            s.runs.push(format!("end {verb}"));
            match act {
                Act::PromptRaw(raw) => raw,
                _ => match &s.prompt {
                    FakePrompt::Kept {
                        bytes,
                        sha256,
                        save_point,
                    } => {
                        let mut out = to_line(&serde_json::json!({"prompt": {
                            "length": bytes.len(), "sha256": sha256, "save_point": save_point,
                        }}));
                        out.extend_from_slice(bytes);
                        out
                    }
                    FakePrompt::None => to_line(&serde_json::json!({"prompt": {"none": {}}})),
                    FakePrompt::Unkept { sha256, save_point } => to_line(
                        &serde_json::json!({"prompt": {"unkept": {"sha256": sha256, "save_point": save_point}}}),
                    ),
                    FakePrompt::Unknown { save_point } => to_line(
                        &serde_json::json!({"prompt": {"unknown": {"save_point": save_point}}}),
                    ),
                },
            }
        };
        last_line(out).await;
        if raw {
            close(writer).await;
        }
        return;
    }
    // **A read's final is its header and bytes, or none**, never a run's
    // line, and it is kept nowhere.
    if matches!(act, Act::ReadLoop | Act::LoopRaw(_)) {
        let raw = matches!(act, Act::LoopRaw(_));
        let out = {
            let mut s = state.lock().unwrap();
            s.runs.push(format!("end {verb}"));
            match act {
                Act::LoopRaw(raw) => raw,
                _ => match &s.laid {
                    Some((bytes, sha256, laid)) => {
                        let mut out = to_line(&serde_json::json!({"loop": {
                            "length": bytes.len(), "sha256": sha256, "laid": laid,
                        }}));
                        out.extend_from_slice(bytes);
                        out
                    }
                    None => to_line(&serde_json::json!({"loop": {"none": {}}})),
                },
            }
        };
        last_line(out).await;
        if raw {
            close(writer).await;
        }
        return;
    }
    let final_line = {
        let mut s = state.lock().unwrap();
        let last = match act {
            Act::State => Final::Ran(Ran {
                run: run.clone(),
                verb: verb.clone(),
                started_ms: None,
                elapsed_ms: None,
                exit_code: 0,
                answer: snapshot,
                stderr: String::new(),
                stderr_cut: false,
            }),
            Act::Answer {
                exit_code,
                answer,
                stderr,
                stderr_cut,
            } => Final::Ran(Ran {
                run: run.clone(),
                verb: verb.clone(),
                started_ms: None,
                elapsed_ms: None,
                exit_code,
                answer,
                stderr,
                stderr_cut,
            }),
            Act::Fault(detail) => Final::Fault(admin_service::Fault {
                run: run.clone(),
                verb: verb.clone(),
                started_ms: None,
                elapsed_ms: None,
                detail,
            }),
            Act::Install { bytes, sha256 } => {
                let digest = admin_service::sha256_hex(&bytes);
                let (exit_code, answer) = if digest == sha256 {
                    let laid = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
                    let length = bytes.len();
                    s.laid = Some((bytes, digest.clone(), laid));
                    (
                        0,
                        serde_json::json!({"kind": "loop_installed", "sha256": digest, "bytes": length}),
                    )
                } else {
                    (
                        1,
                        serde_json::json!({"kind": "loop_refused", "cause": "digest"}),
                    )
                };
                Final::Ran(Ran {
                    run: run.clone(),
                    verb: verb.clone(),
                    started_ms: None,
                    elapsed_ms: None,
                    exit_code,
                    answer,
                    stderr: String::new(),
                    stderr_cut: false,
                })
            }
            Act::GateRequest => {
                let (exit_code, answer) = gate_request(&s);
                Final::Ran(Ran {
                    run: run.clone(),
                    verb: verb.clone(),
                    started_ms: None,
                    elapsed_ms: None,
                    exit_code,
                    answer,
                    stderr: String::new(),
                    stderr_cut: false,
                })
            }
            Act::GateAdopt { bytes, sha256 } => {
                let (exit_code, answer) = gate_adopt(&s, &bytes, &sha256);
                Final::Ran(Ran {
                    run: run.clone(),
                    verb: verb.clone(),
                    started_ms: None,
                    elapsed_ms: None,
                    exit_code,
                    answer,
                    stderr: String::new(),
                    stderr_cut: false,
                })
            }
            Act::Seed { bytes, sha256 } => {
                // **The root program's judge** (section 8.12): the digest,
                // then UTF-8 with no NUL; a prompt that passes is kept under
                // a save point published for it.
                let digest = admin_service::sha256_hex(&bytes);
                let text = std::str::from_utf8(&bytes)
                    .ok()
                    .filter(|t| !t.contains('\0'));
                let (exit_code, answer) = if digest != sha256 {
                    (
                        1,
                        serde_json::json!({"kind": "prompt_refused", "cause": "digest"}),
                    )
                } else if text.is_none() {
                    (
                        1,
                        serde_json::json!({"kind": "prompt_refused", "cause": "encoding"}),
                    )
                } else {
                    // One sequence for both seeding asks (CodeRabbit on
                    // #416): each is counted at its intake, so the sum
                    // names every save point once in either order.
                    let save_point =
                        format!("{:04}-seed.save-point", s.prompts.len() + s.seeds.len());
                    let length = bytes.len();
                    s.prompt = FakePrompt::Kept {
                        bytes,
                        sha256: digest.clone(),
                        save_point: save_point.clone(),
                    };
                    (
                        0,
                        serde_json::json!({"kind": "prompt_seeded", "sha256": digest, "bytes": length, "save_point": save_point}),
                    )
                };
                Final::Ran(Ran {
                    run: run.clone(),
                    verb: verb.clone(),
                    started_ms: None,
                    elapsed_ms: None,
                    exit_code,
                    answer,
                    stderr: String::new(),
                    stderr_cut: false,
                })
            }
            Act::SeedState { bytes, sha256 } => {
                // **The root program's judge** (section 8.14): the digest,
                // then the frame; a seed that passes keeps its prompt under a
                // save point published for it, and names each entry.
                let digest = admin_service::sha256_hex(&bytes);
                let frame = admin_service::check_seed(&bytes);
                let laying = frame.as_ref().ok().and_then(|f| laying_refused(&s, f));
                let (exit_code, answer) = match (frame, laying) {
                    _ if digest != sha256 => (
                        1,
                        serde_json::json!({"kind": "prompt_refused", "cause": "digest"}),
                    ),
                    (Err(_), _) => (
                        1,
                        serde_json::json!({"kind": "prompt_refused", "cause": "entries"}),
                    ),
                    (Ok(_), Some(refused)) => (1, refused),
                    (Ok(frame), None) => {
                        let save_point =
                            format!("{:04}-seed.save-point", s.prompts.len() + s.seeds.len());
                        let prompt = frame.prompt.into_bytes();
                        let prompt_digest = admin_service::sha256_hex(&prompt);
                        let entries: Vec<serde_json::Value> = frame
                            .entries
                            .iter()
                            .map(|(key, value)| {
                                serde_json::json!({"key": key, "sha256": value.sha256(), "bytes": value.spelling().len()})
                            })
                            .collect();
                        let answer = serde_json::json!({
                            "kind": "state_seeded",
                            "sha256": prompt_digest,
                            "bytes": prompt.len(),
                            "save_point": save_point,
                            "entries": entries,
                        });
                        s.prompt = FakePrompt::Kept {
                            bytes: prompt,
                            sha256: prompt_digest,
                            save_point,
                        };
                        (0, answer)
                    }
                };
                Final::Ran(Ran {
                    run: run.clone(),
                    verb: verb.clone(),
                    started_ms: None,
                    elapsed_ms: None,
                    exit_code,
                    answer,
                    stderr: String::new(),
                    stderr_cut: false,
                })
            }
            Act::LaySchema {
                bytes,
                sha256,
                version: schema_version,
                origin,
                routes_required,
            } => {
                // **The root program's lay** (section 8.16): the digest,
                // then the grammar, then, where the frame asks for them on
                // a connection of version 9, `routes`; nothing laid lays
                // it, the same laid again answers `again`, and any other
                // refuses `laid`.
                let digest = admin_service::sha256_hex(&bytes);
                let parsed = crate::schema_file::parse(&bytes);
                let (exit_code, answer) = if digest != sha256 {
                    (
                        1,
                        serde_json::json!({"kind": "schema_refused", "cause": "digest"}),
                    )
                } else if parsed.is_err() {
                    (
                        1,
                        serde_json::json!({"kind": "schema_refused", "cause": "grammar"}),
                    )
                } else if routes_required && !parsed.as_ref().is_ok_and(|f| f.declares_routes()) {
                    (
                        1,
                        serde_json::json!({"kind": "schema_refused", "cause": "routes"}),
                    )
                } else {
                    let this = (
                        bytes.clone(),
                        digest.clone(),
                        schema_version,
                        origin.clone(),
                    );
                    let again = match &s.schema {
                        None => {
                            s.schema = Some(this);
                            Some(false)
                        }
                        Some(laid) if *laid == this => Some(true),
                        Some(_) => None,
                    };
                    match again {
                        Some(again) => (
                            0,
                            serde_json::json!({"kind": "schema_laid", "sha256": digest, "bytes": bytes.len(), "version": schema_version, "origin": origin, "again": again}),
                        ),
                        None => (
                            1,
                            serde_json::json!({"kind": "schema_refused", "cause": "laid"}),
                        ),
                    }
                };
                Final::Ran(Ran {
                    run: run.clone(),
                    verb: verb.clone(),
                    started_ms: None,
                    elapsed_ms: None,
                    exit_code,
                    answer,
                    stderr: String::new(),
                    stderr_cut: false,
                })
            }
            Act::SavePoints => Final::Ran(Ran {
                run: run.clone(),
                verb: verb.clone(),
                started_ms: None,
                elapsed_ms: None,
                exit_code: 0,
                answer: s.save_points.clone(),
                stderr: String::new(),
                stderr_cut: false,
            }),
            Act::RestoreNamed { save_point } => {
                // **Judged as `restore` judges a save point** (section
                // 8.12): listed, and loadable, by name or by digest.
                let named = s.save_points["lines"].as_array().and_then(|lines| {
                    lines
                        .iter()
                        .find(|line| {
                            (line["name"] == save_point.as_str()
                                || line["sha256"] == save_point.as_str())
                                && line["loadable"] == true
                        })
                        .cloned()
                });
                // **`RestoreNamed` as WeaverAgent's `wire.rs` writes it at
                // `b3ab595b`**: the line's published `name` and its digest as
                // `save_point`, whichever form was asked.
                let (exit_code, answer) = match named {
                    Some(line) => (
                        0,
                        serde_json::json!({
                            "kind": "restore_named",
                            "save_point": line["sha256"],
                            "name": line["name"],
                        }),
                    ),
                    None => (1, serde_json::json!({"kind": "restore_unnamed"})),
                };
                Final::Ran(Ran {
                    run: run.clone(),
                    verb: verb.clone(),
                    started_ms: None,
                    elapsed_ms: None,
                    exit_code,
                    answer,
                    stderr: String::new(),
                    stderr_cut: false,
                })
            }
            Act::HeldTurn {
                answer,
                run: held_run,
                turn,
            } => {
                // **`TurnReleased` or `TurnRefused`, naming the run and the
                // turn** (section 8.17), as admin's lifecycle answers are
                // tagged by `kind`.
                let kind = match answer {
                    admin_service::HeldAnswer::Release => "turn_released",
                    admin_service::HeldAnswer::Refuse => "turn_refused",
                };
                Final::Ran(Ran {
                    run: run.clone(),
                    verb: verb.clone(),
                    started_ms: None,
                    elapsed_ms: None,
                    exit_code: 0,
                    answer: serde_json::json!({"kind": kind, "run": held_run, "turn": turn}),
                    stderr: String::new(),
                    stderr_cut: false,
                })
            }
            Act::InstallTables { bytes, sha256 } => {
                // **The root program's install of the tables** (section
                // 8.18): the digest, then the save point it published.
                let digest = admin_service::sha256_hex(&bytes);
                let (exit_code, answer) = if digest != sha256 {
                    (
                        1,
                        serde_json::json!({"kind": "tables_refused", "cause": "digest"}),
                    )
                } else {
                    (
                        0,
                        serde_json::json!({
                            "kind": "tables_installed",
                            "sha256": digest,
                            "bytes": bytes.len(),
                            "save_point": format!("{:04}-tables.save-point", s.tables.len()),
                        }),
                    )
                };
                Final::Ran(Ran {
                    run: run.clone(),
                    verb: verb.clone(),
                    started_ms: None,
                    elapsed_ms: None,
                    exit_code,
                    answer,
                    stderr: String::new(),
                    stderr_cut: false,
                })
            }
            Act::CheckModel => {
                let (exit_code, answer) = s.check.clone();
                Final::Ran(Ran {
                    run: run.clone(),
                    verb: verb.clone(),
                    started_ms: None,
                    elapsed_ms: None,
                    exit_code,
                    answer,
                    stderr: String::new(),
                    stderr_cut: false,
                })
            }
            Act::ReadLoop | Act::LoopRaw(_) | Act::ReadPrompt | Act::PromptRaw(_) => {
                unreachable!("answered above")
            }
            Act::Refuse(_)
            | Act::StartFails
            | Act::Vanish
            | Act::RefuseTaken(_)
            | Act::RefuseAfterStart(_) => unreachable!("answered before the start"),
        };
        // **Kept as the last ended**, unless a `show`, or a run of a start
        // the service has since forgotten.
        let mine = s.held.iter().position(|h| h.run == run);
        if let Some(at) = mine {
            s.held.remove(at);
        }
        let elapsed_ms = u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
        let last = timed(last, started_ms, elapsed_ms);
        if !show && s.instance == instance {
            s.ended = Some(last.clone());
        }
        s.runs.push(format!("end {verb}"));
        at_version(last, version)
    };
    last_line(to_line(&final_line)).await;
}

/// A final line with the run's time on it.
fn timed(last: Final, started_ms: u64, elapsed_ms: u64) -> Final {
    match last {
        Final::Ran(mut ran) => {
            ran.started_ms = Some(started_ms);
            ran.elapsed_ms = Some(elapsed_ms);
            Final::Ran(ran)
        }
        Final::Fault(mut fault) => {
            fault.started_ms = Some(started_ms);
            fault.elapsed_ms = Some(elapsed_ms);
            Final::Fault(fault)
        }
    }
}

/// **A final line as a connection opened at `version` reads it**: the
/// run's time only at [`admin_service::TIMED_VERSION`] or later.
fn at_version(last: Final, version: u64) -> Final {
    if version >= admin_service::TIMED_VERSION {
        return last;
    }
    match last {
        Final::Ran(mut ran) => {
            ran.started_ms = None;
            ran.elapsed_ms = None;
            Final::Ran(ran)
        }
        Final::Fault(mut fault) => {
            fault.started_ms = None;
            fault.elapsed_ms = None;
            Final::Fault(fault)
        }
    }
}

/// **Gate-con's paths in the fake's folder**: its key, its kept request
/// beside it, and its config.
pub(crate) fn gate_paths(s: &State) -> (PathBuf, PathBuf, PathBuf) {
    let dir = s.gate_dir.as_ref().expect("the fake's gate folder").path();
    let key = dir.join("gate-con.key");
    let request = dir.join("gate-con.key.request");
    (key, request, dir.join("gate-con.toml"))
}

/// The gate socket the fake's adopt appends, as the root line appends the
/// agent's.
pub(crate) const FAKE_GATE_SOCKET: &str = "/fake/gate.sock";

/// **`gate-request` as the root line runs it** (`weaver-admin-Spec` section
/// 4): an enrolled agent refused `gate_enrolled`; a key or request no adopt
/// took removed; this repository's `request` making the key, its line kept
/// beside it; the answer naming the request's PEM.
fn gate_request(s: &State) -> (i32, serde_json::Value) {
    let (key, request, config) = gate_paths(s);
    if config.exists() {
        return (1, serde_json::json!({"kind": "gate_enrolled"}));
    }
    let _ = std::fs::remove_file(&key);
    let _ = std::fs::remove_file(&request);
    // SAFETY: getegid takes nothing and cannot fail.
    let group = unsafe { libc::getegid() };
    match crate::link::key_config::request(&key, group) {
        Ok(pem) => {
            let line = serde_json::json!({"event": "request", "request": pem});
            std::fs::write(&request, format!("{line}\n")).unwrap();
            (
                0,
                serde_json::json!({"kind": "gate_request", "request": pem}),
            )
        }
        Err(e) => (
            1,
            serde_json::json!({"kind": "gate_refused", "cause": "request", "reason": format!("{e:?}")}),
        ),
    }
}

/// **`gate-adopt` as the root line runs it** (`weaver-admin-Spec` section
/// 4): the digest judged; `gate_enrolled` where a config stands,
/// `gate_not_requested` where no request does; this repository's `adopt`
/// against the kept request, its refusal `gate_refused` naming `answer` and
/// its reason; the config laid with its `gate_socket` line, the request
/// removed, and the answer naming the agent, its identity and the config's
/// digest.
fn gate_adopt(s: &State, bytes: &[u8], sha256: &str) -> (i32, serde_json::Value) {
    let refused = |cause: &str, reason: &str| {
        (
            1,
            serde_json::json!({"kind": "gate_refused", "cause": cause, "reason": reason}),
        )
    };
    if admin_service::sha256_hex(bytes) != sha256 {
        return refused("digest", "");
    }
    let (key, request, config) = gate_paths(s);
    if config.exists() {
        return (1, serde_json::json!({"kind": "gate_enrolled"}));
    }
    if !key.exists() || !request.exists() {
        return (1, serde_json::json!({"kind": "gate_not_requested"}));
    }
    let dir = key.parent().unwrap().to_path_buf();
    let answer = dir.join(format!("answer-{}.json", draw()));
    let out = dir.join(format!("out-{}.toml", draw()));
    std::fs::write(&answer, bytes).unwrap();
    let adopted = crate::link::key_config::adopt(&crate::link::key_config::Adopting {
        plane: crate::link::frames::Plane::Gate,
        request: &request,
        answer: &answer,
        key_file: &key,
        out: &out,
    });
    let _ = std::fs::remove_file(&answer);
    let answered = match adopted {
        Ok(answered) => answered,
        Err(crate::link::key_config::AdoptRefused::Refused(reason)) => {
            return refused("answer", reason);
        }
        Err(other) => return refused("adopt", &format!("{other:?}")),
    };
    let mut text = std::fs::read_to_string(&out).unwrap();
    let _ = std::fs::remove_file(&out);
    text.push_str(&format!("gate_socket = \"{FAKE_GATE_SOCKET}\"\n"));
    std::fs::write(&config, &text).unwrap();
    let _ = std::fs::remove_file(&request);
    (
        0,
        serde_json::json!({
            "kind": "gate_adopted",
            "agent": answered.agent,
            "agent_id": answered.agent_id,
            "sha256": admin_service::sha256_hex(text.as_bytes()),
        }),
    )
}

/// **A trace connection**: the relay's dial before `open`, then the splice.
async fn trace(reader: BufReader<UnixStream>, state: Arc<Mutex<State>>, version: u64) {
    let mut reader = reader;
    let (relay, die, window, stall) = {
        let mut s = state.lock().unwrap();
        let relay = s.relay.clone().filter(|_| !s.relay_died);
        let die = std::mem::take(&mut s.die_next);
        let window = std::mem::take(&mut s.window_next);
        // The stall waits for the opening after the window's.
        let stall = !die && !window && std::mem::take(&mut s.stall_next);
        if die {
            s.relay_died = true;
        }
        (relay, die, window, stall)
    };
    let unreachable = || refused(Refused::new(word::RELAY_UNREACHABLE, "no relay stands"));
    let Some(relay) = relay else {
        write(reader.get_mut(), &unreachable()).await;
        return;
    };
    if stall {
        // `open`, then nothing until the connector closes.
        let open = open_line(&state, Purpose::Trace, version);
        write(reader.get_mut(), &open).await;
        let _ = tokio::time::timeout(
            Duration::from_secs(60),
            tokio::io::copy(&mut reader, &mut tokio::io::sink()),
        )
        .await;
        return;
    }
    if die || window {
        // `open`, then a close before any header byte.
        let open = open_line(&state, Purpose::Trace, version);
        write(reader.get_mut(), &open).await;
        let mut request = Vec::new();
        let _ = tokio::time::timeout(
            Duration::from_secs(1),
            tokio::io::AsyncBufReadExt::read_until(&mut reader, b'\n', &mut request),
        )
        .await;
        return;
    }
    let Ok(mut dialed) = UnixStream::connect(&relay).await else {
        write(reader.get_mut(), &unreachable()).await;
        return;
    };
    let open = open_line(&state, Purpose::Trace, version);
    write(reader.get_mut(), &open).await;
    let early = reader.buffer().to_vec();
    if !early.is_empty() {
        let _ = dialed.write_all(&early).await;
    }
    let mut client = reader.into_inner();
    let _ = tokio::io::copy_bidirectional(&mut client, &mut dialed).await;
}

/// **A log connection**: the newest replaces the older when it opens.
async fn log(reader: BufReader<UnixStream>, state: Arc<Mutex<State>>, version: u64) {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let open = {
        let mut s = state.lock().unwrap();
        s.log_seq += 1;
        let seq = s.log_seq;
        // The older connection's channel closes as its sender is dropped.
        s.log = Some((seq, tx));
        s.opened.push(Purpose::Log);
        to_line(&serde_json::json!({"open": {"version": version, "instance": s.instance}}))
    };
    let mut stream = reader.into_inner();
    write(&mut stream, &open).await;
    if state.lock().unwrap().log_closes_at_once {
        return;
    }
    let mut byte = [0u8; 1];
    loop {
        tokio::select! {
            out = rx.recv() => match out {
                Some(LogOut::Line(bytes)) => write(&mut stream, &bytes).await,
                Some(LogOut::Behind) => {
                    write(&mut stream, &refused(Refused::new(word::LOG_BEHIND, "1 MiB unsent"))).await;
                    return;
                }
                Some(LogOut::Close) | None => return,
            },
            read = stream.read(&mut byte) => match read {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    write(&mut stream, &refused(Refused::new(word::ASK_MALFORMED, "a byte on a log connection"))).await;
                    return;
                }
            },
        }
    }
}

/// A connection that sends `bytes` as its opening line and returns the
/// service's answer as it came, for tests of the fake's own judging.
pub(crate) async fn raw_opening(socket: &Path, bytes: &[u8]) -> Vec<u8> {
    let mut stream = UnixStream::connect(socket).await.unwrap();
    let _ = stream.write_all(bytes).await;
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut answer)).await;
    answer
}
