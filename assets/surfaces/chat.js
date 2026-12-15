// The agent's chat (Spec 6.3, act 2c): the person's own words are drawn in
// the chat's log as their turn leaves, from the composer's field and as text
// alone, and the field is cleared once the turn is answered. The server
// answers nothing of the text and this module keeps nothing: a reload
// starts the chat empty. It sends nothing; htmx posts the form. No inline
// script.
const log = document.getElementById("chat-log");
const form = document.querySelector("form.chat-compose");
if (log && form) {
  const field = form.querySelector("textarea");
  form.addEventListener("htmx:beforeRequest", () => {
    const turn = document.createElement("p");
    turn.className = "chat-turn";
    const who = document.createElement("b");
    who.textContent = "you";
    const words = document.createElement("span");
    words.textContent = field.value;
    turn.append(who, " ", words);
    log.append(turn);
  });
  form.addEventListener("htmx:afterRequest", (event) => {
    if (event.detail.successful) {
      field.value = "";
    }
  });
}
