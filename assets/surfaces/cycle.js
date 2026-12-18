// The data cycle's Trace lane (Spec 6.5, act b): it reads the stream the
// lane's `data-stream` names and places each card the server sends, rendered
// and escaped there, in the lane: a card already drawn is replaced in place,
// by its id, and a new one appended; the State lane's entries card is
// replaced whole as a write lands. It computes nothing the server did not
// send. Where the page follows the latest turn, the stream's `turn` event
// draws the next turn by loading the page again. A closed view says why.

const lane = document.querySelector("ol.cycle-trace[data-stream]");

// The server's HTML for one card, as a node.
const parsed = (html) => {
  const holder = document.createElement("template");
  holder.innerHTML = html;
  return holder.content.firstElementChild;
};

if (lane) {
  const stream = new EventSource(lane.dataset.stream);
  stream.addEventListener("card", (message) => {
    const card = parsed(message.data);
    if (!card) return;
    const atEnd = lane.scrollTop + lane.clientHeight >= lane.scrollHeight - 1;
    const drawn = card.id ? document.getElementById(card.id) : null;
    if (drawn) {
      drawn.replaceWith(card);
    } else {
      lane.append(card);
    }
    if (atEnd) lane.scrollTop = lane.scrollHeight;
  });
  // The live view's own mark, a sentence: a view fallen behind the window.
  stream.addEventListener("mark", (message) => {
    const li = document.createElement("li");
    li.className = "cycle-card gap";
    const line = document.createElement("span");
    line.className = "line";
    line.textContent = message.data;
    li.append(line);
    lane.append(li);
  });
  // The State lane's entries card, sent whole as a write lands.
  stream.addEventListener("entries", (message) => {
    const card = parsed(message.data);
    const drawn = document.getElementById("cycle-entries");
    if (card && drawn) drawn.replaceWith(card);
  });
  stream.addEventListener("turn", () => {
    stream.close();
    window.location.reload();
  });
  stream.addEventListener("closed", (message) => {
    stream.close();
    const said = document.getElementById("cycle-window");
    if (said) said.textContent = `The view closed: ${message.data}`;
  });
}
