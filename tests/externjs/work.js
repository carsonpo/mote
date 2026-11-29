// A file that touches no page: it may run in a worker (`extern js "./work.js" off`), and on the back end.
export function crunch(xs) {
  let total = 0;
  for (const x of xs) total += x * x;
  return { total, where: typeof document == "undefined" ? (typeof Bun != "undefined" ? "bun" : "worker") : "page" };
}
