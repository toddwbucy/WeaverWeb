# Installing Weaver Web: the operator's guide

This guide is the operator's side of the install. The units, the staging tool and its
parameters are stated in `docs/weaver-web-Spec.md` section 8.1, and where Weaver Web
keeps its data in section 8.5. Signing in with a passkey, and the certificate it needs,
is `docs/operator/signing-in.md`. This first part covers storage: where the data stands,
how to lay it out, how much room it needs, and how to back it up and restore it. Every
command that changes the machine runs with root's authority unless it says otherwise.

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
names. Each agent's trace store page names the three folders as the server reads them. The
dumps always stand in `/var/lib/weaver/state/database/`.

**The map of HeroBench is optional.** To see the whole map on a game's page, name the game's own
file in the server's config, `herobench_map = ".../Virtual_Environment/Data/maps.json"`, from a copy
that the server may read. Without it the page draws what the agent was told of. A file that is no
such map refuses the start.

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
the trace files beside it, names less than the files hold. The next start takes again the
lines that continue each agent's latest feed, and moves every other whole line it does not
name into a folder `aside` in that feed's folder, with an alert. No page shows those lines. The
folder of a feed that the older database does not know at all stays where it is, and an alert
names it, or the server's log where the database does not know the agent either. A trace store
restored alone, older than the database, holds less than the database names, and the next start
records each shortfall as a loss, with a break and an alert. So a backup of the two is taken at
one point in time, and a restore puts both back from that point.

**The dump is the database's copy, and it runs once a day.** A snapshot of `trace/` taken
hours after the last dump holds lines that dump does not name. Restored together, the next
start finds those lines again in each agent's latest feed, and sets them aside from every
other feed, with an alert for each feed. So the dump runs by hand just before each
backup, as the next section says, and the backup takes the trace store after it.

The server never removes what stands in an `aside` folder and shows it on no page, and the
drop of a run does not reach into it. Remove the folder by hand once you no longer need it.

### The daily dump

The install lays `weaver-web-dump.service` and `weaver-web-dump.timer`. Once a day the
timer runs `pg_dump -Fc` as the server's own account into
`/var/lib/weaver/state/database/`. Each dump is named `weaver-web-<UTC time>.dump`, the
time written as `20261224T031500Z`, written under a name of its own and renamed into place
once whole. A run that fails leaves a `.partial` file and no dump, removes no older dump,
and the next run removes the partial file. A day missed while the machine was off is dumped
at its next start, once the local `postgresql.service` has started.

**Seven dumps are kept**: the one a run has just written, which that run never removes, and
the newest six others by name. Only a file named in that form is counted or removed. A dump
you name yourself, `weaver-web-before-upgrade.dump` for one, is yours: no run counts it and
no run removes it.

**The unit dumps a Postgres on this machine, over its local socket, and no other.** It
cannot dump a Postgres on another machine. There, disable the timer (below) and take your
own `pg_dump -Fc` of the server's database, as the role that owns the store's tables, at
the same point in time as the trace store.

**What the dump needs of Postgres.** Nothing in the install lays these, so lay them before
the first dump:

1. **A Postgres role named as the server's account**, which can read every table and
   sequence of the server's database: pg_dump takes `SELECT` on each, and `USAGE` on the
   schema `trace`, which holds the trace's tables. The role that owns
   the store's tables has it, and that is this role wherever the server itself reaches
   Postgres over the local socket, since the server makes every table at its start. Where
   the server connects as another role, make this role a member of that one. The dump
   connects as the server's account and takes no password.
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

**A run is bounded in time, twice.** pg_dump waits at most a minute for a table's lock.
Past it the run fails, and the journal holds pg_dump's
`canceling statement due to statement timeout` and the `LOCK TABLE` it waited on. Something
held a table, a migration at the server's start or a session of your own, so run the dump
again once that is done. And the service manager ends any run still going after an hour.
`systemctl status` then reads `Active: failed (Result: timeout)`, and the journal
`start operation timed out`. A timed-out run leaves its `.partial` file, as any failed run
does. A store whose dump truly needs longer takes a larger `TimeoutStartSec=` in a drop-in
of your own.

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

**The config's `install_state` switch** is off unless the config sets it `true`. While off,
three acts are refused with 403: **Install state** on an agent's Schema page, **Install the
tables** on its data cycle and, once a schema is laid on the agent, **Seed**. Lay schema and
Install prompt do not read the switch. Neither does the Workbench's **Approve and install**,
which installs an agent's first state (`docs/weaver-web-Spec.md` section 6.6).

**Once the server runs, go to the Workbench first**, `/workbench`, where an admin makes an
agent and talks to it. `weaver-web ... person bootstrap <name>` makes the first admin and
prints their enrollment token.

### Taking a backup

The trace store and the dump are taken together, the dump first:

1. Run the dump by hand, as root: `systemctl start weaver-web-dump.service`. The command
   returns once the dump has ended. Check that it succeeded with
   `systemctl status weaver-web-dump.service` before going on.
2. At once, take the trace store (`trace_store`, by default `/var/lib/weaver/trace/`) and
   `state/` (the dumps in `/var/lib/weaver/state/database/`, the authority in
   `authority_dir`, by default `/var/lib/weaver/state/authority/`, and the marks that people
   put on turns in `marks_dir`, by default `/var/lib/weaver/state/marks/`), in one snapshot
   or one backup run.

Lines the server catches between the dump's end and the snapshot are found again at a
restore's start in each agent's latest feed, and set aside from every other. For a backup with no
such window, stop `weaver-web.service` before step 1 and start it after step 2.

The server's config is not under `/var/lib/weaver`. Keep a copy of it with your backups: a
restore onto a new machine needs it.

### Restoring

Restore the trace store and the dump from the same backup, in the order below. In the
commands, `<account>` is the server's account, `<database>` is the database the server's
config names, and `<role>` is the Postgres role the server connects as. That is the role
named as the server's account where the server reaches Postgres over the local socket, and
the role its `database` setting names where it reaches Postgres over TCP with a password.

A restore onto a new machine starts from an install: the server's account, the units, the
server's config with the files it names (its certificate and key where it serves TLS, its
operations log), and the drive mounted where one is used. Do not start the authority's
init there, since the authority comes from the backup. The config's `server_name` must be
the name the authority was made for, or the server refuses to start.

1. **Stop the server and the dump.**

   ```sh
   systemctl stop weaver-web.service weaver-web-dump.timer weaver-web-dump.service
   ```

2. **Restore the folders** from that backup: the trace store (the folder `trace_store`
   names, by default `/var/lib/weaver/trace/`), the authority (the folder `authority_dir`
   names, by default `/var/lib/weaver/state/authority/`), the marks (the folder `marks_dir`
   names, by default `/var/lib/weaver/state/marks/`, where one stands) and the dumps
   (`/var/lib/weaver/state/database/`). Move aside what stands in them first, so that each
   folder holds what the backup held and nothing newer.

3. **Give the restored files to the server's account.** Use a restore that keeps each
   file's owner, where the account has the number it had when the backup was taken, or
   change the owner of everything restored:

   ```sh
   chown -R <account>: /var/lib/weaver/trace /var/lib/weaver/state
   ```

   Name the folders `trace_store`, `authority_dir` and `marks_dir` name where they name others. **Do
   not skip this step.** The service manager changes owners beneath a folder it lays only
   where that folder itself is not the account's. Where `/var/lib/weaver/trace` already
   belongs to the account, files restored into it as root stay root's (`systemd.exec(5)`,
   under `StateDirectory=`), and a folder you named yourself is never touched. What the
   next start does with a file that is not the account's:

   - **An authority file, or an agent's folder in the trace store that the account cannot
     enter**: the server refuses to start, naming the path, and its unit starts it again
     every 5 seconds until the owner is put right.
   - **A feed's folder or a trace file that the account cannot open**: the server starts,
     and records what it could not read as lost, with a break on the feed and an alert.
     The break and the alert stay after the owner is put right, so the remedy is this
     restore again from step 1.

4. **Make the empty database**, as Postgres's superuser. On a Postgres that never held the
   store, lay the role and its local peer line first (step 2 of "The first start"): a dump
   holds no role. Where a database of that name still stands, move it aside first, or drop
   it with `dropdb <database>`:

   ```sh
   psql -c 'ALTER DATABASE "<database>" RENAME TO "<database>_before_restore"'
   ```

   Then make the new one, owned by the role the server connects as:

   ```sh
   createdb --owner=<role> <database>
   ```

5. **Restore the store** from the newest dump in that backup, as `<role>`, with
   `--no-owner`. Where the server reaches Postgres over the local socket, `<role>` is the
   role named as the server's account, so the restore runs as that account:

   ```sh
   runuser -u <account> -- pg_restore --no-owner --single-transaction \
     --dbname=<database> /var/lib/weaver/state/database/weaver-web-<UTC time>.dump
   ```

   Where the server reaches Postgres over TCP with a password, connect as it does. The
   command asks for the role's password:

   ```sh
   runuser -u <account> -- pg_restore --no-owner --single-transaction \
     --host=<host> --username=<role> --dbname=<database> \
     /var/lib/weaver/state/database/weaver-web-<UTC time>.dump
   ```

   A restore that succeeds prints nothing and exits 0. `--single-transaction` makes it
   whole or nothing: on any error it stops, exits non-zero and leaves the database empty,
   so mend the cause and run the same command again.

6. **Start the server and read its start**, then start the timer. On a new machine enable
   both first (`systemctl enable weaver-web.service weaver-web-dump.timer`):

   ```sh
   systemctl start weaver-web.service
   systemctl status weaver-web.service
   journalctl -u weaver-web.service --since "10 minutes ago"
   systemctl start weaver-web-dump.timer
   ```

   The journal says, in order, that the authority loaded, that the store connected with
   its migrations applied, that the trace's catch opened over its store, and where the
   server listens. A warning that a trace file "holds ... bytes past its catalog row, cut
   back" is expected, and so is an error that the start set bytes of a file aside: those
   are the lines caught after the dump, found again in each agent's latest feed and set
   aside from every other, each with an alert. An error that a feed's files "could not
   be read or set aside at the server's start", or that the trace store "holds no folder" for a
   feed, is step 3 skipped or a trace store older than the dump.

**Why `--no-owner`, in both cases.** A dump names an owner for every table, sequence and
function, the role that owned it when the dump was taken, and `pg_restore` gives each back
to that role. Run by a role that is not a superuser, that succeeds only where the role
restoring is that same role under that same name, or a member of it. `--no-owner` leaves the
owners out, so everything restored belongs to the role that runs the restore, on this
machine or another and whatever the role was called before. That role must be the one the
server connects as. The store uses one role for everything: the server applies its
migrations at each start as the owner of every table, and no migration grants a right or
names an owner. The audit is kept append-only by a trigger, which the dump holds and the
restore puts back with the table. It is not a role's right, so no second role has to be made
for it.

**`--role` is for a restore run by another role**, a Postgres superuser for one. Without
it everything restored would belong to that role, and the server could read none of it.
`pg_restore --no-owner --role=<role>` sets the role first, and gives the same owners as the
commands above.

**The model cache needs no restore**: a model missing from it is pulled again by its pinned
commit. Its folder must still stand and be the account's, empty or not. The server's unit
lays the default one; a folder `model_cache` names is yours to make.

### Moving a store later

The catalog names no path, so a store moves by a systems step: stop the server, move the
folder, set or unset its setting in the config, and start the server.

### Putting a new release on

Weaver Web holds the only copy of every trace. In a release without the mend of issue #644, a
restart of Weaver Web, a trace store that refuses writes and a restart of the agent's appliance
can, all three together, cut a stored file to nothing. So, in this order:

1. See that no agent has an open alert "trace store refuses writes". Where one stands, mend the
   disk first and wait for "the trace store takes writes again" in the server's log. Until then
   restart neither the appliance nor its admin service.
2. See that the disk that holds the trace store has room.
3. Unload the agents. Their runs have then ended, and no run's file is open.
4. Take a backup, as above, and put the new release on.
5. Load each agent once before its appliance is restarted.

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

Before you start the new release, in this order:

1. **Stage the units again and place them**, then run `systemctl daemon-reload`. The stage
   now renders the dump's units and the authority's init unit, and the parameter file needs
   `[server] database`. The new server's unit is the one that lays the directories under
   `/var/lib/weaver`. Under the old unit a config that names neither path finds no
   directory there: the new release refuses to start, and the unit starts it again every 5
   seconds without end.
2. **Give the data its room**, one of:
   - **Set the paths.** Name `model_cache` and `trace_store` in the server's config, each a
     directory on storage sized for it that the server's account can write.
   - **Lay the drive.** Mount a drive sized for both at `/var/lib/weaver` (see "Two
     layouts" above).
3. **Start the server.** Where an authority already stands, do not start the init unit: it
   refuses and changes nothing.
