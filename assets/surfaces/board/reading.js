// The board's reads (Spec 6.3, act J2): a page read with a GET, the
// selection taken from it, so the board keeps its pan and zoom, and the
// board redrawn from the page's own address after a write. Only the latest
// selection and the latest redraw land. `board.js` builds one with the
// drawing, the view, the marks and stands it keeps, and two callbacks: busy,
// whether an object, a wire or the name box is in hand, and hold, which
// keeps a redraw for the release.

export const readerOf = ({ svg, view, home, draw, light, standAt, shiftOf, busy, hold }) => {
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
  // **A quiet redraw reloads nothing** (CodeRabbit on #411): one the page
  // asks by itself, at a turn's `proposal-said`, leaves the page as it
  // stands where its read fails, so a message half typed in the composer
  // is never lost to it. A redraw the person's own act asked is owed until
  // one lands, so a quiet one passing it reloads where it fails; a held
  // redraw's re-run, asked with no word, keeps the quietness it was held
  // with.
  let owed = false;
  let heldQuiet = null;
  const redraw = async (quiet) => {
    if (quiet === undefined) {
      quiet = heldQuiet === true;
      heldQuiet = null;
    }
    if (!quiet) owed = true;
    const mine = ++drawn;
    const seen = landed;
    const here = window.location.pathname + window.location.search;
    try {
      const page = await read(here);
      if (mine !== drawn) return;
      if (seen !== landed) {
        redraw(!owed);
        return;
      }
      // **A redraw waits for a wire in hand too** (CodeRabbit on #370),
      // so its preview stands until it is let go.
      if (busy()) {
        heldQuiet = !owed;
        hold();
        return;
      }
      const fresh = page.querySelector(".board-view svg.flow");
      if (!fresh) throw new Error("no board");
      // **The focus follows its node** (CodeRabbit on #370): a step or
      // fixture focused before the redraw is focused again in its new
      // drawing, else the view, unless the focus has gone elsewhere.
      const had = document.activeElement && svg.contains(document.activeElement) ? keyOf(document.activeElement) : null;
      svg.replaceChildren(...[...fresh.childNodes].map((n) => document.importNode(n, true)));
      // **The proposal's bars come with the drawing** (CodeRabbit on
      // #411), so a refusal said beside the board goes once a later
      // proposal is kept, and the standing proposal's bar comes. **Bars
      // that did not change stay**, with a piece chosen in Accept one
      // piece and the focus inside them.
      const freshBars = page.querySelector("#proposal-bars");
      const bars = document.getElementById("proposal-bars");
      if (freshBars && bars && freshBars.innerHTML !== bars.innerHTML) {
        bars.replaceWith(document.importNode(freshBars, true));
      }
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
      owed = false;
    } catch {
      if (mine === drawn && owed) window.location.reload();
    }
  };

  return { select, redraw, keyOf, sentPlaces };
};
