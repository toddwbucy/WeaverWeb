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

// **A file read into its box's field**, at most 1 MiB, as text; the form's
// source becomes `file`.
const MOST = 1 << 20;
document.addEventListener("change", async (event) => {
  const input = event.target;
  if (!(input instanceof HTMLInputElement) || !input.matches("input[data-state-file]")) return;
  const file = input.files && input.files[0];
  const form = input.form;
  if (!file || !form) return;
  if (file.size > MOST) {
    input.setCustomValidity("The file is over 1 MiB, more than any value's spelling.");
    input.reportValidity();
    input.value = "";
    return;
  }
  input.setCustomValidity("");
  const text = await file.text();
  form.elements.namedItem("value").value = text;
  form.elements.namedItem("source").value = "file";
});

// **Typing marks the value typed again.**
document.addEventListener("input", (event) => {
  const field = event.target;
  if (!(field instanceof HTMLTextAreaElement) || field.name !== "value" || !field.form) return;
  const source = field.form.elements.namedItem("source");
  if (source) source.value = "typed";
});
