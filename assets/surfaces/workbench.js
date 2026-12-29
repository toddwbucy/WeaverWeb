// The Workbench's slide (Spec 6.6): which way the steps move. A page leaving keeps its step's
// number in this window's session store, and the page arriving compares its own: an earlier step
// slides back, and the same step does not slide. It reads and writes nothing else.
// A box marked data-end stands at its end, and stays there as it grows or is made smaller,
// until the person scrolls back.
"use strict";
(() => {
  const KEY = "weaver-workbench-step";
  const step = () => Number(document.querySelector("[data-step]")?.dataset.step ?? 0);
  addEventListener("pageswap", () => sessionStorage.setItem(KEY, String(step())));
  addEventListener("pagereveal", (event) => {
    if (!event.viewTransition) return;
    const before = Number(sessionStorage.getItem(KEY) ?? 0);
    const now = step();
    if (now === before) event.viewTransition.skipTransition();
    else document.documentElement.dataset.slide = now < before ? "back" : "forward";
  });
  addEventListener("DOMContentLoaded", () => {
    for (const box of document.querySelectorAll("[data-end]")) {
      let follows = true;
      const end = () => { if (follows) box.scrollTop = box.scrollHeight; };
      box.addEventListener("scroll", () => {
        follows = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
      });
      new MutationObserver(end).observe(box, { childList: true, subtree: true });
      new ResizeObserver(end).observe(box);
      end();
    }
  });
})();
