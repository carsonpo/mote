// The JavaScript tests/externjs/app.mote declares (tests/externjs.real.mjs).
export function double(n) {
  return n * 2;
}

// A promise is waited for.
export async function later(words) {
  await new Promise((ok) => setTimeout(ok, 50));
  return { said: words.toUpperCase(), length: words.length };
}

// Declared to give a number; gives a text.
export function wrong() {
  return "seven";
}

// Declared to give a record of numbers; one field is a text.
export const nested = () => ({ lat: 1, lng: "2" });

export function throws() {
  throw new Error("the widget broke");
}

// A widget mounted in an element, cleaned up when the element goes.
export function mount(el, label) {
  const b = document.createElement("b");
  b.textContent = label;
  b.id = "mounted";
  el.append(b);
  window.mountCount = (window.mountCount || 0) + 1;
  el.addEventListener("mote:gone", () => {
    window.unmounted = (window.unmounted || 0) + 1;
  });
  return el.childElementCount;
}

// A fn handed a callback, which calls it later.
export function soon(then) {
  setTimeout(() => then("called back"), 30);
}
