// **The Loop page's columns** (Spec 6.3; the unified design's child 3 of
// 2026-12-04). Each 16px gap resizes the column beside it, the board giving
// or taking the difference: a drag, the arrow keys 16px at a time, and Home
// or a double-click for the column's default. Dragging a side column (Build,
// Contract or Details) below its floor folds it to its rail, and
// dragging the gap beside a rail outward reopens the column at its floor;
// the Claude column never folds. Each change is drawn at once, a width as
// the grid's custom property and a fold as the page's class, and
// kept by the one write, `POST /loop/columns`, which the server draws on the
// next page as a stylesheet. Served under `script-src 'self'`; no inline
// script, no other request, nothing stored in the browser. With no script
// the gaps stand still and the page keeps its fold and open forms.
// **The Prepare state page's Claude Code panel** resizes by its gap too
// (the Prepare console, 2026-12-11), its three panes giving or taking the
// difference as the board does, its width kept apart from the Loop page's.

const page = document.querySelector(".loop-page, .prepare-page");
const grid = document.querySelector(".loop-grid, .prepare-grid");
const board = document.getElementById("board") || document.getElementById("prepare-panes");

// Each column's custom property, floor and ceiling (the server's own,
// `surfaces::columns`), whether it folds, and which way a drag grows it.
const COLUMNS = {
  left: { prop: "--loop-left-w", floor: 360, ceiling: 960, folds: true, grows: 1, id: "loop-left" },
  contract: { prop: "--loop-contract-w", floor: 480, ceiling: 1200, folds: true, grows: -1, id: "loop-contract" },
  details: { prop: "--loop-details-w", floor: 360, ceiling: 960, folds: true, grows: -1, id: "loop-details" },
  claude: { prop: "--claude-w", floor: 892, ceiling: 1600, folds: false, grows: -1, id: "strip" },
  "prepare-claude": { prop: "--claude-w", floor: 892, ceiling: 1600, folds: false, grows: -1, id: "claude" },
};
// The board never goes below its floor; a key moves a gap one step; a drag
// this far under a column's floor folds it.
const BOARD_FLOOR = 1200;
const STEP = 16;
const FOLD_UNDER = 48;
// How long after the last key the change is kept, so a held key posts once.
const KEEP_AFTER_MS = 400;

if (page && grid && board) {
  const folded = (name) => page.classList.contains(`fold-${name}`);
  const widthOf = (column) => {
    const node = document.getElementById(column.id);
    return node ? Math.round(node.getBoundingClientRect().width) : column.floor;
  };
  const boardWidth = () => Math.round(board.getBoundingClientRect().width);
  // The widest a column may be now: its ceiling, and no wider than the
  // board can give while keeping its floor.
  const widest = (column, from, boardFrom) =>
    Math.max(column.floor, Math.min(column.ceiling, from + boardFrom - BOARD_FLOOR));

  // **The one write**: the change posted through htmx, which answers 204.
  const keep = (values) => {
    if (!window.htmx) return;
    window.htmx.ajax("POST", "/loop/columns", { values, swap: "none" });
  };

  const draw = (gap, column, width) => {
    grid.style.setProperty(column.prop, `${width}px`);
    gap.setAttribute("aria-valuenow", String(width));
  };
  const fold = (name) => page.classList.add(`fold-${name}`);
  const open = (gap, name, column) => {
    page.classList.remove(`fold-${name}`);
    draw(gap, column, column.floor);
  };

  for (const gap of grid.querySelectorAll(".loop-gap[data-column]")) {
    const name = gap.dataset.column;
    const column = COLUMNS[name];
    if (!column) continue;
    gap.setAttribute("aria-valuemin", String(column.floor));
    gap.setAttribute("aria-valuemax", String(column.ceiling));
    gap.setAttribute("aria-valuenow", String(widthOf(column)));

    // **A drag**: the width follows the pointer within the bounds; under
    // the floor a side column folds, and from a rail an outward drag opens.
    let held = null;
    gap.addEventListener("pointerdown", (event) => {
      if (event.button !== 0) return;
      event.preventDefault();
      cancelKeep();
      held = {
        id: event.pointerId,
        x: event.clientX,
        from: widthOf(column),
        board: boardWidth(),
        wasFolded: column.folds && folded(name),
        width: null,
      };
      gap.setPointerCapture(event.pointerId);
      gap.classList.add("held");
    });
    gap.addEventListener("pointermove", (event) => {
      if (!held || event.pointerId !== held.id) return;
      const moved = (event.clientX - held.x) * column.grows;
      if (held.wasFolded) {
        if (moved > STEP && folded(name)) open(gap, name, column);
        else if (moved <= STEP && !folded(name)) fold(name);
        return;
      }
      const wanted = held.from + moved;
      if (column.folds && wanted < column.floor - FOLD_UNDER) {
        fold(name);
        held.width = null;
        return;
      }
      if (column.folds) page.classList.remove(`fold-${name}`);
      held.width = Math.min(widest(column, held.from, held.board), Math.max(column.floor, Math.round(wanted)));
      draw(gap, column, held.width);
    });
    const release = (event) => {
      if (!held || event.pointerId !== held.id) return;
      const was = held;
      held = null;
      gap.classList.remove("held");
      if (gap.hasPointerCapture(event.pointerId)) gap.releasePointerCapture(event.pointerId);
      if (column.folds && folded(name) !== was.wasFolded) {
        keep(folded(name) ? { fold: name } : { open: name, [name]: String(column.floor) });
      } else if (was.width !== null && was.width !== was.from) {
        keep({ [name]: String(was.width) });
      }
    };
    gap.addEventListener("pointerup", release);
    gap.addEventListener("pointercancel", release);

    // **A key's change waits to be kept**; a reset or a drag after it
    // supersedes it, so its write never lands after theirs.
    let keepTimer = null;
    const cancelKeep = () => {
      clearTimeout(keepTimer);
      keepTimer = null;
    };

    // **The default back**: a double-click, or Home with the gap focused.
    // The default is the page root's own value, drawn on the grid, since a
    // width this browser kept is the saved stylesheet's on the grid and
    // stands until the next page.
    const reset = () => {
      cancelKeep();
      const fallback = getComputedStyle(document.documentElement).getPropertyValue(column.prop).trim();
      if (fallback) grid.style.setProperty(column.prop, fallback);
      else grid.style.removeProperty(column.prop);
      gap.setAttribute("aria-valuenow", String(widthOf(column)));
      keep({ reset: name });
    };
    gap.addEventListener("dblclick", (event) => {
      event.preventDefault();
      reset();
    });

    // **The keys**: the arrows move the gap one step, within the bounds and
    // never folding; outward from a rail they open the column.
    gap.addEventListener("keydown", (event) => {
      if (event.altKey || event.ctrlKey || event.metaKey) return;
      if (event.key === "Home") {
        event.preventDefault();
        reset();
        return;
      }
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
      event.preventDefault();
      const moved = (event.key === "ArrowRight" ? STEP : -STEP) * column.grows;
      if (column.folds && folded(name)) {
        if (moved > 0) {
          cancelKeep();
          open(gap, name, column);
          keep({ open: name, [name]: String(column.floor) });
        }
        return;
      }
      const from = widthOf(column);
      const width = Math.min(widest(column, from, boardWidth()), Math.max(column.floor, from + moved));
      if (width === from) return;
      draw(gap, column, width);
      clearTimeout(keepTimer);
      keepTimer = setTimeout(() => keep({ [name]: String(width) }), KEEP_AFTER_MS);
    });
  }
}
