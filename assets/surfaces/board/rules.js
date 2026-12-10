// The board's wiring rules (Spec 6.3; the board as the harness, child 3's
// `store::loop_diagram::kind_of`, which the server checks again): the ends
// each kind of wire joins, in data and in words, and the end a node of the
// drawing stands for. Pure: no state, no request, no listener. `board.js`
// imports them.

// **The ends each kind of wire joins** (Spec 6.3; the board as the
// harness, child 3's `store::loop_diagram::kind_of`, which the server
// checks again): `step` is any step's name, every other word a fixed
// piece's end. A flow never runs from turn in straight to turn ends, and
// no wire joins an end to itself.
export const KINDS = {
  flow: { from: ["step", "turn-in"], to: ["step", "turn-ends"] },
  call: { from: ["step"], to: ["spu.decoder"] },
  write: { from: ["step"], to: ["state"] },
  read: { from: ["state"], to: ["step"] },
  keeps: { from: ["tee"], to: ["state"] },
};
// **What each kind joins, in words**, said where a click takes nothing.
export const JOINS = {
  flow: "a flow runs from a step or turn in to a step or turn ends",
  call: "a call runs from a step to the decoder's port",
  write: "a write runs from a step to state",
  read: "a read runs from state to a step",
  keeps: "the tee's one wire runs from the tee to state",
};
export const FIXED = ["turn-in", "turn-ends", "spu.decoder", "tee", "state"];
export const roleOf = (end) => (FIXED.includes(end) ? end : "step");
export const admitsFrom = (kind, from) => KINDS[kind].from.includes(roleOf(from));
export const admits = (kind, from, to) =>
  admitsFrom(kind, from) &&
  KINDS[kind].to.includes(roleOf(to)) &&
  from !== to &&
  !(from === "turn-in" && to === "turn-ends");
// **The kind two ends make**, or none where no kind admits them.
export const kindOf = (from, to) => Object.keys(KINDS).find((kind) => admits(kind, from, to)) || null;

// **The end a node of the drawing stands for**, on the side asked: a
// step's name; the gate's turn in as a from end and turn ends as a to
// end; the decoder's port; the tee; state. None for anything else, the
// SPU's box and a dashed port among them.
export const endOf = (node, side) => {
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
