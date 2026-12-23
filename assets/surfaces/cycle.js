// The data cycle's Trace lane (Spec 6.5, act b): it reads the stream the
// lane's `data-stream` names and places each card the server sends, rendered
// and escaped there, in the lane: a card already drawn is replaced in place,
// by its id, and a new one appended; the State lane's entries card is
// replaced whole as a write lands. It computes nothing the server did not
// send. Where the page follows the latest turn, the stream's `turn` event
// draws the next turn in place: the page is read again from the server and
// its window sentence, turns, opened column and lanes replace these, while
// the chat, its log, its form and its focus stay as they are, so a turn
// sent from this page's own chat keeps its answer. **The loop's text box is
// kept** where it holds text not saved (typed in, or the person's text kept
// at 409, marked `data-unsaved`) or the focus: the column stays as drawn,
// with the version it was read over, so a Save still meets the stale-head
// check. The page is read from the lane's `data-page` where it names one
// (the 409 page, drawn at the post's address), else from this address,
// read once as the script starts. `#cycle-said`, outside what is replaced,
// says one short line per turn drawn. A closed view says why.

// The regions a later turn replaces, by their selectors; never the chat.
const REPLACED = ["#cycle-window", "nav.cycle-turns", "aside.cycle-open", "div.cycle-lanes"];

// The server's HTML for one card, as a node.
const parsed = (html) => {
  const holder = document.createElement("template");
  holder.innerHTML = html;
  return holder.content.firstElementChild;
};

let stream = null;

// Whether the opened column holds the loop's text box with text not saved,
// or the focus, so a turn drawn in place keeps it.
const kept = (drawn) => {
  const box = drawn.querySelector("textarea[name=text]:not([readonly])");
  if (!box) return false;
  return (
    box.value !== box.defaultValue ||
    box.hasAttribute("data-unsaved") ||
    drawn.contains(document.activeElement)
  );
};

// The page's own address, read once: a later turn's lane, drawn from it,
// names none.
const first = document.querySelector("ol.cycle-trace");
const address = (first && first.dataset.page) || window.location.href;

// The next turn, drawn in place from the page the server renders now.
const drawNext = async (turn) => {
  try {
    const answer = await fetch(address, {
      credentials: "same-origin",
      headers: { Accept: "text/html" },
    });
    if (!answer.ok) throw new Error(`the page answered ${answer.status}`);
    const page = new DOMParser().parseFromString(await answer.text(), "text/html");
    for (const selector of REPLACED) {
      const drawn = document.querySelector(selector);
      const fresh = page.querySelector(selector);
      if (selector === "aside.cycle-open" && drawn && kept(drawn)) continue;
      if (drawn && fresh) drawn.replaceWith(document.importNode(fresh, true));
    }
    const said = document.getElementById("cycle-said");
    if (said) said.textContent = `Turn ${turn} drawn.`;
    listen();
  } catch (failure) {
    const said = document.getElementById("cycle-window");
    if (said) said.textContent = `Turn ${turn} started; reload the page to draw it (${failure.message}).`;
  }
};

// The stream of the lane drawn now.
const listen = () => {
  const lane = document.querySelector("ol.cycle-trace[data-stream]");
  if (!lane) return;
  stream = new EventSource(lane.dataset.stream);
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
  // The State lane's entries card, sent whole as a write lands.
  stream.addEventListener("entries", (message) => {
    const card = parsed(message.data);
    const drawn = document.getElementById("cycle-entries");
    if (card && drawn) drawn.replaceWith(card);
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
  stream.addEventListener("turn", (message) => {
    stream.close();
    drawNext(message.data);
  });
  stream.addEventListener("closed", (message) => {
    stream.close();
    const said = document.getElementById("cycle-window");
    if (said) said.textContent = `The view closed: ${message.data}`;
  });
};

listen();
