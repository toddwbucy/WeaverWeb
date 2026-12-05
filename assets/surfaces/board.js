// The Loop page's board (Spec 6.3, act J2; the design system's Board): pan,
// zoom, fit and the keyboard inside the board's view, and a click selecting
// an object or a staged part. The server draws the board, and each object is
// a link selecting it by the query member `object`, each staged part by the
// member `part` (Todd's walk of 2026-12-04), so the page reads and works
// with no script; this script adds what a link cannot. Pan and zoom move the
// drawing's viewBox, so the dot grid moves with the drawing, and they stay
// inside the view: it keeps the drag, the wheel and a pinch, so the page
// around it neither scrolls nor zooms. A selection reads the link's own
// address, the page the link names, with a GET, and takes the panel and the
// objects' marks from it, so the view keeps its pan and zoom: a read, never
// a write.
//
// **For a person holding operator** (act J3, child 2), where the drawing
// names `data-place`, two acts more. A drag of an object or a drawn card
// moves it, never the default loop, which no store holds, and its release sends the place, the centre of its symbol,
// through htmx, then re-reads the page's own address and takes the board
// from it, so the lines are the server's. Picking a flow symbol in Pieces,
// then clicking a from end and a to end on the board, a part or an object,
// fills the drawing form of a new card in the panel: the save is the form's
// own, a plain post. The move is the script's one write.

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
  // **Where a move is sent**, on the drawing for an operator alone, and the
  // most a coordinate of a place is (`loop_place::PLACE_MOST`).
  const placeHref = svg.dataset.place;
  const PLACE_MOST = 8000;
  // **A drawing in hand**: the symbol picked in Pieces, its piece's words
  // and, once clicked, its from end; none while nothing is being drawn.
  let drawing = null;
  const said = document.querySelector(".board-bar .draw-said");
  const say = (words) => {
    if (said) said.textContent = words;
  };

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

  // **A press on an object, for an operator, moves it** rather than
  // panning: `moving` holds the object, where the press began, where its
  // pointer is now and the centre it began from.
  let moving = null;

  view.addEventListener("pointerdown", (event) => {
    if (event.pointerType === "mouse" && event.button !== 0) return;
    // **A second touch while an object is held makes a pinch**: the object
    // goes back to its place, no move is sent, and both pointers zoom.
    if (moving && event.pointerId !== moving.id) {
      const { node, id, now } = moving;
      moving = null;
      standAt(node, shiftOf(node));
      held.set(id, { x: now.x, y: now.y, from: { x: now.x, y: now.y } });
      if (waiting) {
        waiting = false;
        redraw();
      }
    }
    const node = placeHref && !drawing && event.target.closest("svg.flow a.object:not(.default)");
    if (node && held.size === 0) {
      const base = shiftOf(node);
      moving = {
        node,
        id: event.pointerId,
        from: inDrawing(event.clientX, event.clientY),
        at: { x: Number(node.dataset.x) + base.x, y: Number(node.dataset.y) + base.y },
        base,
        by: { x: 0, y: 0 },
        press: { x: event.clientX, y: event.clientY },
        now: { x: event.clientX, y: event.clientY },
      };
      dragged = false;
      return;
    }
    held.set(event.pointerId, { x: event.clientX, y: event.clientY, from: { x: event.clientX, y: event.clientY } });
    if (held.size === 1) dragged = false;
    if (held.size === 2) {
      pinch = spread();
      dragged = true;
    }
  });

  view.addEventListener("pointermove", (event) => {
    if (moving && event.pointerId === moving.id) {
      moving.now = { x: event.clientX, y: event.clientY };
      if (!dragged && Math.hypot(event.clientX - moving.press.x, event.clientY - moving.press.y) < STILL) return;
      if (!dragged) {
        dragged = true;
        view.setPointerCapture(event.pointerId);
      }
      const now = inDrawing(event.clientX, event.clientY);
      moving.by = { x: now.x - moving.from.x, y: now.y - moving.from.y };
      standAt(moving.node, { x: moving.base.x + moving.by.x, y: moving.base.y + moving.by.y });
      return;
    }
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

  // A coordinate of a place, whole and on the board.
  const bounded = (n) => Math.min(PLACE_MOST, Math.max(0, Math.round(n)));

  // **A moved object stands where it was sent** until a redraw draws it
  // anew: its shift from the drawn place is kept on the node, so a second
  // drag before the redraw starts from the place shown and sends that
  // place plus its own way, never the drawn place plus it.
  const shiftOf = (node) => ({ x: Number(node.dataset.dx || 0), y: Number(node.dataset.dy || 0) });
  const standAt = (node, shift) => {
    if (shift.x || shift.y) node.setAttribute("transform", `translate(${shift.x} ${shift.y})`);
    else node.removeAttribute("transform");
  };

  const release = (event) => {
    if (moving && event.pointerId === moving.id) {
      const { node, at, base, by } = moving;
      moving = null;
      const again = waiting;
      waiting = false;
      if (view.hasPointerCapture(event.pointerId)) view.releasePointerCapture(event.pointerId);
      if (!dragged || event.type === "pointercancel") {
        standAt(node, base);
        if (again) redraw();
        return;
      }
      const sent = { x: bounded(at.x + by.x), y: bounded(at.y + by.y) };
      node.dataset.dx = String(sent.x - Number(node.dataset.x));
      node.dataset.dy = String(sent.y - Number(node.dataset.y));
      standAt(node, shiftOf(node));
      place(node.dataset.name, sent.x, sent.y);
      return;
    }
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

  // **A page read**: the address's page, parsed, or an error. The script's
  // one read, a GET.
  const read = async (href) => {
    const answer = await fetch(href, { credentials: "same-origin" });
    if (!answer.ok) throw new Error(String(answer.status));
    return new DOMParser().parseFromString(await answer.text(), "text/html");
  };

  // **The selection taken from a page read**: the panel and the drawing
  // form together, so a drawn card's next version never stands under
  // another's panel; the Claude column's chip and its tabs' links, so a
  // send is about the object selected (act J3, child 3); the timeline under
  // the board, the selection's turn; and each object's marks.
  const take = (page) => {
    const picked = page.getElementById("picked");
    const here = document.getElementById("picked");
    if (!picked || !here) throw new Error("no selection");
    here.replaceWith(document.importNode(picked, true));
    for (const id of ["tie", "strip-tabs", "template"]) {
      const fresh = page.getElementById(id);
      const stale = document.getElementById(id);
      if (fresh && stale) stale.replaceWith(document.importNode(fresh, true));
    }
    for (const drawn of svg.querySelectorAll("a.object, a.staged")) {
      const marked = page.querySelector(`svg.flow a[href="${CSS.escape(drawn.getAttribute("href"))}"]`);
      if (!marked) continue;
      drawn.setAttribute("class", marked.getAttribute("class"));
      drawn.setAttribute("aria-label", marked.getAttribute("aria-label"));
      const leg = marked.querySelector("[marker-end]");
      const mine = drawn.querySelector("[marker-end]");
      if (leg && mine) mine.setAttribute("marker-end", leg.getAttribute("marker-end"));
    }
  };

  // **A click selects the object**: the link's own page is read with a GET,
  // and its selection taken from it, so the board keeps its pan and zoom.
  // Where the read fails, the link is followed as it is with no script.
  // **Only the latest selection lands**: each read takes a number, and a
  // read a later click has passed changes nothing, neither the panel, the
  // marks and the address, nor, where it fails, the page.
  let latest = 0;
  // Each selection that lands, counted, so a redraw it passed reads again.
  let landed = 0;
  const select = async (href) => {
    const ticket = ++latest;
    try {
      const page = await read(href);
      if (ticket !== latest) return;
      take(page);
      history.replaceState(null, "", href);
      // **The column forms go back to the address the page now shows**, so
      // a fold or an opening after a selection keeps the selection.
      const back = window.location.pathname + window.location.search;
      for (const input of document.querySelectorAll('form[action="/loop/columns"] input[name="back"]')) {
        input.value = back;
      }
      landed += 1;
      return true;
    } catch {
      if (ticket === latest) window.location.assign(href);
      return false;
    }
  };

  // **The board redrawn from the page's own address**, after a move: the
  // drawing's contents, its origin and its size taken from the page read,
  // the view's pan and zoom kept. Where the read fails, the page is loaded
  // again. **A redraw a selection passed reads again**, at the address the
  // selection left, so the marks are never an older selection's. **Only the
  // latest redraw lands**: each takes a number, and one a later redraw has
  // passed installs nothing, so two moves' redraws finishing out of order
  // never leave the older place standing; the latest retries and reloads.
  // **A redraw waits for a drag**: one landing while an object is held
  // would take the held node off the board, so it runs again at the release.
  let drawn = 0;
  let waiting = false;
  const redraw = async () => {
    const mine = ++drawn;
    const seen = landed;
    const here = window.location.pathname + window.location.search;
    try {
      const page = await read(here);
      if (mine !== drawn) return;
      if (seen !== landed) {
        redraw();
        return;
      }
      if (moving) {
        waiting = true;
        return;
      }
      const fresh = page.querySelector(".board-view svg.flow");
      if (!fresh) throw new Error("no board");
      svg.replaceChildren(...[...fresh.childNodes].map((n) => document.importNode(n, true)));
      const size = fresh.viewBox.baseVal;
      home.x = size.x;
      home.y = size.y;
      home.w = size.width;
      home.h = size.height;
      draw();
    } catch {
      if (mine === drawn) window.location.reload();
    }
  };

  // **A move sent**: the name and its place, through htmx as a form's
  // values, its answer swapping nothing; then the board redrawn, so it
  // shows the place the server kept, or the old one where it refused.
  // **A move not kept is said** in the bar: a refusal or a failed send,
  // htmx's two error events, raised on the body, the source of a request
  // sent with none, and counted only where they name the move's address,
  // so a failure of another request on the page never says a kept move
  // was lost. **Moves are sent one at a time**, each after the last has
  // settled: the library queues a second call on the body while one is in
  // flight, answers it at once and replaces any call already queued, so a
  // third move would drop the second and the second's outcome would go
  // unwatched; sent in turn, each move's listeners stand while its own
  // request is the body's only one, and its outcome is its own.
  const NOT_KEPT = ["htmx:responseError", "htmx:sendError"];
  let moves = Promise.resolve();
  const place = (name, x, y) => {
    const turn = moves.then(() => send(name, x, y));
    moves = turn.catch(() => {});
    return turn;
  };
  const send = async (name, x, y) => {
    let kept = true;
    const lost = (event) => {
      const info = event.detail && event.detail.pathInfo;
      if (event.target !== document.body || !info || info.requestPath !== placeHref) return;
      kept = false;
    };
    for (const kind of NOT_KEPT) document.body.addEventListener(kind, lost);
    try {
      await window.htmx.ajax("POST", placeHref, { values: { name, x, y }, swap: "none" });
    } catch {
      kept = false;
    } finally {
      redraw();
    }
    for (const kind of NOT_KEPT) document.body.removeEventListener(kind, lost);
    if (!kept) say(`The move of ${name} was not saved: the board shows the place the server kept.`);
  };

  // An object on the board, or its row in the objects table. A drag's
  // release is no click; a click from the keyboard (`detail` 0) always is.
  // A click another handler took, or one with a modifier or another button,
  // keeps the browser's own way with the link, a new tab among them.
  document.addEventListener("click", (event) => {
    if (drawing) {
      const end = event.target.closest("svg.flow [data-end], svg.flow a.object");
      if (end && svg.contains(end)) {
        event.preventDefault();
        const fromDrag = dragged && event.detail !== 0;
        dragged = false;
        if (!fromDrag) chosen(end.dataset.end || end.dataset.name);
        return;
      }
    }
    const link = event.target.closest("svg.flow a.object, svg.flow a.staged, #object-table a[href]");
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

  // **The drawing form of a new card, filled**: where something is
  // selected, the page's own address with no selection, the strip's tab
  // kept, is read first, so the panel holds the form for a new card. The
  // symbol and the two ends are set, and the name is focused; the save is
  // the form's own. **Only the latest drawing's fill lands**: each takes a
  // number, and a new pick or Escape passes it, so a fill still waiting
  // for its read changes neither the form nor the focus.
  let filling = 0;
  let pending = false;
  const fill = async (symbol, from, to) => {
    const mine = ++filling;
    let form = document.querySelector("#draw form[data-new]");
    if (!form) {
      const talk = new URLSearchParams(window.location.search).get("strip") === "talk";
      const plain = window.location.pathname + (talk ? "?strip=talk" : "");
      pending = true;
      const taken = await select(plain);
      if (mine !== filling) return;
      pending = false;
      if (!taken) return;
      form = document.querySelector("#draw form[data-new]");
    }
    if (!form) {
      say("Drawing needs the form for a new card, which this page does not offer.");
      return;
    }
    for (const radio of form.querySelectorAll('input[name="symbol"]')) radio.checked = radio.value === symbol;
    form.querySelector('input[name="from"]').value = from;
    form.querySelector('input[name="to"]').value = to;
    form.querySelector('input[name="name"]').focus();
    say(`New card from ${from} to ${to}: name it and give its legs in the panel, then save it.`);
  };

  // **An end clicked while drawing**: the first is the from end, the second
  // the to end, which fills the form.
  const chosen = (end) => {
    if (!end || !drawing) return;
    if (!drawing.from) {
      drawing.from = end;
      say(`Drawing ${drawing.said} from ${end}: click its to end.`);
      return;
    }
    const { symbol, from } = drawing;
    drawing = null;
    fill(symbol, from, end);
  };

  // **A flow symbol picked in Pieces** starts a drawing; Escape stops it.
  const pick = (piece) => {
    filling += 1;
    pending = false;
    drawing = { symbol: piece.dataset.draw, said: piece.textContent.trim(), from: null };
    say(`Drawing ${drawing.said}: click its from end on the board, a part or an object. Escape stops.`);
  };
  if (placeHref) {
    for (const piece of document.querySelectorAll("#pieces [data-draw]")) {
      piece.addEventListener("click", () => pick(piece));
      piece.addEventListener("keydown", (event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          pick(piece);
        }
      });
    }
    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && (drawing || pending)) {
        drawing = null;
        filling += 1;
        pending = false;
        say("");
      }
    });
  }

  draw();
}
