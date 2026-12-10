// The board's writes (Spec 6.3; act J3, child 2, and the board as the
// business process, child 4): a move, to the address the
// drawing names, and the drawing's three other writes, a wire, a removal
// and an undo, each to its own route alone, all sent in turn on one queue.
// Each write then has the board redrawn, so the board is the server's.
// `board.js` builds one with the four addresses and the reads it calls.

export const writerOf = ({ placeHref, wiresHref, removeHref, undoHref, keyOf, sentPlaces, redraw, select, say }) => {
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

  return { placeNode, act, wire };
};
