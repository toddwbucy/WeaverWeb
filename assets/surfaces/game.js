// A game of a benchmark (Spec 6.9). The page fetches itself anew while the game goes on. This keeps
// each box where it was scrolled to, what was folded as it was, the focus on its place, and the
// newest message in sight where it was in sight. Where an ask fails it says so, and it stops asking
// where the page is not to be had any more. Up and Down go to the message before and after the open
// one, by the links the page itself draws. It sends nothing itself and keeps nothing.
"use strict";
(() => {
  const by = (id) => document.getElementById(id);
  const open = () => document.querySelector(".turn-pick.here");
  open()?.scrollIntoView({ block: "nearest" });
  document.querySelector("#game .stands")?.scrollIntoView({ block: "center" });
  const boxes = () => [...document.querySelectorAll("#game .bench-box[id]")];
  const folds = () => [...document.querySelectorAll("#game details")];
  const named = (fold) => fold.querySelector("summary").textContent;
  const inSight = () => {
    const [row, box] = [open(), by("game-messages")].map((e) => e?.getBoundingClientRect());
    return !!row && !!box && row.bottom > box.top && row.top < box.bottom;
  };
  let stood = { tops: new Map(), folds: new Map(), focus: "", fold: "", sight: true };
  document.addEventListener("htmx:beforeSwap", () => {
    const at = document.activeElement?.closest("#game") ? document.activeElement : null;
    stood = {
      tops: new Map(boxes().map((box) => [box.id, box.scrollTop])),
      folds: new Map(folds().map((fold) => [named(fold), fold.open])),
      // A fold is known by its words, and all else that takes the focus by its name.
      focus: at?.id || "",
      fold: at?.matches("summary") ? at.textContent : "",
      sight: inSight(),
    };
  });
  document.addEventListener("htmx:afterSwap", () => {
    for (const fold of folds()) fold.open = stood.folds.get(named(fold)) ?? fold.open;
    for (const box of boxes()) box.scrollTop = stood.tops.get(box.id) ?? 0;
    const fold = stood.fold && folds().find((fold) => named(fold) === stood.fold);
    const at = stood.focus ? by(stood.focus) : fold && fold.querySelector("summary");
    at?.focus({ preventScroll: true });
    if (stood.sight && document.querySelector("#game[data-follows]")) {
      open()?.scrollIntoView({ block: "nearest" });
    }
  });
  document.addEventListener("htmx:afterRequest", (event) => {
    const { successful, xhr } = event.detail;
    if (successful) by("game-said").textContent = "";
    else if (!xhr?.status) by("game-said").textContent = "Weaver Web does not answer. This page tries again.";
    if ([401, 404].includes(xhr?.status)) by("game-again")?.remove();
  });
  document.addEventListener("keydown", (event) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || event.isComposing) return;
    const at = event.target;
    if (at !== document.body && !at.closest("#game")) return;
    if (at.matches("#game .bench-box") && at.scrollHeight > at.clientHeight) return;
    const step = { ArrowUp: -1, ArrowDown: 1 }[event.key];
    const all = [...document.querySelectorAll("a.turn-pick")];
    const to = step && all[all.indexOf(open()) + step];
    if (!to) return;
    event.preventDefault();
    to.click();
  });
})();
