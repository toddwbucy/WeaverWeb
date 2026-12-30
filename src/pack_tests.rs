//! The pack file's tests. Each names the fault that turns it red. Every one here was planted and
//! seen to fail on 2026-12-30.

use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

use crate::pack::*;
use crate::test_dir::tempdir;

/// A run's text that no error may hold.
const SECRET: &str = "SECRET-TEXT";

fn line(n: u64, pad: usize) -> Vec<u8> {
    format!("{{\"n\":{n},\"t\":\"{SECRET}{}\"}}\n", "x".repeat(pad)).into_bytes()
}

fn lines(numbers: std::ops::RangeInclusive<u64>, pad: usize) -> Vec<u8> {
    numbers.flat_map(|n| line(n, pad)).collect()
}

/// Ten lines of a little over a million bytes: pieces of four, four and two lines.
fn long_run() -> Vec<u8> {
    lines(1..=10, 1_000_000)
}

fn head() -> Head {
    Head {
        pack: "tp-0123456789abcdef".into(),
        count: 3,
        agent: "ag-1".into(),
        made_at: "2026-12-30T00:00:00Z".into(),
        made_by: "weaver-web test".into(),
        seal: Seal {
            sha256: "ab".repeat(32),
            name: "save".into(),
            run: Some("run-a".into()),
            turn: Some(4),
        },
        before: None,
        feeds: vec![Feed {
            feed: "tf-1".into(),
            instance: None,
            place: 1,
        }],
        missing: Missing::default(),
    }
}

fn source(feed: &str, run_n: u64, bytes: Vec<u8>) -> Source {
    Source {
        about: About {
            feed: feed.into(),
            run_n,
            trace_run: None,
            first_line: 1,
            last_line: 10,
            ended: "unload".into(),
            started_from: None,
            save_points: vec!["cd".repeat(32)],
        },
        length: bytes.len() as u64,
        bytes: Box::new(io::Cursor::new(bytes)),
    }
}

fn quiet(_: u64) -> io::Result<()> {
    Ok(())
}

/// A pack of the runs, numbered from 1, all of feed `tf-1`.
fn packed(runs: &[&[u8]]) -> (TempDir, PathBuf) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("p.tar");
    let sources = (1..).zip(runs);
    let sources = sources.map(|(n, bytes)| source("tf-1", n, bytes.to_vec()));
    write(&path, head(), sources.collect(), &mut quiet).unwrap();
    (dir, path)
}

fn run_of(path: &Path, run_n: u64) -> PackedRun {
    Pack::open(path)
        .unwrap()
        .run("tf-1", run_n)
        .unwrap()
        .unwrap()
}

fn whole(run: &mut PackedRun) -> Vec<u8> {
    let mut bytes = Vec::new();
    run.read_to_end(&mut bytes).unwrap();
    bytes
}

fn range(run: &mut PackedRun, offset: u64, length: usize) -> Result<Vec<u8>, io::ErrorKind> {
    let mut into = vec![0; length];
    match run.read_exact_at(offset, &mut into) {
        Ok(()) => Ok(into),
        Err(e) => Err(e.kind()),
    }
}

fn names(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).unwrap();
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn output(program: &str, args: &[&str], dir: &Path) -> Vec<u8> {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{program}: {:?}", out.stderr);
    out.stdout
}

/// The machine's own `tar` and `gzip` open a pack, an empty run too.
///
/// Perturbation: give an empty run an entry of no bytes, and `gzip` refuses it.
#[test]
fn the_machines_tar_and_gzip_open_a_pack() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("p.tar");
    let runs = [
        ("tf-1", 1, long_run()),
        ("tf-1", 2, Vec::new()),
        ("tf-2", 1, b"{\"n\":1,}\n{\"n\":2,".to_vec()),
    ];
    let sources = runs.iter().map(|(f, n, b)| source(f, *n, b.clone()));
    let made = write(&path, head(), sources.collect(), &mut quiet).unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(names(dir.path()), ["p.tar"]);
    assert_eq!(Pack::open(&path).unwrap().manifest(), &made);

    let listed = String::from_utf8(output("tar", &["-tf", "p.tar"], dir.path())).unwrap();
    let wanted = [
        "manifest.json",
        "runs/tf-1/run-1.ndjson.gz",
        "runs/tf-1/run-2.ndjson.gz",
        "runs/tf-2/run-1.ndjson.gz",
    ];
    assert_eq!(listed.lines().collect::<Vec<_>>(), wanted);
    output("tar", &["-xf", "p.tar"], dir.path());
    for (name, (_, _, bytes)) in wanted[1..].iter().zip(&runs) {
        assert!(
            output("gzip", &["-dc", name], dir.path()) == *bytes,
            "{name}"
        );
    }
    let json: Value =
        serde_json::from_slice(&fs::read(dir.path().join(wanted[0])).unwrap()).unwrap();
    assert_eq!(json["format"], "weaver-pack/1");
    assert_eq!(json["compressed_with"], "gzip");
    assert_eq!(json["agent"], "ag-1");
    assert_eq!(json["runs"][0]["feed"], "tf-1");
    assert_eq!(
        json["runs"][0]["sha256"],
        format!("{:x}", Sha256::digest(&runs[0].2))
    );
    let file = fs::read(&path).unwrap();
    let wanted = (format!("{:x}", Sha256::digest(&file)), file.len() as u64);
    assert_eq!(digest(&path, &mut quiet).unwrap(), wanted);
}

/// Pieces are cut at whole lines at the bound, a longer line stands alone, an empty run has
/// none, and a last line needs no newline.
///
/// Perturbation: cut at the last newline of all that is held, not of the first `PIECE` bytes,
/// and a piece passes the bound.
#[test]
fn pieces_are_whole_lines_at_the_bound() {
    let big = [line(1, 9), line(2, 2 * PIECE + 100), line(3, 9)].concat();
    let mut open_end = long_run();
    open_end.pop();
    // Lines of 1024 bytes, so that the bound falls just after a newline.
    let one = line(1000, 1024 - line(1000, 0).len()).len();
    assert_eq!(one, 1024);
    let exact = lines(1000..=5096, 1024 - line(1000, 0).len());
    let tail = vec![b'y'; PIECE + 7];
    // Here more than a piece comes to be held, with a line that ends past its bound.
    let past_bound = lines(10..=49, 300_000);
    let runs: [&[u8]; 7] = [
        &long_run(),
        &big,
        b"",
        &open_end,
        &exact,
        &tail,
        &past_bound,
    ];
    let (_dir, path) = packed(&runs);
    let pack = Pack::open(&path).unwrap();
    let shape = |i: usize| -> Vec<(Option<u64>, u64)> {
        let pieces = pack.manifest().runs[i].pieces.iter();
        pieces.map(|p| (p.first_line, p.plain_length)).collect()
    };
    let one = line(1, 1_000_000).len() as u64;
    let ten = line(10, 1_000_000).len() as u64;
    assert_eq!(
        shape(0),
        [(Some(1), 4 * one), (Some(5), 4 * one), (Some(9), one + ten)]
    );
    let long = line(2, 2 * PIECE + 100).len() as u64;
    let short = line(1, 9).len() as u64;
    assert_eq!(
        shape(1),
        [(Some(1), short), (Some(2), long), (Some(3), short)]
    );
    assert_eq!(shape(2), []);
    assert_eq!(shape(3)[2], (Some(9), one + ten - 1));
    assert_eq!(shape(4), [(Some(1000), PIECE as u64), (Some(5096), 1024)]);
    assert_eq!(shape(5), [(None, PIECE as u64 + 7)]);
    let cut = shape(6);
    assert_eq!(cut.len(), 4);
    let fits = |(_, length): &(Option<u64>, u64)| *length <= PIECE as u64;
    assert!(cut.iter().all(fits), "{cut:?}");
    for (i, bytes) in (1..).zip(runs) {
        let mut run = run_of(&path, i);
        assert_eq!(run.len(), bytes.len() as u64);
        assert_eq!(run.is_empty(), bytes.is_empty());
        assert!(whole(&mut run) == bytes, "run {i}");
    }
    assert!(pack.run("tf-1", 9).unwrap().is_none());
    assert!(pack.run("tf-2", 1).unwrap().is_none());
}

/// A range at the start, in the middle, across pieces and past the end, and the whole from
/// [`Read`] around them.
///
/// Perturbation: let `read_exact_at` move the place of `Read`.
#[test]
fn a_range_is_read_from_its_offset_or_not_at_all() {
    let bytes = long_run();
    let (_dir, path) = packed(&[&bytes]);
    let mut run = run_of(&path, 1);
    assert_eq!(run.len(), bytes.len() as u64);
    assert!(run.packed_len() < run.len());
    let mut first = [0; 7];
    run.read_exact(&mut first).unwrap();
    let edge = Pack::open(&path).unwrap().manifest().runs[0].pieces[0].plain_length as usize;
    for (from, length) in [
        (0, 5),
        (5_000_000, 20),
        (edge - 3, 9),
        (edge - 3, 5_000_000),
        (bytes.len() - 4, 4),
        (bytes.len(), 0),
    ] {
        let got = range(&mut run, from as u64, length).unwrap();
        assert!(got == bytes[from..from + length], "{from}+{length}");
    }
    let past = Err(io::ErrorKind::UnexpectedEof);
    assert_eq!(range(&mut run, bytes.len() as u64 - 3, 4), past);
    assert_eq!(range(&mut run, u64::MAX, 1), past);
    assert!([&first[..], &whole(&mut run)].concat() == bytes);
}

/// A line by its number in the first, a middle and the last piece, and one that is not there.
///
/// Perturbation: take the first piece that may hold the line, not the last, or look in no piece after
/// it, and line 6 is not found.
#[test]
fn a_line_is_found_by_its_number() {
    let mut bytes = long_run();
    bytes.pop();
    let (_dir, path) = packed(&[&bytes, b""]);
    let mut run = run_of(&path, 1);
    for n in [1, 4, 6, 9, 10] {
        let mut wanted = line(n, 1_000_000);
        wanted.pop();
        assert!(run.line(n).unwrap() == Some(wanted), "line {n}");
    }
    assert_eq!(run.line(0).unwrap(), None);
    assert_eq!(run.line(11).unwrap(), None);
    assert_eq!(run_of(&path, 2).line(1).unwrap(), None);

    // The second piece begins with a line that carries no number.
    let mut bytes = long_run();
    let at = lines(1..=4, 1_000_000).len();
    bytes[at + 1] = b'?';
    let (_dir, path) = packed(&[&bytes]);
    let mut run = run_of(&path, 1);
    for (n, held) in [(4, true), (5, false), (6, true), (8, true), (9, true)] {
        assert_eq!(run.line(n).unwrap().is_some(), held, "line {n}");
    }
}

/// `compare` finds a changed byte, a shorter and a longer loose file, and a manifest whose
/// SHA-256 is another.
///
/// Perturbation: take out the look at `theirs.len() > n`, and a longer file passes.
#[test]
fn compare_finds_each_difference() {
    let bytes = long_run();
    let (_dir, path) = packed(&[&bytes]);
    let against = |loose: &[u8]| {
        let mut run = run_of(&path, 1);
        compare(&mut run, &mut &loose[..], &mut quiet).map_err(|e| e.to_string())
    };
    assert_eq!(against(&bytes), Ok(()));
    let mut changed = bytes.clone();
    changed[4_500_000] ^= 1;
    let said = |text: &str| Err(text.to_owned());
    assert_eq!(
        against(&changed),
        said("the loose file differs at byte 4500000")
    );
    let end = bytes.len() - 1;
    let shorter = format!("the loose file is shorter: it ends at byte {end}");
    assert_eq!(against(&bytes[..end]), Err(shorter));
    let longer = format!(
        "the loose file is longer: it goes past byte {}",
        bytes.len()
    );
    assert_eq!(against(&[&bytes[..], b"z"].concat()), Err(longer));

    let other = remade(&fs::read(&path).unwrap(), |m| {
        m["runs"][0]["sha256"] = json!("00".repeat(32));
    });
    fs::write(&path, other).unwrap();
    assert_eq!(
        against(&bytes),
        said("the run's SHA-256 is not the manifest's")
    );
}

/// The pack with its manifest changed and its header made again; the runs are as they were.
fn remade(pack: &[u8], change: impl FnOnce(&mut Value)) -> Vec<u8> {
    let size = usize::from_str_radix(std::str::from_utf8(&pack[124..135]).unwrap(), 8).unwrap();
    let mut manifest = serde_json::from_slice(&pack[512..512 + size]).unwrap();
    change(&mut manifest);
    let json = serde_json::to_vec(&manifest).unwrap();
    let mut out = header("manifest.json", json.len() as u64).to_vec();
    out.extend(&json);
    out.resize(out.len().next_multiple_of(512), 0);
    let rest = &pack[512 + size.next_multiple_of(512)..];
    // Without the old padding, and padded anew.
    let blocks = rest.chunks(512).collect::<Vec<_>>();
    let used = blocks
        .iter()
        .rposition(|b| b.iter().any(|x| *x != 0))
        .unwrap()
        + 1;
    out.extend(blocks[..used].concat());
    out.resize((out.len() + 1024).next_multiple_of(10240), 0);
    out
}

/// What opening the bytes as a pack, and reading each of its runs, says.
fn refusal(bytes: &[u8]) -> String {
    let dir = tempdir().unwrap();
    let path = dir.path().join("p.tar");
    fs::write(&path, bytes).unwrap();
    let said = Pack::open(&path).and_then(|pack| {
        for run in &pack.manifest().runs {
            let mut run = pack.run(&run.about.feed, run.about.run_n)?.unwrap();
            io::copy(&mut run, &mut io::sink())?;
        }
        Ok(())
    });
    let said = said.expect_err("a damaged pack was read").to_string();
    assert!(!said.contains(SECRET), "{said}");
    said
}

/// A pack cut short, or with a byte changed in the manifest, a header, a piece or its end, is
/// refused; so is another format or program.
///
/// Perturbation: take out the comparison of a header with the one made again.
#[test]
fn a_damaged_pack_is_an_error() {
    let (_dir, path) = packed(&[&long_run(), b"{\"n\":1,}\n"]);
    let good = fs::read(&path).unwrap();
    let manifest = Pack::open(&path).unwrap().manifest().clone();
    // Where the first run's header stands.
    let size = usize::from_str_radix(std::str::from_utf8(&good[124..135]).unwrap(), 8).unwrap();
    let first = 512 + size.next_multiple_of(512);
    let data = first + 512;
    let second = data + (manifest.runs[0].packed_length as usize).next_multiple_of(512);
    for length in [
        0,
        100,
        135,
        600,
        first + 100,
        data + 100,
        second,
        good.len() - 1,
    ] {
        refusal(&good[..length]);
    }
    let changed = |at: usize, to: u8| {
        let mut bytes = good.clone();
        assert_ne!(bytes[at], to);
        bytes[at] = to;
        refusal(&bytes)
    };
    assert!(changed(512, b'[').contains("unreadable"));
    for at in [5, 101, 124, 140, 150, 400] {
        changed(at, good[at] ^ 1);
        changed(first + at, good[first + at] ^ 1);
        changed(second + at, good[second + at] ^ 1);
    }
    let piece = &manifest.runs[0].pieces[1];
    let at = data + piece.at as usize + piece.length as usize / 2;
    assert!(changed(at, good[at] ^ 1).contains("does not unpack"));
    assert!(changed(good.len() - 1, 1).contains("does not end"));
    assert!(changed(second + 1024, 1).contains("does not end"));

    let format = remade(&good, |m| m["format"] = json!("weaver-pack/2"));
    assert!(refusal(&format).contains("another format"));
    let bare = remade(&good, |m| *m = json!({"format": "other/1"}));
    assert!(refusal(&bare).contains("another format"));
    let program = remade(&good, |m| m["compressed_with"] = json!("zstd"));
    assert!(refusal(&program).contains("another program"));
    let unknown = remade(&good, |m| {
        m["later"] = json!(1);
        m["runs"][0]["later"] = json!(1);
    });
    fs::write(&path, unknown).unwrap();
    assert_eq!(Pack::open(&path).unwrap().manifest(), &manifest);
}

/// A manifest whose numbers are huge or do not agree, or whose names are not safe, is refused,
/// with no panic and no memory of the number's size.
///
/// Perturbation: take out the bound of 1032 on a piece's `plain_length`, and a huge claim opens.
#[test]
fn a_manifest_that_does_not_agree_is_an_error() {
    let (_dir, path) = packed(&[&long_run()]);
    let good = fs::read(&path).unwrap();
    let pieces = Pack::open(&path).unwrap().manifest().runs[0].pieces.clone();
    let plain = pieces[0].plain_length;
    let total = long_run().len() as u64;
    let claim =
        |change: &dyn Fn(&mut Value)| refusal(&remade(&good, |m| change(&mut m["runs"][0])));
    let both = |piece: u64, run: u64| {
        claim(&|r| {
            r["pieces"][0]["plain_length"] = json!(piece);
            r["length"] = json!(run);
        })
    };
    // The sums agree, so only unpacking can tell.
    assert!(both(plain - 1, total - 1).contains("does not unpack"));
    assert!(both(plain + 1, total + 1).contains("does not unpack"));
    assert!(both(1 << 50, total - plain + (1 << 50)).contains("do not agree"));
    assert!(both(u64::MAX, total).contains("do not agree"));
    for (member, value) in [
        ("at", 1),
        ("length", u64::MAX),
        ("length", 0),
        ("plain_length", 0),
    ] {
        let said = claim(&|r| r["pieces"][1][member] = json!(value));
        assert!(said.contains("do not agree"), "{member}");
    }
    for value in [0, 1, u64::MAX] {
        claim(&|r| r["packed_length"] = json!(value));
        claim(&|r| r["length"] = json!(value));
    }
    // Lengths that add past the largest number.
    claim(&|r| {
        for i in 0..3 {
            r["pieces"][i]["length"] = json!(u64::MAX / 2);
            r["pieces"][i]["at"] = json!(u64::MAX / 2 * i as u64);
        }
    });
    // An entry that would pass the end of the file.
    let huge = u64::MAX - 100;
    let said = claim(&|r| {
        r["pieces"] = json!([]);
        r["length"] = json!(0);
        r["packed_length"] = json!(huge);
    });
    assert!(said.contains("header"), "{said}");
    claim(&|r| r["file"] = json!("runs/tf-1/run-2.ndjson.gz"));
    claim(&|r| r["feed"] = json!("../up"));
    assert!(
        refusal(&remade(&good, |m| {
            let again = m["runs"][0].clone();
            m["runs"].as_array_mut().unwrap().push(again);
        }))
        .contains("twice")
    );

    let mut size = good.clone();
    size[124..135].copy_from_slice(b"77777777777");
    assert!(refusal(&size).contains("manifest's size"));
}

/// A name that is not letters, digits and `-`, or a run given twice, is refused and leaves
/// nothing.
///
/// Perturbation: take out `word` from `entry_name`.
#[test]
fn a_name_that_is_not_safe_is_refused() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("p.tar");
    let refused = |head: Head, runs: Vec<Source>| {
        write(&path, head, runs, &mut quiet).expect_err("written");
        assert!(names(dir.path()).is_empty());
    };
    for feed in ["", "../up", "a/b", "a.b", &"f".repeat(90)] {
        refused(head(), vec![source(feed, 1, line(1, 0))]);
    }
    let mut agent = head();
    agent.agent = "a b".into();
    refused(agent, Vec::new());
    for pack in ["tp-1", "0123456789abcdef", "tp-0123456789abcdeg"] {
        let mut number = head();
        number.pack = pack.into();
        refused(number, Vec::new());
    }
    let twice = vec![source("tf-1", 1, line(1, 0)), source("tf-1", 1, line(1, 0))];
    refused(head(), twice);
}

/// A source that gives more or fewer bytes than its length is refused, and nothing is left.
///
/// Perturbation: take out the comparison of `given` with the length at the source's end.
#[test]
fn a_source_of_another_length_is_refused() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("p.tar");
    for (off, how) in [(-1i64, "more"), (1, "fewer")] {
        let mut wrong = source("tf-1", 1, long_run());
        wrong.length = wrong.length.checked_add_signed(off).unwrap();
        let said = write(&path, head(), vec![wrong], &mut quiet)
            .unwrap_err()
            .to_string();
        assert!(said.contains(how) && !said.contains(SECRET), "{said}");
        assert!(names(dir.path()).is_empty());
    }
}

/// A step's error stops the writing at once, from the first step to the last, and leaves
/// neither the part file nor the spool. No step stands for more than a MiB.
///
/// Perturbation: take out the removal of the part file, or of the spool's name.
#[test]
fn a_step_that_fails_stops_the_writing() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("p.tar");
    // Bytes that do not compress, so that a packed piece is more than a MiB.
    let mut state = 1u64;
    let noise: Vec<u8> = std::iter::repeat_with(|| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as u8
    })
    .take(3 << 20)
    .collect();
    let runs = || vec![source("tf-1", 1, noise.clone())];
    let attempt = |fail_at: usize, inside: &mut Vec<Vec<String>>| {
        let (mut calls, mut most) = (0, 0);
        let done = write(&path, head(), runs(), &mut |n| {
            calls += 1;
            most = most.max(n);
            inside.push(names(dir.path()));
            if calls == fail_at {
                return Err(io::Error::other("enough"));
            }
            Ok(())
        });
        assert!(most <= 1 << 20, "a step of {most} bytes");
        (done, calls)
    };
    let mut inside = Vec::new();
    let (done, total) = attempt(0, &mut inside);
    done.unwrap();
    assert!(total > 9);
    // The spool never stands under its name while the work goes on.
    assert!(inside.iter().all(|held| held == &["p.tar"]));
    fs::remove_file(&path).unwrap();
    for fail_at in 1..=total {
        let (done, calls) = attempt(fail_at, &mut Vec::new());
        assert_eq!(done.unwrap_err().to_string(), "enough");
        assert_eq!(calls, fail_at);
        assert!(names(dir.path()).is_empty(), "after step {fail_at}");
    }
    // `compare` and `digest` stop as well.
    write(&path, head(), runs(), &mut quiet).unwrap();
    let mut stop = |_| Err(io::Error::other("enough"));
    let mut run = run_of(&path, 1);
    let said = compare(&mut run, &mut &noise[..], &mut stop).unwrap_err();
    assert_eq!(said.to_string(), "enough");
    assert_eq!(digest(&path, &mut stop).unwrap_err().to_string(), "enough");
}

/// A part file that stands is refused and not touched. A spool that a dead writer left is
/// replaced.
///
/// Perturbation: open the part file with `create` and `truncate` in place of `create_new`.
#[test]
fn a_standing_part_file_is_not_touched() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("p.tar");
    fs::write(&path, b"mine").unwrap();
    let runs = || vec![source("tf-1", 1, line(1, 0))];
    let refused = write(&path, head(), runs(), &mut quiet).unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&path).unwrap(), b"mine");
    assert_eq!(names(dir.path()), ["p.tar"]);
    fs::remove_file(&path).unwrap();
    fs::write(dir.path().join("p.tar.runs"), b"left").unwrap();
    write(&path, head(), runs(), &mut quiet).unwrap();
    assert_eq!(names(dir.path()), ["p.tar"]);
}

/// The header of a size past 8 GiB is in the base-256 form, which GNU tar reads.
///
/// Perturbation: write every size in octal.
#[test]
fn a_large_size_is_written_in_base_256() {
    let octal = header("big", (1 << 33) - 1);
    assert_eq!(&octal[124..136], b"77777777777\0");
    let size: u64 = 9 << 30;
    let large = header("big", size);
    assert_eq!(large[124..128], [0x80, 0, 0, 0]);
    assert_eq!(large[128..136], size.to_be_bytes());
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("h.tar"), large).unwrap();
    // The listing names the size; that the bytes are not there is no matter here.
    let listed = Command::new("tar")
        .args(["-tvf", "h.tar"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let listed = String::from_utf8(listed.stdout).unwrap();
    assert!(listed.contains(&size.to_string()), "{listed}");
}
