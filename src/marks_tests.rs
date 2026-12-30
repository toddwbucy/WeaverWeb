//! conforms: web-the-marks-file-has-one-writer-and-only-grows
//!
//! **The marks files** (Spec 7.14), in a folder of the test's own.

use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use crate::marks::{MOST_LINE, Marks, kept};
use crate::store::AgentId;
use crate::test_dir::tempdir;

fn agent(last: char) -> AgentId {
    format!("ag-000000000000000{last}").parse().unwrap()
}

/// **A line is kept letter for letter, after the ones before it, in the file
/// of its agent alone**, in a folder that only the server's account enters.
/// An agent with no mark has an empty file. What is not one line is refused
/// and leaves the file as it was.
///
/// Perturbations (measured 2026-12-30): write from the file's start, and the second line takes the
/// first's place; take a text with a newline in it, and two lines stand.
#[tokio::test]
async fn a_line_is_kept_as_it_came_after_those_before_it() {
    let dir = tempdir().unwrap();
    let marks = Marks::at(dir.path().join("marks"));
    let (one, other) = (agent('1'), agent('2'));
    let path = marks.read(&one).await.unwrap().path().to_owned();
    let text = || std::fs::read_to_string(&path).unwrap();
    assert_eq!(text(), "");
    let lines = [
        r#"{"mark":"correct",  "by":"a \u00e9"}"#,
        r#"{"mark":"incorrect"}"#,
    ];
    for line in lines {
        marks.add(&one, line).await.unwrap();
    }
    let kept = format!("{}\n{}\n", lines[0], lines[1]);
    assert_eq!(text(), kept);
    for bad in ["", "{}\n{}", "{}\n", &"x".repeat(MOST_LINE + 1)] {
        assert!(marks.add(&one, bad).await.is_err(), "{}", bad.len());
    }
    assert_eq!(text(), kept);
    let another = marks.read(&other).await.unwrap();
    assert_eq!(std::fs::read(another.path()).unwrap(), b"");
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(path.parent().unwrap()), mode(&path)), (0o700, 0o600));
}

/// **A part line that a dead server left is removed before a line is added
/// and before the program reads**, and every whole line stays, however long
/// the part is. A file that is one part line alone becomes empty.
///
/// Perturbation (measured 2026-12-30): leave the part line, and the next line is joined to it.
#[tokio::test]
async fn a_line_cut_by_a_dead_server_is_removed() {
    let dir = tempdir().unwrap();
    // Each server that starts is one `Marks`.
    let server = || Marks::at(dir.path().to_owned());
    let path = server().path(&agent('1'));
    let one = agent('1');
    let long = "y".repeat(20_000);
    for (left, whole) in [
        (format!("{{\"a\":1}}\n{{\"b\":\"{long}"), "{\"a\":1}\n"),
        ("{\"a\":1}\n{".to_owned(), "{\"a\":1}\n"),
        (long.clone(), ""),
        ("{\"a\":1}\n".to_owned(), "{\"a\":1}\n"),
    ] {
        std::fs::write(&path, &left).unwrap();
        drop(server().read(&one).await.unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), whole);
        std::fs::write(&path, &left).unwrap();
        server().add(&one, "{\"c\":3}").await.unwrap();
        let after = std::fs::read_to_string(&path).unwrap();
        assert_eq!(after, format!("{whole}{{\"c\":3}}\n"));
    }
}

/// **No line is added while the program reads the file**, and lines asked at
/// once all stand, each whole. Two read one file at once, and another
/// agent's file is not held.
///
/// Perturbations (measured 2026-12-30): let the reading go at once, and the line is added under
/// it; let one read at a time, and the second reading never comes.
#[tokio::test]
async fn no_line_is_added_while_the_file_is_read() {
    let dir = tempdir().unwrap();
    let marks = Marks::at(dir.path().join("marks"));
    let one = agent('1');
    let reading = marks.read(&one).await.unwrap();
    let path = reading.path().to_owned();
    let bound = Duration::from_secs(10);
    let second = tokio::time::timeout(bound, marks.read(&one)).await;
    drop(second.expect("two read at once").unwrap());
    let adding: Vec<_> = (0..20)
        .map(|n| {
            let (marks, one) = (marks.clone(), one.clone());
            tokio::spawn(async move { marks.add(&one, &format!("{{\"n\":{n}}}")).await })
        })
        .collect();
    marks.add(&agent('2'), "{}").await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(std::fs::read(&path).unwrap(), b"");
    drop(reading);
    for added in adding {
        added.await.unwrap().unwrap();
    }
    let text = std::fs::read_to_string(&path).unwrap();
    let mut lines: Vec<_> = text.lines().collect();
    lines.sort_unstable();
    let mut want: Vec<_> = (0..20).map(|n| format!("{{\"n\":{n}}}")).collect();
    want.sort_unstable();
    assert_eq!(lines, want);
}

/// **A line that did not reach the disk leaves nothing of itself**, and its
/// failure is the answer. One that did stays.
///
/// Perturbation (measured 2026-12-30): leave what reached the file, and the part line stands.
#[test]
fn a_line_that_failed_on_its_way_is_cut_off_again() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("marks");
    std::fs::write(&path, "{\"a\":1}\n{\"b\"").unwrap();
    let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    let full = std::io::Error::from(std::io::ErrorKind::StorageFull);
    let failed = kept(&file, 8, Err(full)).unwrap_err();
    assert_eq!(failed.kind(), std::io::ErrorKind::StorageFull);
    assert_eq!(std::fs::read(&path).unwrap(), b"{\"a\":1}\n");
    kept(&file, 0, Ok(())).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"{\"a\":1}\n");
}

/// **The file is looked at before each reading**: one that is gone since the
/// last is made anew, and a part line is removed though this server has read
/// the file before. **A link in its place is refused**, to read and to add,
/// and what it names is not written.
///
/// Perturbations (measured 2026-12-30): take a file that was read once as whole, and the missing
/// one is handed over; follow links, and the line stands in the other file.
#[tokio::test]
async fn the_file_is_looked_at_before_each_use_and_a_link_is_refused() {
    let dir = tempdir().unwrap();
    let marks = Marks::at(dir.path().join("marks"));
    let one = agent('1');
    marks.add(&one, "{}").await.unwrap();
    let path = marks.path(&one);
    std::fs::remove_file(&path).unwrap();
    drop(marks.read(&one).await.unwrap());
    assert_eq!(std::fs::read(&path).unwrap(), b"");
    std::fs::write(&path, "{}\n{").unwrap();
    drop(marks.read(&one).await.unwrap());
    assert_eq!(std::fs::read(&path).unwrap(), b"{}\n");

    std::fs::remove_file(&path).unwrap();
    let target = dir.path().join("other");
    std::fs::write(&target, "").unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();
    assert!(marks.read(&one).await.is_err());
    assert!(marks.add(&one, "{}").await.is_err());
    assert_eq!(std::fs::read(&target).unwrap(), b"");
}
