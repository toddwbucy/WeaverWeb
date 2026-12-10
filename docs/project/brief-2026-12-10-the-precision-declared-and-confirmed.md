# Brief: the precision declared and confirmed, Weaver Web's side

From the Planner, 2026-12-10. For the WeaverWeb Executor. Weaver Web's side of
`toddwbucy/WeaverAgent#750` ("the precision declared and confirmed"), read at its head
`d91918c9c48d96d546c3052b2dd3cb36d91b8cde`, and the one reader change of
`toddwbucy/WeaverAgent#751`, merged as `c2909a8716de56a87c58226c5ea47b29dcaa8cbd`.

## Why now

WeaverAgent #750 is in its last review rounds, and every round since its fourth has only
reworded the check's stated limits, none changing what Weaver Web builds. So this act
builds against #750's head, and its pull requests stay in draft until #750 merges. Then
#750 as merged is diffed against the head built on, and any drift is fixed before a
pull request leaves draft. #751 is merged.

## Read first

- WeaverAgent #750 at the head above: the pull request's "Required of WeaverWeb" section
  (five items), `weaver-admin-operator-contract` section 8.13 (`check_model`),
  `weaver-admin-Spec` section 4 (the check's steps and its trust boundary),
  `weaver-types-Spec` (`ModelChecked`, `ModelMismatch`, `ModelUnread`), and the decode
  binding's `sha256` and `file-type` members.
- WeaverAgent #751 as merged, its WeaverWeb item: the reader of finished records takes
  `tag` and `round` as per-generation facts.

## What to build

1. **admin-con speaks version 5** of the operator contract: the `check_model` ask, the
   sixteen grants, and the fake service taking the ask with a configured answer.
   `ModelChecked` is `{ file_type, files, artifact }`, where `files` is the count of files
   confirmed. It carries no digests, because of the root program's 64 KiB bound.
2. **The declaration writer** puts `sha256` and `file-type` in the serving decode binding.
   `sha256` is one digest, or a list for a split or a directory: the value the download
   checked against Hugging Face for a large-file-storage file, and Weaver Web's own digest
   over the bytes for any other file. `file-type` is the precision the operator chose,
   from the closed list. The classify and STE100 bindings carry neither.
3. **The pull lays the artifact under the model mount** as regular files, or as relative
   links that stay on the mount, owned and writable by neither the agent's account nor its
   groups. No absolute link, no link off the mount, no second hard link. **The duty:**
   from the end of the pull until the first load, the console changes nothing along any
   path the check resolves: no file, no directory entry and no link, by writing, renaming,
   linking or removing. Every code path that could touch the model directory in that
   window (a re-pull, a cleanup, a cache move, a retry) is found, made to respect it, and
   named.
4. **The pairing's Confirm step asks `check_model`** after the pull, with the declaration
   naming the model, and before the first load, with the agent down. It goes on only on
   `ModelChecked` at exit 0. On `ModelMismatch` it refuses and shows the operator the
   check, the declared value and the value found. Every other answer refuses the pairing.
   **The ask is long:** one full read of the base, about 58.6 GB for a 30B model at 16
   bits. Its time bound allows that, and the page shows the operator that the check is
   running, not frozen.
5. **The contract copy**, where Weaver Web keeps one, takes section 8.13 and the version 5
   sites.
6. **From #751:** the reader of finished records takes `tag` and `round` as
   per-generation facts, like the derived seed, so a second-rule run of more than one
   generation is not named a defect.

## How

- Plan first: the acts as a stack of draft pull requests (the base aimed at `main`, the
  children at the base, each under 100 files), the tests each adds, and any question that
  needs a ruling. Then child 1 starts, unless a question blocks it.
- Tests: each refusal path of item 4 against the fake (mismatch, unread, another refusal,
  a fault, and a long-running ask), the declaration's two members in item 2, and item 6's
  multi-generation case. One test suite at a time.
- The repository is public: no host names, paths outside the repository, accounts or
  credentials in any pull request, issue or commit.
