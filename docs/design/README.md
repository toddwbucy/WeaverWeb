# The frontend design

This directory holds the design system of the Weaver Web pages, under `system/`, and the
elections of the first drawing that still hold. That drawing, a canvas of 2026-09-30 with
six surfaces, showed an earlier look and left the tree on 2027-01-02; it stands in the
repository's history under `docs/design/canvas/`.

## Elections made in the drawing

- **One look, a research instrument.** Since 2026-12-04 the look is the unified design
  Weaver Web shares with the suite's other screens: Atkinson Hyperlegible Next for text
  and Atkinson Hyperlegible Mono for every identifier, token, position and tuple value,
  served from the binary, nothing under 14px; Floorplan's dark and light, Dark the
  default, with no brand hue, the primary button the ink itself (`system/README.md`).
  Green, amber and red belong to status, each always carrying its word, and a blocker has
  its own color with the word "Blocked". No gradients, no emoji, no icon fonts.
- **Absence is a word, never a blank.** The Spec's section 6 rule is drawn as a dashed
  outline pill carrying one of four words: `absent` (the record did not carry the
  member), `no run` (a staged value that never produced a run), `not served` (a seam
  with no party yet, today the classifier's labels and the full map), `uncomputable`
  (the SPU's identity sentinel). A stub-answered connector shows as a `stub` badge in
  the header of every surface. Surprisal on a prefix where its election did not stand
  is drawn as a hatched column, not a zero bar.
- **Dark mode, both ways.** The header of every surface carries an auto / light / dark
  control. Auto follows the browser's `prefers-color-scheme`; light or dark is an
  override kept in a cookie of the browser's own, which the server reads as it draws, so a
  page never flashes the wrong theme on load. The dark palette keeps each color's role and
  lightness order: the two series still differ in lightness, primary buttons flip to a light
  fill with dark text, and the absence pill keeps its dashed outline. The hex values are in
  `system/palettes.md`.
- **A chip is a query.** Record's filter chips are clauses; clearing one widens the
  list in place. No surface exists only as a pre-applied chip.
- **A verb that does not apply is disabled, not hidden.** Load state is admin's own
  word over the client, never inferred from the link being up.
- **The session pill says what the gate can prove.** `claimed, not proven`, until the
  credential model lands.

## The design system, 2026-11-06

The design session of 2026-11-06, the design seat with the operator and the architecture
seat, produced the design system: tokens, the brand book, the pane grammar, the stage rail
across the eight lifecycle stages, the marks and controls, and two proofs that the grammar
holds, the Declare diagram for an unbuilt stage and the Observe pane set for a built one.
The rulings it took are recorded in `weaver-web-PRD` section 3.0. The files are the record
and sit under `system/`, laid out as the artifact keeps them:

| path | what |
| --- | --- |
| `system/README.md` | the brand book: the first principle, the standing positions as mechanisms, color, type, spacing, the pane grammar, navigation across the eight stages, marks, controls |
| `system/tokens.json` | the unified design's tokens of 2026-12-04: its dark and light colors with Weaver Web's role names as aliases, the fonts, the type scale, spacing, radius, shadow and size (its five non-ASCII sample characters written as JSON escapes) |
| `system/tokens.css` | the tokens the grammar draws as CSS custom properties, the file `components/bundle.css` imports: the four `@font-face` rules, the dark and light color blocks as `tokens.json` holds them, the role aliases, and the type, spacing, radius and size tokens |
| `system/palettes.md` | the palette of 2026-12-04, every role's values and every measured contrast pair |
| `system/stages.md` | the eight stages pane by pane, each with its backing on 2026-11-07 |
| `system/declare.md` | Declare, the Workbench's steps from Pair to Build: what each step asks and the rules they share |
| `system/components/` | the pane grammar's stylesheet (`bundle.css`, served with `tokens.css` as `assets/surfaces/instrument.css`) and one preview with guidelines per piece: Cover, Masthead, StageRail, Marks, Controls, Pane, Workspace, ObservePane, LoopPage. A preview opened from the tree draws in the system's fallback faces, since the fonts are served at `/assets/fonts/` |

The working copies are two private artifacts, shared from their own pages:

    the design system      https://claude.ai/artifact/LSyMXnKexZfsX7EAWnNj97
    the palette comparison https://claude.ai/artifact/VPCENsZE1rkKvbnGDbt3on

The comparison shows each theme on the Observe pane set and the Declare diagram side by
side, with the two proposals not chosen, Carbon and Frost, kept for the record.
