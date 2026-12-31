// The Analysis tab's keys and its box of the fork (Spec 6.7): Up and Down go to the turn before and after the open one, by
// the links the page itself draws; a number presses the mark that shows it, U takes the open mark
// back and N goes to its note. In a field a key is the field's own, and Escape leaves it. A box that
// is itself the focused thing and has more to show is scrolled by Up and Down.
//
// While a press is on its way the boxes take no letter, since the answer draws them anew, and a
// further press or link waits for that answer. Where the answer asks or refuses, or draws another mark
// in the pressed button's place, it is let go. A
// page that holds words which are not saved asks before it is left.
//
// The button of the fork's box says what it does by the words that stand there, and the reason
// beside it is the one for that. What the server takes the press for, it reads from the words
// itself. Where the fork takes messages the box is Talk's composer, which htmx sends and chat.js
// draws. This module sends nothing itself and keeps nothing.
"use strict";
(() => {
  const open = document.querySelector(".turn-pick.here");
  open?.scrollIntoView({ block: "nearest" });
  // The fork stands under the turn that it left where the page has no room beside it.
  document.querySelector(".pair > :last-child")?.scrollIntoView({ block: "nearest" });

  // What is said in the fork from here on stands at the end of the middle column, which stays there
  // once a message is sent, until the person scrolls back.
  const middle = document.getElementById("look-middle");
  let follows = false;
  middle?.addEventListener("scroll", () => {
    follows &&= middle.scrollHeight - middle.scrollTop - middle.clientHeight < 40;
  });
  document.addEventListener("htmx:beforeRequest", (event) => {
    if (event.detail?.elt?.matches?.("#look-fork-box .chat-compose, #talk-now form")) follows = true;
  });
  if (middle) {
    new MutationObserver(() => {
      if (follows) middle.scrollTop = middle.scrollHeight;
    }).observe(middle, { childList: true, subtree: true });
  }

  const plain = (text) => text.replaceAll("\r\n", "\n");
  const says = () => {
    const box = document.querySelector("#look-fork-box textarea[data-was]");
    const button = document.querySelector("#look-fork-box .try");
    if (!box || !button) return;
    const now = plain(box.value) === plain(box.dataset.was) ? "same" : "other";
    button.textContent = button.dataset[now];
    let can = true;
    for (const why of document.querySelectorAll("#look-fork-box [data-why]")) {
      why.hidden = why.dataset.why !== now;
      can = can && why.hidden;
    }
    button.disabled = !can;
  };
  says();
  document.addEventListener("input", (event) => {
    if (event.target.closest("#look-fork-box")) says();
  });
  const column = () => document.getElementById("look-marks");
  const boxes = () => [...(column()?.querySelectorAll("textarea") ?? [])];
  const all = () => [...document.querySelectorAll(".look-side textarea:not([readonly])")];

  document.addEventListener("keydown", (event) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || event.isComposing) return;
    if (event.target.closest("input, textarea, select, [contenteditable]")) {
      if (event.key === "Escape") event.target.blur();
      return;
    }
    const key = event.key.toLowerCase();
    if (key === "n") {
      const note = document.getElementById("text-note");
      if (!note) return;
      event.preventDefault();
      note.focus();
      return;
    }
    if (/^[1-9u]$/.test(key)) {
      if (!event.repeat) column()?.querySelector(`[data-key="${key}"]`)?.click();
      return;
    }
    const box = event.target;
    if (box.matches(".look [tabindex]") && box.scrollHeight > box.clientHeight) return;
    const to = { ArrowUp: "previousElementSibling", ArrowDown: "nextElementSibling" }[event.key];
    const turn = to && open?.[to];
    if (!turn?.matches(".turn-pick")) return;
    event.preventDefault();
    turn.click();
  });

  // The form whose answer is awaited, what was pressed meanwhile, and whether the focus was in it.
  let asking = null;
  let next = null;
  let within = false;
  // The form that is sent as a page of its own, whose words go with it.
  let leaving = null;
  const ours = (event) => event.detail?.elt?.matches?.("#look-marks form");
  const answered = () => {
    asking = null;
    const to = next;
    next = null;
    if (within && document.activeElement === document.body) {
      const buttons = column()?.querySelector("#mark-no, [aria-pressed=true], button");
      buttons?.focus();
    }
    if (!to || column()?.querySelector(".mark-ask, #look-said:not(:empty)")) return;
    // The new column's button of that name may be another mark's by now: then nothing is pressed.
    const now = (to.id && document.getElementById(to.id)) || to;
    if (now.name === to.name && now.value === to.value) now.click();
  };
  document.addEventListener("htmx:beforeRequest", (event) => {
    if (!ours(event)) return;
    asking = event.detail.elt;
    within = asking.contains(document.activeElement);
    for (const box of boxes()) box.readOnly = true;
  });
  document.addEventListener("htmx:afterRequest", (event) => {
    if (!ours(event) || !asking?.isConnected) return;
    // The answer drew no boxes, so these still hold what was typed.
    for (const box of boxes()) box.readOnly = false;
    if (!event.detail.xhr?.status) {
      document.getElementById("look-said").textContent =
        "Weaver Web did not answer, so this may not be saved. Press again.";
    }
    answered();
  });
  document.addEventListener("htmx:afterSettle", () => {
    says();
    if (asking && !asking.isConnected) answered();
  });
  document.addEventListener("click", (event) => {
    if (!asking || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const to = event.target.closest?.("a[href], .look-side button, #look-foot button");
    if (!to) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    next = to;
  }, true);
  document.addEventListener("submit", (event) => {
    if (!event.defaultPrevented) leaving = event.target;
  });
  window.addEventListener("beforeunload", (event) => {
    const goes = leaving;
    leaving = null;
    const typed = all().some((box) => box.form !== goes && box.value !== box.defaultValue);
    const unsaved = column()?.querySelector("form[data-unsaved]");
    if (typed || (unsaved && unsaved !== goes)) event.preventDefault();
  });
})();
