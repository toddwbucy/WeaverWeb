// The agent's chat (Spec 6.3, act 2c): the person's own words are drawn in
// the chat's log as their turn leaves, from the composer's field and as text
// alone. The field is cleared only once the turn is answered (a 2xx), and
// only while it still holds the words sent, so a draft typed while the turn
// was in flight stays: a refusal before the turn left the server is drawn
// in the log as its fragment and the words stay in the field to be changed. A turn the server did not answer (an error the page
// does not swap, or no response) leaves a line in the log saying so. The
// server answers nothing of the text and this module keeps nothing: a
// reload starts the chat empty. It sends nothing; htmx posts the form. No
// inline script.
const NO_ANSWER =
  "No answer came back for this turn. It may have reached the agent: the live trace on the agent's page shows what arrived.";
const log = document.getElementById("chat-log");
const form = document.querySelector("form.chat-compose");
if (log && form) {
  const field = form.querySelector("textarea");
  let sent = "";
  form.addEventListener("htmx:beforeRequest", () => {
    sent = field.value;
    const turn = document.createElement("p");
    turn.className = "chat-turn";
    const who = document.createElement("b");
    who.textContent = "you";
    const words = document.createElement("span");
    words.textContent = sent;
    turn.append(who, " ", words);
    log.append(turn);
  });
  form.addEventListener("htmx:afterRequest", (event) => {
    const status = event.detail.xhr ? event.detail.xhr.status : 0;
    if (status >= 200 && status < 300) {
      if (field.value === sent) {
        field.value = "";
      }
    } else if (event.detail.successful !== true) {
      const none = document.createElement("p");
      none.className = "note";
      none.setAttribute("role", "status");
      none.textContent = NO_ANSWER;
      log.append(none);
    }
  });
}
// A held turn's deadline (Spec 6.3, s107c): each second, the time left is
// drawn beside the deadline's text, as text, from the harness's wall clock
// and so approximate; past it, the hold has lapsed. The panel is re-fetched
// every 5 s, so the deadline is looked up at each tick. It sends nothing.
const leftOf = (ms) => {
  if (ms <= 0) {
    return ", lapsed";
  }
  const s = Math.floor(ms / 1000);
  return `, ${Math.floor(s / 60)} min ${s % 60} s left`;
};
const countDown = () => {
  for (const at of document.querySelectorAll("[data-deadline-ms]")) {
    const to = Number(at.dataset.deadlineMs);
    const left = at.parentElement ? at.parentElement.querySelector(".held-left") : null;
    if (left && Number.isFinite(to)) {
      left.textContent = leftOf(to - Date.now());
    }
  }
};
setInterval(countDown, 1000);
// The panel's refresh swaps in an empty countdown: fill it at once.
document.body.addEventListener("htmx:afterSwap", countDown);
