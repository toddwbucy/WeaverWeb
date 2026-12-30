// **The Prepare state page's Claude Code panel** (Spec 6.3, 6.4). The 16px
// gap beside it resizes it, the panes giving or taking the difference: a
// drag, the arrow keys 16px at a time, and Home or a double-click for the
// default. Each change is drawn at once, as the grid's custom property, and
// kept by the one write, `POST /loop/columns`, which the server draws on the
// next page as a stylesheet. Served under `script-src 'self'`; no inline
// script, no other request, nothing stored in the browser. With no script
// the gap stands still.

const grid = document.querySelector(".prepare-grid");
const panes = document.getElementById("prepare-panes");

// The panel's custom property, floor and ceiling (the server's own,
// `surfaces::columns`), and which way a drag grows it.
const COLUMNS = {
  "prepare-claude": { prop: "--claude-w", floor: 892, ceiling: 1600, grows: -1, id: "claude" },
};
// The panes never go below their floor; a key moves the gap one step.
const PANES_FLOOR = 1200;
const STEP = 16;
// How long after the last key the change is kept, so a held key posts once.
const KEEP_AFTER_MS = 400;

if (grid && panes) {
  const widthOf = (column) => {
    const node = document.getElementById(column.id);
    return node ? Math.round(node.getBoundingClientRect().width) : column.floor;
  };
  const panesWidth = () => Math.round(panes.getBoundingClientRect().width);
  // The widest the panel may be now: its ceiling, and no wider than the
  // panes can give while keeping their floor.
  const widest = (column, from, panesFrom) =>
    Math.max(column.floor, Math.min(column.ceiling, from + panesFrom - PANES_FLOOR));

  // **The one write**: the change posted through htmx, which answers 204.
  const keep = (values) => {
    if (!window.htmx) return;
    window.htmx.ajax("POST", "/loop/columns", { values, swap: "none" });
  };

  const draw = (gap, column, width) => {
    grid.style.setProperty(column.prop, `${width}px`);
    gap.setAttribute("aria-valuenow", String(width));
  };
  for (const gap of grid.querySelectorAll(".loop-gap[data-column]")) {
    const name = gap.dataset.column;
    const column = COLUMNS[name];
    if (!column) continue;
    gap.setAttribute("aria-valuemin", String(column.floor));
    gap.setAttribute("aria-valuemax", String(column.ceiling));
    gap.setAttribute("aria-valuenow", String(widthOf(column)));

    // **A drag**: the width follows the pointer within the bounds.
    let held = null;
    gap.addEventListener("pointerdown", (event) => {
      if (event.button !== 0) return;
      event.preventDefault();
      cancelKeep();
      held = {
        id: event.pointerId,
        x: event.clientX,
        from: widthOf(column),
        panes: panesWidth(),
        width: null,
      };
      gap.setPointerCapture(event.pointerId);
      gap.classList.add("held");
    });
    gap.addEventListener("pointermove", (event) => {
      if (!held || event.pointerId !== held.id) return;
      const moved = (event.clientX - held.x) * column.grows;
      const wanted = held.from + moved;
      held.width = Math.min(widest(column, held.from, held.panes), Math.max(column.floor, Math.round(wanted)));
      draw(gap, column, held.width);
    });
    const release = (event) => {
      if (!held || event.pointerId !== held.id) return;
      const was = held;
      held = null;
      gap.classList.remove("held");
      if (gap.hasPointerCapture(event.pointerId)) gap.releasePointerCapture(event.pointerId);
      if (was.width !== null && was.width !== was.from) {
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

    // **The keys**: the arrows move the gap one step, within the bounds.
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
      const from = widthOf(column);
      const width = Math.min(widest(column, from, panesWidth()), Math.max(column.floor, from + moved));
      if (width === from) return;
      draw(gap, column, width);
      clearTimeout(keepTimer);
      keepTimer = setTimeout(() => keep({ [name]: String(width) }), KEEP_AFTER_MS);
    });
  }
}
