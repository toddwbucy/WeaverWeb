# Brief, 2026-12-07: the look

**The operator's word of 2026-12-07:** all of Weaver Web is brutal in its squareness; rounded
corners and a more liberal use of the highlight are in order. Walks of the Loop page found it
short of colour. The operator preapproved the plan below the same day and judges the built
change live on the test host before it merges.

**The scope is the look alone**: styles, a little markup and the one reading the Loop page
already makes. No page changes what it does, no workflow changes, no route, store, migration
or script changes. The design's rules hold: neutral panes, solid ink, hue only where it carries
meaning, status colours only beside their words.

## What changes

1. **Parts and lines in colour.** The Floorplan design's kind colours (`tokens.json`'s `n-`
   for a part, `k-` for a line, already in the design system, not yet in the stylesheet) on the
   Loop board, strokes only, each beside its word:

   | On the board | Kind | Dark | Light |
   |---|---|---|---|
   | the gate | `n-route` | #7aa7ff | #2f6fe0 |
   | the decoder | `n-service` | #b49cff | #7a5ad8 |
   | state | `n-data` | #63d2b8 | #0f8a76 |
   | the trace | `n-external` | #e3a6f0 | #a24dbb |
   | an object or drawn card (its symbol) | `n-script` | #f5a66b | #c06a1d |
   | an object's legs and arrowhead (the default loop's gate to decoder) | `k-rpc` | #8f9bff | #4450cf |
   | the stored prompt to the front at load | `k-data` | #63d2b8 | #0b7f6b |
   | state teed off the trace | `k-event` | #f19ac7 | #c43a85 |

   The frame, the grid and every word stay neutral. The Pieces box gains a row of the lines,
   each swatch beside its word, so the board carries its legend.
2. **A thing in flight.** One modifier, `flight`, on the existing hold mark: its border in
   `hold` and its dot breathing, still under a preference for reduced motion; no new hue. A
   Claude Code turn running, an install pending, a download queued or running, the copy onto
   the models disk, and an ask being placed carry it. It stops when the page draws the end.
3. **The selected state.** The ring over every kind, 3px (wider than any unselected line), a
   halo in the ring and the label bold, so a selection reads at any screen width and not by
   hue alone. Hover is a width change, never a hue change.
4. **Connections.** The Loop page's head carries admin-con and gate-con as status marks, each
   its name and word in the agent page's hues, from the reading the gate's panel already
   makes. The unavailable banner takes the hold tint and a hold dot beside its words.
5. **Folding panels as cards.** Each box of a side column is a card (`r-card`, 20px), the
   column's ground showing `space-3` between them.
6. **Corners on every page.** `tokens.json`'s radius enters the stylesheet: `r-ctl` 12px,
   `r-card` 20px, `r-panel` 24px. `radius-sm` and `radius-md` become their aliases, so every
   pane on every page goes from 10px to 20px in one place. Every `border-radius` names a token.

## Acceptance

The gates green with the database set; a test for each claim above with its perturbation; the
brand book (`docs/design/system/README.md`) saying what the stylesheet now does; one draft pull
request to `main`, under 100 files; a test release for the operator's walk.
