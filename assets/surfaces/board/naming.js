// The board's name box (#384, round 2; Spec 6.3): a shape put at a place
// stands pending, dashed, and the box opens beside it; Enter saves the step
// under the name typed, to the route the box's form names alone; Escape, or
// the box left empty, takes the pending shape away and writes nothing.
// `board.js` builds one with the drawing, the route of moves (the box is on
// the page for an operator alone), the reads it calls and released, which
// runs a redraw held for the pending step.

export const namerOf = ({ svg, view, placeHref, say, select, redraw, released }) => {
  // **The name box** (#384, round 2), on the page for an operator alone:
  // its form, the route its form names and its field; and **a step
  // pending**, its symbol, its place, its shape drawn on the board and
  // whether its save is in flight; none while no box is open.
  const nameForm = placeHref ? document.querySelector(".board form.name-box") : null;
  const sketchesHref = nameForm ? nameForm.getAttribute("action") : null;
  const nameField = nameForm ? nameForm.querySelector('input[name="name"]') : null;
  const nameSaid = nameForm ? nameForm.querySelector(".name-said") : null;
  let naming = null;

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
    released();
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
      // The board's own address (act 2b): the bare loop address is the ring.
      const here = window.location.pathname + "?board=open" + (object ? `&object=${encodeURIComponent(object)}` : "");
      await select(here + (talk ? "&strip=talk" : ""));
      redraw();
      say(`The step ${name}: saved at its place.`);
      return;
    }
    nameSaid.textContent = status === 409 ? TAKEN : status === 0 ? NOT_SENT : answer.responseText.trim();
    nameField.focus();
  };

  return { nameForm, nameField, pending: () => naming, boxAt, unname, pendAt, nameIt };
};
