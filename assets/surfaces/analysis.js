// The Analysis tab's keys (Spec 6.7): Up and Down go to the turn before and after the open one, by
// the links the page itself draws. In a field a key is the field's own, and in the turn's box Up and
// Down scroll while it has more to show. It sends nothing, reads no text of a turn and keeps nothing.
"use strict";
(() => {
  const open = document.querySelector(".turn-pick.here");
  open?.scrollIntoView({ block: "nearest" });
  document.addEventListener("keydown", (event) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || event.isComposing) return;
    if (event.target.closest("input, textarea, select, [contenteditable]")) return;
    const box = event.target.closest(".look [tabindex]");
    if (box && box.scrollHeight > box.clientHeight) return;
    const to = { ArrowUp: "previousElementSibling", ArrowDown: "nextElementSibling" }[event.key];
    const turn = to && open?.[to];
    if (!turn?.matches(".turn-pick")) return;
    event.preventDefault();
    turn.click();
  });
})();
