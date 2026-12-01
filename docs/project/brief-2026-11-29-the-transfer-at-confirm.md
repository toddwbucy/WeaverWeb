# Brief: the model's transfer moves to the Confirm page

From the Planner, 2026-11-29, on the Executor's plan of the same day and the operator's
yes: "on the ticketed side connection, yes confirmed".

## What happens today

- The model reaches the appliance's models disk only through `admin-con setup pull`, which
  the operator runs at the appliance's console. It is a one-shot setup connection on the
  admin credential.
- The listener refuses that connection `already_connected` while admin-con's service holds
  its link (Spec 8.3, one live connection per credential), so the appliance's kit pauses
  the link around the pull.
- The operator should initiate nothing at the appliance. Confirm is where the model goes
  down.

## What to build

**Confirm runs the transfer as its last check**, and writes the deployment tuple only once
every file of the picks stands on the models disk and matches its SHA-256.

- **The ask rides the standing admin link.** Confirm asks admin-con `transfer` over the
  admin connection admin-con already holds, so Weaver Web still calls no appliance. The ask
  is audited the way `show` is: its first record goes in before the frame.
- **admin-con offers the transfer in its hello** only where its config names `models_dir`,
  an absolute path, and that place stands as a directory admin-con's own user owns, reached
  without following a link. Otherwise it offers none and says why in the hello. An older
  admin-con, which reads no `models_dir`, offers none, and Confirm says the transfer is not
  offered and names the recovery command, `admin-con setup pull`, at the appliance's
  console. admin-con's config ignores keys it does not know, so the kit may write
  `models_dir` before an admin-con that reads it is installed.
- **The bytes travel on a side connection, bound to a ticket.** The `transfer` frame
  carries a one-time ticket: 32 random bytes held only in the server's memory, bound to the
  agent's row, the setup and that transfer, and ending with the transfer.
  - admin-con dials one connection per file with the same credential, presenting the
    ticket, and the server answers with the existing `serving` line and the raw bytes.
  - The listener admits such a connection beside the live admin connection only with a
    live ticket naming a blob of that transfer's plan.
  - This is the one exception to one live connection per credential (the operator's
    ruling of 2026-11-29). Large files never cross as frames, so the trace relay and the
    verbs are never held behind them.
- **admin-con writes the files** with the six steps of `setup pull`, made a library, into
  `models_dir`:
  - a blob that stands and matches is `found` and no bytes move;
  - a partial is resumed from its length;
  - the free space is checked first;
  - the bytes are hashed while written;
  - the partial is renamed only on a match.
  Paths come only from the plan's checked paths. Nothing from the link enters a command,
  and nothing runs with root's authority.
- **Modes.** The transfer sets each file it writes 0644 and each folder 0755 itself, on
  the partial before the rename, whatever admin-con's umask. A file that stands and matches
  but has another mode is set 0644 and reported `found`, not sent again.
- **A verified blob is remembered** by its identity (path, size, inode, modification time
  and SHA-256), so a later Confirm does not read 58.6 GB again. The memory is a hidden file
  in the models place itself, so it travels with the disk.
- **Names outside the plan are left alone**, `lost+found` at a disk's root among them.
- **Progress stays on the Confirm page.**
  - admin-con sends progress frames, per file, at most one a second.
  - The listener keeps them in memory and lands each file's result in the store: one
    transfer row and a row per file (`found`, `pulled` or `failed`, with SHA-256 and
    bytes).
  - Confirm's pane re-fetches a fragment that shows each file's bar and result.
- **The outcomes Confirm draws:**
  - every check on the server not yet passed: Confirm waits, as today;
  - the admin link down: Confirm says so and writes nothing;
  - the transfer not offered: Confirm names the recovery command;
  - running: each file's bar;
  - a failed file: named, and the setup stays open. Confirm again resumes from the
    partials and skips the files already right;
  - done: the tuple written.
- **`admin-con setup pull` stays** as a manual recovery command.

## Already ruled out

- The bytes on the admin connection as frames. They would stall the trace and the verbs.
- A fixed models mount point standing for the place. The operator may choose another
  place at the appliance, so the kit writes `models_dir` into admin-con's config.
- Refusing to start admin-con where the place is missing or not its own. It offers no
  transfer instead, and says why.

## Read first

- Spec 2.15 (the pulls), 6.2 (Confirm and the tuple), 8.3 (the setup asks and `setup
  pull`).
- `src/link/setup_pull.rs`, `src/link/listener.rs` (`serve_setup`, `serve_pull`, the
  admission), `src/link/frames.rs`, `src/link/admin_con.rs`, `src/surfaces/setup/confirm.rs`.

## Shape

One stack, `act/the-transfer-at-confirm`, on the refusal stack's seventh child
(`act/a-refusal-stays-on-the-page-7-the-stage-mark-once`), since Confirm must already
wait on the server's queue and checks. This brief is its first commit.

| # | Child | Tests, each with a perturbation |
|---|---|---|
| 1 | The Spec: 6.2 (Confirm runs the transfer as its last check), 8.3 (the `transfer` ask, the ticket connection, the progress frames, `models_dir`), section 9 rows | none |
| 2 | Frames and listener: the `transfer` ask with its audit, the capability and its reason in the hello, the ticket connection admitted beside the live link, progress in memory and results in the store (one migration) | real listener, a fake admin-con. A ticket admits; no ticket, another agent's ticket, an ended ticket and a blob outside the plan are refused; the live connection and presence are untouched |
| 3 | admin-con: the transfer on the library of `setup pull`, into `models_dir`, one at a time, progress frames, the modes, the verified-blob memory, an orderly stop keeping partials | in-process admin-con against the real listener with temporary directories: fills the place with and without an adapter, a cut resumes, a wrong byte is never placed, a found blob moves no bytes, a matching file of another mode is set and found, no `models_dir` offers none |
| 4 | The Confirm page: Confirm starts the transfer, a progress fragment, a per-file table, the tuple only once every file matches | each outcome above; the tuple never written before the transfer's end |
| 5 | End to end: a large part through the real listener and the real admin-con; the runbook without the console pull | throughput and peak memory, measured |

The page follows the operator's new design where it can: one stage mark, refusals on the
page, per-file progress in the pane. A board for Confirm is being drawn and may change its
look later, not its behaviour.

## Scope boundary

- No WeaverAgent edit. The kit's change (the place handed to admin-con's user, `models_dir`
  written) is the weaver-agent seat's, as is dropping the console pull and the link pause
  after this is installed.
- No box fact in the repository: no account, group, umask or real path. The place is
  whatever `models_dir` names.
- Draft only. Push on the Planner's word.
