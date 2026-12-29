//! conforms: web-the-browsers-certificate-is-for-one-name
//!
//! **The script that makes the browser's certificate** (Spec 2.13),
//! `install/browser-certificate.sh`, run as an operator runs it, on folders
//! of the test's own: what it signs is taken by the listener's own start
//! check and verifies under its authority for the one name alone, a renewal
//! is seen by no device, and what it cannot finish leaves the pair in use as
//! it was.

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, ServerName, UnixTime};
use time::OffsetDateTime;

use crate::listen::browser_tls;
use crate::listen_tests::with;

const NAME: &str = "web.example.internal";

/// A folder for the authority, not made yet, and the pair's two places.
struct Host {
    _dir: tempfile::TempDir,
    authority: PathBuf,
    certificate: PathBuf,
    key: PathBuf,
}

impl Host {
    fn new() -> Self {
        let dir = crate::test_dir::tempdir().unwrap();
        let tls = dir.path().join("tls");
        std::fs::create_dir(&tls).unwrap();
        Self {
            authority: dir.path().join("authority"),
            certificate: tls.join("cert.pem"),
            key: tls.join("key.pem"),
            _dir: dir,
        }
    }

    fn run(&self, verb: &str, args: &[&str]) -> Output {
        self.command(verb, args).output().unwrap()
    }

    fn command(&self, verb: &str, args: &[&str]) -> Command {
        let mut command = Command::new(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("install/browser-certificate.sh"),
        );
        command.arg(verb).arg("--authority").arg(&self.authority);
        if matches!(verb, "sign" | "back") {
            command.arg("--certificate").arg(&self.certificate);
            command.arg("--key").arg(&self.key);
        }
        command.args(args);
        command
    }

    /// This host with its two places named otherwise.
    fn at(&self, certificate: &Path, key: &Path) -> Paths<'_> {
        Paths {
            host: self,
            certificate: certificate.to_path_buf(),
            key: key.to_path_buf(),
        }
    }

    /// Run to success, and what it said.
    fn done(&self, verb: &str, args: &[&str]) -> String {
        let out = self.run(verb, args);
        assert!(out.status.success(), "{verb}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    /// Refused with `why`, the pair and the authority as they were.
    fn refused(&self, verb: &str, args: &[&str], why: &str) {
        let before = self.held();
        let out = self.run(verb, args);
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(1), "{verb}: {out:?}");
        assert!(said.contains(why), "{verb}: {said}");
        assert!(before == self.held(), "{verb} changed a file: {said}");
    }

    /// Every file under the two folders with its bytes, the lock's apart.
    fn held(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut found = Vec::new();
        let mut folders = vec![
            self.authority.clone(),
            self.certificate.parent().unwrap().to_path_buf(),
        ];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).into_iter().flatten() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path != self.authority.join("lock") {
                    let bytes = std::fs::read(&path).unwrap_or_default();
                    found.push((path, bytes));
                }
            }
        }
        found.sort();
        found
    }

    /// An authority, and a first pair signed by it.
    fn signed() -> Self {
        let host = Self::new();
        host.done("make", &["--name", NAME]);
        host.done("sign", &["--group", &group()]);
        host
    }

    fn pair(&self) -> (Vec<u8>, Vec<u8>) {
        (
            std::fs::read(&self.certificate).unwrap(),
            std::fs::read(&self.key).unwrap(),
        )
    }

    /// The listener's own start check on the pair, under `https://<name>`.
    fn starts(&self, name: &str) -> Result<Vec<String>, String> {
        let config = with(
            Some(&format!("https://{name}")),
            Some((self.certificate.clone(), self.key.clone())),
        );
        browser_tls(&config, OffsetDateTime::now_utc())
            .map(|tls| tls.unwrap().1)
            .map_err(|e| e.to_string())
    }
}

/// A host's authority with other places named for the pair.
struct Paths<'a> {
    host: &'a Host,
    certificate: PathBuf,
    key: PathBuf,
}

impl Paths<'_> {
    /// Both verbs that write refuse these places with `why`, and every file
    /// of the host is as it was.
    fn refused(&self, why: &str) {
        for verb in ["sign", "back"] {
            let before = self.host.held();
            let out = Command::new(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("install/browser-certificate.sh"),
            )
            .arg(verb)
            .arg("--authority")
            .arg(&self.host.authority)
            .arg("--certificate")
            .arg(&self.certificate)
            .arg("--key")
            .arg(&self.key)
            .output()
            .unwrap();
            let said = String::from_utf8_lossy(&out.stderr).into_owned();
            assert_eq!(out.status.code(), Some(1), "{verb}: {out:?}");
            assert!(said.contains(why), "{verb}: {said}");
            assert!(before == self.host.held(), "{verb} changed a file: {said}");
        }
    }
}

/// The test's own group, by number: the one it can give a file to.
fn group() -> String {
    let dir = crate::test_dir::tempdir().unwrap();
    std::fs::metadata(dir.path()).unwrap().gid().to_string()
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

/// Whether a device that trusts `authority` takes `certificate` for `name`:
/// the chain, its limits, its use, its dates and its name.
fn trusts(authority: &[u8], certificate: &[u8], name: &str) -> bool {
    let root = CertificateDer::from_pem_slice(authority).unwrap();
    let anchor = webpki::anchor_from_trusted_cert(&root).unwrap();
    let leaf = CertificateDer::from_pem_slice(certificate).unwrap();
    let leaf = webpki::EndEntityCert::try_from(&leaf).unwrap();
    let provider = rustls::crypto::ring::default_provider();
    leaf.verify_for_usage(
        provider.signature_verification_algorithms.all,
        &[anchor],
        &[],
        UnixTime::now(),
        webpki::KeyUsage::server_auth(),
        None,
        None,
    )
    .is_ok()
        && leaf
            .verify_is_valid_for_subject_name(&ServerName::try_from(name).unwrap())
            .is_ok()
}

fn openssl(args: &[&str]) {
    let out = Command::new("openssl").args(args).output().unwrap();
    assert!(out.status.success(), "openssl {args:?}: {out:?}");
}

/// **What it signs is taken by the server and by a device that trusts the
/// authority**, for the one name; the authority's folder and key are its
/// owner's alone, and the pair's key is read by the group and by no other.
///
/// Perturbation (measured 2026-12-29): sign without `subjectAltName`, and
/// the script's own check refuses the certificate.
#[test]
fn the_signed_pair_serves_the_one_name() {
    let host = Host::signed();
    assert_eq!(host.starts(NAME), Ok(vec![]));
    let error = host.starts("other.example.internal").unwrap_err();
    assert!(error.contains("not valid for the origin's host"), "{error}");
    let authority = std::fs::read(host.authority.join("authority.pem")).unwrap();
    assert!(trusts(&authority, &host.pair().0, NAME));
    assert_eq!(mode(&host.authority), 0o700);
    assert_eq!(mode(&host.authority.join("authority.key")), 0o600);
    assert_eq!(mode(&host.certificate), 0o644);
    assert_eq!(mode(&host.key), 0o640);
    let shown = host.done("show", &[]);
    assert!(shown.contains(NAME), "{shown}");
    assert!(shown.contains("-----BEGIN CERTIFICATE-----"), "{shown}");
    assert!(!shown.contains("PRIVATE"), "{shown}");
}

/// **The authority vouches for its one name and what is under it, and for no
/// other name or address**, whoever holds its key: a certificate signed with
/// that key for another host, or for an address, is refused by a device that
/// trusts the authority. One made the same way for the name is taken, so
/// the refusals are the limit's.
///
/// Nor does it vouch for a person's mail or a program: openssl refuses a
/// certificate for either under it.
///
/// Perturbations (each measured 2026-12-29): make the authority without
/// `nameConstraints`, the name given to `sign` by hand, and the other name is
/// taken; without its excluded addresses, and the address is; without its
/// `extendedKeyUsage`, and the mail's certificate is.
#[test]
fn the_authority_vouches_for_no_other_name() {
    let host = Host::signed();
    let authority = std::fs::read(host.authority.join("authority.pem")).unwrap();
    let dir = crate::test_dir::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
    let signed_as = |san: &str, usage: &str| {
        std::fs::write(
            dir.path().join("cnf"),
            format!(
                "[req]\ndistinguished_name=dn\nprompt=no\n[dn]\nCN=x\n[ext]\n\
                 basicConstraints=critical,CA:FALSE\nextendedKeyUsage={usage}\n\
                 subjectAltName={san}\n"
            ),
        )
        .unwrap();
        #[rustfmt::skip]
        openssl(&["req", "-new", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1",
            "-nodes", "-config", &at("cnf"), "-keyout", &at("key"), "-out", &at("csr")]);
        #[rustfmt::skip]
        openssl(&["x509", "-req", "-in", &at("csr"), "-days", "2", "-set_serial", "7",
            "-CA", host.authority.join("authority.pem").to_str().unwrap(),
            "-CAkey", host.authority.join("authority.key").to_str().unwrap(),
            "-extfile", &at("cnf"), "-extensions", "ext", "-out", &at("pem")]);
        std::fs::read(dir.path().join("pem")).unwrap()
    };
    let signed_for = |san: &str| signed_as(san, "serverAuth");
    let own = signed_for(&format!("DNS:{NAME}"));
    assert!(trusts(&authority, &own, NAME));
    let other = signed_for("DNS:bank.example");
    assert!(!trusts(&authority, &other, "bank.example"));
    for address in ["192.0.2.7", "2001:db8::7"] {
        let leaf = signed_for(&format!("IP:{address}"));
        assert!(!trusts(&authority, &leaf, address), "{address}");
    }
    for (san, usage, purpose) in [
        (format!("DNS:{NAME}"), "serverAuth", "sslserver"),
        (
            "email:ada@bank.example".to_owned(),
            "emailProtection",
            "smimesign",
        ),
        (format!("DNS:{NAME}"), "codeSigning", "codesign"),
    ] {
        signed_as(&san, usage);
        #[rustfmt::skip]
        let out = Command::new("openssl").args(["verify", "-purpose", purpose, "-CAfile",
            host.authority.join("authority.pem").to_str().unwrap(), &at("pem")]).output().unwrap();
        assert_eq!(out.status.success(), purpose == "sslserver", "{out:?}");
    }
}

/// **A renewal is a new certificate on a new key under the same authority**,
/// so a device that trusted it once takes the new one; the pair's modes
/// stay, `back` puts the pair before in its place whole, and a renewal after
/// that serves again.
///
/// Perturbations (each measured 2026-12-29): keep no pair before the move,
/// and `back` refuses; let `back` keep none, and the pair it replaced is gone;
/// leave the new files' own modes, on a renewal or on the way back, and no
/// other account reads them.
#[test]
fn a_renewal_is_taken_by_the_same_devices_and_can_be_undone() {
    let host = Host::signed();
    let authority = std::fs::read(host.authority.join("authority.pem")).unwrap();
    let first = host.pair();
    host.refused("back", &[], "no pair from before is kept");
    std::fs::set_permissions(&host.key, std::fs::Permissions::from_mode(0o440)).unwrap();
    host.done("sign", &[]);
    let second = host.pair();
    assert!(first.0 != second.0 && first.1 != second.1);
    assert_eq!(
        authority,
        std::fs::read(host.authority.join("authority.pem")).unwrap()
    );
    assert!(trusts(&authority, &second.0, NAME));
    assert_eq!(host.starts(NAME), Ok(vec![]));
    let modes = || (mode(&host.certificate), mode(&host.key));
    assert_eq!(modes(), (0o644, 0o440));
    host.done("back", &[]);
    assert!(host.pair() == first);
    assert_eq!(modes(), (0o644, 0o440));
    let kept = |file: &str| std::fs::read(host.authority.join("after").join(file)).unwrap();
    assert!((kept("certificate"), kept("key")) == second);
    assert_eq!(host.starts(NAME), Ok(vec![]));
    host.done("sign", &[]);
    assert_eq!(host.starts(NAME), Ok(vec![]));
    assert_eq!(
        std::fs::read_dir(host.key.parent().unwrap())
            .unwrap()
            .count(),
        2
    );
}

/// **A run that stopped between its two moves is mended by the next**: the
/// key of one pair beside the certificate of another serves nothing, a run
/// again puts a pair there that does, and the unmatched one is not kept in
/// place of the pair before, but apart. The run that stopped says what to do.
///
/// Perturbations (each measured 2026-12-29): keep the pair before without the
/// check that it fits, and `back` finds no pair; say nothing at the stop, and
/// the person is not told.
#[test]
fn an_unmatched_pair_is_mended_and_never_kept() {
    let host = Host::signed();
    let first = host.pair();
    // An `mv` that cannot put the certificate in its place, and is the real
    // one for every other file.
    let programs = crate::test_dir::tempdir().unwrap();
    let fake = programs.path().join("mv");
    std::fs::write(
        &fake,
        "#!/bin/sh\nPATH=${PATH#*:}\nfor last; do :; done\n\
         case $last in */cert.pem) exit 1 ;; esac\nexec mv \"$@\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = format!(
        "{}:{}",
        programs.path().display(),
        std::env::var("PATH").unwrap()
    );
    let out = host
        .command("sign", &[])
        .env("PATH", path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        said.contains("Stopped between the key and the certificate"),
        "{said}"
    );
    assert!(host.pair().0 == first.0 && host.pair().1 != first.1);
    assert!(host.starts(NAME).is_err());
    let half = host.pair();
    host.done("sign", &[]);
    assert_eq!(host.starts(NAME), Ok(vec![]));
    let apart = std::fs::read(host.authority.join("unmatched/key")).unwrap();
    assert!(apart == half.1);
    host.done("back", &[]);
    assert!(host.pair() == first);
}

/// **What it cannot do it refuses, and changes nothing**: an authority is
/// never replaced, its folder is its owner's alone, a name is a host's as a
/// browser writes it, the pair is whole and in files of its own, a
/// certificate that does not verify is never put in place, and two runs do
/// not meet.
///
/// Perturbations (each measured 2026-12-29): put the new pair in place
/// without the check, and one that no browser takes stands there; drop the
/// lock, the folder's mode, the check for a standing authority or the one for
/// its end, and the run goes on.
#[test]
fn each_refusal_leaves_everything_as_it_was() {
    let host = Host::new();
    for name in [
        "Web.example.internal",
        "*.example.internal",
        "192.0.2.7",
        "2001:db8::7",
        "web..internal",
        "web.internal:8080",
        "-web.internal",
        "web.internal,DNS:other.internal",
    ] {
        host.refused("make", &["--name", name], "is not a host name in lowercase");
        assert!(!host.authority.exists(), "{name}");
    }
    host.refused("sign", &["--group", &group()], "is not a folder");
    std::fs::create_dir(&host.authority).unwrap();
    std::fs::set_permissions(&host.authority, std::fs::Permissions::from_mode(0o755)).unwrap();
    host.refused("make", &["--name", NAME], "is open to others");
    std::fs::set_permissions(&host.authority, std::fs::Permissions::from_mode(0o700)).unwrap();
    host.done("make", &["--name", NAME]);
    host.refused("make", &["--name", NAME], "It is never replaced");
    host.refused("sign", &[], "--group must name the group");
    host.done("sign", &["--group", &group()]);
    host.refused("sign", &["--group", &group()], "Leave --group out");

    let lock = std::fs::File::open(host.authority.join("lock")).unwrap();
    lock.lock().unwrap();
    host.refused("sign", &[], "another run of this");
    drop(lock);

    let aside = host.key.with_file_name("aside");
    std::fs::rename(&host.key, &aside).unwrap();
    host.refused("sign", &[], "stands without the other");
    std::os::unix::fs::symlink(&aside, &host.key).unwrap();
    host.refused("sign", &[], "is a link");
    std::fs::rename(&aside, &host.key).unwrap();

    // Another key in the authority's place, which signs nothing.
    let (pem, own) = (
        host.authority.join("authority.pem"),
        host.authority.join("authority.key"),
    );
    let kept = (std::fs::read(&pem).unwrap(), std::fs::read(&own).unwrap());
    std::fs::copy(&host.key, &own).unwrap();
    host.refused("sign", &[], "openssl signed nothing");
    std::fs::write(&own, &kept.1).unwrap();
    // The authority's own key under a certificate that is no authority: it
    // signs, and no browser takes what it signed.
    let cnf = host.authority.join("cnf");
    std::fs::write(
        &cnf,
        format!(
            "[req]\ndistinguished_name=dn\nprompt=no\nx509_extensions=ext\n[dn]\nCN=x\n[ext]\n\
             basicConstraints=critical,CA:FALSE\nnameConstraints=critical,permitted;DNS:{NAME}\n"
        ),
    )
    .unwrap();
    #[rustfmt::skip]
    openssl(&["req", "-x509", "-new", "-key", own.to_str().unwrap(), "-days", "900",
        "-config", cnf.to_str().unwrap(), "-out", pem.to_str().unwrap()]);
    host.refused("sign", &[], "the new certificate does not pass");
    std::fs::write(&pem, &kept.0).unwrap();
    host.done("sign", &[]);
    std::fs::remove_file(&cnf).unwrap();

    // The same authority with an hour left.
    let mut params = rcgen::CertificateParams::default();
    params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Constrained(0));
    params.name_constraints = Some(rcgen::NameConstraints {
        permitted_subtrees: vec![rcgen::GeneralSubtree::DnsName(NAME.to_owned())],
        excluded_subtrees: vec![],
    });
    params.not_after = OffsetDateTime::now_utc() + time::Duration::hours(1);
    let of_the_authority =
        rcgen::KeyPair::from_pem(&std::fs::read_to_string(&own).unwrap()).unwrap();
    std::fs::write(&pem, params.self_signed(&of_the_authority).unwrap().pem()).unwrap();
    host.refused("sign", &[], "the authority has ended");

    let link = host.authority.with_file_name("link");
    std::os::unix::fs::symlink(&host.authority, &link).unwrap();
    let linked = Host {
        authority: link,
        ..host
    };
    linked.refused("sign", &[], "is not a folder");

    let out = linked.run("renew", &[]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
}

/// **Places named wrongly cost no key**, at a renewal and at the way back:
/// the two swapped, another file for either, one file for both, whatever way
/// it is written, or the authority's own key are each refused, and nothing is
/// written.
///
/// Perturbations (each measured 2026-12-29): drop the reading of the
/// certificate, and the swapped places put a key where everyone reads; of the
/// key, and a config is replaced by one; the comparison by the file itself,
/// and one file is taken for both; the authority's own folder, and its key is
/// replaced.
#[test]
fn places_named_wrongly_change_nothing() {
    let host = Host::signed();
    host.done("sign", &[]);
    let (certificate, key) = (host.certificate.clone(), host.key.clone());
    let tls = certificate.parent().unwrap().to_path_buf();
    let config = tls.join("config.toml");
    std::fs::write(&config, "listen = \"127.0.0.1:0\"\n").unwrap();
    host.at(&key, &certificate).refused("holds no certificate");
    host.at(&config, &key).refused("holds no certificate");
    host.at(&certificate, &config)
        .refused("holds no private key");
    host.at(&certificate, &certificate).refused("are one file");
    host.at(&certificate, &tls.join("../tls/cert.pem"))
        .refused("are one file");
    std::fs::hard_link(&certificate, tls.join("other")).unwrap();
    host.at(&certificate, &tls.join("other"))
        .refused("are one file");
    host.at(&certificate, &host.authority.join("authority.key"))
        .refused("in the authority's own folder");
    assert_eq!(host.starts(NAME), Ok(vec![]));
}

/// **A make that failed can be run again**, and one folder never holds
/// another's files: where openssl fails, no authority stands and the next run
/// makes one; a folder that holds anything else is refused.
///
/// Perturbation (measured 2026-12-29): take what a stopped run leaves for
/// another's file, and the second run is refused.
#[test]
fn a_make_that_failed_can_be_run_again() {
    let host = Host::new();
    let programs = crate::test_dir::tempdir().unwrap();
    let fake = programs.path().join("openssl");
    std::fs::write(&fake, "#!/bin/sh\nexit 1\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = format!(
        "{}:{}",
        programs.path().display(),
        std::env::var("PATH").unwrap()
    );
    let mut failing = host.command("make", &["--name", NAME]);
    assert_eq!(failing.env("PATH", path).status().unwrap().code(), Some(1));
    assert!(!host.authority.join("authority.pem").exists());
    std::fs::create_dir(host.authority.join("new.stopped")).unwrap();
    std::fs::write(host.authority.join("ca.key"), "another's").unwrap();
    host.refused("make", &["--name", NAME], "holds other files");
    std::fs::remove_file(host.authority.join("ca.key")).unwrap();
    host.done("make", &["--name", NAME]);
    host.done("sign", &["--group", &group()]);
    assert_eq!(host.starts(NAME), Ok(vec![]));
}

/// **A certificate never outlives its authority**, where every browser would
/// refuse it with days left on its own date: under an authority of ten days
/// it ends before that authority, and the script says that a new one is due.
///
/// Perturbation (measured 2026-12-29): sign for the full term whatever the
/// authority's end, and the certificate ends after it.
#[test]
fn no_certificate_outlives_its_authority() {
    let host = Host::new();
    host.done("make", &["--name", NAME]);
    let (pem, key) = (
        host.authority.join("authority.pem"),
        host.authority.join("authority.key"),
    );
    let short = host.authority.join("short.pem");
    #[rustfmt::skip]
    openssl(&["x509", "-in", pem.to_str().unwrap(), "-signkey", key.to_str().unwrap(),
        "-days", "10", "-out", short.to_str().unwrap()]);
    std::fs::rename(&short, &pem).unwrap();
    let said = host.done("sign", &["--group", &group()]);
    assert!(said.contains("It ends with the authority"), "{said}");
    let end = |path: &Path| {
        let der = CertificateDer::from_pem_file(path).unwrap();
        crate::listen::validity(der.as_ref()).unwrap().1
    };
    assert!(end(&host.certificate) <= end(&pem));
    assert_eq!(host.starts(NAME).unwrap().len(), 1);
}
