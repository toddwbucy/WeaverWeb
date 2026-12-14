// A table's CSV import form (Spec 6.4): a file chosen is read as text into
// its form's `csv` field. Without script the picker stays hidden and the
// file is pasted into the field. The page writes nothing here: the form's
// own Import posts what the field holds. No inline script.

// **The pickers shown**, now and after each swap of a pane.
const show = () => {
  for (const picker of document.querySelectorAll("label.csv-file[hidden]")) {
    picker.hidden = false;
  }
};
show();
document.body.addEventListener("htmx:afterSettle", show);

// **A file read into its form's field**, at most 1 MiB, as text. A file
// refused or not read is said beside its picker, the field left as it
// stood. Only the form's latest selection lands: each selection and each
// keystroke advances the form's generation.
const MOST = 1 << 20;
const generations = new WeakMap();
const advance = (form) => {
  const generation = (generations.get(form) ?? 0) + 1;
  generations.set(form, generation);
  return generation;
};
const say = (input, words) => {
  const label = input.closest("label.csv-file");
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
  if (!(input instanceof HTMLInputElement) || !input.matches("input[data-csv-file]")) return;
  const form = input.form;
  if (!form) return;
  const generation = advance(form);
  const file = input.files && input.files[0];
  if (!file) return;
  if (file.size > MOST) {
    input.value = "";
    say(input, "The file is over 1 MiB, more than an import takes.");
    return;
  }
  let text;
  try {
    text = await file.text();
  } catch {
    if (generations.get(form) === generation && form.isConnected) {
      say(input, "The file could not be read; the field is as it stood.");
    }
    return;
  }
  if (generations.get(form) !== generation || !form.isConnected) return;
  say(input, "");
  form.elements.namedItem("csv").value = text;
});

// **Typing in the field** leaves a read still in flight unlanded.
document.addEventListener("input", (event) => {
  const field = event.target;
  if (!(field instanceof HTMLTextAreaElement) || field.name !== "csv" || !field.form) return;
  advance(field.form);
});
