// The agent page's columns (Spec 6.3, act 3a; the floorplan-weaver hub's
// columns, the operator's word of 2026-12-15). At the full width the ring
// keeps the middle, never folds and takes the difference, down to its
// floor; each side column, the tables column, the Details column (act 3b)
// and the agent's chat, stands left or right of it in the order the person
// keeps. The Details column stands as its rail while the selection names no
// entry and no row, whatever its kept fold (`data-empty`), with no gap. A side column moves
// by dragging its title to another place, or by its two move forms; it is
// resized by the 16px gap beside it, toward the ring, dragged or with the
// arrow keys 16px at a time, Home putting back its default width; under its
// floor it folds to its 44px rail, and from the rail the widening key or
// a drag opens it again. On a window too narrow for what is kept, the side
// columns give way: first down to their floors, then folded to rails, the
// least recently opened first, the one opened last keeping its width until
// the others have folded. Giving way is drawn and never kept.
//
// Each change is drawn at once, as the custom properties the stylesheet
// reads (--ring-order, --ring-col-w) and the fold's class, and kept by the
// one write, POST /agent-page/columns, through htmx, which the server keeps
// per person and draws on the next page. The writes go one at a time, in
// the order made, and a width the arrow keys set is sent before any later
// change; a write the server did not answer 2xx is said on the page, and
// nothing more is sent until the page is drawn again (the Planner's review
// of #454). Below the full width (act 3c) the stylesheet draws one side
// column standing beside the ring and the others as rails opening drawers
// through the browser's popover, no script needed; this module keeps the
// standing column as the server names it after a fold or an opening, and
// closes a drawer when the row is drawn. Served under script-src 'self'; no
// inline script, no other request, nothing stored in the browser. With no
// script the forms post and the page is drawn again, at the kept widths.
const WRITE = "/agent-page/columns";
const FLOOR = 320;
const CEILING = 4096;
const RAIL = 44;
const GAP = 16;
const STEP = 16;
// The side columns never opened give way first, in this order: the chat,
// then the list, the selected row's form last.
const GIVE_WAY = ["chat", "tables", "details"];
const SIDES = ["tables", "details", "chat"];
// How long after the last key a width is kept, so a held key posts once.
const KEEP_AFTER_MS = 400;

// **The layout as numbers**, no page needed: each side column's width and
// fold at a row `total` px wide, from what is kept. A column folded stands
// as its rail; the others first go down to their floors, then fold, the
// least recently opened first, until the ring has its floor; the one opened
// last goes down to its floor only once the others have folded, and never
// folds itself.
const laidOut = (total, kept, ringFloor) => {
  const sides = {};
  for (const id of SIDES) {
    sides[id] = kept.folded[id]
      ? { width: RAIL, folded: true }
      : { width: Math.max(FLOOR, kept.widths[id]), folded: false };
  }
  let ring = total - SIDES.length * GAP - SIDES.reduce((sum, id) => sum + sides[id].width, 0);
  const opened = kept.opened.filter((id) => SIDES.includes(id));
  const order = [...GIVE_WAY.filter((id) => !opened.includes(id)), ...opened];
  const lastId = opened.length ? opened[opened.length - 1] : null;
  const last = lastId && !sides[lastId].folded ? lastId : null;
  const others = order.filter((id) => id !== last);
  const give = (id) => {
    const s = sides[id];
    if (s.folded || ring >= ringFloor || s.width <= FLOOR) return;
    const take = Math.min(s.width - FLOOR, ringFloor - ring);
    s.width -= take;
    ring += take;
  };
  for (const id of others) give(id);
  for (const id of others) {
    if (ring >= ringFloor) break;
    const s = sides[id];
    if (!s.folded) {
      ring += s.width - RAIL;
      s.width = RAIL;
      s.folded = true;
    }
  }
  if (last) give(last);
  return { sides, ring };
};

// **The side column standing open beside the ring below the full width**
// (act 3c), as the server names it (`Layout::standing`): the Details column
// while it holds an entry or a row, else the one opened last and not
// folded, then those never opened, the one giving way last first.
const standing = (kept, detailsOpen) => {
  if (detailsOpen) return "details";
  const never = [...GIVE_WAY].reverse().filter((id) => !kept.opened.includes(id));
  const found = [...kept.opened].reverse().concat(never).find((id) => id !== "details" && !kept.folded[id]);
  return found || null;
};
// A drawer open now (the browser's popover); none where it has no popover.
const drawerOpen = (column) => {
  try {
    return column.matches(":popover-open");
  } catch {
    return false;
  }
};

const grid = document.querySelector(".ring-grid");
const columns = grid
  ? {
      ring: grid.querySelector('[data-col="ring"]'),
      tables: grid.querySelector('.ring-col[data-col="tables"]'),
      details: grid.querySelector('.ring-col[data-col="details"]'),
      chat: grid.querySelector('.ring-col[data-col="chat"]'),
    }
  : null;
if (columns && columns.ring && SIDES.every((id) => columns[id])) {
  const field = (form, name) => {
    const input = form.querySelector(`input[name="${name}"]`);
    return input ? input.value : "";
  };
  const first = grid.querySelector("form.col-act");
  const back = first ? { agent: field(first, "agent"), query: field(first, "query") } : {};
  const ringFloor = Number(grid.dataset.ringFloor) || 640;
  const gaps = {};
  const defaults = {};
  for (const id of SIDES) {
    gaps[id] = columns[id].querySelector(".col-gap");
    defaults[id] = Number(gaps[id] && gaps[id].dataset.default) || FLOOR;
  }
  // **What is kept**, as the page was drawn with it, changed as the person
  // changes it.
  const kept = {
    order: (grid.dataset.order || "ring,tables,details,chat").split(","),
    widths: {},
    folded: {},
    opened: (grid.dataset.opened || "").split(",").filter((id) => SIDES.includes(id)),
  };
  for (const id of SIDES) {
    kept.widths[id] = Number(gaps[id] && gaps[id].getAttribute("aria-valuenow")) || defaults[id];
    kept.folded[id] = columns[id].classList.contains("folded");
  }
  const markOpened = (id) => {
    kept.opened = [...kept.opened.filter((x) => x !== id), id];
  };
  // The full width is the row the stylesheet marks (--ring-row); below it
  // nothing drags or gives way, and a drawer opens from a rail.
  const inRow = () => getComputedStyle(grid).getPropertyValue("--ring-row").trim() === "1";
  const detailsOpen = grid.hasAttribute("data-details");
  const rowWidth = () => {
    const style = getComputedStyle(grid);
    return grid.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
  };
  // **The one write**, through htmx, which answers 204: one at a time,
  // from the grid, each sent once the one before it was answered, so none
  // replaces another in htmx's queue. A write not answered 2xx says so on
  // the page and ends the writing.
  const unkept = document.getElementById("columns-unkept");
  let chain = Promise.resolve();
  let settle = null;
  let broken = false;
  grid.addEventListener("htmx:afterRequest", (event) => {
    if (event.target !== grid || !settle) return;
    const status = event.detail.xhr ? event.detail.xhr.status : 0;
    const done = settle;
    settle = null;
    done(status >= 200 && status < 300);
  });
  const send = (values) =>
    new Promise((resolve) => {
      settle = resolve;
      window.htmx
        .ajax("POST", WRITE, { source: grid, values: { ...back, ...values }, swap: "none" })
        .catch(() => {
          if (settle === resolve) {
            settle = null;
            resolve(false);
          }
        });
    });
  const keep = (values, onKept) => {
    if (!window.htmx || broken) return;
    chain = chain.then(async () => {
      if (broken) return;
      if (!(await send(values))) {
        broken = true;
        if (unkept) unkept.hidden = false;
      } else if (onKept) {
        onKept();
      }
    });
  };
  // **A width the arrow keys set**, sent once the keys rest, or at once
  // before any other change.
  let pending = null;
  const flush = () => {
    if (!pending) return;
    clearTimeout(pending.timer);
    const values = pending.values;
    pending = null;
    keep(values);
  };
  const later = (values) => {
    if (pending && pending.values.column !== values.column) flush();
    if (pending) clearTimeout(pending.timer);
    pending = { values, timer: setTimeout(flush, KEEP_AFTER_MS) };
  };
  // A side column's gap faces the ring: a column left of it grows as the
  // pointer moves right, one right of it as the pointer moves left.
  const grows = (id) => (kept.order.indexOf(id) < kept.order.indexOf("ring") ? 1 : -1);
  // **The layout drawn**: the order, each move form drawn off at its
  // edge, each column's side of the ring, and in the row each side column's
  // width and fold as laid out, giving way where the window is narrow.
  let shown = null;
  const draw = () => {
    kept.order.forEach((id, place) => columns[id].style.setProperty("--ring-order", String(place)));
    grid.dataset.order = kept.order.join(",");
    shown = inRow() ? laidOut(rowWidth(), kept, ringFloor) : null;
    for (const id of SIDES) {
      const column = columns[id];
      const place = kept.order.indexOf(id);
      const left = column.querySelector('button[data-to="left"]');
      const right = column.querySelector('button[data-to="right"]');
      if (left) left.disabled = place === 0;
      if (right) right.disabled = place === SIDES.length;
      column.dataset.side = grows(id) > 0 ? "left" : "right";
      if (shown) {
        column.classList.toggle("folded", shown.sides[id].folded);
        column.style.setProperty("--ring-col-w", `${shown.sides[id].width}px`);
      } else {
        column.classList.toggle("folded", kept.folded[id]);
        column.style.setProperty("--ring-col-w", `${kept.widths[id]}px`);
      }
      // The gap says the width drawn, which its keys start from; on a
      // rail, the kept width, said folded.
      if (gaps[id]) {
        const folded = shown ? shown.sides[id].folded : kept.folded[id];
        const width = shown && !folded ? shown.sides[id].width : kept.widths[id];
        gaps[id].setAttribute("aria-valuenow", String(width));
        if (folded) gaps[id].setAttribute("aria-valuetext", `Folded, ${width} pixels when open`);
        else gaps[id].removeAttribute("aria-valuetext");
      }
    }
    // Below the full width one side column stands beside the ring; at it
    // no drawer stays open over the row.
    const stands = standing(kept, detailsOpen);
    for (const id of SIDES) {
      columns[id].toggleAttribute("data-stands", id === stands);
      if (shown && drawerOpen(columns[id])) columns[id].hidePopover();
    }
  };
  // While a gap is held its preview is the column's width, so a resize of
  // the grid (the ring's drawing growing or shrinking under the drag) does
  // not draw the kept width back over it.
  let holding = false;
  draw();
  if (window.ResizeObserver) {
    new ResizeObserver(() => {
      if (!holding) draw();
    }).observe(grid);
  }
  // **A form's change** (a move one place, a fold or an opening) goes by
  // the one write with script, after any width the keys set and in turn
  // with every other change, and is drawn once the server kept it (a 2xx);
  // one not kept is said and ends the writing, the forms included. Without
  // script the form posts itself.
  grid.addEventListener(
    "submit",
    (event) => {
      const form = event.target;
      if (!(form instanceof HTMLFormElement) || !form.classList.contains("col-act") || !window.htmx) return;
      event.preventDefault();
      event.stopPropagation();
      const act = field(form, "act");
      const id = field(form, "column");
      if (broken || !SIDES.includes(id)) return;
      const values = {};
      for (const [name, value] of new FormData(form)) values[name] = String(value);
      flush();
      keep(values, () => {
        if (act === "move") {
          const at = kept.order.indexOf(id);
          const to = field(form, "to") === "left" ? at - 1 : at + 1;
          if (to < 0 || to > SIDES.length) return;
          [kept.order[at], kept.order[to]] = [kept.order[to], kept.order[at]];
        } else if (act === "fold") {
          kept.folded[id] = true;
        } else if (act === "open") {
          kept.folded[id] = false;
          markOpened(id);
        }
        // A held gap's preview stands; its release draws.
        if (!holding) draw();
      });
    },
    true,
  );
  // A width shown now, and how far a column may widen: by what the ring
  // has above its floor.
  const widthNow = (id) => (shown ? shown.sides[id].width : kept.widths[id]);
  const room = () => (shown ? Math.max(0, shown.ring - ringFloor) : 0);
  for (const id of SIDES) {
    const column = columns[id];
    // **A drag by the title**: dropped where the pointer is, among the
    // other three by their middles.
    const head = column.querySelector(".column-head[data-drag]");
    if (head) {
      let held = null;
      head.addEventListener("pointerdown", (event) => {
        if (event.button !== 0 || !inRow()) return;
        if (event.target.closest("button, a, input, textarea, form, .col-gap")) return;
        event.preventDefault();
        held = { id: event.pointerId };
        head.setPointerCapture(event.pointerId);
        column.classList.add("dragging");
      });
      const release = (event) => {
        if (!held || event.pointerId !== held.id) return;
        held = null;
        column.classList.remove("dragging");
        if (head.hasPointerCapture(event.pointerId)) head.releasePointerCapture(event.pointerId);
        if (event.type === "pointercancel") return;
        const others = kept.order.filter((w) => w !== id);
        const place = others.filter((w) => {
          const box = columns[w].getBoundingClientRect();
          return box.left + box.width / 2 < event.clientX;
        }).length;
        const next = others.slice();
        next.splice(place, 0, id);
        if (next.join(",") === kept.order.join(",")) return;
        flush();
        kept.order = next;
        draw();
        keep({ act: "arrange", order: kept.order.join(",") });
      };
      head.addEventListener("pointerup", release);
      head.addEventListener("pointercancel", release);
    }
    // **The gap**: a drag sets the width, held under what the ring can
    // give; under the floor the column folds, and a drag from the rail
    // opens it. Kept at the release.
    const gap = gaps[id];
    if (!gap) continue;
    let held = null;
    // A width asked drawn as it would be kept: under the floor, folded.
    const preview = (width) => {
      const folds = width < FLOOR;
      column.classList.toggle("folded", folds);
      column.style.setProperty("--ring-col-w", `${folds ? RAIL : width}px`);
      if (!folds) gap.setAttribute("aria-valuenow", String(width));
    };
    gap.addEventListener("pointerdown", (event) => {
      if (event.button !== 0 || !inRow()) return;
      event.preventDefault();
      flush();
      const from = widthNow(id);
      // From the rail a drag may always open the column at its floor, the
      // other column giving way to it.
      const most = Math.min(CEILING, Math.max(from + room(), from < FLOOR ? FLOOR : 0));
      held = { id: event.pointerId, x: event.clientX, from, most, width: null };
      holding = true;
      gap.classList.add("held");
      gap.setPointerCapture(event.pointerId);
    });
    gap.addEventListener("pointermove", (event) => {
      if (!held || event.pointerId !== held.id) return;
      held.width = Math.min(held.most, Math.round(held.from + (event.clientX - held.x) * grows(id)));
      preview(held.width);
    });
    const letGo = (event) => {
      if (!held || event.pointerId !== held.id) return;
      const was = held;
      held = null;
      holding = false;
      gap.classList.remove("held");
      if (gap.hasPointerCapture(event.pointerId)) gap.releasePointerCapture(event.pointerId);
      if (was.width === null || was.width === was.from || event.type === "pointercancel") {
        draw();
        return;
      }
      // The row may have changed under the hold: the width kept is held
      // under what the ring can give now, by the rule the press applied.
      draw();
      const now = widthNow(id);
      const width = Math.min(was.width, Math.min(CEILING, Math.max(now + room(), now < FLOOR ? FLOOR : 0)));
      if (width < FLOOR) {
        kept.folded[id] = true;
        keep({ act: "fold", column: id });
      } else {
        kept.widths[id] = width;
        kept.folded[id] = false;
        markOpened(id);
        keep({ act: "width", column: id, px: String(width) });
      }
      draw();
    };
    gap.addEventListener("pointerup", letGo);
    gap.addEventListener("pointercancel", letGo);
    // **The keys on a focused gap**: the arrows move it 16px, Home puts
    // back the default width; from the rail the widening key opens the
    // column at its floor, and under the floor it folds.
    gap.addEventListener("keydown", (event) => {
      if (event.altKey || event.ctrlKey || event.metaKey || !inRow()) return;
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight" && event.key !== "Home") return;
      event.preventDefault();
      if (event.key === "Home") {
        flush();
        kept.widths[id] = defaults[id];
        kept.folded[id] = false;
        markOpened(id);
        draw();
        keep({ act: "home", column: id });
        return;
      }
      const widen = (event.key === "ArrowRight" ? 1 : -1) * grows(id) > 0;
      if (shown && shown.sides[id].folded) {
        if (!widen) return;
        flush();
        kept.widths[id] = FLOOR;
        kept.folded[id] = false;
        markOpened(id);
        draw();
        keep({ act: "width", column: id, px: String(FLOOR) });
        return;
      }
      const now = widthNow(id);
      const width = widen ? Math.min(CEILING, now + Math.min(STEP, room())) : now - STEP;
      if (width === now) return;
      if (width < FLOOR) {
        flush();
        kept.folded[id] = true;
        draw();
        keep({ act: "fold", column: id });
        return;
      }
      kept.widths[id] = width;
      markOpened(id);
      draw();
      later({ act: "width", column: id, px: String(width) });
    });
  }
}
