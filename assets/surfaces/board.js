// The Loop page's board (Spec 6.3, act J2; the design system's Board): pan,
// zoom, fit and the keyboard inside the board's view, and a click selecting
// an object. The server draws the board, and each object is a link selecting
// it by the query member `object`, so the page reads and works with no
// script; this script adds what a link cannot. Pan and zoom move the
// drawing's viewBox, so the dot grid moves with the drawing, and they stay
// inside the view: it keeps the drag, the wheel and a pinch, so the page
// around it neither scrolls nor zooms. A selection reads the link's own
// address, the page the link names, with a GET, and takes the panel and the
// objects' marks from it, so the view keeps its pan and zoom: a read, never
// a write. Nothing here saves.

const view = document.querySelector(".board-view");
const svg = view && view.querySelector("svg.flow");

if (svg) {
  const readout = document.querySelector(".board-bar .zoom");
  const given = svg.viewBox.baseVal;
  const home = { x: given.x, y: given.y, w: given.width, h: given.height };
  let box = { ...home };
  // The zoom's bounds, as a share of the drawing's own size.
  const LEAST = 0.25;
  const MOST = 4;
  // A press that moves farther than this, in pixels, is a drag, not a click.
  const STILL = 4;

  const scale = () => home.w / box.w;

  const draw = () => {
    svg.setAttribute("viewBox", `${box.x} ${box.y} ${box.w} ${box.h}`);
    if (readout) readout.textContent = `${Math.round(scale() * 100)}%`;
  };

  // The drawing's units per pixel of the view, the larger of the two since
  // the drawing is fitted whole (`xMidYMid meet`).
  const unitsPerPixel = () => {
    const r = svg.getBoundingClientRect();
    return Math.max(box.w / r.width, box.h / r.height);
  };

  // A point of the view in the drawing's units.
  const inDrawing = (clientX, clientY) => {
    const m = svg.getScreenCTM();
    if (!m) return centre();
    const p = new DOMPoint(clientX, clientY).matrixTransform(m.inverse());
    return { x: p.x, y: p.y };
  };

  const centre = () => ({ x: box.x + box.w / 2, y: box.y + box.h / 2 });

  // Zoom by a factor about a point of the drawing, which stays where it is.
  const zoomAt = (factor, at) => {
    const s = Math.min(MOST, Math.max(LEAST, scale() * factor));
    const f = s / scale();
    box = {
      x: at.x - (at.x - box.x) / f,
      y: at.y - (at.y - box.y) / f,
      w: box.w / f,
      h: box.h / f,
    };
    draw();
  };

  const fit = () => {
    box = { ...home };
    draw();
  };

  const pan = (dx, dy) => {
    box.x += dx;
    box.y += dy;
    draw();
  };

  // The bar's buttons.
  for (const button of document.querySelectorAll(".board-bar button[data-zoom]")) {
    button.addEventListener("click", () => {
      const how = button.dataset.zoom;
      if (how === "in") zoomAt(1.25, centre());
      else if (how === "out") zoomAt(1 / 1.25, centre());
      else fit();
    });
  }

  // The wheel zooms at the pointer, a trackpad's pinch among it, and never
  // scrolls or zooms the page.
  view.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      zoomAt(event.deltaY < 0 ? 1.1 : 1 / 1.1, inDrawing(event.clientX, event.clientY));
    },
    { passive: false },
  );

  // One pointer drags to pan; two pinch to zoom about their midpoint. A
  // press that does not move is left to the click.
  const held = new Map();
  let dragged = false;
  let pinch = null;

  const spread = () => {
    const [a, b] = [...held.values()];
    return {
      d: Math.hypot(a.x - b.x, a.y - b.y),
      mid: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 },
    };
  };

  view.addEventListener("pointerdown", (event) => {
    if (event.pointerType === "mouse" && event.button !== 0) return;
    held.set(event.pointerId, { x: event.clientX, y: event.clientY, from: { x: event.clientX, y: event.clientY } });
    if (held.size === 1) dragged = false;
    if (held.size === 2) {
      pinch = spread();
      dragged = true;
    }
  });

  view.addEventListener("pointermove", (event) => {
    const p = held.get(event.pointerId);
    if (!p) return;
    const last = { x: p.x, y: p.y };
    p.x = event.clientX;
    p.y = event.clientY;
    if (held.size === 2 && pinch) {
      const now = spread();
      const u = unitsPerPixel();
      pan(-(now.mid.x - pinch.mid.x) * u, -(now.mid.y - pinch.mid.y) * u);
      if (pinch.d > 0) zoomAt(now.d / pinch.d, inDrawing(now.mid.x, now.mid.y));
      pinch = now;
      return;
    }
    if (held.size !== 1) return;
    if (!dragged && Math.hypot(p.x - p.from.x, p.y - p.from.y) < STILL) return;
    if (!dragged) {
      dragged = true;
      view.setPointerCapture(event.pointerId);
      view.classList.add("panning");
    }
    const u = unitsPerPixel();
    pan(-(p.x - last.x) * u, -(p.y - last.y) * u);
  });

  const release = (event) => {
    if (!held.delete(event.pointerId)) return;
    if (held.size < 2) pinch = null;
    if (held.size === 0) view.classList.remove("panning");
    if (view.hasPointerCapture(event.pointerId)) view.releasePointerCapture(event.pointerId);
  };
  view.addEventListener("pointerup", release);
  view.addEventListener("pointercancel", release);

  // The keyboard inside the view: the arrows pan, + and - zoom, 0 fits.
  view.addEventListener("keydown", (event) => {
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    const step = 0.1;
    const keys = {
      ArrowLeft: () => pan(-box.w * step, 0),
      ArrowRight: () => pan(box.w * step, 0),
      ArrowUp: () => pan(0, -box.h * step),
      ArrowDown: () => pan(0, box.h * step),
      "+": () => zoomAt(1.25, centre()),
      "=": () => zoomAt(1.25, centre()),
      "-": () => zoomAt(1 / 1.25, centre()),
      0: fit,
    };
    const act = keys[event.key];
    if (!act) return;
    event.preventDefault();
    act();
  });

  // **A click selects the object**: the link's own page is read with a GET,
  // and its panel and each object's marks are taken from it, so the board
  // keeps its pan and zoom. Where the read fails, the link is followed as it
  // is with no script. **Only the latest selection lands**: each read takes
  // a number, and a read a later click has passed changes nothing, neither
  // the panel, the marks and the address, nor, where it fails, the page.
  let latest = 0;
  const select = async (href) => {
    const ticket = ++latest;
    try {
      const answer = await fetch(href, { credentials: "same-origin" });
      if (!answer.ok) throw new Error(String(answer.status));
      const text = await answer.text();
      if (ticket !== latest) return;
      const page = new DOMParser().parseFromString(text, "text/html");
      const panel = page.getElementById("panel");
      const here = document.getElementById("panel");
      if (!panel || !here) throw new Error("no panel");
      here.replaceWith(document.importNode(panel, true));
      for (const drawn of svg.querySelectorAll("a.object")) {
        const read = page.querySelector(`a.object[href="${CSS.escape(drawn.getAttribute("href"))}"]`);
        if (!read) continue;
        drawn.setAttribute("class", read.getAttribute("class"));
        drawn.setAttribute("aria-label", read.getAttribute("aria-label"));
        const leg = read.querySelector("[marker-end]");
        const mine = drawn.querySelector("[marker-end]");
        if (leg && mine) mine.setAttribute("marker-end", leg.getAttribute("marker-end"));
      }
      history.replaceState(null, "", href);
    } catch {
      if (ticket === latest) window.location.assign(href);
    }
  };

  // An object on the board, or its row in the objects table. A drag's
  // release is no click; a click from the keyboard (`detail` 0) always is.
  // A click another handler took, or one with a modifier or another button,
  // keeps the browser's own way with the link, a new tab among them.
  document.addEventListener("click", (event) => {
    const link = event.target.closest("svg.flow a.object, #object-table a[href]");
    if (!link) return;
    if (
      event.defaultPrevented ||
      event.button !== 0 ||
      event.metaKey ||
      event.ctrlKey ||
      event.shiftKey ||
      event.altKey
    ) {
      dragged = false;
      return;
    }
    event.preventDefault();
    const fromDrag = dragged && event.detail !== 0 && svg.contains(link);
    dragged = false;
    if (fromDrag) return;
    select(link.getAttribute("href"));
  });

  draw();
}
