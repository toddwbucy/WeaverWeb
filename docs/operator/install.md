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
agent's trace into `/var/lib/weaver/trace`.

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

The server's unit lays every directory at each start, owned by the server's account
(`StateDirectory=`), on the drive or on the root disk alike. Nothing needs to be made by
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

### The daily dump

The install lays `weaver-web-dump.service` and `weaver-web-dump.timer`. Once a day the
timer runs `pg_dump -Fc` as the server's own account, which the database admits by peer
authentication with no password, into `/var/lib/weaver/state/database/`. Each dump is named
`weaver-web-<UTC time>.dump`, written under a name of its own and renamed into place once
whole, and the newest seven are kept. A day missed while the machine was off is dumped at
its next start.

The dump is an offer, not a check. Nothing in Weaver Web reads whether it ran. To take the
database another way, disable the timer:

```sh
systemctl disable --now weaver-web-dump.timer
```

Your backup then takes the database by its own means, at the same point in time as
`trace/`.

### The first start

The server refuses to start where no authority stands, and the directories are made only
when the server's unit starts. So the first start runs in this order:

1. Mount the drive at `/var/lib/weaver`, where one is used.
2. Start `weaver-web.service` once. The service manager makes the directories, and the
   server refuses to start, naming the authority's path. Stop the unit.
3. Run `weaver-web --config <config root>/config.toml authority init` as the server's
   account.
4. Enable and start `weaver-web.service` and `weaver-web-dump.timer`.

### Restoring

Restore `trace/` and the dump from the same point in time, in this order:

1. Stop `weaver-web.service` and `weaver-web-dump.timer`.
2. Restore `/var/lib/weaver/trace/` and `/var/lib/weaver/state/` from one point in time.
3. Restore the store from the dump of that point into an empty database of the server's,
   with `pg_restore`, as the server's account.
4. Start `weaver-web.service`, then the timer.

The model cache needs no restore: a model missing from it is pulled again by its pinned
commit.

### Moving a store later

The catalog names no path, so a store moves by a systems step: stop the server, move the
folder, set or unset its setting in the config, and start the server.
