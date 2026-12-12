//! The laid report's reader against `weaver-laid/1` (Spec 8.3): the
//! format's worked examples read, every cause of its section 3 refuses, and
//! which kept report stands for a tuple's laying.

use crate::laid_report::{Cause, Kept, Outcome, read, standing};

const TUPLE: &str = "dt-0123456789abcdef";

/// A report with each member as given, the rest as the format's first
/// worked example.
fn report(members: &[(&str, &str)]) -> String {
    let mut all = vec![
        ("format", r#""weaver-laid/1""#.to_owned()),
        ("tuple", format!(r#""{TUPLE}""#)),
        ("outcome", r#""laid""#.to_owned()),
        ("exit", "0".to_owned()),
        ("lines", r#"["Made first."]"#.to_owned()),
        ("agent_directory", r#""/mnt/weaver/state""#.to_owned()),
    ];
    for (name, value) in members {
        match all.iter_mut().find(|(n, _)| n == name) {
            Some(member) => member.1 = (*value).to_owned(),
            None => all.push((name, (*value).to_owned())),
        }
    }
    let body: Vec<String> = all
        .iter()
        .filter(|(_, v)| v != "<absent>")
        .map(|(n, v)| format!(r#""{n}":{v}"#))
        .collect();
    format!("{{{}}}\n", body.join(","))
}

fn cause(text: &str) -> Cause {
    read(text.as_bytes()).expect_err(text).cause
}

/// **The format's four worked examples read** as the format says, each of
/// its three outcomes among them, an unknown member kept and ignored, and
/// whitespace before and inside the object free.
#[test]
fn the_formats_worked_examples_read() {
    let laid = read(br#"{"format":"weaver-laid/1","tuple":"dt-0123456789abcdef","outcome":"laid","exit":0,"lines":["Made first."],"agent_directory":"/mnt/weaver/state"}
"#)
    .unwrap();
    assert_eq!(laid.outcome, Outcome::Laid);
    assert_eq!(laid.exit, Some(0));
    assert_eq!(laid.lines, vec!["Made first.".to_owned()]);
    assert_eq!(laid.agent_directory.as_deref(), Some("/mnt/weaver/state"));

    let refused = read(br#"{"format":"weaver-laid/1","tuple":"dt-0123456789abcdef","outcome":"refused","exit":1,"lines":["REFUSED: --context-capacity 2048 is below 4096"],"agent_directory":"/mnt/weaver/state"}"#).unwrap();
    assert_eq!(refused.outcome, Outcome::Refused);
    assert_eq!(refused.exit, Some(1));

    let admitted = read(br#"{"format":"weaver-laid/1","tuple":"dt-0123456789abcdef","outcome":"admitted","exit":1,"lines":["STANDS MADE: first was admitted before this run stopped, and needs no take-down."],"agent_directory":"/mnt/weaver/state"}"#).unwrap();
    assert_eq!(admitted.outcome, Outcome::Admitted);

    let before = read(br#"{"format":"weaver-laid/1","tuple":"dt-0123456789abcdef","outcome":"refused","exit":null,"lines":["The confirmed tuple names no file type, so the agent cannot be laid from it. Make a new setup in Weaver Web."],"agent_directory":null}"#).unwrap();
    assert_eq!(before.exit, None);
    assert_eq!(before.agent_directory, None);

    // An unknown member is kept and ignored; whitespace is free.
    let spaced = report(&[("later", r#"{"any": [1, 2]}"#)]).replace(',', " ,\n ");
    assert_eq!(read(format!("  \n{spaced}").as_bytes()).unwrap(), laid);

    // **A signal-stopped run may name no step left** (the format's section
    // 1, the Planner's note of 2026-12-12): `admitted` with no lines reads,
    // as does a death by SIGKILL, 128 + 9.
    let killed = read(
        report(&[
            ("outcome", r#""admitted""#),
            ("exit", "137"),
            ("lines", "[]"),
        ])
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(
        (killed.outcome, killed.exit),
        (Outcome::Admitted, Some(137))
    );
    assert!(killed.lines.is_empty());
}

/// **Each cause of the format's section 3 refuses the report**, with its
/// number, and the bounds read at their edge.
///
/// Perturbations (measured 2026-12-12): read `exit` as any number, and an
/// exit of -1 reads; drop the null directory's rule, and a run's report
/// naming no folder reads.
#[test]
fn every_cause_of_section_3_refuses_the_report() {
    // 1: not UTF-8, not an object, something after it.
    assert_eq!(cause("\u{feff}{}"), Cause::Encoding);
    assert_eq!(
        read(b"{\"format\":\"weaver-laid/1\"\xff}")
            .unwrap_err()
            .cause,
        Cause::Encoding
    );
    assert_eq!(cause("[]"), Cause::Encoding);
    assert_eq!(cause(&format!("{}\n", report(&[]))), Cause::Encoding);
    assert_eq!(
        cause(&format!("{} x", report(&[]).trim_end())),
        Cause::Encoding
    );
    // 2: past 64 KiB, whatever else.
    let big = format!("{}{}", report(&[]), " ".repeat(65536));
    assert_eq!(cause(&big), Cause::TooLarge);
    // 3: a name twice, at the top or inside.
    let twice = report(&[]).replacen("\"exit\":0", "\"exit\":0,\"exit\":0", 1);
    assert_eq!(cause(&twice), Cause::NameTwice);
    assert_eq!(
        cause(&report(&[("later", r#"{"a":1,"a":2}"#)])),
        Cause::NameTwice
    );
    // 4: format missing, another version, not a string.
    assert_eq!(cause(&report(&[("format", "<absent>")])), Cause::Format);
    assert_eq!(
        cause(&report(&[("format", r#""weaver-laid/2""#)])),
        Cause::Format
    );
    assert_eq!(cause(&report(&[("format", "1")])), Cause::Format);
    // 5: each member missing or of the wrong type.
    for name in ["tuple", "outcome", "exit", "lines", "agent_directory"] {
        assert_eq!(
            cause(&report(&[(name, "<absent>")])),
            Cause::Member,
            "{name} missing"
        );
        assert_eq!(
            cause(&report(&[(name, "true")])),
            Cause::Member,
            "{name} a bool"
        );
    }
    assert_eq!(cause(&report(&[("tuple", "null")])), Cause::Member);
    assert_eq!(cause(&report(&[("outcome", "null")])), Cause::Member);
    assert_eq!(cause(&report(&[("lines", "null")])), Cause::Member);
    assert_eq!(cause(&report(&[("lines", r#"["a", 1]"#)])), Cause::Member);
    assert_eq!(cause(&report(&[("exit", r#""0""#)])), Cause::Member);
    // 6: a tuple of another shape.
    for tuple in [
        "dt-0123456789ABCDEF",
        "dt-0123456789abcde",
        "dt-0123456789abcdef0",
        "xx-0123456789abcdef",
        "",
    ] {
        assert_eq!(
            cause(&report(&[("tuple", &format!("\"{tuple}\""))])),
            Cause::Tuple,
            "{tuple}"
        );
    }
    // 7: the outcome, the exit's form and bound, and their pairing.
    assert_eq!(cause(&report(&[("outcome", r#""stood""#)])), Cause::Outcome);
    for exit in ["-1", "-0", "1.0", "1e0", "256", "18446744073709551616"] {
        assert_eq!(
            cause(&report(&[("outcome", r#""refused""#), ("exit", exit)])),
            Cause::Outcome,
            "{exit}"
        );
    }
    assert!(read(report(&[("outcome", r#""refused""#), ("exit", "255")]).as_bytes()).is_ok());
    assert_eq!(
        cause(&report(&[("exit", "1")])),
        Cause::Outcome,
        "laid, exit 1"
    );
    assert_eq!(
        cause(&report(&[("exit", "null")])),
        Cause::Outcome,
        "laid, exit null"
    );
    assert_eq!(
        cause(&report(&[("outcome", r#""admitted""#)])),
        Cause::Outcome,
        "admitted, exit 0"
    );
    assert_eq!(
        cause(&report(&[
            ("outcome", r#""admitted""#),
            ("exit", "null"),
            ("agent_directory", "null")
        ])),
        Cause::Outcome,
        "admitted, exit null"
    );
    assert!(
        read(report(&[("outcome", r#""refused""#)]).as_bytes()).is_ok(),
        "refused, exit 0"
    );
    // 8: the lines' count, length and bytes, at their edges.
    let line = |n: usize| format!("\"{}\"", "a".repeat(n));
    let lines = |count: usize| format!("[{}]", vec![line(1); count].join(","));
    assert!(read(report(&[("lines", &lines(32))]).as_bytes()).is_ok());
    assert_eq!(cause(&report(&[("lines", &lines(33))])), Cause::Lines);
    assert!(read(report(&[("lines", &format!("[{}]", line(512)))]).as_bytes()).is_ok());
    assert_eq!(
        cause(&report(&[("lines", &format!("[{}]", line(513)))])),
        Cause::Lines
    );
    // A bound counts the value as decoded: 512 escaped quotes are 512 bytes.
    let quotes = format!("[\"{}\"]", "\\\"".repeat(512));
    assert!(read(report(&[("lines", &quotes)]).as_bytes()).is_ok());
    assert_eq!(cause(&report(&[("lines", r#"["a\tb"]"#)])), Cause::Lines);
    assert_eq!(
        cause(&report(&[("lines", r#"["caf\u00e9"]"#)])),
        Cause::Lines
    );
    // 9: the directory's shape, its bound, and null beside an exit.
    assert_eq!(
        cause(&report(&[("agent_directory", r#""mnt/weaver""#)])),
        Cause::Directory
    );
    assert_eq!(
        cause(&report(&[("agent_directory", r#""""#)])),
        Cause::Directory
    );
    let long = |n: usize| format!("\"/{}\"", "a".repeat(n - 1));
    assert!(read(report(&[("agent_directory", &long(1024))]).as_bytes()).is_ok());
    assert_eq!(
        cause(&report(&[("agent_directory", &long(1025))])),
        Cause::Directory
    );
    assert_eq!(
        cause(&report(&[("agent_directory", r#""/mnt/\u0001""#)])),
        Cause::Directory
    );
    // **`null` with an exit that is not** (the format's cause 9; the
    // Planner's note of 2026-12-12): every outcome, `refused` included.
    assert_eq!(
        cause(&report(&[("agent_directory", "null")])),
        Cause::Directory
    );
    assert_eq!(
        cause(&report(&[
            ("outcome", r#""refused""#),
            ("exit", "1"),
            ("agent_directory", "null")
        ])),
        Cause::Directory
    );
    assert!(
        read(
            report(&[
                ("outcome", r#""refused""#),
                ("exit", "null"),
                ("agent_directory", "null")
            ])
            .as_bytes()
        )
        .is_ok()
    );
    // A directory with an exit of null is read: refused before the run, its
    // folder already named.
    assert!(read(report(&[("outcome", r#""refused""#), ("exit", "null")]).as_bytes()).is_ok());
}

/// **What stands for a tuple's laying** (the format's section 3): the latest
/// `laid` or `admitted` report naming it, a later `refused` one shown beside
/// it and never in its place, a later `laid` taking an `admitted` one's
/// place, and a report of another tuple or one refused standing for none.
///
/// Perturbation (measured 2026-12-12): let a `refused` report stand, and
/// the later refusal takes the laying's place.
#[test]
fn the_latest_laid_or_admitted_report_of_the_tuple_stands() {
    let at = chrono::Utc::now();
    let kept = |seq: i32, text: String| Kept {
        seq,
        arrived_at: at,
        read: read(text.as_bytes()),
    };
    let admitted = report(&[("outcome", r#""admitted""#), ("exit", "1")]);
    let refused = report(&[("outcome", r#""refused""#), ("exit", "1")]);
    let other = report(&[("tuple", r#""dt-fedcba9876543210""#)]);

    assert!(standing(&[], TUPLE).is_none());
    assert!(standing(&[kept(1, refused.clone())], TUPLE).is_none());
    assert!(
        standing(&[kept(1, other.clone())], TUPLE).is_none(),
        "another tuple's"
    );
    assert!(
        standing(&[kept(1, "{}".to_owned())], TUPLE).is_none(),
        "an unread one"
    );

    let reports = [kept(1, admitted.clone()), kept(2, refused.clone())];
    assert_eq!(
        standing(&reports, TUPLE).map(|k| k.seq),
        Some(1),
        "refused shown beside"
    );

    let reports = [
        kept(1, admitted),
        kept(2, report(&[])),
        kept(3, refused),
        kept(4, other),
    ];
    let stood = standing(&reports, TUPLE).unwrap();
    assert_eq!(stood.seq, 2, "a later laid takes the admitted one's place");
    assert_eq!(stood.read.as_ref().unwrap().outcome, Outcome::Laid);
}

/// **A `weaver-laid/1` report** of `tuple` with its outcome and exit, the
/// rest as the format's first worked example.
#[cfg(feature = "passkeys")]
pub(crate) fn laid_report_of(tuple: &str, outcome: &str, exit: Option<u8>) -> String {
    let exit = exit.map_or("null".to_owned(), |n| n.to_string());
    format!(
        r#"{{"format":"weaver-laid/1","tuple":"{tuple}","outcome":"{outcome}","exit":{exit},"lines":["Made first."],"agent_directory":"/mnt/weaver/state"}}"#
    )
}

/// **The setup's tuple laid**, as the setup script's report lands it: a
/// `laid` report naming the setup's tuple, kept at the store's next place,
/// so Check the model no longer waits on the laying (Spec 6.2). A setup
/// confirmed at the schema, with no tuple, is laid as of `TUPLE`.
#[cfg(feature = "passkeys")]
pub(crate) async fn laid(s: &crate::store::Store, setup: &str) {
    let tuple = s
        .deployment_tuple(setup)
        .await
        .unwrap()
        .map_or(TUPLE.to_owned(), |c| c.tuple_id);
    sqlx::query(
        "INSERT INTO agent_setup_laid (setup_id, seq, report, arrived_at) \
         SELECT $1, COALESCE(max(seq), 0) + 1, $2, now() FROM agent_setup_laid \
         WHERE setup_id = $1",
    )
    .bind(setup)
    .bind(laid_report_of(&tuple, "laid", Some(0)))
    .execute(&s.pool)
    .await
    .unwrap();
}
