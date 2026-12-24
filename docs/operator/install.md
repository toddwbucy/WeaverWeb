# Installing Weaver Web: the operator's guide

This guide is the operator's side of the install. The units, the staging tool and its
parameters are stated in `docs/weaver-web-Spec.md` section 8.1, and where Weaver Web keeps
its data in section 8.5. This first part covers storage: where the data stands, how to lay
it out, how much room it needs, and how to back it up and restore it. Every command that
changes the machine runs with root's authority unless it says otherwise.

## Storage

Weaver Web keeps everything worth backing up under `/var/lib/weaver`. Back it up. `trace/`
is the only copy of your agents' traces: an agent keeps its lines only until Weaver Web has
them. `state/` holds Weaver Web's own records and its authority. A mirror is not a backup,
since it copies a deletion or a corruption at once. Take `trace/` and `state/` at one point
in time and restore them together. Weaver Web cannot see your backups and does not check
for them.

This is the operator's ruling of 2026-12-22: the paths are fixed defaults, one drive or the
root disk may hold them, and backup and redundancy of that storage are the operator's job,
as normal hypervisor administration.

### What stands where

| Path | What it holds | Back it up |
|---|---|---|
| `/var/lib/weaver/trace/<agent>/<feed>/` | each agent's caught trace: `run-<n>.ndjson` per run, `feed.ndjson` per feed | yes: the only copy |
| `/var/lib/weaver/state/authority/` | the server's authority, its key and certificate | yes, kept as you keep keys |
| `/var/lib/weaver/state/database/` | the store's daily dumps, the newest seven | yes |
| `/var/lib/weaver/models/` | the models pulled from Hugging Face | optional: each is pulled again by its pinned commit |

Each is a setting in the server's config with this path as its default: `trace_store`,
`authority_dir` and `model_cache`. Leave them unset to use the defaults. Another path may
be named, but there is no "off": a server that names no `trace_store` catches every
agent's trace into `/var/lib/weaver/trace`. **Where a setting names another path, that path
is the folder to back up and restore**, in place of the default this guide names: the
trace store is the folder `trace_store` names, and the authority the folder `authority_dir`
names. The trace store page names its own folder. The dumps always stand in
`/var/lib/weaver/state/database/`.

Not under `/var/lib/weaver`:

- **Postgres's data directory** stays where the distribution puts it. The daily dump is the
  copy of the store that lands in `state/`, and it is consistent by itself.
- **The drafts folder and `weaver-claude`'s own folder** stay where their install puts
  them. The drafts are work in progress, not Weaver Web's records.
- **The operations log** is a log, and stays where logs go.

### Two layouts

Either layout serves. No second drive is required.

1. **One drive mounted at `/var/lib/weaver`.** Mount it before the server's first start,
   so the directories are made on the drive and not beneath the mount point. A backup of
   the drive, or a snapshot of it, takes `trace/` and `state/` at one point in time.
2. **The root disk, sized for it.** Nothing is mounted. Back up `/var/lib/weaver` with
   the rest of the machine, at one point in time.

The server's unit lays every directory at each start, owned by the server's account at
mode `0700` (`StateDirectory=` and `StateDirectoryMode=0700`), on the drive or on the root
disk alike, so no other local account reads or lists them. Nothing needs to be made by
hand.

### Sizes to plan for

- **The model cache** is the largest. One decoder at Q8_0 is about 31 GB, and each model
  pulled adds its own size. Plan for every model the agents load, or keep the cache off a
  backup and pull again after a restore.
- **The traces** grow with every run and are kept until a person drops a run on the trace
  store page. One measured run of 86 turns was 1,025,719 bytes, about 1 MB. Plan from the
  turns your agents run and how long you keep them.
- **The dumps** are small beside the models: each is the store in pg_dump's compressed
  format, and seven are kept.
- **The authority** is a few kilobytes.

### Why `trace/` and `state/` go together

The store's catalog records, for each feed and each run, its file's length at its last
commit, and each start reads the files against it. A database restored alone, older than
the trace files beside it, makes the next start cut each trace file back to the length
that older database names, and the lines past it are lost. A trace store restored alone,
older than the database, holds less than the database names, and the next start records
each shortfall as a loss, with a break and an alert. So a backup of the two is taken at
one point in time, and a restore puts both back from that point.

**The dump is the database's copy, and it runs once a day.** A snapshot of `trace/` taken
hours after the last dump holds lines that dump does not name. Restored together, the next
start finds those lines again in each agent's latest feed, and cuts them from every other
feed, with only a warning in the server's log. So the dump runs by hand just before each
backup, as the next section says, and the backup takes the trace store after it.

### The daily dump

The install lays `weaver-web-dump.service` and `weaver-web-dump.timer`. Once a day the
timer runs `pg_dump -Fc` as the server's own account into
`/var/lib/weaver/state/database/`. Each dump is named `weaver-web-<UTC time>.dump`,
written under a name of its own and renamed into place once whole, and the newest seven are
kept. A run that fails leaves a `.partial` file and no dump, removes no older dump, and the
next run removes the partial file. A day missed while the machine was off is dumped at its
next start, once the local `postgresql.service` has started.

**What the dump needs of Postgres.** Nothing in the install lays these, so lay them before
the first dump:

1. **A Postgres role named as the server's account**, with the right to read the server's
   database. The dump connects as that account and takes no password.
2. **A local peer authentication line** for that role in Postgres's `pg_hba.conf`, a
   `local` line with the `peer` method, so a connection over the local socket by the
   server's account is admitted as the role of the same name. A server that reaches
   Postgres over TCP with a password still needs this line for the dump.
3. **The same database as the config's `database`.** The parameter file's
   `[server] database` names the database the dump takes. The staging tool does not read
   the server's config, so nothing checks that the two agree: name the same database in
   both, and change both together.

**To see a failed run**, read the dump service's state and its journal:

```sh
systemctl status weaver-web-dump.service
journalctl -u weaver-web-dump.service
systemctl list-timers weaver-web-dump.timer
```

A failed run shows `failed` with pg_dump's own error in the journal, and the newest dump
in `/var/lib/weaver/state/database/` is then older than a day. Nothing in Weaver Web says
so: the check is yours.

The dump is an offer, not a check. Nothing in Weaver Web reads whether it ran. To take the
database another way, disable the timer:

```sh
systemctl disable --now weaver-web-dump.timer
```

Your backup then takes the database by its own means, at the same point in time as
`trace/`.

### The first start

The server refuses to start where no authority stands, and it never makes one at its
start. The install lays `weaver-web-authority-init.service`, a unit you start once by hand
that makes the authority as the server's account, with the directories laid as the
server's unit lays them. So the first start runs in this order:

1. Mount the drive at `/var/lib/weaver`, where one is used.
2. Lay the database and its role: the server's database, a Postgres role named as the
   server's account, and its local peer line (see "What the dump needs of Postgres"
   above). The authority's init writes its audit record in the store, so the store comes
   first.
3. Start the authority's init once, and read its answer:

   ```sh
   systemctl start weaver-web-authority-init.service
   journalctl -u weaver-web-authority-init.service
   ```

   The answer is one JSON object with `"ok": true`. Do not enable this unit. A second
   start fails and changes nothing, since an authority already stands.
4. Enable and start `weaver-web.service` and `weaver-web-dump.timer`.

Where the server's certificate needs further names or addresses (`authority init
--san`), run the init with them instead of starting the unit, with the same properties:

```sh
systemd-run --wait --pipe -p User=<server account> -p UMask=0077 -p StateDirectoryMode=0700 \
  -p StateDirectory=weaver/trace -p StateDirectory=weaver/state \
  -p StateDirectory=weaver/state/authority -p StateDirectory=weaver/state/database \
  -p StateDirectory=weaver/models \
  <binaries>/weaver-web --config <config root>/config.toml authority init --san <name>
```

### Taking a backup

The trace store and the dump are taken together, the dump first:

1. Run the dump by hand, as root: `systemctl start weaver-web-dump.service`. The command
   returns once the dump has ended. Check that it succeeded with
   `systemctl status weaver-web-dump.service` before going on.
2. At once, take the trace store (`trace_store`, by default `/var/lib/weaver/trace/`) and
   `state/` (the dumps in `/var/lib/weaver/state/database/` and the authority in
   `authority_dir`, by default `/var/lib/weaver/state/authority/`), in one snapshot or
   one backup run.

Lines the server catches between the dump's end and the snapshot are found again at a
restore's start in each agent's latest feed. For a backup with no such window, stop
`weaver-web.service` before step 1 and start it after step 2.

### Restoring

Restore the trace store and the dump from the same backup, in this order:

1. Stop `weaver-web.service` and `weaver-web-dump.timer`.
2. Restore the trace store (the folder `trace_store` names, by default
   `/var/lib/weaver/trace/`), the authority (the folder `authority_dir` names, by default
   `/var/lib/weaver/state/authority/`) and the dumps (`/var/lib/weaver/state/database/`)
   from that backup.
3. Restore the store from the newest dump in that backup into an empty database of the
   server's, with `pg_restore`, as the server's account.
4. Start `weaver-web.service`, then the timer.

The model cache needs no restore: a model missing from it is pulled again by its pinned
commit.

### Moving a store later

The catalog names no path, so a store moves by a systems step: stop the server, move the
folder, set or unset its setting in the config, and start the server.

### Upgrading an install made before these defaults

Before the operator's ruling of 2026-12-22, `model_cache` and `trace_store` had no default.
A config that names neither now takes the defaults, and two behaviours change at the first
start of the new release:

- **An unset `model_cache` used to refuse every pull.** It now writes each model pulled
  into `/var/lib/weaver/models`. One decoder at Q8_0 is about 31 GB, so a first pull can
  fill a root disk that was not sized for it.
- **An unset `trace_store` used to catch no trace**, and the agent's service held its
  lines. It now catches every agent's trace into `/var/lib/weaver/trace`, and the agent
  keeps its lines only until Weaver Web has them.

Before you start the new release, do one of these:

1. **Set the paths.** Name `model_cache` and `trace_store` in the server's config, each a
   directory on storage sized for it that the server's account can write.
2. **Lay the drive first.** Mount a drive sized for both at `/var/lib/weaver` (see "Two
   layouts" above), then start the server.

Stage the units again too. The stage now renders the dump's units and the authority's init
unit, and the parameter file needs `[server] database`. Where an authority already
stands, do not start the init unit: it refuses and changes nothing.
