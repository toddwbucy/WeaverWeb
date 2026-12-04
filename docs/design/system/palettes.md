# The palette, 2026-12-04

The six themes of 2026-11-06 (Slate the default, Graphite, Umber, Chalk, Mist and Paper) were
replaced on 2026-12-04 by the unified design that Weaver Web shares with the suite's other
screens: Floorplan's dark and light, by Todd's ruling that "the Slate scheme goes, Floorplan's is
much better". The six themes and their measurements are in git's history. A stored choice of one
of them reads as the theme of its kind: `slate`, `graphite` and `umber` as Dark, `chalk`, `mist`
and `paper` as Light.

`tokens.json` is the unified design's tokens and holds every value; `tokens.css` carries the ones
the grammar draws, with Weaver Web's role names as aliases. The rules are in the brand book,
`README.md`, under Color.

## The roles and their values

| role | unified token | dark | light |
| --- | --- | --- | --- |
| `bg` | `bg` | `#0f0f0f` | `#f3f3f1` |
| `panel` | `surface` | `#191919` | `#ffffff` |
| `inset` | `raise` | `#232323` | `#ebebe8` |
| `line` | `hair-2` | `rgba(255, 255, 255, .1)` | `rgba(0, 0, 0, .15)` |
| `line-soft` | `hair` | `rgba(255, 255, 255, .06)` | `rgba(0, 0, 0, .09)` |
| `fg` | `text` | `#ececec` | `#161616` |
| `dim` | `text-2` | `#b4b4b4` | `#3f3f3f` |
| `faint` | `text-3` | `#8b8b8b` | `#595959` |
| `accent` | `ring` | `rgba(255, 255, 255, .88)` | `rgba(0, 0, 0, .85)` |
| `accent-soft` | `focus` | `rgba(255, 255, 255, .16)` | `rgba(0, 0, 0, .14)` |
| `ok` | `ok` | `#6fd7a8` | `#1a8a5b` |
| `hold` | `sev-medium` | `#f0c36b` | `#946000` |
| `fail` | `sev-high` | `#f28b8b` | `#c94a4a` |
| (none) | `blocked` | `#e07a2a` | `#96410f` |
| (the primary's fill) | `on` | `#ececec` | `#161616` |
| (the primary's text) | `on-text` | `#0f0f0f` | `#fff` |

`line`, `line-soft`, `accent` and `accent-soft` are the theme's ink at low alpha, never a fixed
tint. There is no brand hue: the primary button is the ink itself.

## Measured

Computed from `tokens.json` with WCAG's contrast ratio, a tint laid over `surface` first. A
status word is its word role: the status color in dark, its text color (`ok-text`, `warn-text`,
`err-text`) in light, where `ok`, `sev-medium` and `sev-high` sit under 4.5:1 on `surface`. The
test `text_and_every_status_word_stand_at_4_5_to_1_in_both_themes` in `src/surfaces/mod.rs`
holds every pair below to its floor.

| measured pair | floor | dark | light |
| --- | --- | --- | --- |
| text on surface | 4.5 | 14.9 | 18.1 |
| text-2 on surface | 4.5 | 8.5 | 10.5 |
| text-3 on surface | 4.5 | 5.2 | 7.0 |
| ok word on surface | 4.5 | 10.0 | 7.6 |
| hold word on surface | 4.5 | 10.7 | 8.5 |
| fail word on surface | 4.5 | 7.4 | 6.6 |
| blocked on surface | 4.5 | 5.8 | 6.9 |
| ok word on its tint | 4.5 | 8.6 | 6.5 |
| hold word on its tint | 4.5 | 9.1 | 7.5 |
| fail word on its tint | 4.5 | 6.3 | 5.7 |
| blocked on its tint | 4.5 | 5.0 | 5.9 |
| on-text on on | 4.5 | 16.2 | 18.1 |
| ring on surface | 3.0 | 13.8 | 15.1 |

In light, six kind and method colors of the unified tokens (`m-GET`, `m-PUT`, `n-data`,
`n-library`, `n-script`, `n-worker`) and `ok` sit between 3.9:1 and 4.4:1 on `surface`; they are
kept for dots, lines and edges, never for text.
