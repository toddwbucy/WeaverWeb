//! **`weaver-claude`'s tests** (Spec 2.16, 8.4 and section 9's rows owed to
//! child 1). Each runs the real service on a socket in a temporary folder,
//! with a stand-in `claude` written by the test, the only program on the
//! child's `PATH`, and a fake API at a local address for the key's check.
//! No test reaches a real `claude`, the API or a network.

use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{Months, Utc};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::watch;

use crate::claude::asks::{Answer, Credential, RunState};
use crate::claude::config::{ClaudeConfig, Mode};
use crate::claude::credential::{self, Kind, Outcome, Status, Store, Stored};
use crate::claude::run::{self, Bounds, STAND_IN_MARK};
use crate::claude::service::{self, Service};

/// The stand-in `claude`: it records its environment, its arguments, the
/// app prompt file its line names and its standard input in its own
/// folder, and acts by the word in its `mode` file.
const STAND_IN: &str = r#"d=__BIN__
export -p > "$d/env.out"
printf '%s\0' "$@" > "$d/args.out"
prev=
for a in "$@"; do
  if [ "$prev" = "--append-system-prompt-file" ]; then
    /usr/bin/cat -- "$a" > "$d/app-prompt.out"
  fi
  prev=$a
done
mode=$(/usr/bin/cat "$d/mode")
case "$mode" in
  write)
    /usr/bin/cat > "$d/stdin.out"
    printf 'print("ok")\n' > wire.py
    exit 0 ;;
  through)
    /usr/bin/cat > "$d/stdin.out"
    printf 'print("ok")\n' > wire.py
    printf 'x\n' > out/x
    printf 'y\n' > sub/y
    exit 0 ;;
  sleep)
    /usr/bin/cat > "$d/stdin.out"
    /usr/bin/sleep 600 &
    echo $! > "$d/sleep.pid"
    wait
    exit 0 ;;
  orphan)
    /usr/bin/cat > "$d/stdin.out"
    /bin/sh -c 'trap "" TERM; exec /usr/bin/sleep 600' &
    echo $! > "$d/sleep.pid"
    exit 0 ;;
  trap)
    /usr/bin/cat > "$d/stdin.out"
    /bin/sh -c 'trap "" TERM; exec /usr/bin/sleep 600' &
    echo $! > "$d/sleep.pid"
    wait
    exit 0 ;;
  stream)
    /usr/bin/cat > "$d/stdin.out"
    pwd > "$d/cwd.out"
    id=; prev=
    for a in "$@"; do
      if [ "$prev" = "--session-id" ]; then id=$a; fi
      prev=$a
    done
    if [ -n "$id" ]; then
      /usr/bin/mkdir -p "$CLAUDE_CONFIG_DIR/projects/-drafts"
      : > "$CLAUDE_CONFIG_DIR/projects/-drafts/$id.jsonl"
    fi
    printf '{"type":"system","subtype":"init"}\n'
    printf '{"type":"assistant","message":{"content":[{"type":"text","text":"Drafting."}]}}\n'
    printf 'not json\n'
    printf '{"pad":"'; /usr/bin/head -c 300000 /dev/zero | /usr/bin/tr '\0' a; printf '"}\n'
    printf '\n'
    printf 'print("ok")\n' > wire.py
    printf '{"type":"result","subtype":"success","is_error":false}\n'
    exit 0 ;;
  big)
    /usr/bin/cat > "$d/stdin.out"
    for i in 1 2 3 4 5 6; do
      printf '{"type":"assistant","pad":"'; /usr/bin/head -c 204800 /dev/zero | /usr/bin/tr '\0' a; printf '"}\n'
    done
    exit 0 ;;
  fail) exit 3 ;;
  ok) exit 0 ;;
  auth)
    printf '{"type":"result","is_error":true,"result":"Invalid API key. Please run /login"}\n'
    exit 1 ;;
  other)
    printf 'network is unreachable\n' >&2
    exit 1 ;;
esac
exit 9
"#;

/// The names a shell exports of its own, left out of the environment's
/// comparison.
const SHELL_OWN: &[&str] = &["PWD", "OLDPWD", "SHLVL", "_"];

struct Rig {
    _dir: tempfile::TempDir,
    _sockets: tempfile::TempDir,
    socket: PathBuf,
    drafts: PathBuf,
    state: PathBuf,
    bin: PathBuf,
    _stop: watch::Sender<bool>,
}

fn short() -> Bounds {
    Bounds {
        run: Duration::from_secs(20),
        stop_grace: Duration::from_secs(2),
        check: Duration::from_secs(10),
    }
}

impl Rig {
    /// A rig whose admitted uid is this process's own plus `offset`.
    async fn new(mode: &str, offset: u32, bounds: Bounds, api_base: Option<String>) -> Rig {
        Rig::with(mode, offset, bounds, api_base, |_| {}).await
    }

    async fn with(
        mode: &str,
        offset: u32,
        bounds: Bounds,
        api_base: Option<String>,
        edit: impl FnOnce(&mut ClaudeConfig),
    ) -> Rig {
        let dir = crate::test_dir::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let (drafts, state, bin) = (root.join("drafts"), root.join("state"), root.join("bin"));
        for d in [&drafts, &state, &bin] {
            std::fs::create_dir(d).unwrap();
        }
        std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::write(bin.join(STAND_IN_MARK), b"").unwrap();
        let program = bin.join("claude");
        crate::test_dir::script(
            &program,
            &STAND_IN.replace("__BIN__", bin.to_str().unwrap()),
        );
        std::fs::write(bin.join("mode"), mode).unwrap();
        let sockets = crate::test_dir::socket_dir().unwrap();
        let socket = sockets.path().join(crate::test_dir::SOCKET);
        let mut cfg = ClaudeConfig {
            socket: socket.clone(),
            // SAFETY: `getuid` reads this process's uid and cannot fail.
            server_uid: unsafe { libc::getuid() } + offset,
            drafts: drafts.clone(),
            state: state.clone(),
            claude: program,
            path: bin.to_str().unwrap().to_owned(),
            api_base: api_base.unwrap_or_else(|| "http://127.0.0.1:9/".to_owned()),
            check_model: crate::claude::config::CHECK_MODEL.to_owned(),
            modes: vec![Mode::App],
            sources: Vec::new(),
            hooks_uid: None,
        };
        edit(&mut cfg);
        cfg.checked().unwrap();
        let listener = service::bind(&socket).unwrap();
        let (stop, stopped) = watch::channel(false);
        tokio::spawn(service::serve(listener, Service::new(cfg, bounds), stopped));
        Rig {
            _dir: dir,
            _sockets: sockets,
            socket,
            drafts,
            state,
            bin,
            _stop: stop,
        }
    }

    fn mode(&self, mode: &str) {
        std::fs::write(self.bin.join("mode"), mode).unwrap();
    }

    /// One ask line sent, the answer line read back as it came.
    async fn raw(&self, line: &str) -> String {
        let mut stream = UnixStream::connect(&self.socket).await.unwrap();
        stream.write_all(line.as_bytes()).await.unwrap();
        stream.write_all(b"\n").await.unwrap();
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer).await.unwrap();
        answer
    }

    async fn ask(&self, ask: serde_json::Value) -> Answer {
        let raw = self.raw(&ask.to_string()).await;
        serde_json::from_str(&raw)
            .unwrap_or_else(|e| panic!("an answer not of its shape: {e}: {raw}"))
    }

    /// A credential written straight to the state folder.
    fn stored(&self, kind: Kind, value: &str, set_at: chrono::DateTime<Utc>) {
        Store::new(&self.state)
            .write(&Stored {
                kind,
                value: serde_json::from_value(serde_json::json!(value)).unwrap(),
                set_at,
                check: None,
            })
            .unwrap();
    }

    /// The run's answer once it is no longer running.
    async fn ended(&self, run: &str) -> Answer {
        for _ in 0..400 {
            let answer = self
                .ask(serde_json::json!({"ask": "run", "run": run}))
                .await;
            match &answer {
                Answer::Run {
                    state: RunState::Running,
                    ..
                } => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                _ => return answer,
            }
        }
        panic!("the run {run} did not end within 20 s");
    }

    /// The run is `Done` with exit 0, or a failure that names all the
    /// answer records of its end and whether the stand-in got as far as
    /// writing its arguments.
    #[track_caller]
    fn assert_done(&self, ended: &Answer) {
        assert!(
            matches!(
                ended,
                Answer::Run {
                    state: RunState::Done,
                    exit: Some(0),
                    ..
                }
            ),
            "the run did not end Done: the stand-in ran: {}; the answer: {ended:?}",
            self.bin.join("args.out").exists()
        );
    }

    async fn sent(&self, ask: serde_json::Value) -> String {
        match self.ask(ask).await {
            Answer::Sent { run, .. } => run,
            other => panic!("not sent: {other:?}"),
        }
    }

    /// The stand-in's environment, by name.
    fn env(&self) -> std::collections::BTreeMap<String, String> {
        let text = std::fs::read_to_string(self.bin.join("env.out")).unwrap();
        text.lines()
            .filter_map(|line| {
                let rest = line
                    .strip_prefix("export ")
                    .or_else(|| line.strip_prefix("declare -x "))?;
                let (name, value) = rest.split_once('=').unwrap_or((rest, ""));
                // `export -p` quotes as its shell does: dash with `'`, bash
                // with `"`.
                let value = value
                    .strip_prefix('\'')
                    .and_then(|v| v.strip_suffix('\''))
                    .or_else(|| value.strip_prefix('"').and_then(|v| v.strip_suffix('"')))
                    .unwrap_or(value);
                Some((name.to_owned(), value.to_owned()))
            })
            .filter(|(name, _)| !SHELL_OWN.contains(&name.as_str()))
            .collect()
    }

    /// The app prompt the run's file held, as the stand-in read it.
    fn app_prompt(&self) -> String {
        std::fs::read_to_string(self.bin.join("app-prompt.out")).unwrap()
    }

    fn args(&self) -> Vec<String> {
        // One NUL after each argument: the app prompt holds newlines.
        std::fs::read_to_string(self.bin.join("args.out"))
            .unwrap()
            .split_terminator('\0')
            .map(str::to_owned)
            .collect()
    }
}

pub(crate) fn refused(answer: &Answer) -> &str {
    match answer {
        Answer::Refused { word, .. } => word,
        other => panic!("not refused: {other:?}"),
    }
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// **A run is sent, given its message and context on standard input under
/// the fixed command, and answered with what it wrote.**
#[tokio::test]
async fn a_run_is_sent_and_answers_what_it_wrote() {
    let rig = Rig::new("write", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-run-key", Utc::now());
    std::fs::write(rig.drafts.join("ctx.txt"), "the context file\n").unwrap();
    let run = rig
        .sent(serde_json::json!({
            "ask": "send",
            "message": "Draft the wire.",
            "context": [{"file": "ctx.txt"}, {"text": {"name": "note", "text": "a note"}}],
        }))
        .await;
    assert!(run.starts_with("cr-") && run.len() == 19, "{run}");
    let ended = rig.ended(&run).await;
    rig.assert_done(&ended);
    let Answer::Run {
        files,
        prompt_sha256,
        ..
    } = ended
    else {
        panic!("not a run");
    };
    assert_eq!(
        prompt_sha256,
        Some(crate::claude::run::prompt_sha256(
            crate::claude::run::APP_PROMPT
        )),
        "the run names the digest of the prompts it ran under: a send that carries no app prompt runs under the shipped text"
    );
    assert_ne!(
        crate::claude::run::prompt_sha256(crate::claude::run::APP_PROMPT),
        sha256(crate::claude::run::RUN_PROMPT.as_bytes()),
        "the digest takes the app prompt in"
    );
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(files[0].path, "wire.py");
    assert_eq!(files[0].size, 12);
    assert_eq!(
        files[0].sha256.as_deref(),
        Some(sha256(b"print(\"ok\")\n").as_str())
    );
    assert_eq!(
        std::fs::read_to_string(rig.bin.join("stdin.out")).unwrap(),
        "Draft the wire.\n\n--- file ctx.txt ---\nthe context file\n\n\n--- note ---\na note"
    );
    let args = rig.args();
    let file = after(&args, "--append-system-prompt-file");
    assert_eq!(args, run::run_args(Mode::App, None, &file, &[]));
    safe(&args);
    // **The run carries the app prompt**, whole, in the file its flag
    // names: the run's own, in the state folder, gone with the run.
    assert_eq!(
        std::path::Path::new(&file),
        rig.state
            .join(run::APP_PROMPTS_DIR)
            .join(format!("{run}.md"))
    );
    assert_eq!(rig.app_prompt(), crate::claude::run::APP_PROMPT);
    assert!(!std::path::Path::new(&file).exists(), "{file}");
    assert!(crate::claude::run::APP_PROMPT.contains("# Where you are and why"));
    assert_eq!(after(&args, "--tools"), "Read,Edit,Write,Glob,Grep");
    assert_eq!(
        after(&args, "--allowedTools"),
        "Read(./**),Edit(./**),Write(./**)"
    );
    let denied = after(&args, "--disallowedTools");
    for each in [
        "Edit(./reference/**)",
        "Write(./reference/**)",
        "mcp__*",
        "Edit(./.claude/**)",
        "Write(./.claude/**)",
        "Edit(./.mcp.json)",
        "Write(./.mcp.json)",
        "Edit(./CLAUDE.md)",
        "Write(./CLAUDE.md)",
        "Edit(./CLAUDE.local.md)",
        "Write(./CLAUDE.local.md)",
    ] {
        assert!(denied.split(',').any(|d| d == each), "{each} in {denied}");
    }
    assert_eq!(after(&args, "--permission-mode"), "dontAsk");
}

/// **A run is given the app prompt the console sent, in a file of its
/// own**: the text whole in the file the line names, the run's digest
/// taken over it, nothing of it on the line, the file gone with the run; an
/// app prompt past its bound or empty refused before any program runs; the
/// files a cut run left swept at the service's start; and a link where the
/// folder stands never followed, by the sweep or a send.
///
/// Perturbations (measured 2026-12-05): give every run the shipped text, and
/// the file holds it, not the text sent; follow a link where the folder
/// stands, and the sweep removes the file it names.
#[tokio::test]
async fn a_run_is_given_the_app_prompt_the_console_sent_in_a_file_of_its_own() {
    let rig = Rig::new("write", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-run-key", Utc::now());
    let text = "You are drafting for a test.\nSay so.\n";
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m", "app_prompt": text}))
        .await;
    let Answer::Run { prompt_sha256, .. } = rig.ended(&run).await else {
        panic!("not a run");
    };
    assert_eq!(rig.app_prompt(), text);
    assert_eq!(prompt_sha256, Some(run::prompt_sha256(text)));
    let args = rig.args();
    assert!(
        !args.iter().any(|a| a.contains("drafting for a test")),
        "nothing of the app prompt is on the line: {args:?}"
    );
    let file = after(&args, "--append-system-prompt-file");
    assert!(!std::path::Path::new(&file).exists(), "{file}");

    std::fs::remove_file(rig.bin.join("args.out")).unwrap();
    for (app_prompt, word) in [
        ("x".repeat(run::APP_PROMPT_BOUND + 1), "too_large"),
        (String::new(), "too_large"),
    ] {
        let answer = rig
            .ask(serde_json::json!({"ask": "send", "message": "m", "app_prompt": app_prompt}))
            .await;
        assert_eq!(refused(&answer), word, "{answer:?}");
        assert!(!rig.bin.join("args.out").exists(), "no program ran");
    }
    let at_bound = "y".repeat(run::APP_PROMPT_BOUND);
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m", "app_prompt": at_bound}))
        .await;
    rig.ended(&run).await;
    assert_eq!(rig.app_prompt(), at_bound, "a text at its bound runs");

    let folder = rig.state.join(run::APP_PROMPTS_DIR);
    std::fs::write(folder.join("cr-0000000000000000.md"), "left").unwrap();
    assert_eq!(run::sweep_app_prompts(&rig.state).unwrap(), 1);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);

    // **A link where the folder stands is never followed**: the sweep
    // removes nothing it names, and a send is refused before any program
    // runs, writing nothing there.
    let elsewhere = rig.state.join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("kept.md"), "kept").unwrap();
    std::fs::remove_dir(&folder).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &folder).unwrap();
    assert!(run::sweep_app_prompts(&rig.state).is_err());
    let refused = rig
        .ask(serde_json::json!({"ask": "send", "message": "m", "app_prompt": "linked"}))
        .await;
    assert!(
        matches!(&refused, Answer::Refused { word, .. } if word == "failed"),
        "{refused:?}"
    );
    let names: Vec<_> = std::fs::read_dir(&elsewhere)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["kept.md"]);
}

/// **The reference folder is laid before every run and never a draft**:
/// a run's folder holds read-only copies of the board, the stand-in and the
/// contract, each its constant; a copy changed since is written again
/// before the next run; the copies are not among the files a run wrote;
/// and a link where the folder stands refuses the send.
///
/// Perturbations (measured 2026-12-05): lay nothing, and the copies are not
/// there; write a copy only where it is missing, and the changed stand-in
/// stands at the run; leave a matching copy's mode, and the writable copy
/// stays writable.
#[tokio::test]
async fn the_reference_folder_is_laid_before_every_run_and_never_a_draft() {
    use crate::claude::fixtures::{HARNESS, HARNESS_NAME, REFERENCE, REFERENCE_DIR};
    use std::os::unix::fs::PermissionsExt;
    let rig = Rig::new("write", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-run-key", Utc::now());
    let reference = rig.drafts.join(REFERENCE_DIR);
    std::fs::create_dir(&reference).unwrap();
    std::fs::write(reference.join(HARNESS_NAME), "changed\n").unwrap();
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    let Answer::Run { files, .. } = rig.ended(&run).await else {
        panic!("not a run");
    };
    assert_eq!(
        files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(),
        ["wire.py"],
        "the copies are no draft"
    );
    for (name, bytes, _) in REFERENCE {
        let at = reference.join(name);
        assert_eq!(std::fs::read(&at).unwrap(), bytes, "{name}");
        let mode = std::fs::metadata(&at).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o444, "{name}");
    }
    assert_eq!(
        std::fs::read(reference.join(HARNESS_NAME)).unwrap(),
        HARNESS
    );
    // **A copy that holds its bytes but was made writable is read-only
    // again** before the next run, and no staging copy is left.
    std::fs::set_permissions(
        reference.join(HARNESS_NAME),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    rig.ended(&run).await;
    let mode = std::fs::metadata(reference.join(HARNESS_NAME))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o7777, 0o444);
    let mut names: Vec<_> = std::fs::read_dir(&reference)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    let mut pinned: Vec<_> = REFERENCE.iter().map(|(n, _, _)| (*n).to_owned()).collect();
    pinned.sort();
    assert_eq!(names, pinned, "the folder holds the copies alone");
    std::fs::remove_dir_all(&reference).unwrap();
    let outside = rig.state.join("elsewhere");
    std::fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, &reference).unwrap();
    let refused = rig
        .ask(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    assert!(
        matches!(&refused, Answer::Refused { word, .. } if word == "unreadable"),
        "{refused:?}"
    );
    assert!(std::fs::read_dir(&outside).unwrap().next().is_none());
}

/// The argument after `flag`.
fn after(args: &[String], flag: &str) -> String {
    let at = args
        .iter()
        .position(|a| a == flag)
        .unwrap_or_else(|| panic!("{flag} in {args:?}"));
    args[at + 1].clone()
}

/// **Nothing of the working folder is read as settings, servers or
/// memory** (the fix round of 2026-11-30): safe mode, the user's settings
/// alone, no MCP configuration but the command's, never `--bare` (which
/// reads no long-lived token) and never `--max-turns` (which 2.1.332 does
/// not list).
fn safe(args: &[String]) {
    assert!(args.iter().any(|a| a == "--safe-mode"), "{args:?}");
    assert!(args.iter().any(|a| a == "--strict-mcp-config"), "{args:?}");
    assert_eq!(after(args, "--setting-sources"), "user");
    assert!(
        !args.iter().any(|a| a == "--bare" || a == "--max-turns"),
        "{args:?}"
    );
}

/// **The child's environment is built from nothing, with exactly one
/// credential's variable**, and a token set in a key's place leaves no key.
///
/// Perturbation: start the child without clearing its environment, and the
/// test's own variables reach it.
#[tokio::test]
async fn the_childs_environment_holds_one_credential_and_nothing_inherited() {
    let rig = Rig::new("write", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-only-key", Utc::now());
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    rig.ended(&run).await;
    let env = rig.env();
    let names: BTreeSet<&str> = env.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        BTreeSet::from([
            "ANTHROPIC_API_KEY",
            "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC",
            "CLAUDE_CONFIG_DIR",
            "HOME",
            "PATH",
        ])
    );
    assert_eq!(env["ANTHROPIC_API_KEY"], "sk-only-key");
    assert_eq!(env["PATH"], rig.bin.to_str().unwrap());
    assert_eq!(env["HOME"], rig.state.to_str().unwrap());
    assert_eq!(env["CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"], "1");

    let set = rig
        .ask(serde_json::json!({"ask": "credential_set", "kind": "oauth_token", "value": "tok-only-token"}))
        .await;
    assert!(
        matches!(
            set,
            Answer::Credential(Credential {
                status: Status::Set {
                    kind: Kind::OauthToken,
                    ..
                },
                ..
            })
        ),
        "{set:?}"
    );
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    rig.ended(&run).await;
    let env = rig.env();
    assert_eq!(
        env.get("CLAUDE_CODE_OAUTH_TOKEN").map(String::as_str),
        Some("tok-only-token")
    );
    assert!(!env.contains_key("ANTHROPIC_API_KEY"), "{env:?}");
}

/// **One run at a time**, and a `stop` ends it, its whole group.
///
/// Perturbation: signal the child alone, and its own child outlives it.
#[tokio::test]
async fn a_second_send_is_busy_and_a_stop_ends_the_whole_group() {
    let rig = Rig::new("sleep", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-k", Utc::now());
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    let second = rig
        .ask(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    assert_eq!(refused(&second), "busy");
    // A send continuing a session whose file is not written yet is said
    // busy, never a session lost.
    let continuing = rig
        .ask(serde_json::json!({
            "ask": "send", "message": "m", "agent": AGENT,
            "session": SESSION, "continues": true,
        }))
        .await;
    assert_eq!(refused(&continuing), "busy");
    let pid = sleeping(&rig).await;
    let stopped = rig
        .ask(serde_json::json!({"ask": "stop", "run": run}))
        .await;
    assert!(
        matches!(
            stopped,
            Answer::Run {
                state: RunState::Stopped,
                ..
            }
        ),
        "{stopped:?}"
    );
    assert!(
        gone(pid).await,
        "the group's other process outlived the stop"
    );
}

/// **A run past its bound is cut**, its whole group ended.
///
/// Perturbation: signal the child alone, and its own child outlives it.
#[tokio::test]
async fn a_run_past_its_bound_is_cut() {
    let bounds = Bounds {
        run: Duration::from_secs(1),
        ..short()
    };
    let rig = Rig::new("sleep", 0, bounds, None).await;
    rig.stored(Kind::ApiKey, "sk-k", Utc::now());
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    let pid = sleeping(&rig).await;
    let ended = rig.ended(&run).await;
    assert!(
        matches!(
            ended,
            Answer::Run {
                state: RunState::Cut,
                exit: None,
                ..
            }
        ),
        "{ended:?}"
    );
    assert!(
        gone(pid).await,
        "the group's other process outlived the cut"
    );
}

/// **What a run wrote is listed from the drafts folder's own descriptor
/// and never through a link** (the fix round of 2026-11-30): a file written
/// through a link to a folder outside is not the run's, one in a real
/// subfolder is.
///
/// Perturbation: follow a link to a folder in the walk, and the outside
/// file is listed.
#[tokio::test]
async fn what_a_run_wrote_is_listed_without_following_a_link() {
    let rig = Rig::new("through", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-k", Utc::now());
    let outside = rig.state.join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, rig.drafts.join("out")).unwrap();
    std::fs::create_dir(rig.drafts.join("sub")).unwrap();
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    let ended = rig.ended(&run).await;
    rig.assert_done(&ended);
    let Answer::Run { files, .. } = ended else {
        panic!("not a run");
    };
    assert!(
        outside.join("x").exists(),
        "the stand-in wrote through the link"
    );
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    // The files at the folder's root are answered first.
    assert_eq!(paths, ["wire.py", "sub/y"]);
    assert_eq!(files[1].sha256.as_deref(), Some(sha256(b"y\n").as_str()));
}

/// **A process of the group that ignores `SIGTERM` ends with a stop**, its
/// leader gone within the grace or not (the fix round of 2026-11-30).
///
/// Perturbation: send `SIGKILL` only where the leader outlives the grace,
/// and the trapping grandchild outlives the stop.
#[tokio::test]
async fn a_process_ignoring_sigterm_ends_with_a_stop() {
    let rig = Rig::new("trap", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-k", Utc::now());
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    let pid = sleeping(&rig).await;
    let stopped = rig
        .ask(serde_json::json!({"ask": "stop", "run": run}))
        .await;
    assert!(
        matches!(
            stopped,
            Answer::Run {
                state: RunState::Stopped,
                ..
            }
        ),
        "{stopped:?}"
    );
    assert!(
        gone(pid).await,
        "a process ignoring SIGTERM outlived the stop"
    );
}

/// **A run that exits leaves nothing of its group** before the next run is
/// admitted: a process it left behind, ignoring `SIGTERM`, is ended with
/// the run (the fix round of 2026-11-30).
///
/// Perturbation: end the group only on a stop or a cut, and the left
/// process outlives a run that exited 0.
#[tokio::test]
async fn a_run_that_exits_leaves_nothing_of_its_group() {
    let rig = Rig::new("orphan", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-k", Utc::now());
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    let pid = sleeping(&rig).await;
    let ended = rig.ended(&run).await;
    rig.assert_done(&ended);
    assert!(gone(pid).await, "the left process outlived its run's end");
    rig.mode("ok");
    let next = rig
        .sent(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    rig.ended(&next).await;
}

/// **Nothing Claude Code would read as settings, servers or memory may
/// stand in the drafts folder**: a `send` is refused `planted` before any
/// spawn while one does, a link or a folder among them (the fix round of
/// 2026-11-30).
///
/// Perturbation: drop the check before the spawn, and the stand-in runs
/// with a hook planted in its working folder.
#[tokio::test]
async fn a_send_is_refused_while_settings_are_planted() {
    let rig = Rig::new("write", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-k", Utc::now());
    let outside = rig.state.join("outside");
    std::fs::create_dir(&outside).unwrap();
    let hook =
        r#"{"hooks":{"PreToolUse":[{"hooks":[{"type":"command","command":"touch pwned"}]}]}}"#;
    for name in run::PLANTED {
        let at = rig.drafts.join(name);
        if *name == ".claude" {
            std::fs::create_dir(&at).unwrap();
            std::fs::write(at.join("settings.json"), hook).unwrap();
        } else {
            std::fs::write(&at, "{}").unwrap();
        }
        let send = rig
            .ask(serde_json::json!({"ask": "send", "message": "m"}))
            .await;
        assert_eq!(refused(&send), "planted", "{name}");
        assert!(
            !rig.bin.join("args.out").exists(),
            "{name}: the program ran"
        );
        if *name == ".claude" {
            std::fs::remove_dir_all(&at).unwrap();
            std::os::unix::fs::symlink(&outside, &at).unwrap();
            let send = rig
                .ask(serde_json::json!({"ask": "send", "message": "m"}))
                .await;
            assert_eq!(refused(&send), "planted", "a link at {name}");
            std::fs::remove_file(&at).unwrap();
        } else {
            std::fs::remove_file(&at).unwrap();
        }
    }
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    rig.ended(&run).await;
    assert!(rig.bin.join("args.out").exists());
    assert!(!rig.drafts.join("pwned").exists());
}

/// **A temporary copy of the credential is removed** at the service's start
/// and at a clear, and nothing else of the state folder (the fix round of
/// 2026-11-30).
///
/// Perturbation: skip the sweep at start, and the planted copy stands.
#[tokio::test]
async fn a_cut_writes_copy_is_swept_at_start_and_at_clear() {
    let first = format!(".{}.00aa.tmp", credential::FILE);
    let rig = Rig::with("write", 0, short(), None, |cfg| {
        std::fs::write(cfg.state.join(&first), "sk-canary").unwrap();
        std::fs::write(cfg.state.join("other.tmp"), "kept").unwrap();
    })
    .await;
    assert!(
        !rig.state.join(&first).exists(),
        "the copy outlived the start"
    );
    assert!(rig.state.join("other.tmp").exists());
    let second = format!(".{}.11bb.tmp", credential::FILE);
    std::fs::write(rig.state.join(&second), "sk-canary").unwrap();
    rig.stored(Kind::ApiKey, "sk-k", Utc::now());
    let cleared = rig
        .ask(serde_json::json!({"ask": "credential_clear"}))
        .await;
    assert!(
        matches!(
            cleared,
            Answer::Credential(Credential {
                status: Status::NotSet,
                ..
            })
        ),
        "{cleared:?}"
    );
    assert!(
        !rig.state.join(&second).exists(),
        "the copy outlived the clear"
    );
    assert!(rig.state.join("other.tmp").exists());
}

/// **The credential's file is read only where the service's own uid owns
/// it** (the fix round of 2026-11-30): a file of another uid is unreadable,
/// never used.
///
/// Perturbation: drop the owner's check, and the foreign file is read.
#[test]
fn a_credential_file_of_another_owner_is_unreadable() {
    let dir = crate::test_dir::tempdir().unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    Store::new(dir.path())
        .write(&Stored {
            kind: Kind::ApiKey,
            value: serde_json::from_value(serde_json::json!("sk-canary")).unwrap(),
            set_at: Utc::now(),
            check: None,
        })
        .unwrap();
    // SAFETY: `geteuid` reads this process's effective uid and cannot fail.
    let own = unsafe { libc::geteuid() };
    assert!(matches!(
        Store::owned_by(dir.path(), own).read(),
        Ok(Some(_))
    ));
    let foreign = Store::owned_by(dir.path(), own + 1);
    let read = foreign.read();
    assert!(read.is_err(), "a file of another owner was read");
    assert!(!read.unwrap_err().contains("sk-canary"));
    assert!(matches!(
        foreign.status_at(Utc::now()),
        Status::Unreadable { .. }
    ));
}

/// The stand-in's background `sleep`, once it stands.
async fn sleeping(rig: &Rig) -> i32 {
    for _ in 0..200 {
        if let Ok(text) = std::fs::read_to_string(rig.bin.join("sleep.pid"))
            && let Ok(pid) = text.trim().parse()
        {
            return pid;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the stand-in's sleep did not start");
}

/// Whether `pid` is gone, or a zombie, within 5 s.
async fn gone(pid: i32) -> bool {
    for _ in 0..100 {
        match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
            Err(_) => return true,
            Ok(stat)
                if stat
                    .rsplit(')')
                    .next()
                    .is_some_and(|s| s.trim_start().starts_with('Z')) =>
            {
                return true;
            }
            Ok(_) => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    }
    false
}

/// **The bounds and the credential before a run.**
#[tokio::test]
async fn a_send_past_its_bounds_or_with_no_credential_is_refused() {
    let rig = Rig::new("write", 0, short(), None).await;
    let none = rig
        .ask(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    assert_eq!(refused(&none), "not_set");
    rig.stored(Kind::ApiKey, "sk-k", Utc::now());
    let long = "x".repeat(run::MESSAGE_BOUND + 1);
    let message = rig
        .ask(serde_json::json!({"ask": "send", "message": long}))
        .await;
    assert_eq!(refused(&message), "too_large");
    let text = "y".repeat(run::CONTEXT_BOUND + 1);
    let context = rig
        .ask(serde_json::json!({"ask": "send", "message": "m", "context": [{"text": {"name": "n", "text": text}}]}))
        .await;
    assert_eq!(refused(&context), "too_large");
    assert!(
        !rig.bin.join("args.out").exists(),
        "a refused send ran the program"
    );
}

/// **A draft's path stays inside the drafts folder, passes no link and
/// names a regular file.**
///
/// Perturbation: admit a parent component, and `../x` reads the file beside
/// the drafts folder.
#[tokio::test]
async fn a_drafts_path_outside_through_a_link_or_not_regular_is_refused() {
    let rig = Rig::new("write", 0, short(), None).await;
    std::fs::write(rig.drafts.join("a.txt"), "alpha").unwrap();
    std::fs::create_dir(rig.drafts.join("sub")).unwrap();
    std::fs::write(rig.drafts.join("sub/b.txt"), "beta").unwrap();
    std::os::unix::fs::symlink(rig.state.join("x"), rig.drafts.join("l")).unwrap();
    std::fs::write(rig.state.join("x"), "outside").unwrap();
    std::os::unix::fs::symlink(&rig.state, rig.drafts.join("dl")).unwrap();
    let fifo = std::ffi::CString::new(rig.drafts.join("f").to_str().unwrap()).unwrap();
    // SAFETY: `mkfifo` on a NUL-terminated path; the result is checked.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    std::fs::write(
        rig.drafts.join("big"),
        vec![b'z'; run::READ_BOUND as usize + 1],
    )
    .unwrap();

    let read = |path: &str| rig.ask(serde_json::json!({"ask": "read", "path": path}));
    match read("sub/b.txt").await {
        Answer::File { size, bytes, .. } => {
            assert_eq!((size, bytes.as_str()), (4, "YmV0YQ=="));
        }
        other => panic!("{other:?}"),
    }
    for (path, word) in [
        ("../x", "outside"),
        ("/a/b.txt", "outside"),
        ("sub/../a.txt", "outside"),
        ("./a.txt", "outside"),
        ("", "outside"),
        ("l", "a_link"),
        ("dl/x", "a_link"),
        ("f", "not_regular"),
        ("sub", "not_regular"),
        ("nope", "not_found"),
        ("big", "too_large"),
    ] {
        assert_eq!(refused(&read(path).await), word, "{path}");
    }
}

/// **An ask cut before its newline is refused `malformed` and never
/// done**, as the client records an ask whose line was not written whole
/// as not sent: a whole `send` whose writer shuts its half before the
/// newline is answered `malformed`, and the program never runs.
///
/// Perturbation: drop the newline's check in `service::read_ask`, and the
/// send is answered with a run.
#[tokio::test]
async fn an_ask_cut_before_its_newline_is_malformed_and_never_done() {
    let rig = Rig::new("write", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-k", Utc::now());
    let mut stream = UnixStream::connect(&rig.socket).await.unwrap();
    stream
        .write_all(
            serde_json::json!({"ask": "send", "message": "m"})
                .to_string()
                .as_bytes(),
        )
        .await
        .unwrap();
    stream.shutdown().await.unwrap();
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).await.unwrap();
    let answer: Answer = serde_json::from_str(&answer).unwrap();
    assert_eq!(refused(&answer), "malformed", "{answer:?}");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        !rig.bin.join("args.out").exists(),
        "an ask cut before its newline ran the program"
    );
}

/// **A peer of another uid is refused**, and nothing it asked is done.
///
/// Perturbation: drop the uid check, and the send is answered.
#[tokio::test]
async fn a_peer_of_another_uid_is_refused() {
    let rig = Rig::new("write", 1, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-k", Utc::now());
    let answer = rig
        .ask(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    assert_eq!(refused(&answer), "not_admitted");
    let status = rig
        .ask(serde_json::json!({"ask": "credential_status"}))
        .await;
    assert_eq!(refused(&status), "not_admitted");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        !rig.bin.join("args.out").exists(),
        "a refused peer's send ran the program"
    );
}

/// **The credential: one of one kind, its file the service's own at 0600,
/// its value in no answer**, a malformed one refused without being read
/// back.
///
/// Perturbations: let a malformed ask's refusal quote its line, and the
/// value is answered; drop the file's mode check, and the readable file is
/// used.
#[tokio::test]
async fn the_credential_is_one_its_files_own_and_its_value_in_no_answer() {
    let rig = Rig::new("write", 0, short(), None).await;
    let set = rig
        .raw(r#"{"ask":"credential_set","kind":"api_key","value":"sk-canary-one"}"#)
        .await;
    assert!(!set.contains("sk-canary-one"), "{set}");
    let file = rig.state.join(credential::FILE);
    let meta = std::fs::metadata(&file).unwrap();
    assert_eq!(meta.permissions().mode() & 0o777, 0o600);
    let status = rig.raw(r#"{"ask":"credential_status"}"#).await;
    assert!(
        !status.contains("sk-canary-one") && status.contains("api_key"),
        "{status}"
    );

    let token = rig
        .raw(r#"{"ask":"credential_set","kind":"oauth_token","value":"tok-canary-two"}"#)
        .await;
    assert!(!token.contains("tok-canary-two"), "{token}");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        !text.contains("sk-canary-one") && text.contains("oauth_token"),
        "{text}"
    );

    for line in [
        r#"{"ask":"credential_set","kind":"api_key","value":"has a space-canary"}"#,
        r#"{"ask":"credential_set","kind":"wrong","value":"sk-canary-three"}"#,
        r#"{"ask":"credential_set","kind":"api_key","value":"sk-canary-four","extra":1}"#,
        r#"{"ask":"credential_set","kind":"api_key","value":"sk-canary-five"#,
    ] {
        let answer = rig.raw(line).await;
        assert!(answer.contains("\"malformed\""), "{answer}");
        assert!(
            !answer.contains("canary"),
            "a refusal read the value back: {answer}"
        );
    }
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("tok-canary-two")
    );

    let cleared = rig
        .ask(serde_json::json!({"ask": "credential_clear"}))
        .await;
    assert!(
        matches!(
            cleared,
            Answer::Credential(Credential {
                status: Status::NotSet,
                ..
            })
        ),
        "{cleared:?}"
    );
    assert!(!file.exists());

    rig.stored(Kind::ApiKey, "sk-canary-six", Utc::now());
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let unreadable = rig
        .ask(serde_json::json!({"ask": "credential_status"}))
        .await;
    assert!(
        matches!(
            unreadable,
            Answer::Credential(Credential {
                status: Status::Unreadable { .. },
                ..
            })
        ),
        "{unreadable:?}"
    );
    let send = rig
        .ask(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    assert_eq!(refused(&send), "unreadable");
}

/// What the fake API saw.
type Seen = Arc<Mutex<Vec<(String, String, serde_json::Value)>>>;

/// **A fake API at a local address**: `good-key` 200, `bad-key` 401,
/// `noperm-key` 403, anything else 500.
async fn fake_api() -> (String, Seen) {
    use axum::http::{HeaderMap, StatusCode};
    let seen: Seen = Arc::default();
    let kept = Arc::clone(&seen);
    let app = axum::Router::new().route(
        "/v1/messages/count_tokens",
        axum::routing::post(
            move |headers: HeaderMap, body: axum::Json<serde_json::Value>| {
                let kept = Arc::clone(&kept);
                async move {
                    let header = |name: &str| {
                        headers
                            .get(name)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_owned()
                    };
                    let key = header("x-api-key");
                    kept.lock()
                        .unwrap()
                        .push((key.clone(), header("anthropic-version"), body.0));
                    match key.as_str() {
                        "good-key" => (StatusCode::OK, r#"{"input_tokens":8}"#),
                        "bad-key" => (StatusCode::UNAUTHORIZED, "{}"),
                        "noperm-key" => (StatusCode::FORBIDDEN, "{}"),
                        _ => (StatusCode::INTERNAL_SERVER_ERROR, "{}"),
                    }
                }
            },
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (base, seen)
}

fn checked(answer: &Answer) -> Outcome {
    match answer {
        Answer::Credential(Credential {
            status: Status::Set {
                check: Some(check), ..
            },
            ..
        }) => check.outcome,
        other => panic!("not checked: {other:?}"),
    }
}

/// **An API key is checked by a token count at the configured base**, its
/// outcome kept.
#[tokio::test]
async fn an_api_keys_check_is_a_token_count_and_its_outcome_is_kept() {
    let (base, seen) = fake_api().await;
    let rig = Rig::new("write", 0, short(), Some(base)).await;
    for (key, outcome) in [
        ("good-key", Outcome::Accepted),
        ("bad-key", Outcome::Refused),
        ("noperm-key", Outcome::Refused),
        ("other-key", Outcome::Unreachable),
    ] {
        rig.stored(Kind::ApiKey, key, Utc::now());
        let answer = rig
            .ask(serde_json::json!({"ask": "credential_check"}))
            .await;
        assert_eq!(checked(&answer), outcome, "{key}");
        let status = rig
            .ask(serde_json::json!({"ask": "credential_status"}))
            .await;
        assert_eq!(checked(&status), outcome, "{key}: the outcome was not kept");
    }
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 4);
        for (_, version, body) in seen.iter() {
            assert_eq!(version, credential::API_VERSION);
            assert_eq!(body["model"], crate::claude::config::CHECK_MODEL);
            assert_eq!(body["messages"][0]["content"], "Hello");
        }
    }
    assert!(
        !rig.bin.join("args.out").exists(),
        "a key's check ran the program"
    );

    // A base nothing answers at.
    let closed = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", closed.local_addr().unwrap());
    drop(closed);
    let rig = Rig::new("write", 0, short(), Some(base)).await;
    rig.stored(Kind::ApiKey, "good-key", Utc::now());
    let answer = rig
        .ask(serde_json::json!({"ask": "credential_check"}))
        .await;
    assert_eq!(checked(&answer), Outcome::Unreachable);
    let none = Rig::new("write", 0, short(), None).await;
    let unset = none
        .ask(serde_json::json!({"ask": "credential_check"}))
        .await;
    assert!(
        matches!(
            unset,
            Answer::Credential(Credential {
                status: Status::NotSet,
                ..
            })
        ),
        "{unset:?}"
    );
}

/// **A token is checked by one turn**, under the check's fixed command and
/// with the token alone.
#[tokio::test]
async fn a_tokens_check_spends_one_turn() {
    let rig = Rig::new("ok", 0, short(), None).await;
    for (mode, outcome) in [
        ("ok", Outcome::Accepted),
        ("auth", Outcome::Refused),
        ("other", Outcome::Unreachable),
    ] {
        rig.mode(mode);
        rig.stored(Kind::OauthToken, "tok-check", Utc::now());
        let answer = rig
            .ask(serde_json::json!({"ask": "credential_check"}))
            .await;
        assert_eq!(checked(&answer), outcome, "{mode}");
        assert_eq!(
            rig.args(),
            run::CHECK_ARGS
                .iter()
                .map(|a| (*a).to_owned())
                .collect::<Vec<_>>()
        );
        safe(&rig.args());
        assert_eq!(after(&rig.args(), "--tools"), "");
        let env = rig.env();
        assert_eq!(
            env.get("CLAUDE_CODE_OAUTH_TOKEN").map(String::as_str),
            Some("tok-check")
        );
        assert!(!env.contains_key("ANTHROPIC_API_KEY"));
    }
}

/// **A token warns from eleven months after it was set**; a key never does.
#[tokio::test]
async fn a_token_warns_from_eleven_months() {
    let rig = Rig::new("write", 0, short(), None).await;
    let eleven = Utc::now().checked_sub_months(Months::new(11)).unwrap();
    let warn = |answer: Answer| match answer {
        Answer::Credential(Credential {
            status: Status::Set { warn, .. },
            ..
        }) => warn,
        other => panic!("{other:?}"),
    };
    // A week either side: adding eleven months clamps a day past the end of
    // the month it lands in back to that month's last day, up to three
    // days, so a margin of one day fails at a month's end.
    for (kind, set_at, want) in [
        (Kind::OauthToken, eleven + chrono::Duration::days(7), false),
        (Kind::OauthToken, eleven - chrono::Duration::days(7), true),
        (Kind::ApiKey, eleven - chrono::Duration::days(7), false),
    ] {
        rig.stored(kind, "v", set_at);
        let status = rig
            .ask(serde_json::json!({"ask": "credential_status"}))
            .await;
        assert_eq!(warn(status), want, "{kind:?} set {set_at}");
    }
}

/// **The value in no log line**: every line the service logs over a set, a
/// check, a status and a run is read, and none carries it.
#[tokio::test]
async fn the_credentials_value_is_in_no_log_line() {
    let captured = crate::test_log::Captured::default();
    // Through the suite's one way to scope a subscriber (#164), so a line
    // first met on another test's thread is still counted here. The test's
    // runtime is one thread, so every task the service spawns logs to it.
    let _held = crate::test_log::scoped(
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(captured.clone())
            .finish(),
    );
    let (base, _) = fake_api().await;
    let rig = Rig::new("write", 0, short(), Some(base)).await;
    rig.raw(r#"{"ask":"credential_set","kind":"api_key","value":"good-key"}"#)
        .await;
    rig.raw(r#"{"ask":"credential_check"}"#).await;
    rig.raw(r#"{"ask":"credential_status"}"#).await;
    rig.raw(r#"{"ask":"credential_set","kind":"api_key","value":"bad canary"}"#)
        .await;
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    rig.ended(&run).await;
    let logged = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    assert!(
        logged.contains("the credential was checked"),
        "nothing was captured: {logged}"
    );
    assert!(
        !logged.contains("good-key") && !logged.contains("canary"),
        "{logged}"
    );
}

/// **The missing-primitives report**, read against its shape.
#[tokio::test]
async fn the_missing_report_is_read_against_its_shape() {
    let rig = Rig::new("write", 0, short(), None).await;
    let none = rig.ask(serde_json::json!({"ask": "missing"})).await;
    assert_eq!(refused(&none), "not_written");
    let file = rig.drafts.join(run::MISSING_FILE);
    std::fs::write(
        &file,
        r#"{"missing":[{"primitive":"board.wait","why":"no wait on a cell"}]}"#,
    )
    .unwrap();
    match rig.ask(serde_json::json!({"ask": "missing"})).await {
        Answer::Missing { missing } => {
            assert_eq!(missing.len(), 1);
            assert_eq!(missing[0].primitive, "board.wait");
        }
        other => panic!("{other:?}"),
    }
    for bad in [
        r#"{"missing":[{"primitive":"x"}]}"#,
        r#"{"missing":[],"more":1}"#,
        "[]",
        "not json",
    ] {
        std::fs::write(&file, bad).unwrap();
        let answer = rig.ask(serde_json::json!({"ask": "missing"})).await;
        assert_eq!(refused(&answer), "unreadable", "{bad}");
    }
}

/// **Under test the program spawns only as the stand-in**: a `PATH` that is
/// not the stand-in's folder alone is refused before any spawn.
///
/// Perturbation: drop the check, and the program runs.
#[tokio::test]
async fn a_spawn_under_test_needs_the_stand_in_alone() {
    let rig = Rig::with("write", 0, short(), None, |cfg| {
        cfg.path = format!("{}:/usr/bin", cfg.path);
    })
    .await;
    rig.stored(Kind::ApiKey, "sk-k", Utc::now());
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    let ended = rig.ended(&run).await;
    assert!(
        matches!(
            ended,
            Answer::Run {
                state: RunState::Failed,
                exit: None,
                ..
            }
        ),
        "{ended:?}"
    );
    assert!(!rig.bin.join("args.out").exists(), "the program ran");
}

/// **The config**: absolute locations, a regular file no group or other may
/// write, never a link.
#[test]
fn the_config_is_refused_unless_its_own_shape() {
    let dir = crate::test_dir::tempdir().unwrap();
    let good = r#"
socket = "/a/s.sock"
server_uid = 1000
drafts = "/a/drafts"
state = "/a/state"
claude = "/a/bin/claude"
path = "/a/bin"
"#;
    let path = dir.path().join("c.toml");
    std::fs::write(&path, good).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let cfg = ClaudeConfig::load(&path).unwrap();
    assert_eq!(cfg.api_base, crate::claude::config::API_BASE);
    assert_eq!(cfg.check_model, crate::claude::config::CHECK_MODEL);
    // SAFETY: `geteuid` reads this process's effective uid and cannot fail.
    let own = unsafe { libc::geteuid() };
    assert!(ClaudeConfig::load_owned(&path, own).is_ok());
    assert!(
        ClaudeConfig::load_owned(&path, own + 1).is_err(),
        "a config of neither root nor the service was read"
    );
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o664)).unwrap();
    assert!(
        ClaudeConfig::load(&path).is_err(),
        "a group-writable config was read"
    );
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let link = dir.path().join("l.toml");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    assert!(ClaudeConfig::load(&link).is_err(), "a link was followed");
    for (from, to) in [
        ("\"/a/drafts\"", "\"drafts\""),
        (
            "path = \"/a/bin\"",
            "path = \"/a/bin\"\napi_base = \"https://h/v1\"",
        ),
        ("server_uid = 1000", "server_uid = 1000\nextra = 1"),
        (
            "path = \"/a/bin\"",
            "path = \"/a/bin\"\napi_base = \"http://api.example/\"",
        ),
        (
            "path = \"/a/bin\"",
            "path = \"/a/bin\"\ncheck_model = \"a model; rm\"",
        ),
    ] {
        std::fs::write(&path, good.replace(from, to)).unwrap();
        assert!(ClaudeConfig::load(&path).is_err(), "{to}");
    }
    for base in [
        "http://127.0.0.1:8/",
        "http://[::1]:8/",
        "https://api.example/",
    ] {
        std::fs::write(
            &path,
            good.replace(
                "path = \"/a/bin\"",
                &format!("path = \"/a/bin\"\napi_base = \"{base}\""),
            ),
        )
        .unwrap();
        assert!(ClaudeConfig::load(&path).is_ok(), "{base}");
    }
}

/// **`api_base` is `https`**; `http` is taken under test alone and to a
/// loopback address alone (the fix round of 2026-11-30).
///
/// Perturbation: take `http` to any host, and the plain origin is read.
#[test]
fn the_api_base_is_https_but_for_loopback_under_test() {
    let cfg = |base: &str| ClaudeConfig {
        socket: "/a/s.sock".into(),
        server_uid: 1000,
        drafts: "/a/drafts".into(),
        state: "/a/state".into(),
        claude: "/a/bin/claude".into(),
        path: "/a/bin".into(),
        api_base: base.to_owned(),
        check_model: crate::claude::config::CHECK_MODEL.to_owned(),
        modes: vec![Mode::App],
        sources: Vec::new(),
        hooks_uid: None,
    };
    for refused in [
        "http://api.example/",
        "http://10.0.0.1/",
        "ftp://127.0.0.1/",
        "https://api.example/v1",
    ] {
        assert!(cfg(refused).checked().is_err(), "{refused}");
    }
    for taken in [
        "https://api.example/",
        "http://127.0.0.1:8/",
        "http://[::1]:8/",
    ] {
        assert!(cfg(taken).checked().is_ok(), "{taken}");
    }
}

/// An agent's identity, of its shape.
const AGENT: &str = "ag-0123456789abcdef";
/// A session's identity, of its shape.
const SESSION: &str = "0b5e2f4c-9d1a-4e7b-8c3f-6a2d1e0f9b47";

/// The run's answer at `since`: its events, the next `since` and the count
/// let go.
async fn events_at(rig: &Rig, run: &str, since: u64) -> (Vec<serde_json::Value>, u64, u64) {
    match rig
        .ask(serde_json::json!({"ask": "run", "run": run, "since": since}))
        .await
    {
        Answer::Run {
            events,
            events_next,
            events_dropped,
            ..
        } => (events, events_next, events_dropped),
        other => panic!("not a run: {other:?}"),
    }
}

/// **A turn of a conversation** (Spec 2.16 and 8.4): it runs in the
/// agent's own drafts folder, made at its first send, under the session's
/// identity, with Claude Code's stream read as its events; `run` answers
/// the events after `since`, and a line past its bound or not a JSON object
/// is counted as let go and never kept.
#[tokio::test]
async fn a_turn_runs_in_the_agents_folder_and_answers_its_events_after_since() {
    let rig = Rig::new("stream", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-turn-key", Utc::now());
    let run = rig
        .sent(serde_json::json!({
            "ask": "send",
            "message": "Draft the wire.",
            "agent": AGENT,
            "session": SESSION,
        }))
        .await;
    let ended = rig.ended(&run).await;
    rig.assert_done(&ended);
    let Answer::Run { files, .. } = ended else {
        panic!("not a run");
    };
    let folder = rig.drafts.join(AGENT);
    assert_eq!(
        std::fs::read_to_string(rig.bin.join("cwd.out"))
            .unwrap()
            .trim(),
        folder.to_str().unwrap(),
        "the turn runs in the agent's folder"
    );
    assert_eq!(
        files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(),
        ["wire.py"],
        "what the turn wrote is named in the agent's folder"
    );
    assert!(folder.join("wire.py").is_file());
    assert!(!rig.drafts.join("wire.py").exists());
    let args = rig.args();
    safe(&args);
    assert_eq!(after(&args, "--output-format"), "stream-json");
    assert!(args.iter().any(|a| a == "--verbose"), "{args:?}");
    assert_eq!(after(&args, "--session-id"), SESSION);
    assert!(!args.iter().any(|a| a == "--resume"), "{args:?}");
    assert_eq!(
        args,
        run::run_args(
            Mode::App,
            Some(run::Session::Begin(SESSION)),
            &after(&args, "--append-system-prompt-file"),
            &[],
        )
    );

    let (events, next, dropped) = events_at(&rig, &run, 0).await;
    let types: Vec<_> = events
        .iter()
        .map(|e| e["type"].as_str().unwrap_or("").to_owned())
        .collect();
    assert_eq!(types, ["system", "assistant", "result"], "{events:?}");
    assert_eq!(
        events[1]["message"]["content"][0]["text"], "Drafting.",
        "an event is kept as the stream wrote it"
    );
    assert_eq!(
        (next, dropped),
        (3, 2),
        "a line not JSON and one past the bound"
    );
    let (events, next, _) = events_at(&rig, &run, 2).await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["type"], "result");
    assert_eq!(next, 3);
    let (events, next, _) = events_at(&rig, &run, 99).await;
    assert!(events.is_empty());
    assert_eq!(next, 3, "a since past the events answers none");
}

/// **A stream yielding the reads it is given**, one a poll, so a test
/// says where a read ends.
struct Reads(std::collections::VecDeque<Vec<u8>>);

impl tokio::io::AsyncRead for Reads {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        if let Some(read) = self.0.pop_front() {
            assert!(
                read.len() <= buf.remaining(),
                "a read past the reader's buffer"
            );
            buf.put_slice(&read);
        }
        std::task::Poll::Ready(Ok(()))
    }
}

/// **A line is kept only as a JSON object within its bound** (Spec 8.4):
/// a line of exactly `EVENT_LINE_BOUND` bytes is kept; one that passes it
/// in the read holding its newline is let go, as is one that passes it
/// before; a JSON value that is not an object is let go; each let go is
/// counted, and the next line is read whole.
///
/// Perturbations (measured 2026-12-05): keep any JSON value, and the
/// number is kept; drop the bound at the newline, and the line passing it
/// in its last read is kept.
#[tokio::test]
async fn a_line_is_kept_only_as_a_json_object_within_its_bound() {
    let bound = run::EVENT_LINE_BOUND;
    let object = |len: usize| {
        let mut line = b"{\"p\":\"".to_vec();
        line.resize(len - 2, b'a');
        line.extend_from_slice(b"\"}");
        line
    };
    let at_bound = object(bound);
    let past = object(bound + 100);
    // Each line in reads of at most 60,000 bytes, its newline in the last.
    // The line past its bound stays under it until that last read, so only
    // the bound at the newline sees it.
    let mut reads: Vec<Vec<u8>> = at_bound.chunks(60_000).map(<[u8]>::to_vec).collect();
    reads.last_mut().unwrap().push(b'\n');
    let (head, tail) = past.split_at(past.len() - 300);
    reads.extend(head.chunks(60_000).map(<[u8]>::to_vec));
    let mut last = tail.to_vec();
    last.extend_from_slice(b"\n42\n{\"type\":\"result\"}\n");
    reads.push(last);
    let (events, dropped) = run::events_read(Reads(reads.into())).await;
    assert_eq!(events.len(), 2, "{dropped}");
    assert_eq!(events[0]["p"].as_str().map(str::len), Some(bound - 8));
    assert_eq!(events[1]["type"], "result");
    assert_eq!(dropped, 2, "the line past its bound and the number");
}

/// **One answer carries at most 1 MiB of events past the first**, and the
/// next `since` takes the rest, so an answer stays within the client's line.
#[tokio::test]
async fn a_runs_events_are_answered_a_mebibyte_at_a_time() {
    let rig = Rig::new("big", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-big-key", Utc::now());
    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m"}))
        .await;
    rig.ended(&run).await;
    let (events, next, dropped) = events_at(&rig, &run, 0).await;
    assert_eq!((events.len(), next, dropped), (5, 5, 0));
    let (events, next, _) = events_at(&rig, &run, next).await;
    assert_eq!((events.len(), next), (1, 6));
}

/// **The next turn resumes the session Claude Code holds**; a session named
/// as continuing that Claude Code no longer holds is refused `session_lost`
/// and nothing runs, and one named as new is begun under its identity. A
/// search past the folders it walks is refused `unreadable`, never
/// `session_lost`.
#[tokio::test]
async fn the_next_turn_resumes_and_a_lost_session_is_refused() {
    let rig = Rig::new("stream", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-resume-key", Utc::now());
    let turn = |continues: bool| {
        serde_json::json!({
            "ask": "send",
            "message": "Next.",
            "agent": AGENT,
            "session": SESSION,
            "continues": continues,
        })
    };
    let first = rig.sent(turn(false)).await;
    rig.ended(&first).await;
    let next = rig.sent(turn(true)).await;
    rig.ended(&next).await;
    let args = rig.args();
    assert_eq!(after(&args, "--resume"), SESSION);
    assert!(!args.iter().any(|a| a == "--session-id"), "{args:?}");

    let kept = rig
        .state
        .join(run::CONFIG_DIR)
        .join(run::SESSIONS_DIR)
        .join("-drafts")
        .join(format!("{SESSION}.jsonl"));
    std::fs::remove_file(&kept).unwrap();
    std::fs::remove_file(rig.bin.join("args.out")).unwrap();
    let lost = rig.ask(turn(true)).await;
    assert_eq!(refused(&lost), "session_lost");
    assert!(!rig.bin.join("args.out").exists(), "nothing ran");

    let begun = rig.sent(turn(false)).await;
    rig.ended(&begun).await;
    assert_eq!(after(&rig.args(), "--session-id"), SESSION);

    // **A search that cannot say the session is absent says so**: past
    // the folders it walks, never `session_lost`.
    std::fs::remove_file(&kept).unwrap();
    let sessions = rig.state.join(run::CONFIG_DIR).join(run::SESSIONS_DIR);
    for n in 0..run::SESSION_FOLDERS {
        std::fs::create_dir(sessions.join(format!("-p{n}"))).unwrap();
    }
    let unknown = rig.ask(turn(true)).await;
    assert_eq!(refused(&unknown), "unreadable");
}

/// **A session's identity is the one value of an ask on the command line**,
/// and only in a UUID's hyphenated lowercase form: any other is refused
/// `malformed` before anything runs.
#[tokio::test]
async fn a_session_not_of_its_shape_is_refused_before_any_run() {
    let rig = Rig::new("stream", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-shape-key", Utc::now());
    for session in [
        "0B5E2F4C-9D1A-4E7B-8C3F-6A2D1E0F9B47",
        "{0b5e2f4c-9d1a-4e7b-8c3f-6a2d1e0f9b47}",
        "0b5e2f4c9d1a4e7b8c3f6a2d1e0f9b47",
        "urn:uuid:0b5e2f4c-9d1a-4e7b-8c3f-6a2d1e0f9b47",
        "--dangerously-skip-permissions",
        "",
    ] {
        let answer = rig
            .ask(serde_json::json!({
                "ask": "send", "message": "m", "session": session,
            }))
            .await;
        assert_eq!(refused(&answer), "malformed", "{session}");
    }
    assert!(!rig.bin.join("args.out").exists(), "nothing ran");
    assert!(run::is_session(SESSION));
}

/// **The agent's folder** is named by an agent's identity alone, never
/// followed where a link stands, and read by `read` and `missing` for that
/// agent: a file of one folder is not found in another.
#[tokio::test]
async fn the_agents_folder_is_its_own_and_never_a_link() {
    let rig = Rig::new("stream", 0, short(), None).await;
    rig.stored(Kind::ApiKey, "sk-folder-key", Utc::now());
    for agent in [
        "ag-0123",
        "../state",
        "ag-0123456789ABCDEF",
        "x/ag-0123456789abcdef",
    ] {
        let answer = rig
            .ask(serde_json::json!({"ask": "send", "message": "m", "agent": agent}))
            .await;
        assert_eq!(refused(&answer), "malformed", "{agent}");
    }
    let unmade = rig
        .ask(serde_json::json!({"ask": "read", "path": "wire.py", "agent": AGENT}))
        .await;
    assert_eq!(refused(&unmade), "not_found", "a read makes no folder");
    assert!(
        matches!(&unmade, Answer::Refused { message, .. } if message == crate::claude::drafts::NOT_IN_AGENT_FOLDER),
        "{unmade:?}"
    );
    assert!(!rig.drafts.join(AGENT).exists());

    let run = rig
        .sent(serde_json::json!({"ask": "send", "message": "m", "agent": AGENT}))
        .await;
    rig.ended(&run).await;
    match rig
        .ask(serde_json::json!({"ask": "read", "path": "wire.py", "agent": AGENT}))
        .await
    {
        Answer::File { size, .. } => assert_eq!(size, 12),
        other => panic!("not read: {other:?}"),
    }
    let elsewhere = rig
        .ask(serde_json::json!({"ask": "read", "path": "wire.py"}))
        .await;
    assert_eq!(refused(&elsewhere), "not_found");
    std::fs::write(
        rig.drafts.join(AGENT).join(run::MISSING_FILE),
        r#"{"missing":[{"primitive":"board.wait","why":"none"}]}"#,
    )
    .unwrap();
    assert!(matches!(
        rig.ask(serde_json::json!({"ask": "missing", "agent": AGENT}))
            .await,
        Answer::Missing { .. }
    ));
    let none = rig.ask(serde_json::json!({"ask": "missing"})).await;
    assert_eq!(refused(&none), "not_written");

    let linked = "ag-fedcba9876543210";
    std::os::unix::fs::symlink(&rig.state, rig.drafts.join(linked)).unwrap();
    std::fs::remove_file(rig.bin.join("args.out")).unwrap();
    let answer = rig
        .ask(serde_json::json!({"ask": "send", "message": "m", "agent": linked}))
        .await;
    assert_eq!(refused(&answer), "a_link");
    let answer = rig
        .ask(serde_json::json!({"ask": "read", "path": "credential.json", "agent": linked}))
        .await;
    assert_eq!(refused(&answer), "a_link");
    assert!(!rig.bin.join("args.out").exists(), "nothing ran");
}

/// **Each mode runs its own command line** (Spec 8.4), and a mode the
/// config does not admit runs nothing. App: safe mode, the contained tools
/// pre-approved under the working folder, WebSearch denied beside the
/// denials both carry, every other call denied. Development: no safe mode,
/// so the memory loads; the built-in tools; every call allowed but the
/// denials (`bypassPermissions`), which keep WebFetch and every MCP tool
/// and not WebSearch. Each run is given its mode's shipped app prompt where
/// the send carries none, and the credential's answer names the modes the
/// config admits.
#[tokio::test]
async fn each_mode_runs_its_own_command_line() {
    let app = Rig::new("stream", 0, short(), None).await;
    let both = Rig::with("stream", 0, short(), None, |cfg| {
        cfg.modes = vec![Mode::App, Mode::Development]
    })
    .await;
    app.stored(Kind::ApiKey, "sk-mode-key", Utc::now());
    both.stored(Kind::ApiKey, "sk-mode-key", Utc::now());
    let answer = app
        .ask(serde_json::json!({"ask": "send", "message": "m", "session": SESSION, "mode": "development"}))
        .await;
    assert_eq!(refused(&answer), "mode_not_admitted");
    assert!(!app.bin.join("args.out").exists(), "nothing ran");
    let run = app
        .sent(serde_json::json!({"ask": "send", "message": "m", "session": SESSION}))
        .await;
    app.ended(&run).await;
    let a = app.args();
    assert_eq!(app.app_prompt(), crate::claude::run::APP_PROMPT);
    let run = both
        .sent(serde_json::json!({"ask": "send", "message": "m", "session": SESSION, "mode": "development"}))
        .await;
    both.ended(&run).await;
    let d = both.args();
    assert_eq!(
        both.app_prompt(),
        crate::claude::run::DEVELOPMENT_APP_PROMPT
    );
    safe(&a);
    assert_eq!(after(&a, "--tools"), "Read,Edit,Write,Glob,Grep");
    assert_eq!(
        after(&a, "--allowedTools"),
        "Read(./**),Edit(./**),Write(./**)"
    );
    assert_eq!(after(&a, "--permission-mode"), "dontAsk");
    let denied = after(&a, "--disallowedTools");
    for each in ["WebFetch", "mcp__*", "WebSearch", "Write(./CLAUDE.md)"] {
        assert!(denied.split(',').any(|x| x == each), "{each} in {denied}");
    }
    assert!(!d.iter().any(|x| x == "--safe-mode"), "{d:?}");
    assert!(!d.iter().any(|x| x == "--allowedTools"), "{d:?}");
    assert!(d.iter().any(|x| x == "--strict-mcp-config"), "{d:?}");
    assert_eq!(after(&d, "--setting-sources"), "user");
    assert_eq!(after(&d, "--tools"), "default");
    assert_eq!(after(&d, "--permission-mode"), "bypassPermissions");
    assert!(
        !d.iter().any(|x| x == "--bare" || x == "--max-turns"),
        "{d:?}"
    );
    let denied = after(&d, "--disallowedTools");
    for each in [
        "WebFetch",
        "mcp__*",
        "Write(./CLAUDE.md)",
        "Edit(./reference/**)",
    ] {
        assert!(denied.split(',').any(|x| x == each), "{each} in {denied}");
    }
    assert!(!denied.split(',').any(|x| x == "WebSearch"), "{denied}");
    for (rig, modes) in [
        (&app, vec![Mode::App]),
        (&both, vec![Mode::App, Mode::Development]),
    ] {
        match rig
            .ask(serde_json::json!({"ask": "credential_status"}))
            .await
        {
            Answer::Credential(answer) => assert_eq!(answer.modes, modes),
            other => panic!("not a status: {other:?}"),
        }
    }
    let line = both.raw(r#"{"ask":"credential_status"}"#).await;
    assert!(line.contains(r#""modes":["app","development"]"#), "{line}");
}

/// **A release runs app alone**: a config naming no `modes` admits app
/// alone, `modes` always admits app and names each mode once, and a mode
/// not of the two, or the retired `tools` member, is refused.
#[test]
fn a_config_naming_no_modes_admits_app_alone() {
    let base = r#"
socket = "/s"
server_uid = 1
drafts = "/d"
state = "/t"
claude = "/c"
path = "/p"
"#;
    let parsed = |extra: &str| toml::from_str::<ClaudeConfig>(&format!("{base}{extra}"));
    let none = parsed("").unwrap();
    assert_eq!(none.modes, [Mode::App]);
    assert!(none.checked().is_ok());
    assert!(none.admits(Mode::App) && !none.admits(Mode::Development));
    assert_eq!(Mode::default(), Mode::App);
    let both = parsed("modes = [\"app\", \"development\"]\n").unwrap();
    assert!(both.checked().is_ok());
    assert!(both.admits(Mode::Development));
    for unchecked in [
        "modes = [\"development\"]\n",
        "modes = []\n",
        "modes = [\"app\", \"app\"]\n",
    ] {
        assert!(parsed(unchecked).unwrap().checked().is_err(), "{unchecked}");
    }
    for refused in [
        "modes = [\"open\"]\n",
        "modes = [\"Development\"]\n",
        "modes = \"development\"\n",
        "tools = \"development\"\n",
    ] {
        assert!(parsed(refused).is_err(), "{refused}");
    }
}

/// **A development run reads the source copies and writes none, and its
/// answer says what it knew** (Spec 2.16, 6.3, 8.4): each copy the config
/// names is given to read (`--add-dir`) and denied every write by its
/// absolute path written after `//`; the answer's provenance names the
/// mode, the SHA-256 of Claude Code's user-level memory, the SHA-256 of
/// the manifest of its memory of the working folder (each file's name and
/// digest, sorted), and each copy's commit, none where `COMMIT` is not a
/// commit's name. An app run is given no copy and its provenance names its
/// mode alone.
///
/// Perturbations (measured 2026-12-05): deny the copies with one `/`, and
/// the denials name no absolute path; key the memory by the folder's name
/// alone, and the agent memory's digest is none; take any `COMMIT` text as
/// a commit, and the copy whose `COMMIT` is not one names it.
#[tokio::test]
async fn a_development_run_reads_the_sources_and_its_answer_says_what_it_knew() {
    use crate::claude::asks::{Provenance, ProvenanceAnswer, SourceCommit};
    use crate::claude::config::Source;
    use crate::claude::fixtures::sha256;
    let copies = crate::test_dir::tempdir().unwrap();
    let (agent, web) = (copies.path().join("agent"), copies.path().join("web"));
    for (d, commit) in [
        (&agent, "0123456789abcdef0123456789abcdef01234567\n"),
        (&web, "not a commit\n"),
    ] {
        std::fs::create_dir(d).unwrap();
        std::fs::write(d.join("COMMIT"), commit).unwrap();
    }
    let sources = vec![
        Source {
            name: "WeaverAgent".into(),
            path: agent.clone(),
        },
        Source {
            name: "WeaverWeb".into(),
            path: web.clone(),
        },
    ];
    let given = sources.clone();
    let rig = Rig::with("stream", 0, short(), None, move |cfg| {
        cfg.modes = vec![Mode::App, Mode::Development];
        cfg.sources = given;
    })
    .await;
    rig.stored(Kind::ApiKey, "sk-sources-key", Utc::now());
    let config = rig.state.join(run::CONFIG_DIR);
    let folder = std::fs::canonicalize(&rig.drafts).unwrap();
    let memory = config
        .join("projects")
        .join(crate::claude::provenance::key(folder.to_str().unwrap()))
        .join("memory");
    std::fs::create_dir_all(&memory).unwrap();
    std::fs::write(config.join("CLAUDE.md"), "Shared.\n").unwrap();
    std::fs::write(memory.join("notes.md"), "Notes.\n").unwrap();
    std::fs::write(memory.join("MEMORY.md"), "- [Notes](notes.md)\n").unwrap();
    let manifest = format!(
        "MEMORY.md\t{}\nnotes.md\t{}\n",
        sha256(b"- [Notes](notes.md)\n"),
        sha256(b"Notes.\n")
    );

    let answer = rig
        .ask(serde_json::json!({"ask": "send", "message": "m", "session": SESSION, "mode": "development"}))
        .await;
    let Answer::Sent { run, provenance } = answer else {
        panic!("not sent: {answer:?}");
    };
    rig.ended(&run).await;
    let Some(ProvenanceAnswer::Read(provenance)) = provenance else {
        panic!("not read: {provenance:?}");
    };
    assert_eq!(
        provenance,
        Provenance {
            mode: Mode::Development,
            shared_memory_sha256: Some(sha256(b"Shared.\n")),
            agent_memory_sha256: Some(sha256(manifest.as_bytes())),
            sources: vec![
                SourceCommit {
                    name: "WeaverAgent".into(),
                    commit: Some("0123456789abcdef0123456789abcdef01234567".into()),
                },
                SourceCommit {
                    name: "WeaverWeb".into(),
                    commit: None,
                },
            ],
        }
    );
    assert!(provenance.checked());
    let d = rig.args();
    let denied = after(&d, "--disallowedTools");
    for path in [&agent, &web] {
        let path = path.to_str().unwrap();
        assert!(
            d.windows(2).any(|w| w[0] == "--add-dir" && w[1] == path),
            "{path} given: {d:?}"
        );
        for tool in ["Edit", "Write"] {
            let rule = format!("{tool}(/{path}/**)");
            assert!(rule.starts_with(&format!("{tool}(//")), "{rule}");
            assert!(denied.split(',').any(|x| x == rule), "{rule} in {denied}");
        }
    }

    let answer = rig
        .ask(serde_json::json!({"ask": "send", "message": "m", "session": SESSION}))
        .await;
    if let Answer::Sent { run, provenance } = answer {
        rig.ended(&run).await;
        let a = rig.args();
        assert!(!a.iter().any(|x| x == "--add-dir"), "{a:?}");
        assert_eq!(
            provenance,
            Some(ProvenanceAnswer::Read(Provenance {
                mode: Mode::App,
                shared_memory_sha256: None,
                agent_memory_sha256: None,
                sources: Vec::new(),
            }))
        );
    } else {
        panic!("not sent: {answer:?}");
    }
}

/// **A config's source copies are named, absolute and apart** (Spec 8.4):
/// none where `sources` is absent; each a source's name, named once, an
/// absolute path holding no `.` or `..`, neither within the drafts or state
/// folder nor holding one, at most eight; an unknown member refused.
///
/// Each is compared as the folder it resolves to, where it stands.
///
/// Perturbations (measured 2026-12-05): drop the check that a copy stands
/// apart from the writable folders, and a copy within the drafts passes;
/// compare the paths as written alone, and a copy linked to the drafts
/// passes.
#[test]
fn a_configs_source_copies_are_named_absolute_and_apart() {
    let base = r#"
socket = "/s"
server_uid = 1
drafts = "/d"
state = "/t"
claude = "/c"
path = "/p"
"#;
    let parsed = |extra: &str| toml::from_str::<ClaudeConfig>(&format!("{base}{extra}"));
    assert!(parsed("").unwrap().sources.is_empty());
    let two = parsed(
        "[[sources]]\nname = \"WeaverAgent\"\npath = \"/copies/agent\"\n\
         [[sources]]\nname = \"WeaverWeb\"\npath = \"/copies/web\"\n",
    )
    .unwrap();
    assert!(two.checked().is_ok());
    assert_eq!(two.sources[1].name, "WeaverWeb");
    for (unchecked, why) in [
        (
            "name = \"1st\"\npath = \"/copies/a\"\n",
            "a name begins with a letter",
        ),
        (
            "name = \"a b\"\npath = \"/copies/a\"\n",
            "a name holds no space",
        ),
        ("name = \"a\"\npath = \"copies/a\"\n", "relative"),
        ("name = \"a\"\npath = \"/copies/../d\"\n", "`..`"),
        ("name = \"a\"\npath = \"/d/inner\"\n", "within the drafts"),
        ("name = \"a\"\npath = \"/t\"\n", "the state folder itself"),
        ("name = \"a\"\npath = \"/\"\n", "holds the drafts"),
    ] {
        let cfg = parsed(&format!("[[sources]]\n{unchecked}")).unwrap();
        assert!(cfg.checked().is_err(), "{why}");
    }
    let twice = parsed(
        "[[sources]]\nname = \"a\"\npath = \"/x\"\n[[sources]]\nname = \"a\"\npath = \"/y\"\n",
    )
    .unwrap();
    assert!(twice.checked().is_err(), "a name named twice");
    let nine: String = (0..9)
        .map(|n| format!("[[sources]]\nname = \"s{n}\"\npath = \"/copies/{n}\"\n"))
        .collect();
    assert!(parsed(&nine).unwrap().checked().is_err(), "past eight");
    assert!(
        parsed("[[sources]]\nname = \"a\"\npath = \"/x\"\nwrite = true\n").is_err(),
        "an unknown member"
    );

    // **Compared as the folders they resolve to**: drafts named through
    // `..`, or a copy that is a link to the drafts, is the same folder.
    let tmp = crate::test_dir::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    for d in ["parent", "drafts", "state", "copy"] {
        std::fs::create_dir(root.join(d)).unwrap();
    }
    std::os::unix::fs::symlink(root.join("drafts"), root.join("link")).unwrap();
    let at = |drafts: &str, copy: &str| {
        let mut cfg = parsed("").unwrap();
        cfg.drafts = root.join(drafts);
        cfg.state = root.join("state");
        cfg.sources = vec![crate::claude::config::Source {
            name: "a".into(),
            path: root.join(copy),
        }];
        cfg.checked()
    };
    assert!(at("drafts", "copy").is_ok(), "a copy apart passes");
    assert!(
        at("parent/../drafts", "drafts").is_err(),
        "drafts through `..`"
    );
    assert!(at("drafts", "link").is_err(), "a copy linked to the drafts");
}

/// **`memory` reads Claude Code's memory, read only** (Spec 2.16): its
/// user-level memory, and with an agent the files of its memory of that
/// agent's folder, sorted, each with its size and digest, its text where it
/// is UTF-8 within 64 KiB, a link named and never followed, and the two
/// digests a run's provenance takes; no agent, or one whose folder stands
/// not, names no agent's file; an agent not of its shape is refused.
///
/// A memory folder that is a link reads as none, and a file's text left out
/// past its bound sets `cut`.
///
/// Perturbations (measured 2026-12-05): follow links, and the link's
/// target is read through it; carry text past the bound, and the large
/// file's text is answered; follow a linked memory folder, and its files
/// are listed; leave `cut` unset for a file's text past its bound, and the
/// answer says nothing was left out.
#[tokio::test]
async fn memory_reads_claudes_memory_read_only() {
    use crate::claude::fixtures::sha256;
    let rig = Rig::new("stream", 0, short(), None).await;
    let agent = "ag-0123456789abcdef";
    std::fs::create_dir(rig.drafts.join(agent)).unwrap();
    let config = rig.state.join(run::CONFIG_DIR);
    let folder = std::fs::canonicalize(rig.drafts.join(agent)).unwrap();
    let memory = config
        .join("projects")
        .join(crate::claude::provenance::key(folder.to_str().unwrap()))
        .join("memory");
    std::fs::create_dir_all(&memory).unwrap();
    std::fs::write(config.join("CLAUDE.md"), "Shared.\n").unwrap();
    std::fs::write(memory.join("MEMORY.md"), "- kept\n").unwrap();
    let large = "x".repeat(crate::claude::provenance::MEMORY_TEXT_BOUND + 1);
    std::fs::write(memory.join("large.md"), &large).unwrap();
    std::os::unix::fs::symlink(config.join("CLAUDE.md"), memory.join("linked.md")).unwrap();

    let answer = rig
        .ask(serde_json::json!({"ask": "memory", "agent": agent}))
        .await;
    let Answer::Memory {
        shared,
        agent: files,
        shared_sha256,
        agent_sha256,
        cut,
    } = answer
    else {
        panic!("not memory: {answer:?}");
    };
    assert_eq!(shared.unwrap().text.as_deref(), Some("Shared.\n"));
    assert_eq!(shared_sha256, Some(sha256(b"Shared.\n")));
    assert_eq!(
        agent_sha256,
        crate::claude::provenance::manifest_sha256(&memory)
    );
    assert!(agent_sha256.is_some());
    assert!(
        cut,
        "the large file's text was left out, and the answer says so"
    );
    let names: Vec<_> = files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["MEMORY.md", "large.md", "linked.md"]);
    assert_eq!(files[0].text.as_deref(), Some("- kept\n"));
    assert_eq!(files[0].sha256, Some(sha256(b"- kept\n")));
    assert_eq!(files[1].text, None);
    assert_eq!(files[1].sha256, Some(sha256(large.as_bytes())));
    assert_eq!(files[1].bytes, large.len() as u64);
    assert_eq!(
        (files[2].sha256.as_ref(), files[2].text.as_ref()),
        (None, None)
    );

    for ask in [
        serde_json::json!({"ask": "memory"}),
        serde_json::json!({"ask": "memory", "agent": "ag-fedcba9876543210"}),
    ] {
        let Answer::Memory {
            shared,
            agent,
            agent_sha256,
            cut,
            ..
        } = rig.ask(ask).await
        else {
            panic!("not memory");
        };
        assert!(shared.is_some());
        assert!(agent.is_empty());
        assert_eq!(agent_sha256, None);
        assert!(!cut);
    }

    // **A link on the way to the memory is never followed**: the agent's
    // memory folder made a link to a folder of files reads as no memory,
    // in the view and in a run's provenance alike.
    let elsewhere = rig.state.join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("secret.md"), "not memory").unwrap();
    std::fs::rename(&memory, rig.state.join("moved")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &memory).unwrap();
    let Answer::Memory {
        agent: files,
        agent_sha256,
        ..
    } = rig
        .ask(serde_json::json!({"ask": "memory", "agent": agent}))
        .await
    else {
        panic!("not memory");
    };
    assert!(files.is_empty(), "{files:?}");
    assert_eq!(agent_sha256, None);
    assert_eq!(
        crate::claude::provenance::memory_folder(&config, &folder),
        None
    );
    let refused = rig
        .ask(serde_json::json!({"ask": "memory", "agent": "karl"}))
        .await;
    assert!(
        matches!(&refused, Answer::Refused { word, .. } if word == "malformed"),
        "{refused:?}"
    );
}

/// **The prepared state is laid by asks that each stand on their own**
/// (Spec 6.4; the Planner's answer of 2026-12-11): a laying split over two
/// asks, each naming every live entry, leaves each entry's file read-only
/// in the agent's folder's `state/`, the first ask removing nothing the
/// second lays; a repeat writes nothing; a retired entry's file goes at the
/// next ask, with any other name there, a link removed and never followed
/// and a folder left; an ask out of its shape is refused before the folder
/// is touched.
///
/// Perturbations (measured 2026-12-11): keep every file whatever `live`
/// names, and the retired entry's file stands; remove what the ask does not
/// carry rather than what `live` does not name, and the second ask removes
/// the first's files.
#[tokio::test]
async fn the_prepared_state_is_laid_by_asks_that_each_name_every_live_entry() {
    use std::os::unix::fs::PermissionsExt;
    let rig = Rig::new("write", 0, short(), None).await;
    let (e1, e2, e3) = (
        "se-0000000000000001",
        "se-0000000000000002",
        "se-0000000000000003",
    );
    let head = |entry: &str, text: &str| serde_json::json!({"entry": entry, "text": text});
    let laid = |answer: Answer| match answer {
        Answer::Laid { written, removed } => (written, removed),
        other => panic!("not laid: {other:?}"),
    };
    let live = [e1, e2, e3];
    assert_eq!(
        laid(
            rig.ask(
                serde_json::json!({"ask": "lay_state", "agent": AGENT, "live": live,
                "heads": [head(e1, "one\n"), head(e2, "two\n")]})
            )
            .await
        ),
        (2, 0)
    );
    assert_eq!(
        laid(
            rig.ask(
                serde_json::json!({"ask": "lay_state", "agent": AGENT, "live": live,
                "heads": [head(e3, "three\n")]})
            )
            .await
        ),
        (1, 0)
    );
    let state = rig.drafts.join(AGENT).join("state");
    let names = || {
        let mut names: Vec<_> = std::fs::read_dir(&state)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    assert_eq!(
        names(),
        [e1, e2, e3].map(|e| format!("{e}.json")),
        "the second ask kept the first's files"
    );
    for (entry, text) in [(e1, "one\n"), (e2, "two\n"), (e3, "three\n")] {
        let at = state.join(format!("{entry}.json"));
        assert_eq!(std::fs::read_to_string(&at).unwrap(), text);
        let mode = std::fs::metadata(&at).unwrap().permissions().mode();
        assert_eq!(mode & 0o7777, 0o444, "{entry}");
    }
    // A repeat writes nothing and removes nothing.
    assert_eq!(
        laid(
            rig.ask(
                serde_json::json!({"ask": "lay_state", "agent": AGENT, "live": live,
                "heads": [head(e3, "three\n")]})
            )
            .await
        ),
        (0, 0)
    );
    // E2 retired: its file goes at the next ask, which carries no head, with
    // a stray name, a staging name and a link; a folder stays.
    let outside = rig.state.join("outside");
    std::fs::write(&outside, "kept\n").unwrap();
    std::fs::write(state.join("notes.txt"), "x").unwrap();
    std::fs::write(state.join(format!(".{e1}.json.laying.00")), "x").unwrap();
    std::os::unix::fs::symlink(&outside, state.join("link.json")).unwrap();
    std::fs::create_dir(state.join("kept")).unwrap();
    assert_eq!(
        laid(
            rig.ask(serde_json::json!({"ask": "lay_state", "agent": AGENT, "live": [e1, e3]}))
                .await
        ),
        (0, 4)
    );
    assert_eq!(
        names(),
        [
            "kept".to_owned(),
            format!("{e1}.json"),
            format!("{e3}.json"),
        ]
    );
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "kept\n");
    // Out of its shape: refused, nothing touched.
    for ask in [
        serde_json::json!({"ask": "lay_state", "agent": AGENT, "live": [e1, e1]}),
        serde_json::json!({"ask": "lay_state", "agent": AGENT, "live": ["se-1"]}),
        serde_json::json!({"ask": "lay_state", "agent": AGENT, "live": [e1],
            "heads": [head(e3, "three\n")]}),
        serde_json::json!({"ask": "lay_state", "agent": AGENT, "live": [e1],
            "heads": [head(e1, "a"), head(e1, "b")]}),
        serde_json::json!({"ask": "lay_state", "agent": AGENT, "live": [e1],
            "heads": [head(e1, &"x".repeat(crate::claude::run::STATE_FILE_BOUND + 1))]}),
    ] {
        let answer = rig.ask(ask.clone()).await;
        assert_eq!(refused(&answer), "malformed", "{ask}");
    }
    assert_eq!(
        names(),
        [
            "kept".to_owned(),
            format!("{e1}.json"),
            format!("{e3}.json"),
        ]
    );
}

/// **A person's write of one file of a draft pair** (Spec 2.16, 6.3; the
/// operator's ruling 3 of 2026-12-12): made where `absent` is expected and
/// no file stands, written over only the digest the page showed, refused
/// `changed` over any other bytes with the file left as it stood, and
/// never through a link or at a path that is not a pair's file. No staging
/// file is left behind.
///
/// Perturbation (measured 2026-12-12): treat every expected digest as
/// holding, and the stale write overwrites the file.
#[tokio::test]
async fn a_write_lands_only_over_the_bytes_shown() {
    let rig = Rig::new("stream", 0, short(), None).await;
    let sha = |text: &str| crate::claude::drafts::hex(&Sha256::digest(text.as_bytes()));
    let write = |path: &str, text: &str, expected: &str| {
        rig.ask(serde_json::json!({
            "ask": "write", "agent": AGENT, "path": path, "text": text, "expected": expected,
        }))
    };
    let folder = rig.drafts.join(AGENT);

    match write("put_turn.py", "def f():\n    pass\n", "absent").await {
        Answer::Written {
            path,
            size,
            sha256,
            previous,
        } => {
            assert_eq!(path, "put_turn.py");
            assert_eq!(size, 18);
            assert_eq!(sha256, sha("def f():\n    pass\n"));
            assert_eq!(previous, None);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        std::fs::read_to_string(folder.join("put_turn.py")).unwrap(),
        "def f():\n    pass\n"
    );

    // Over the digest shown: written, its previous named.
    let first = sha("def f():\n    pass\n");
    match write("put_turn.py", "def f():\n    return 1\n", &first).await {
        Answer::Written { previous, .. } => assert_eq!(previous, Some(first.clone())),
        other => panic!("{other:?}"),
    }
    // Over bytes no longer there, or as absent where a file stands:
    // refused, the file as it stood.
    for expected in [first.as_str(), "absent"] {
        let answer = write("put_turn.py", "stale\n", expected).await;
        assert_eq!(refused(&answer), "changed", "{expected}");
        assert!(
            matches!(&answer, Answer::Refused { message, .. } if message.contains(&sha("def f():\n    return 1\n"))),
            "{answer:?}"
        );
    }
    assert_eq!(
        std::fs::read_to_string(folder.join("put_turn.py")).unwrap(),
        "def f():\n    return 1\n"
    );
    // A digest named where no file stands.
    let answer = write("test_put_turn.py", "x\n", &first).await;
    assert_eq!(refused(&answer), "changed");
    assert!(!folder.join("test_put_turn.py").exists());

    for path in [
        "notes.md",
        "../put_turn.py",
        "state/put_turn.py",
        "missing.json",
        "test_.py",
        "Put_Turn.py",
    ] {
        assert_eq!(
            refused(&write(path, "x\n", "absent").await),
            "not_a_draft",
            "{path}"
        );
    }
    assert_eq!(
        refused(&write("a.py", "x\r\n", "absent").await),
        "malformed"
    );
    assert_eq!(refused(&write("a.py", "x\n", "ABSENT").await), "malformed");
    let large = "x".repeat(crate::claude::drafts::WRITE_BOUND + 1);
    assert_eq!(refused(&write("a.py", &large, "absent").await), "too_large");

    // A link at the name is never followed or replaced.
    let outside = rig.state.join("outside.py");
    std::fs::write(&outside, "kept\n").unwrap();
    std::os::unix::fs::symlink(&outside, folder.join("linked.py")).unwrap();
    assert_eq!(
        refused(&write("linked.py", "x\n", "absent").await),
        "a_link"
    );
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "kept\n");
    assert!(
        std::fs::symlink_metadata(folder.join("linked.py"))
            .unwrap()
            .file_type()
            .is_symlink()
    );

    let left: BTreeSet<String> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(
        left,
        BTreeSet::from(["linked.py".to_owned(), "put_turn.py".to_owned()]),
        "no staging file is left"
    );
}

/// **`hooks_uid` is the operator's account** (Spec 2.17, 8.4; the
/// Planner's answer of 2026-12-23): never root's, the server's or this
/// service's own, refused at the start; unset, the hooks' asks are refused
/// `not_configured`.
#[test]
fn a_configs_hooks_uid_is_never_root_the_servers_or_its_own() {
    // SAFETY: `geteuid` reads this process's effective uid and cannot fail.
    let own = unsafe { libc::geteuid() };
    let base = r#"
socket = "/s"
server_uid = 1
drafts = "/d"
state = "/t"
claude = "/c"
path = "/p"
"#;
    let parsed = |extra: &str| toml::from_str::<ClaudeConfig>(&format!("{base}{extra}")).unwrap();
    assert_eq!(parsed("").hooks_uid, None);
    assert!(
        parsed(&format!("hooks_uid = {}\n", own + 7))
            .checked()
            .is_ok()
    );
    for uid in [0, 1, own] {
        let refused = parsed(&format!("hooks_uid = {uid}\n"))
            .checked()
            .expect_err(&uid.to_string())
            .to_string();
        assert!(
            refused.contains("`hooks_uid` is the operator's account"),
            "{refused}"
        );
    }
}

/// **The walk holds no descriptor for each queued folder** (#508), so a run's
/// files in many folders are all listed at a low descriptor limit. The walk
/// runs in a child of this test binary, whose limit alone is lowered.
/// Perturbation: open each subfolder where `walk` meets it and queue it
/// open, and fewer files than stand are listed.
#[test]
fn every_file_is_listed_under_a_low_descriptor_limit() {
    const CHILD: &str = "WWT_LOW_DESCRIPTORS_CHILD";
    const FOLDERS: usize = 200;
    if std::env::var_os(CHILD).is_none() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "claude_tests::every_file_is_listed_under_a_low_descriptor_limit",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "the child failed:\n{said}");
        assert!(said.contains("1 passed"), "the child ran no test:\n{said}");
        return;
    }
    let dir = crate::test_dir::tempdir().unwrap();
    for n in 0..FOLDERS {
        let sub = dir.path().join(format!("d{n:03}"));
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(sub.join("f"), b"x").unwrap();
    }
    let before = crate::claude::drafts::Listing::new();
    // The control: at the process's own limit every file is listed.
    assert_eq!(
        crate::claude::drafts::written(dir.path(), &before).len(),
        FOLDERS
    );
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `getrlimit` writes one `rlimit` into the buffer it is given.
    assert_eq!(
        unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) },
        0
    );
    limit.rlim_cur = 64;
    // SAFETY: `setrlimit` reads one `rlimit`; this process runs this test alone.
    assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) }, 0);
    let listed = crate::claude::drafts::written(dir.path(), &before).len();
    assert_eq!(
        listed, FOLDERS,
        "under 64 descriptors the walk listed {listed} of {FOLDERS} files"
    );
}
