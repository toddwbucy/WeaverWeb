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
// moves it, and its release sends the place, the centre of its symbol,
// through htmx, then re-reads the page's own address and takes the board
// from it, so the lines are the server's. The move is the script's one
// write of its own.
//
// **The editor** (child 4 of the board as the agent's business process;
// Pieces, child 5 of the board as the harness), for the same person, each
// act also a plain form in Contract, so the page works with no script.
// **Pieces holds what the operator builds**: the three shapes and the five
// kinds of wire, each a button, marked while picked. A shape picked and
// then a click on the board, a shape dragged onto it, or a shape placed
// with the keyboard (Enter on the shape, the arrows, Enter), stands the
// shape pending at its place and opens the name box beside it, focused
// (#384, round 2): Enter saves the step under the name typed, at that
// place, through the drawn card's route, and selects its Contract card; a
// refused name keeps the box open with the refusal's sentence; Escape, or
// the box left empty, takes the pending shape away and writes nothing. No
// rename exists: a wrong name is a removal and a new step, which Undo
// covers. A step's ends are its wires, drawn after. A kind of wire picked
// lights the ends it may start at, then, once one is clicked, the ends it
// may go to; the second click posts the wire, and a click on an end the
// kind does not admit takes nothing and says why. A drag from a step's
// port to a step, the gate for turn ends, the decoder's port or state, from
// the gate's port (turn in) to a step, from state's port to a step, or from
// the tee's port to state, adds the wire its ends make; with a step
// selected, C starts one from it, Tab picks its other end and Enter saves
// it. Escape lets go of a picked piece and of a wire half drawn. The arrows
// move a selected step a grid step, Delete removes it once confirmed, and
// Ctrl+Z undoes the person's own last act. The writes are the move, the
// drawing's three, each to the route its form in Contract posts to, and the
// name box's, to the route its form names, each through htmx, and nothing
// is kept in the browser.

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
  // **Where the drawing's three writes go** (child 4), on the drawing for
  // an operator alone, beside the move's: a wire added, a step or a wire
  // removed, the person's last act undone.
  const wiresHref = svg.dataset.wires;
  const removeHref = svg.dataset.remove;
  const undoHref = svg.dataset.undo;
  // A keyboard move's step, and a keyboard placement's, in the board's
  // units: the dot grid's.
  const GRID = 16;
  // **A piece in hand**: the shape or the kind of wire picked in Pieces,
  // its piece and its words and, for a kind once clicked, its from end;
  // none while nothing is picked.
  let drawing = null;
  // **The name box** (#384, round 2), on the page for an operator alone:
  // its form, the route its form names and its field; and **a step
  // pending**, its symbol, its place, its shape drawn on the board and
  // whether its save is in flight; none while no box is open.
  const nameForm = placeHref ? document.querySelector(".board form.name-box") : null;
  const sketchesHref = nameForm ? nameForm.getAttribute("action") : null;
  const nameField = nameForm ? nameForm.querySelector('input[name="name"]') : null;
  const nameSaid = nameForm ? nameForm.querySelector(".name-said") : null;
  let naming = null;
  const said = document.querySelector(".board-bar .draw-said");
  const say = (words) => {
    if (said) said.textContent = words;
  };

  // **The ends each kind of wire joins** (Spec 6.3; the board as the
  // harness, child 3's `store::loop_diagram::kind_of`, which the server
  // checks again): `step` is any step's name, every other word a fixed
  // piece's end. A flow never runs from turn in straight to turn ends, and
  // no wire joins an end to itself.
  const KINDS = {
    flow: { from: ["step", "turn-in"], to: ["step", "turn-ends"] },
    call: { from: ["step"], to: ["spu.decoder"] },
    write: { from: ["step"], to: ["state"] },
    read: { from: ["state"], to: ["step"] },
    keeps: { from: ["tee"], to: ["state"] },
  };
  // **What each kind joins, in words**, said where a click takes nothing.
  const JOINS = {
    flow: "a flow runs from a step or turn in to a step or turn ends",
    call: "a call runs from a step to the decoder's port",
    write: "a write runs from a step to state",
    read: "a read runs from state to a step",
    keeps: "the tee's one wire runs from the tee to state",
  };
  const FIXED = ["turn-in", "turn-ends", "spu.decoder", "tee", "state"];
  const roleOf = (end) => (FIXED.includes(end) ? end : "step");
  const admitsFrom = (kind, from) => KINDS[kind].from.includes(roleOf(from));
  const admits = (kind, from, to) =>
    admitsFrom(kind, from) &&
    KINDS[kind].to.includes(roleOf(to)) &&
    from !== to &&
    !(from === "turn-in" && to === "turn-ends");
  // **The kind two ends make**, or none where no kind admits them.
  const kindOf = (from, to) => Object.keys(KINDS).find((kind) => admits(kind, from, to)) || null;

  // **The end a node of the drawing stands for**, on the side asked: a
  // step's name; the gate's turn in as a from end and turn ends as a to
  // end; the decoder's port; the tee; state. None for anything else, the
  // SPU's box and a dashed port among them.
  const endOf = (node, side) => {
    // **Only a standing step is an end** (CodeRabbit on #384): code whose
    // step was removed, or that no step drew, stays drawn and is none.
    const step = node.closest("svg.flow a.object");
    if (step) return step.hasAttribute("data-stands") ? step.dataset.name : null;
    // **A port clicked** (CodeRabbit on #384): a step's by its name, the
    // gate's as turn in or turn ends by the side asked, the tee's and
    // state's by their word, as a drag from it reads it.
    const port = node.closest("svg.flow [data-port]");
    if (port) {
      const said = port.dataset.port;
      if (said === "turn-in") return side === "from" ? "turn-in" : "turn-ends";
      return said;
    }
    // **A fixed piece's link taken from the keyboard** (CodeRabbit on
    // #384): Enter clicks the link, whose group inside it carries the end;
    // a dashed port's group carries none.
    const end =
      node.closest("svg.flow [data-end]") ||
      (node.matches && node.matches("svg.flow a") ? node.querySelector(":scope > [data-end]") : null);
    const word = end && end.dataset.end;
    if (word === "gate") return side === "from" ? "turn-in" : "turn-ends";
    if (word === "decoder") return "spu.decoder";
    if (word === "tee" || word === "state") return word;
    return null;
  };

  // **Whether the tee's one wire stands** (CodeRabbit on #384): its port
  // marked so on the drawing, read again at each redraw.
  const TEE_WIRED = "The tee has its wire: change its ends on its card.";
  const teeWired = () => Boolean(svg.querySelector('[data-port="tee"][data-wired]'));

  // **The ends a kind in hand may take, lit**: where it starts, until its
  // from end is clicked, then where it may go.
  const unlight = () => {
    for (const was of svg.querySelectorAll(".lit")) was.classList.remove("lit");
  };
  const light = () => {
    unlight();
    if (!drawing || !drawing.kind) return;
    const { kind, from } = drawing;
    for (const node of svg.querySelectorAll("a.object, [data-end]")) {
      const end = endOf(node, from ? "to" : "from");
      if (end && (from ? admits(kind, from, end) : admitsFrom(kind, end))) node.classList.add("lit");
    }
  };

  // **A piece let go**: none in hand, none marked, nothing lit.
  const letGo = () => {
    drawing = null;
    for (const piece of document.querySelectorAll("#pieces [aria-pressed]")) piece.setAttribute("aria-pressed", "false");
    unlight();
  };

  const scale = () => home.w / box.w;

  const draw = () => {
    svg.setAttribute("viewBox", `${box.x} ${box.y} ${box.w} ${box.h}`);
    if (readout) readout.textContent = `${Math.round(scale() * 100)}%`;
    // **The name box follows its step** through a pan or a zoom.
    if (naming) boxAt();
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

  // **A wire in hand** (child 4): the port it started at, its pointer and
  // the line drawn to the pointer; none while no wire is being dragged.
  let wiring = null;

  view.addEventListener("pointerdown", (event) => {
    if (event.pointerType === "mouse" && event.button !== 0) return;
    // **One wire in hand at a time** (CodeRabbit on #370): a press on a
    // port while a wire is dragged starts none, so no preview is left.
    const port =
      placeHref && !drawing && !wiring && held.size === 0 && !moving && event.target.closest("svg.flow [data-port]");
    if (port) {
      event.preventDefault();
      // **No second tee wire** (CodeRabbit on #384): its card changes the
      // one standing.
      if (port.dataset.port === "tee" && teeWired()) {
        say(TEE_WIRED);
        return;
      }
      // A fixed piece's port stands where its piece was moved to.
      const owner = port.dataset.with && svg.querySelector(`a[data-fixture="${CSS.escape(port.dataset.with)}"]`);
      const shift = owner ? shiftOf(owner) : { x: 0, y: 0 };
      const from = { x: Number(port.getAttribute("cx")) + shift.x, y: Number(port.getAttribute("cy")) + shift.y };
      const line = document.createElementNS("http://www.w3.org/2000/svg", "path");
      line.setAttribute("class", "wire");
      line.setAttribute("d", `M${from.x} ${from.y} L${from.x} ${from.y}`);
      svg.append(line);
      wiring = { end: port.dataset.port, id: event.pointerId, from, line };
      view.setPointerCapture(event.pointerId);
      return;
    }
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
    // **A fixture is moved as a step is** (child 8): its link carries its
    // word and its centre, and a drag of it sends its place.
    const node = placeHref && !drawing && event.target.closest("svg.flow a.object, svg.flow a[data-fixture]");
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
    if (wiring && event.pointerId === wiring.id) {
      const at = inDrawing(event.clientX, event.clientY);
      wiring.line.setAttribute("d", `M${wiring.from.x} ${wiring.from.y} L${at.x} ${at.y}`);
      return;
    }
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
  // **A fixed piece's own marks move with it** (CodeRabbit on #384): the
  // SPU's port links and a piece's port, each marked `data-with` its word,
  // stand where the piece stands through a drag, a cancel and a pending
  // save, each port keeping its own link.
  const standAt = (node, shift) => {
    const word = node.dataset.fixture;
    const marks = word ? [...svg.querySelectorAll(`[data-with="${CSS.escape(word)}"]`)] : [];
    for (const one of [node, ...marks]) {
      if (shift.x || shift.y) one.setAttribute("transform", `translate(${shift.x} ${shift.y})`);
      else one.removeAttribute("transform");
    }
  };

  // **The end a wire dragged to joins**: a step's name, by its symbol or
  // its port; turn ends where it is the gate or its port; the decoder's
  // port; state, by its body or its port; the tee. None elsewhere.
  const endAt = (clientX, clientY) => {
    const hit = document.elementFromPoint(clientX, clientY);
    if (!hit || !svg.contains(hit)) return null;
    const port = hit.closest("[data-port]");
    if (port) return port.dataset.port === "turn-in" ? "turn-ends" : port.dataset.port;
    return endOf(hit, "to");
  };

  const release = (event) => {
    if (wiring && event.pointerId === wiring.id) {
      const { end, line } = wiring;
      wiring = null;
      line.remove();
      if (view.hasPointerCapture(event.pointerId)) view.releasePointerCapture(event.pointerId);
      // **A redraw held for the wire** runs now that it is let go.
      if (waiting) {
        waiting = false;
        redraw();
      }
      // **The wire its two ends make**, an end no kind admits taking
      // nothing.
      const to = event.type === "pointercancel" ? null : endAt(event.clientX, event.clientY);
      if (to && kindOf(end, to)) wire(end, to);
      else say(`No wire from ${end}${to ? ` to ${to}` : ""}: ${Object.values(JOINS).join("; ")}.`);
      return;
    }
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
      placeNode(node, sent);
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
    if (editKey(event)) return;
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

  // **The selection taken from a page read**: the panel with its Contract
  // card, a drawn card's next version inside it, so that form never stands
  // under another's panel; the Claude column's chip and its tabs' links, so a
  // send is about the object selected (act J3, child 3), the step's turn
  // standing on its Contract card inside the panel; Details, what is set
  // on the selection (the operator's walk 3 of 2026-12-08); and each
  // object's marks.
  const take = (page, classesBefore) => {
    const picked = page.getElementById("picked");
    const here = document.getElementById("picked");
    if (!picked || !here) throw new Error("no selection");
    here.replaceWith(document.importNode(picked, true));
    // **Details with the selection**: its rail, its column where the page
    // read draws one and none where it draws none, its gap shown or hidden
    // and the page's folds, so Details stands folded where the selection
    // has nothing to set.
    const freshRail = page.querySelector(".loop-rail.details");
    const rail = document.querySelector(".loop-rail.details");
    if (freshRail && rail) rail.replaceWith(document.importNode(freshRail, true));
    const freshDetails = page.getElementById("loop-details");
    const details = document.getElementById("loop-details");
    if (details) details.remove();
    const railNow = document.querySelector(".loop-rail.details");
    if (freshDetails && railNow) railNow.after(document.importNode(freshDetails, true));
    const freshGap = page.querySelector(".loop-gap.gd");
    const gap = document.querySelector(".loop-gap.gd");
    if (freshGap && gap) gap.hidden = freshGap.hidden;
    const freshPage = page.querySelector(".loop-page");
    const loopPage = document.querySelector(".loop-page");
    // **A fold made while the read was in flight stands** (CodeRabbit on
    // #384): a class the person changed since the read began keeps their
    // change; every other takes the page read's, and Details' own fold, the
    // selection's, always does.
    if (freshPage && loopPage) {
      const before = new Set(classesBefore || []);
      const now = new Set(loopPage.classList);
      const fresh = new Set(freshPage.classList);
      const kept = [...new Set([...before, ...now, ...fresh])].filter((c) =>
        c !== "fold-details" && before.has(c) !== now.has(c) ? now.has(c) : fresh.has(c),
      );
      loopPage.className = kept.join(" ");
    }
    for (const id of ["tie", "strip-tabs"]) {
      const fresh = page.getElementById(id);
      const stale = document.getElementById(id);
      if (fresh && stale) stale.replaceWith(document.importNode(fresh, true));
    }
    // **Every selectable drawing's marks** (CodeRabbit on #370): a step's,
    // a fixture's and a wire's, so a wire selected before never stays
    // ringed beside another selection.
    for (const drawn of svg.querySelectorAll("a.object, a.staged, a.wire, a[data-fixture]")) {
      const marked = page.querySelector(`svg.flow a[href="${CSS.escape(drawn.getAttribute("href"))}"]`);
      if (!marked) continue;
      drawn.setAttribute("class", marked.getAttribute("class"));
      drawn.setAttribute("aria-label", marked.getAttribute("aria-label"));
      const leg = marked.querySelector("[marker-end]");
      const mine = drawn.querySelector("[marker-end]");
      if (leg && mine) mine.setAttribute("marker-end", leg.getAttribute("marker-end"));
    }
    // **The lit ends stand through a selection**, whose marks replace a
    // step's class.
    light();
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
    const pageNow = document.querySelector(".loop-page");
    const classesBefore = pageNow ? [...pageNow.classList] : [];
    try {
      const page = await read(href);
      if (ticket !== latest) return;
      take(page, classesBefore);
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
  // **A node's key**, which survives a redraw: a step's by its name, a
  // fixture's by its word; none for anything else.
  const keyOf = (el) => {
    const node = el.closest && el.closest("svg.flow a.object, svg.flow a[data-fixture]");
    if (!node) return null;
    return node.dataset.fixture ? `fixture:${node.dataset.fixture}` : `step:${node.dataset.name}`;
  };
  const nodeOf = (key) => {
    const [kind, word] = [key.slice(0, key.indexOf(":")), key.slice(key.indexOf(":") + 1)];
    return kind === "fixture"
      ? svg.querySelector(`a[data-fixture="${CSS.escape(word)}"]`)
      : svg.querySelector(`a.object[data-name="${CSS.escape(word)}"]`);
  };
  // **Each node's latest place sent and not yet settled** (CodeRabbit on
  // #370), kept outside the nodes a redraw replaces: a later arrow builds
  // on it, and a redraw stands the node there. A move settled drops its
  // entry where no later one replaced it; a refused move drops it, so the
  // server's reread stands.
  const sentPlaces = new Map();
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
      // **A redraw waits for a wire in hand too** (CodeRabbit on #370),
      // so its preview stands until it is let go.
      if (moving || wiring || naming) {
        waiting = true;
        return;
      }
      const fresh = page.querySelector(".board-view svg.flow");
      if (!fresh) throw new Error("no board");
      // **The focus follows its node** (CodeRabbit on #370): a step or
      // fixture focused before the redraw is focused again in its new
      // drawing, else the view, unless the focus has gone elsewhere.
      const had = document.activeElement && svg.contains(document.activeElement) ? keyOf(document.activeElement) : null;
      svg.replaceChildren(...[...fresh.childNodes].map((n) => document.importNode(n, true)));
      const size = fresh.viewBox.baseVal;
      home.x = size.x;
      home.y = size.y;
      home.w = size.width;
      home.h = size.height;
      draw();
      // **The moves still in flight stand where they were sent**, over the
      // place the page read drew.
      for (const [key, at] of sentPlaces) {
        const node = nodeOf(key);
        if (!node) continue;
        node.dataset.dx = String(at.x - Number(node.dataset.x));
        node.dataset.dy = String(at.y - Number(node.dataset.y));
        standAt(node, shiftOf(node));
      }
      // **The lit ends stand through a redraw**, on the new drawing.
      light();
      const lost = !document.activeElement || document.activeElement === document.body;
      if (had !== null && lost) (nodeOf(had) || view).focus();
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
  const place = (name, x, y, fixture) => {
    const turn = moves.then(() => send(name, x, y, fixture));
    moves = turn.catch(() => {});
    return turn;
  };
  // **A node's move**: a step's by its name, a fixture's by its word under
  // `fixture` (child 8), the one route either way.
  const placeNode = (node, sent) => {
    const key = keyOf(node);
    sentPlaces.set(key, sent);
    const turn = node.dataset.fixture
      ? place(node.dataset.fixture, sent.x, sent.y, true)
      : place(node.dataset.name, sent.x, sent.y, false);
    const settled = () => {
      // **Only this move's own entry goes** (CodeRabbit's second pass on
      // #370), kept or not: a newer move queued behind it keeps its place.
      if (sentPlaces.get(key) === sent) sentPlaces.delete(key);
    };
    turn.then(settled, settled);
    return turn;
  };
  const send = async (name, x, y, fixture) => {
    let kept = true;
    const lost = (event) => {
      const info = event.detail && event.detail.pathInfo;
      if (event.target !== document.body || !info || info.requestPath !== placeHref) return;
      kept = false;
    };
    for (const kind of NOT_KEPT) document.body.addEventListener(kind, lost);
    try {
      const values = fixture ? { fixture: name, x, y } : { name, x, y };
      await window.htmx.ajax("POST", placeHref, { values, swap: "none" });
    } catch {
      kept = false;
    } finally {
      redraw();
    }
    for (const kind of NOT_KEPT) document.body.removeEventListener(kind, lost);
    if (!kept) say(`The move of ${name} was not saved: the board shows the place the server kept.`);
    return kept;
  };

  // **The drawing's other writes** (child 4): a wire added, a step
  // removed, the person's last act undone, each to its own route with the
  // values its form in Contract posts, sent in turn with the moves; then the
  // selection read again and the board redrawn, so both are the server's.
  // A write to any other address is never sent.
  const WRITES = [wiresHref, removeHref, undoHref];
  const act = (href, values, what) => {
    const turn = moves.then(() => write(href, values, what));
    moves = turn.catch(() => {});
    return turn;
  };
  const write = async (href, values, what) => {
    if (!href || !WRITES.includes(href)) return;
    let kept = true;
    const lost = (event) => {
      const info = event.detail && event.detail.pathInfo;
      if (event.target !== document.body || !info || info.requestPath !== href) return;
      kept = false;
    };
    for (const kind of NOT_KEPT) document.body.addEventListener(kind, lost);
    try {
      await window.htmx.ajax("POST", href, { values, swap: "none" });
    } catch {
      kept = false;
    } finally {
      await select(window.location.pathname + window.location.search);
      redraw();
    }
    for (const kind of NOT_KEPT) document.body.removeEventListener(kind, lost);
    say(kept ? `${what}: saved.` : `${what} was not saved: the board shows what the server kept.`);
  };
  const wire = (from, to) => act(wiresHref, { from, to, label: "" }, `The wire from ${from} to ${to}`);

  // An object on the board, or its row in the objects table. A drag's
  // release is no click; a click from the keyboard (`detail` 0) always is.
  // A click another handler took, or one with a modifier or another button,
  // keeps the browser's own way with the link, a new tab among them.
  document.addEventListener("click", (event) => {
    // **A click on the board with a piece in hand** is the piece's: a
    // shape is dropped where it lands, a kind of wire takes the end it
    // lands on; never a selection or a link followed. A pan's release is
    // no click.
    if (drawing && view.contains(event.target)) {
      event.preventDefault();
      const fromDrag = dragged && event.detail !== 0;
      dragged = false;
      if (fromDrag) return;
      if (drawing.kind) chosen(event.target.closest("svg.flow [data-end], svg.flow a.object") || event.target);
      else dropAt(drawing.piece, inDrawing(event.clientX, event.clientY));
      return;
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

  // **A step pending at its place** (#384, round 2): its symbol's shape,
  // dashed, the size of a step's, drawn on the board until it is named or
  // taken away; no record is written for it.
  const SHAPES = {
    process: (x, y) => `${x - 60},${y - 12} ${x + 60},${y - 12} ${x + 60},${y + 12} ${x - 60},${y + 12}`,
    decision: (x, y) => `${x},${y - 14} ${x + 60},${y} ${x},${y + 14} ${x - 60},${y}`,
    in_out: (x, y) => `${x - 52},${y - 12} ${x + 60},${y - 12} ${x + 52},${y + 12} ${x - 60},${y + 12}`,
  };
  // **The box beside its step**: right of the shape, inside the view.
  const boxAt = () => {
    const m = svg.getScreenCTM();
    if (!naming || !m) return;
    const p = new DOMPoint(naming.at.x + 64, naming.at.y - 14).matrixTransform(m);
    const v = view.getBoundingClientRect();
    const b = nameForm.parentElement.getBoundingClientRect();
    const x = Math.max(v.left, Math.min(p.x, v.right - nameForm.offsetWidth));
    const y = Math.max(v.top, Math.min(p.y, v.bottom - nameForm.offsetHeight));
    nameForm.style.setProperty("--name-x", `${Math.round(x - b.left)}px`);
    nameForm.style.setProperty("--name-y", `${Math.round(y - b.top)}px`);
  };
  // **The pending step taken away**, writing nothing, and a redraw held
  // for it run. Never while its save is in flight: that save's answer
  // closes it.
  const unname = () => {
    if (!naming || naming.saving) return false;
    naming.node.remove();
    naming = null;
    nameForm.hidden = true;
    nameSaid.textContent = "";
    if (waiting) {
      waiting = false;
      redraw();
    }
    return true;
  };
  // **A shape put at a place at once**, drawn pending, and the name box
  // opened beside it, focused. An earlier pending step goes first.
  const pendAt = (symbol, words, at) => {
    if (naming && !unname()) {
      say("A step's name is being saved: wait for its answer.");
      return;
    }
    if (!nameForm || !SHAPES[symbol]) {
      say("This page offers no name box, so no step is placed here.");
      return;
    }
    const node = document.createElementNS("http://www.w3.org/2000/svg", "polygon");
    node.setAttribute("class", "pending-step");
    node.setAttribute("points", SHAPES[symbol](at.x, at.y));
    svg.append(node);
    naming = { symbol, at, node, saving: false };
    for (const [field, value] of [
      ["symbol", symbol],
      ["x", String(at.x)],
      ["y", String(at.y)],
    ]) {
      nameForm.querySelector(`input[name="${field}"]`).value = value;
    }
    nameField.value = "";
    nameSaid.textContent = "";
    nameForm.hidden = false;
    boxAt();
    nameField.focus();
    say(`A ${words} at its place: type its name, Enter saves it, Escape takes it away.`);
  };
  // **A pending step named**: the box's form posted as its fields stand,
  // through htmx, to the route the form names and no other. Saved, the box
  // closes, the new step's Contract card is selected and the board redrawn
  // from the server; refused, the box stays open with the refusal's
  // sentence; empty, it is taken away and nothing is written.
  const TAKEN = "A step of that name is drawn already: name this one otherwise. Nothing was saved.";
  const NOT_SENT = "The name was not sent: try again, or Escape takes the step away.";
  const nameIt = async () => {
    if (!naming || naming.saving) return;
    const name = nameField.value.trim();
    if (!name) {
      unname();
      view.focus();
      say("");
      return;
    }
    nameField.value = name;
    const mine = naming;
    mine.saving = true;
    const values = {};
    for (const input of nameForm.querySelectorAll("input[name]")) values[input.name] = input.value;
    let answer = null;
    const heard = (event) => {
      const info = event.detail && event.detail.pathInfo;
      if (event.target !== document.body || !info || info.requestPath !== sketchesHref) return;
      answer = event.detail.xhr;
    };
    document.body.addEventListener("htmx:afterRequest", heard);
    try {
      if (sketchesHref && sketchesHref === nameForm.getAttribute("action")) {
        await window.htmx.ajax("POST", sketchesHref, { values, swap: "none" });
      }
    } catch {
      answer = null;
    }
    document.body.removeEventListener("htmx:afterRequest", heard);
    mine.saving = false;
    const status = answer ? answer.status : 0;
    if (status >= 200 && status < 300) {
      unname();
      const landed = new URL(answer.responseURL || window.location.href, window.location.href);
      const object = landed.searchParams.get("object");
      const talk = new URLSearchParams(window.location.search).get("strip") === "talk";
      const here = window.location.pathname + (object ? `?object=${encodeURIComponent(object)}` : "");
      await select(here + (talk ? `${object ? "&" : "?"}strip=talk` : ""));
      redraw();
      say(`The step ${name}: saved at its place.`);
      return;
    }
    nameSaid.textContent = status === 409 ? TAKEN : status === 0 ? NOT_SENT : answer.responseText.trim();
    nameField.focus();
  };

  // **An end clicked with a kind of wire in hand**: the first must be one
  // the kind starts at, the second one it may go to, which posts the wire;
  // a click on any other end takes nothing and says why, the kind kept in
  // hand.
  const chosen = (node) => {
    if (!drawing || !drawing.kind) return;
    const { kind, said: words, from } = drawing;
    if (!from) {
      const end = endOf(node, "from");
      if (!end || !admitsFrom(kind, end)) {
        say(`${words} does not start there: ${JOINS[kind]}.`);
        return;
      }
      drawing.from = end;
      light();
      say(`${words} from ${end}: click its other end, lit. Escape lets go.`);
      return;
    }
    const end = endOf(node, "to");
    if (!end || !admits(kind, from, end)) {
      say(`${words} from ${from} does not go there: ${JOINS[kind]}.`);
      return;
    }
    letGo();
    wire(from, end);
  };

  // **A shape dropped at a place** (child 4; #384, round 2): the shape let
  // go and put there at once, pending its name.
  const dropAt = (piece, at) => {
    letGo();
    pendAt(piece.dataset.draw, piece.textContent.trim(), { x: bounded(at.x), y: bounded(at.y) });
  };

  // **A symbol carried from Pieces by the pointer**: released over the
  // board, it is dropped there; released on its piece, it is a click.
  let carrying = null;
  document.addEventListener("pointerup", (event) => {
    if (!carrying || event.pointerId !== carrying.id) return;
    const { piece } = carrying;
    carrying = null;
    const r = view.getBoundingClientRect();
    const over =
      event.clientX >= r.left && event.clientX <= r.right && event.clientY >= r.top && event.clientY <= r.bottom;
    if (over) dropAt(piece, inDrawing(event.clientX, event.clientY));
  });

  // **A symbol placed by the keyboard**: a cursor the size of a symbol on
  // the board, at its centre, moved by the arrows a grid step at a time;
  // Enter drops it there, Escape stops.
  let placing = null;
  const cursorAt = () => {
    const { node, at } = placing;
    if (!node.isConnected) svg.append(node);
    node.setAttribute("x", String(at.x - 60));
    node.setAttribute("y", String(at.y - 14));
  };
  const startPlacing = (piece) => {
    unname();
    letGo();
    stopEditing();
    const node = document.createElementNS("http://www.w3.org/2000/svg", "rect");
    node.setAttribute("class", "draw-cursor");
    node.setAttribute("width", "120");
    node.setAttribute("height", "28");
    const c = centre();
    placing = { piece, node, at: { x: Math.round(c.x / GRID) * GRID, y: Math.round(c.y / GRID) * GRID } };
    piece.setAttribute("aria-pressed", "true");
    cursorAt();
    view.focus();
    say(`Placing ${piece.textContent.trim()}: the arrows move it, Enter drops it, Escape stops.`);
  };

  // **A wire started by the keyboard**: from the selected step, Tab and
  // Shift+Tab pick the end it goes to among the other steps and turn ends,
  // Enter saves it, Escape stops.
  let connecting = null;
  // Its ends: every other step, turn ends, and where the board bears them,
  // the decoder's port for a call and state for a write.
  const ON_BOARD = { "turn-ends": "gate", "spu.decoder": "decoder", state: "state" };
  const ends = (from) =>
    [
      ...[...svg.querySelectorAll("a.object[data-stands]")].map((a) => a.dataset.name).filter((n) => n && n !== from),
      ...Object.keys(ON_BOARD),
    ].filter((end) => marked(end));
  const marked = (end) =>
    ON_BOARD[end]
      ? svg.querySelector(`[data-end="${ON_BOARD[end]}"]`)
      : svg.querySelector(`a.object[data-stands][data-name="${CSS.escape(end)}"]`);
  const markTarget = () => {
    for (const was of svg.querySelectorAll(".wire-target")) was.classList.remove("wire-target");
    const { targets, i, from } = connecting;
    const node = marked(targets[i]);
    if (node) node.classList.add("wire-target");
    say(`A wire from ${from} to ${targets[i]}: Tab picks another end, Enter saves it, Escape stops.`);
  };
  const stopEditing = () => {
    if (placing) {
      placing.node.remove();
      placing.piece.setAttribute("aria-pressed", "false");
    }
    placing = null;
    connecting = null;
    for (const was of svg.querySelectorAll(".wire-target")) was.classList.remove("wire-target");
  };

  // **The selected step**, the selection's or the focused one's.
  const selectedStep = () => {
    const focused = document.activeElement && document.activeElement.closest && document.activeElement.closest("svg.flow a.object");
    return svg.querySelector("a.object.selected") || focused || null;
  };
  // **The selected fixture** (child 8), the selection's or the focused
  // one's, which the arrows move as they move a step.
  const selectedFixture = () => {
    const focused =
      document.activeElement && document.activeElement.closest && document.activeElement.closest("svg.flow a[data-fixture]");
    return svg.querySelector("a[data-fixture].selected") || focused || null;
  };

  // **A step moved by the keyboard**: from where it stands, a grid step,
  // sent as a move.
  const nudge = (node, dx, dy) => {
    const shift = shiftOf(node);
    const from = sentPlaces.get(keyOf(node)) || {
      x: Number(node.dataset.x) + shift.x,
      y: Number(node.dataset.y) + shift.y,
    };
    const sent = { x: bounded(from.x + dx), y: bounded(from.y + dy) };
    node.dataset.dx = String(sent.x - Number(node.dataset.x));
    node.dataset.dy = String(sent.y - Number(node.dataset.y));
    standAt(node, shiftOf(node));
    placeNode(node, sent);
  };

  const ARROWS = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };

  // **The editor's keys inside the view**, for an operator: a placement's
  // arrows, Enter and Escape; a keyboard wire's Tab, Enter and Escape; and
  // on a selected step C, the arrows and Delete. Answers whether it took
  // the key, so the view's own keys do not.
  const editKey = (event) => {
    if (!placeHref) return false;
    if (placing) {
      const by = ARROWS[event.key];
      if (by) {
        placing.at = { x: placing.at.x + by[0] * GRID, y: placing.at.y + by[1] * GRID };
        cursorAt();
      } else if (event.key === "Enter") {
        const { piece, at } = placing;
        stopEditing();
        dropAt(piece, at);
      } else if (event.key === "Escape") {
        stopEditing();
        say("");
      } else return false;
      event.preventDefault();
      return true;
    }
    if (connecting) {
      if (event.key === "Tab") {
        const n = connecting.targets.length;
        connecting.i = (connecting.i + (event.shiftKey ? n - 1 : 1)) % n;
        markTarget();
      } else if (event.key === "Enter") {
        const { from, targets, i } = connecting;
        stopEditing();
        wire(from, targets[i]);
      } else if (event.key === "Escape") {
        stopEditing();
        say("");
      } else return false;
      event.preventDefault();
      return true;
    }
    const step = selectedStep();
    if (!step) {
      // A fixture takes the arrows alone: nobody connects or removes one.
      const fixture = selectedFixture();
      const by = fixture && ARROWS[event.key];
      if (!by) return false;
      nudge(fixture, by[0] * GRID, by[1] * GRID);
      event.preventDefault();
      return true;
    }
    const by = ARROWS[event.key];
    if (by) {
      nudge(step, by[0] * GRID, by[1] * GRID);
    } else if (event.key === "c" || event.key === "C") {
      if (!step.hasAttribute("data-stands")) {
        say(`No step stands at ${step.dataset.name}: a wire reaches a standing step alone.`);
      } else {
        connecting = { from: step.dataset.name, targets: ends(step.dataset.name), i: 0 };
        markTarget();
      }
    } else if (event.key === "Delete") {
      const name = step.dataset.name;
      const sure = window.confirm(
        `Remove the step ${name}? It leaves the board and stays in the history; Undo brings it back.`,
      );
      if (sure) act(removeHref, { kind: "step", target: name }, `The removal of ${name}`);
    } else return false;
    event.preventDefault();
    return true;
  };

  // **A piece picked in Pieces**, marked while in hand: a shape waits for
  // a click on the board, a kind of wire lights the ends it may start at.
  // Picked again, or Escape, it is let go.
  const pick = (piece) => {
    unname();
    if (drawing && drawing.piece === piece) {
      letGo();
      say("");
      return;
    }
    stopEditing();
    letGo();
    const words = piece.textContent.trim();
    // **No second tee wire** (CodeRabbit on #384): with the tee's one wire
    // standing, its kind lights nothing and the line says where its ends
    // change.
    if (piece.dataset.wire === "keeps" && teeWired()) {
      say(TEE_WIRED);
      return;
    }
    drawing = piece.dataset.wire
      ? { piece, kind: piece.dataset.wire, said: words, from: null }
      : { piece, shape: piece.dataset.draw, said: words };
    piece.setAttribute("aria-pressed", "true");
    light();
    // **A call with no step standing** (the operator's walk of 2026-12-08):
    // only a step's call reaches the decoder, so the line says to place one.
    if (drawing.kind === "call" && !svg.querySelector("a.object[data-stands]")) {
      say("place a step first: a call runs from a step to the decoder");
      return;
    }
    say(
      drawing.kind
        ? `${words}: click its from end on the board, lit. Escape lets go.`
        : `${words}: click a place on the board to put it there. Escape lets go.`,
    );
  };
  if (placeHref) {
    // **A kind of wire is picked by a click, or by Enter or Space**; its
    // ends are then clicked, or reached by Tab and taken by Enter.
    for (const piece of document.querySelectorAll("#pieces [data-wire]")) {
      piece.addEventListener("click", () => pick(piece));
      piece.addEventListener("keydown", (event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          pick(piece);
        }
      });
    }
    for (const piece of document.querySelectorAll("#pieces [data-draw]")) {
      piece.addEventListener("click", () => pick(piece));
      piece.addEventListener("pointerdown", (event) => {
        if (event.pointerType === "mouse" && event.button !== 0) return;
        event.preventDefault();
        carrying = { piece, id: event.pointerId };
      });
      piece.addEventListener("keydown", (event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          startPlacing(piece);
        }
      });
    }
    // **Ctrl+Z undoes the person's own last act** on the agent's drawing,
    // anywhere on the page but a field being typed in.
    document.addEventListener("keydown", (event) => {
      if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
      if (event.key !== "z" && event.key !== "Z") return;
      if (event.target.closest && event.target.closest("input, textarea, select")) return;
      event.preventDefault();
      act(undoHref, {}, "The undo of your last act");
    });
    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && (placing || connecting)) {
        stopEditing();
        say("");
      }
    });
    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && drawing) {
        letGo();
        say("");
      }
    });
    // **The name box's keys and its leaving** (#384, round 2): Enter names
    // the pending step, never the browser's own sending of the form;
    // Escape takes it away; the box left empty, as the focus goes elsewhere
    // in the page, takes it away too.
    if (nameForm) {
      nameField.addEventListener("keydown", (event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          nameIt();
        } else if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          if (unname()) {
            view.focus();
            say("");
          }
        }
      });
      nameField.addEventListener("blur", () => {
        if (!document.hasFocus() || nameField.value.trim()) return;
        if (unname()) say("");
      });
    }
  }

  draw();
}
