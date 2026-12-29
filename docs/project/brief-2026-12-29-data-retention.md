# Brief: data retention

From the Planner, 2026-12-29. For the WeaverWeb Executor.

**Why.** Every run of every agent is kept for ever as a loose file. The operator ruled on
2026-12-29 that old traces are packed and sealed to a save point, that a person may delete a
pack, and that the time counts whole days with one day as the shortest.

**What.** Section 7.13 of the Spec, in these acts, each a draft of its own:

| Number | What | Waits for |
|---|---|---|
| 0 | The Spec's section 7.13 | nothing |
| 1 | One function that gives a run's bytes, and every reader through it | 0 |
| 2 | The list of save points, read from new lines and once from old traces | 0 |
| 3 | The pack: its file, its manifest, its checks, with the compression measured | 1, 2 |
| 4 | The connector's side of the ask of admin | WeaverAgent's contract, and the Planner's word |
| 5 to 7 | The job, the pages, deleting a pack, the warnings at a load | 3, 4 |

**The rules of the work**

- No line of a trace is ever in neither place. The loose file goes last.
- A stop after any step is finished or taken back by the next start, and a test stops there.
- No connector's code changes before the connectors' move is through.
- Which program compresses is chosen in number 3 from a measurement on one real long talk. If
  zstd leaves half or less of what gzip leaves, it is zstd, and else gzip.
