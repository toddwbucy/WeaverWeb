# Signing in with a passkey: the operator's guide

A passkey is a key that your browser or your password manager keeps for you. You sign in to Weaver
Web with your name and that key, and there is no password. This guide takes you there in order:

1. The server gets a certificate that your browser trusts.
2. Each device trusts it once.
3. Your password manager is set up.
4. You enroll a passkey, and sign in.

The last sections say how to get back in without your key, and what was tried. The rules behind all
this are in `docs/weaver-web-Spec.md` section 2.13.

## 1. The certificate, on the server

Chrome and Firefox refuse a passkey on a page whose certificate warning you clicked past. So the
page has to open with no warning.

**If your browsers trust the certificate already**, from an authority of your organization for
example, go on to section 3. Otherwise `install/browser-certificate.sh` makes a small authority of
your own. It can vouch for a server with Weaver Web's name, or a name under it, and for nothing
else.

Run these with root's authority. Three things are yours to fill in:

- `<folder>`: a new folder for the authority, that nobody else reads. It is not `authority_dir`,
  which holds the connectors' authority. The script makes the folder.
- `<name>`: the host in the `origin` of the server's config, without the port.
- `<cert>`, `<key>` and `<group>`: the config's `tls_certificate` and `tls_key`, and the group the
  server runs in.

**On a server that has none of these settings yet**, decide them first, and write them into the
config after `sign`. The folder of the two files has to stand, and the server's group has to be able
to enter it.

```toml
origin = "https://<name>:<port>"
rp_id = "<name>"
tls_certificate = "<cert>"
tls_key = "<key>"
sign_in = ["passkey", "token"]
```

`origin` is the address in the browser, exactly. Settle `<name>` before anyone enrolls: a passkey
belongs to its name, and a new name loses them all.

```sh
install/browser-certificate.sh make --authority <folder> --name <name>
install/browser-certificate.sh sign --authority <folder> --certificate <cert> --key <key>
install/browser-certificate.sh show --authority <folder>
```

- **`make`** makes the authority, for ten years. Do it once.
- **`sign`** makes the certificate, for 397 days, and puts it in place. If no certificate stands
  there yet, add `--group <group>`. If one does, who may read each file is kept.
- **`show`** prints the authority's certificate and its fingerprint. Save the lines from `-----BEGIN
  CERTIFICATE-----` to `-----END CERTIFICATE-----` as `weaver-web-authority.crt`. The file is no
  secret.

Then restart Weaver Web, since it reads the certificate at its start.

**Every year:** run `sign` again and restart Weaver Web. No device has to be touched. Weaver Web's
log warns at a start within fourteen days of the end.

**If something is wrong:** `install/browser-certificate.sh back`, with the same options as `sign`,
puts the certificate from before the last `sign` in its place. Restart Weaver Web. The one it
replaced is kept in the folder, under `after`.

**Keep the folder safe.** Whoever takes `authority.key` can pretend to be Weaver Web to your
devices. Back it up as you back up keys. If it is lost, make a new authority in a new folder, sign,
and trust the new one on each device.

## 2. Trust it, on each device

Bring `weaver-web-authority.crt` to the device. **Compare the fingerprint** that the device shows
with the one that `show` printed on the server.

### Chrome and Brave on Linux

1. Open `chrome://certificate-manager` (in Brave, `brave://certificate-manager`). By the menus:
   Settings, "Privacy and security", "Security", "Manage certificates".
2. Under "Custom", open "Installed by you".
3. Beside "Trusted Certificates", press "Import" and choose the file.
4. "Weaver Web authority" stands in the list, with the start of its fingerprint. The button beside
   it copies the whole.

From a terminal it can be done with `certutil` instead (package `nss-tools` or `libnss3-tools`),
before the browser starts:

```sh
certutil -d sql:<database> -A -t "C,," -n "Weaver Web authority" -i weaver-web-authority.crt
```

`<database>` is `$HOME/.pki/nssdb` if that folder is there, and `$HOME/.local/share/pki/nssdb`
otherwise. An authority takes `C,,`.

### Firefox on Linux

1. Open Settings, "Privacy and security", "Connection and software security".
2. Under "Certificates", press "Manage certificates". In older versions it is "View
   Certificates...".
3. Open the tab "Authorities", press "Import..." and choose the file.
4. Tick "Trust this CA to identify websites." and confirm.

Firefox keeps its own list, so trusting the authority in another browser does not help here.

### A phone

The phone has to find Weaver Web by its name, so it has to use a name server that knows it.

- **Android:** Settings, then search for "CA certificate". It stands under "Install a certificate",
  and its place differs from maker to maker. Android warns that your traffic could be watched. That
  is true of an authority in general, and this one can vouch for one name alone.
- **iPhone and iPad:** open the file, then Settings, "Profile Downloaded", "Install". Then go to
  General, About, "Certificate Trust Settings", and turn on the authority.

### Check it

Open Weaver Web by its name. The page opens with no warning. If it warns, stop here and do not click
past it: enrolling would fail.

## 3. Your password manager

**On Linux, take Chrome with its own password manager first.** It is the one that was tried. Let one
manager alone offer to keep passkeys, since two get in each other's way.

### Chrome's own manager (Google Password Manager)

1. Sign in to Chrome with your Google account.
2. Open the menu, "Passwords and autofill", "Google Password Manager", then "Settings".
3. Turn on "Offer to save passwords and passkeys".

At your first passkey Google asks you to make a PIN. The key belongs to your Google account, and
Chrome has it wherever you sign in with that account. **Another browser does not have it.** There
you sign in with a security key that you added (section 4), or with a token from the host
(section 5).

### LastPass

LastPass's staff say in its own forum that it supports neither Linux nor Brave. We have not tried
it. We found one report of its passkeys on Linux, in Firefox, and there they failed. If you want to
try it, take Chrome or Firefox:

1. Sign in to the LastPass extension.
2. Turn off the browser's own offer: in Chrome, "Offer to save passwords and passkeys" (above), and
   in Firefox Settings, "Passwords and autofill", "Ask to save passwords".
3. **Turn on "Re-prompt for Master Password"** for the passkey. One tester found that without it
   LastPass signs in with one click, and still tells the site that it checked who you are.
4. If the browser's own window appears in place of LastPass, cancel it, sign in to the extension,
   reload the page and try again.

### Brave

Brave has the same setting as Chrome, under Settings, "Autofill and passwords", "Password Manager",
"Settings". We found no statement of Brave's on whether its manager keeps passkeys on Linux, and we
have not tried it. A security key does not depend on it.

### Firefox

On Linux we found no sign that Firefox keeps passkeys itself. Use a security key, or the extension
of a password manager that says it supports passkeys in Firefox on Linux.

## 4. Enroll and sign in

1. Get an enrollment token. An admin gives you one from Weaver Web's page of persons, or the host
   prints one with `person token <name>`. The very first person of a new server is made with
   `person bootstrap <name>`, which prints one too.
2. Open `/enroll` on Weaver Web, paste the token and press "Enroll". Your password manager asks to
   keep the key. The page then says "Your passkey is enrolled. Sign in with it to continue."
3. Open `/sign-in`, give your name and press "Sign in". Your password manager asks for the key.
4. **Add a second key**, best a security key: in the same browser, on the page "Passkeys", press
   "Add a passkey". You answer with the key you have, and then the browser asks where to keep the
   new one. A security key then works in every browser. If one key is lost, you still have the
   other.

A second key is always added from a browser that has the first. A person who holds a key gets no new
enrollment token, unless the host clears their keys (section 5).

If nothing offers a key at the sign-in, see that the browser is the one you enrolled in, and that
its password manager is signed in.

## 5. The way back in

- **Another browser, or no key at hand:** where the server's config names `token` in `sign_in`, the
  host prints a sign-in token with `person sign-in-token <name>`. Give it with your name on the
  sign-in page. It works once, and for ten minutes.
- **All your keys are lost:** the host runs `person reset <name>`. It removes your passkeys and
  prints a new enrollment token. Start again at section 4.

Try the sign-in token once before you rely on passkeys alone.

## What was tried, and what was not

Tried by us on 2026-12-29, on Linux, with a throwaway server and an authority made by the script:

| What | Chrome 159 | Brave 1.101 | Firefox 162 |
|---|---|---|---|
| The page is refused before the authority is trusted | yes | yes | yes |
| Trusted by the steps above, the page opens with no warning | yes | yes | yes, imported by a program and not by hand |
| A passkey is refused past a clicked warning | yes | yes | not tried: Mozilla's notice says so |
| With the authority trusted, the browser asks for a passkey | yes | past the certificate check, not seen further | yes |
| The menu names in this guide | seen | seen | seen, but not the box of step 4 |

A real password manager on Linux: **Chrome's own** kept a passkey and signed in with it, by an
operator's try on the same day, on `localhost`. No other was tried.

Not tried at all: `certutil` with these three versions, Android, iPhone and iPad, LastPass, a
security key. Those steps come from the makers' pages, or from what users report, and menus change
with versions.

Sources, read on 2026-12-29:

- Chrome: [its password manager](https://support.google.com/chrome/answer/95606),
  [passkeys in it, Linux included](https://support.google.com/chrome/answer/13168025),
  [the certificate database on Linux](https://chromium.googlesource.com/chromium/src/+/HEAD/docs/linux/cert_management.md)
- Firefox: [no passkey past a certificate error, since version 140](https://www.mozilla.org/en-US/security/advisories/mfsa2025-51/)
- LastPass: [its forum on Linux and Brave](https://community.lastpass.com/discussion/3791/does-lastpass-have-passkey-support-for-firefox-on-linux-mint)
- iPhone and iPad: [installing a profile](https://support.apple.com/en-us/102400),
  [trusting its certificate](https://support.apple.com/en-us/102390)
