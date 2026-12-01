// The documents of bench/search/app.mote, the same generator written in JavaScript for the page
// that runs the battery on its main thread (main.steps.mjs): `vocabulary()` and `segmentDocs(number, count)`.
function vocabulary() {
  const syl = ["a", "e", "i", "o", "u", "ka", "ri", "to", "na", "mo", "le", "sa", "ve", "di", "po", "lu", "ne", "ta", "ro", "mi", "be", "so", "ga", "fe", "ki", "lo", "ma", "nu", "pe", "ra", "se", "ti", "vo", "za", "du", "he", "jo", "ku", "ba", "ce", "fi", "go", "hu", "je", "la", "me", "ni", "pu", "re", "si", "tu", "wa", "ye", "zo", "bra", "tri", "sto", "pla", "cre", "dro", "gli", "spe", "fla", "pro"];
  const words = [];
  for (let i = 0; i < 60000; i++) {
    let x = Math.imul(i, 2654435761) >>> 0;
    const n = i < 50 ? 1 : i < 800 ? 2 : i < 12000 ? 3 : 4;
    let w = "";
    for (let k = 0; k < 4; k++) {
      if (k < n) {
        x = (x ^ (x >>> 13)) >>> 0;
        x = Math.imul(x, 1540483477) >>> 0;
        w = w + syl[x % syl.length];
      }
    }
    words.push(i % 97 == 96 ? `${w}${i % 10}` : w);
  }
  return words;
}
function segmentDocs(number, count) {
  const words = vocabulary();
  const cdf = [];
  let total = 0;
  for (let i = 0; i < words.length; i++) {
    total += 1 / Math.pow(i + 1, 1.07);
    cdf.push(total);
  }
  let s = (number * 7919 + 17) >>> 0;
  const docs = [];
  for (let i = 0; i < count; i++) {
    const parts = [];
    for (const which of [0, 1, 2]) {
      s = (s ^ (s << 13)) >>> 0;
      s = (s ^ (s >>> 17)) >>> 0;
      s = (s ^ (s << 5)) >>> 0;
      const n = which == 0 ? 3 + (s % 7) : which == 1 ? 2 : 15 + (s % 46);
      const ws = [];
      for (let k = 0; k < n; k++) {
        s = (s ^ (s << 13)) >>> 0;
        s = (s ^ (s >>> 17)) >>> 0;
        s = (s ^ (s << 5)) >>> 0;
        if (which == 1) ws.push(words[(k == 0 ? 200 : 1000) + (s % (k == 0 ? 3000 : 8000))]);
        else {
          const u = (s / 4294967296) * total;
          let lo = 0;
          let hi = words.length - 1;
          while (lo < hi) {
            const mid = (lo + hi) >> 1;
            if (cdf[mid] < u) lo = mid + 1;
            else hi = mid;
          }
          ws.push(words[lo]);
        }
      }
      parts.push(which == 1 ? `${ws[0]} ${ws[1]} <${ws[0]}.${ws[1]}@${words[50 + (s % 400)]}.example>` : ws.join(" "));
    }
    docs.push({ id: `m${number}-${i}`, fields: { subject: parts[0], from: parts[1], body: parts[2] } });
  }
  return docs;
}
