// The Prepare state page's file pickers (Spec 6.4, child 3): an entry's
// value read from a file is placed in its box's field and marked as from a
// file; typing in the field marks it typed again. Without script the
// pickers stay hidden and a value is typed or pasted. The page writes
// nothing here: the box's own form saves the value. No inline script.

// **The pickers shown**, now and after each swap of an entries' box.
const show = () => {
  for (const picker of document.querySelectorAll("label.state-file[hidden]")) {
    picker.hidden = false;
  }
};
show();
document.body.addEventListener("htmx:afterSettle", show);

// **A file read into its box's field**, at most 1 MiB, as UTF-8 text; the form's
// source becomes `file`. A file refused or not read is said beside its
// picker, the field and its source left as they stood, and the picker is
// never left invalid, so Save still posts what the field holds. **Only the
// form's latest input is applied** (CodeRabbit on #416): each selection and
// each keystroke advances the form's generation, and a read lands only while
// its generation is current and its form still on the page.
const MOST = 1 << 20;
const generations = new WeakMap();
const advance = (form) => {
  const generation = (generations.get(form) ?? 0) + 1;
  generations.set(form, generation);
  return generation;
};
const say = (input, words) => {
  const label = input.closest("label.state-file");
  if (!label) return;
  let said = label.querySelector("span.note");
  if (!said) {
    said = document.createElement("span");
    said.className = "note";
    said.setAttribute("role", "status");
    label.append(said);
  }
  said.textContent = words;
};
document.addEventListener("change", async (event) => {
  const input = event.target;
  if (!(input instanceof HTMLInputElement) || !input.matches("input[data-state-file]")) return;
  const form = input.form;
  if (!form) return;
  const generation = advance(form);
  const file = input.files && input.files[0];
  if (!file) return;
  if (file.size > MOST) {
    input.value = "";
    say(input, "The file is over 1 MiB, more than any value's spelling.");
    return;
  }
  // **Decoded strictly as UTF-8**: a lossy read would turn a byte that is
  // not UTF-8 into U+FFFD without a word, and Save would keep it, so a file
  // in another encoding is refused here and the field left as it stood, as
  // the CSV import's picker does (`prepare_import.js`).
  let text;
  try {
    const bytes = await file.arrayBuffer();
    try {
      text = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    } catch {
      if (generations.get(form) === generation && form.isConnected) {
        // The selection cleared, so choosing the same file again, saved
        // as UTF-8, is a change the picker hears (CodeRabbit on #444).
        input.value = "";
        say(input, "The file is not UTF-8; save it as UTF-8 and choose it again. The field is as it stood.");
      }
      return;
    }
  } catch {
    if (generations.get(form) === generation && form.isConnected) {
      input.value = "";
      say(input, "The file could not be read; the field is as it stood.");
    }
    return;
  }
  if (generations.get(form) !== generation || !form.isConnected) return;
  say(input, "");
  form.elements.namedItem("value").value = text;
  form.elements.namedItem("source").value = "file";
});

// **Typing marks the value typed again**, and a read still in flight no
// longer lands.
document.addEventListener("input", (event) => {
  const field = event.target;
  if (!(field instanceof HTMLTextAreaElement) || field.name !== "value" || !field.form) return;
  const source = field.form.elements.namedItem("source");
  if (source) source.value = "typed";
  advance(field.form);
});

// **A seed's refusal drawn in its pane** (CodeRabbit on #416): the layout
// draws 409 and leaves 422 unswapped, and a seed refused before any record
// (no prompt, a value missing or misfit, the frame past its bound) answers
// 422 with its reason, which a page drawn before the state moved would
// otherwise never show.
document.body.addEventListener("htmx:beforeSwap", (event) => {
  const target = event.detail.target;
  if (event.detail.xhr.status === 422 && target instanceof HTMLElement && target.id === "seed-box") {
    event.detail.shouldSwap = true;
    event.detail.isError = false;
  }
});
