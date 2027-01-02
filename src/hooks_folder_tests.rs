//! conforms: web-a-hooks-turns-provenance-is-the-servers-own-listing
//!
//! **An agent's folder for the hooks, on `weaver-claude`'s side** (Spec 2.17,
//! 8.4): the listing a hooks turn's provenance is taken from, a reference
//! file laid read only, and the operator's account's entries in the
//! folder's access lists set at `hooks_open` and taken at `hooks_close`. The
//! account is any uid but the test's own: an owner names any uid in an
//! access list, and no test needs that account to exist.

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use crate::claude::asks::ListedKind;
use crate::claude::hooks_folder::{
    self, LIST_FILES, access_list, default_list, reference_name, tag,
};
use crate::link::dir_at::Dir;

fn dir(path: &Path) -> Dir {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(path)
        .expect("the folder opens");
    Dir::of(&file).expect("held")
}

/// The operator's account in these tests: a uid that is not the test's.
fn operator() -> u32 {
    // SAFETY: `getuid` reads the process's uid and cannot fail.
    (unsafe { libc::getuid() }) + 12_345
}

pub(crate) fn own() -> u32 {
    // SAFETY: as above.
    unsafe { libc::getuid() }
}

fn sha(bytes: &[u8]) -> String {
    use sha2::Digest;
    crate::claude::drafts::hex(&sha2::Sha256::digest(bytes))
}

/// The operator's entry on a list, its permission, where it names one.
fn named(list: &[(u16, u32, u16)], uid: u32) -> Option<u16> {
    list.iter()
        .find(|(t, id, _)| *t == tag::USER && *id == uid)
        .map(|(_, _, perm)| *perm)
}

#[test]
fn a_listing_names_every_file_its_owner_size_and_digest_and_a_link_unfollowed() {
    let top = crate::test_dir::tempdir().expect("a folder");
    let root = top.path();
    std::fs::write(root.join("loop.py"), b"print(1)\n").unwrap();
    std::fs::create_dir(root.join(".claude")).unwrap();
    std::fs::write(root.join(".claude/settings.json"), b"{}").unwrap();
    std::fs::write(root.join("secret"), b"x").unwrap();
    std::fs::set_permissions(root.join("secret"), std::fs::Permissions::from_mode(0o000)).unwrap();
    symlink("/etc/hostname", root.join("away")).unwrap();

    let listed = hooks_folder::list(&dir(root)).expect("listed");
    assert!(!listed.cut);
    let paths: Vec<&str> = listed.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        [".claude/settings.json", "away", "loop.py", "secret"]
    );
    let by = |p: &str| listed.files.iter().find(|f| f.path == p).unwrap();
    assert_eq!(by("loop.py").kind, ListedKind::File);
    assert_eq!(by("loop.py").size, 9);
    assert_eq!(by("loop.py").owner, Some(own()));
    assert_eq!(
        by("loop.py").sha256.as_deref(),
        Some(sha(b"print(1)\n").as_str())
    );
    assert_eq!(
        by(".claude/settings.json").sha256.as_deref(),
        Some(sha(b"{}").as_str())
    );
    // **A link is named and never followed**: no digest of what it names.
    assert_eq!(by("away").kind, ListedKind::Link);
    assert_eq!(by("away").sha256, None);
    // **A file the service cannot read is named, never left out.**
    assert_eq!(by("secret").kind, ListedKind::Unreadable);
    assert_eq!(by("secret").sha256, None);
}

#[test]
fn a_listing_past_its_file_bound_is_cut_and_says_so() {
    let top = crate::test_dir::tempdir().expect("a folder");
    for n in 0..=LIST_FILES {
        std::fs::write(top.path().join(format!("f{n:05}")), b"").unwrap();
    }
    let listed = hooks_folder::list(&dir(top.path())).expect("listed");
    assert!(listed.cut, "a listing past its bound says it was cut");
    assert_eq!(listed.files.len(), LIST_FILES);
}

/// **Every entry met counts against the bound** (CodeRabbit on #507): a
/// folder of empty folders, split across two folders each under the bound
/// and past it together, which list no file, is cut too, so the second
/// read depends on what the first left of the allowance.
#[test]
fn a_listing_of_empty_folders_past_its_bound_is_cut() {
    let top = crate::test_dir::tempdir().expect("a folder");
    for part in ["a", "b"] {
        let sub = top.path().join(part);
        std::fs::create_dir(&sub).unwrap();
        for n in 0..=LIST_FILES / 2 {
            std::fs::create_dir(sub.join(format!("d{n:05}"))).unwrap();
        }
    }
    let listed = hooks_folder::list(&dir(top.path())).expect("listed");
    assert!(listed.cut, "a listing past its bound says it was cut");
    assert!(listed.files.is_empty(), "{:?}", listed.files.len());
}

#[test]
fn a_reference_file_is_laid_read_only_and_its_name_is_of_its_shape() {
    let top = crate::test_dir::tempdir().expect("a folder");
    let wrote = hooks_folder::lay_reference(&dir(top.path()), "facts.md", b"# facts\n").unwrap();
    assert!(wrote);
    let path = top.path().join("reference/facts.md");
    assert_eq!(std::fs::read(&path).unwrap(), b"# facts\n");
    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777;
    assert_eq!(mode, 0o444);
    // The same text again is kept, not written.
    let again = hooks_folder::lay_reference(&dir(top.path()), "facts.md", b"# facts\n").unwrap();
    assert!(!again);

    for good in ["facts.md", "turn-tf-0123456789abcdef-1-2.ndjson"] {
        assert!(reference_name(good), "{good}");
    }
    for bad in [
        "",
        ".hidden",
        "Facts.md",
        "a/b",
        "..",
        ".facts.md.laying.0011",
        "facts.md.laying.0011",
        &"a".repeat(129),
    ] {
        assert!(!reference_name(bad), "{bad}");
    }
}

#[test]
fn hooks_open_gives_the_account_its_entries_and_hooks_close_takes_them() {
    let top = crate::test_dir::tempdir().expect("a folder");
    let root = top.path();
    std::fs::create_dir(root.join("sub")).unwrap();
    std::fs::write(root.join("loop.py"), b"x").unwrap();
    std::fs::set_permissions(root.join("loop.py"), std::fs::Permissions::from_mode(0o640)).unwrap();
    std::fs::create_dir(root.join("reference")).unwrap();
    std::fs::write(root.join("reference/facts.md"), b"f").unwrap();
    std::fs::set_permissions(
        root.join("reference/facts.md"),
        std::fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    let uid = operator();

    let set = hooks_folder::open_to(&dir(root), uid).expect("opened");
    assert_eq!(set, 5, "the folder, sub, loop.py, reference and its file");
    // **The folder and what is in it: read and write to the account**, and
    // a default list on each folder giving what is made in it to the
    // account and the group.
    assert_eq!(named(&access_list(root), uid), Some(7));
    assert_eq!(named(&default_list(root), uid), Some(7));
    assert_eq!(named(&access_list(&root.join("sub")), uid), Some(7));
    assert_eq!(named(&default_list(&root.join("sub")), uid), Some(7));
    assert_eq!(named(&access_list(&root.join("loop.py")), uid), Some(6));
    // **`reference/`: read and search alone, and no default list**, so the
    // account reads what the server lays and replaces none of it.
    assert_eq!(named(&access_list(&root.join("reference")), uid), Some(5));
    assert!(default_list(&root.join("reference")).is_empty());
    assert_eq!(
        named(&access_list(&root.join("reference/facts.md")), uid),
        Some(4)
    );
    // A file the folder's default list made is the account's to write.
    std::fs::write(root.join("new.py"), b"y").unwrap();
    assert!(named(&access_list(&root.join("new.py")), uid).is_some());

    let closed = hooks_folder::close_to(&dir(root), uid).expect("closed");
    assert!(closed >= 5);
    for path in [
        root.to_path_buf(),
        root.join("sub"),
        root.join("loop.py"),
        root.join("reference"),
        root.join("reference/facts.md"),
        root.join("new.py"),
    ] {
        assert_eq!(named(&access_list(&path), uid), None, "{}", path.display());
        assert!(
            access_list(&path).iter().all(|(t, _, _)| *t != tag::MASK),
            "a list that names no one again keeps no mask: {}",
            path.display()
        );
    }
    assert!(default_list(root).is_empty());
    assert!(default_list(&root.join("sub")).is_empty());
    // **The mode is what it was**: the group's bits are the group's again,
    // never the mask's.
    let mode = std::fs::metadata(root.join("loop.py"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o640);
}

/// **What an entry is let do**: its permission under the list's mask,
/// where the list keeps one and the entry is of the group class.
fn effective(list: &[(u16, u32, u16)], t: u16, uid: u32) -> Option<u16> {
    let mask = list.iter().find(|(m, _, _)| *m == tag::MASK).map(|e| e.2);
    list.iter()
        .find(|(e, id, _)| *e == t && (t != tag::USER || *id == uid))
        .map(|(e, _, perm)| match mask {
            Some(mask) if *e != tag::USER_OBJ && *e != tag::OTHER => perm & mask,
            _ => *perm,
        })
}

/// **Opening and closing keep every other entry's effective rights**
/// (CodeRabbit on #507): another named user holding `rwx` under a mask of
/// `r--` reads alone, and neither the mask `hooks_open` sets for the
/// operator's account nor the one `hooks_close` leaves gives it more.
#[test]
fn opening_and_closing_never_widen_another_named_users_rights() {
    let top = crate::test_dir::tempdir().expect("a folder");
    let root = top.path();
    std::fs::write(root.join("loop.py"), b"x").unwrap();
    let uid = operator();
    let other = operator() + 1;
    let narrowed = [
        (tag::USER_OBJ, 0, 7),
        (tag::USER, other, 7),
        (tag::GROUP_OBJ, 0, 5),
        (tag::MASK, 0, 4),
        (tag::OTHER, 0, 0),
    ];
    for path in [root.to_path_buf(), root.join("loop.py")] {
        hooks_folder::set_access_list(&path, &narrowed);
    }
    let rights = |path: &Path| {
        let list = access_list(path);
        (
            effective(&list, tag::USER, other),
            effective(&list, tag::GROUP_OBJ, 0),
        )
    };
    assert_eq!(rights(root), (Some(4), Some(4)), "read alone, as set");
    hooks_folder::open_to(&dir(root), uid).expect("opened");
    for path in [root.to_path_buf(), root.join("loop.py")] {
        assert_eq!(rights(&path), (Some(4), Some(4)), "{}", path.display());
    }
    assert_eq!(effective(&access_list(root), tag::USER, uid), Some(7));
    assert_eq!(
        effective(&access_list(&root.join("loop.py")), tag::USER, uid),
        Some(6)
    );
    hooks_folder::close_to(&dir(root), uid).expect("closed");
    for path in [root.to_path_buf(), root.join("loop.py")] {
        assert_eq!(rights(&path), (Some(4), Some(4)), "{}", path.display());
        assert_eq!(named(&access_list(&path), uid), None, "{}", path.display());
    }
}

#[test]
fn a_laying_in_an_open_folder_leaves_reference_read_only_to_the_account() {
    let top = crate::test_dir::tempdir().expect("a folder");
    let root = top.path();
    let uid = operator();
    hooks_folder::open_to(&dir(root), uid).expect("opened");
    // `reference/` is made after the opening, so it takes the folder's
    // default list: read and write to the account, until it is settled.
    hooks_folder::lay_reference(&dir(root), "facts.md", b"f").unwrap();
    assert_eq!(named(&access_list(&root.join("reference")), uid), Some(7));
    hooks_folder::settle(&dir(root), uid).expect("settled");
    assert_eq!(named(&access_list(&root.join("reference")), uid), Some(5));
    assert!(default_list(&root.join("reference")).is_empty());
    assert_eq!(
        named(&access_list(&root.join("reference/facts.md")), uid),
        Some(4)
    );
    // **A folder never opened is left as it is.**
    let shut = crate::test_dir::tempdir().expect("a folder");
    hooks_folder::lay_reference(&dir(shut.path()), "facts.md", b"f").unwrap();
    hooks_folder::settle(&dir(shut.path()), uid).expect("settled");
    assert_eq!(
        named(&access_list(&shut.path().join("reference")), uid),
        None
    );
}

/// **A folder whose entries cannot be statted fails the planted check**
/// (CodeRabbit on #507): a folder the service may list and not search is
/// refused `unreadable`, never passed as holding no planted file.
#[test]
fn a_folder_listed_and_not_searched_fails_the_planted_check() {
    if own() == 0 {
        return;
    }
    let top = crate::test_dir::tempdir().expect("a folder");
    let root = top.path();
    std::fs::create_dir(root.join("sub")).unwrap();
    std::fs::create_dir(root.join("sub/inner")).unwrap();
    std::fs::set_permissions(root.join("sub"), std::fs::Permissions::from_mode(0o600)).unwrap();
    let checked = crate::claude::drafts::planted_within(&dir(root), &["CLAUDE.md"], false);
    std::fs::set_permissions(root.join("sub"), std::fs::Permissions::from_mode(0o700)).unwrap();
    let refused = checked.expect_err("a folder not read whole is refused");
    assert_eq!(refused.word, "unreadable", "{refused:?}");
    assert!(refused.message.contains("sub/inner"), "{refused:?}");
}

/// **A read that fails still counts its bytes** (CodeRabbit on #507): a
/// file past the allowance is read until it passes it, and those bytes are
/// answered with no digest, so the listing deducts them.
#[test]
fn a_digest_that_fails_answers_the_bytes_it_read() {
    use std::os::fd::OwnedFd;
    let top = crate::test_dir::tempdir().expect("a folder");
    let path = top.path().join("big");
    std::fs::write(&path, vec![7u8; 1 << 20]).unwrap();
    let fd = OwnedFd::from(std::fs::File::open(&path).unwrap());
    let (digest, read) = hooks_folder::digest_within(fd, 256 << 10);
    assert!(digest.is_none());
    assert!(read > 256 << 10, "{read}");
    let fd = OwnedFd::from(std::fs::File::open(&path).unwrap());
    let (digest, read) = hooks_folder::digest_within(fd, 2 << 20);
    assert_eq!(digest.map(|d| d.size), Some(1 << 20));
    assert_eq!(read, 1 << 20);
}
