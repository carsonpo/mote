// The terminal element (runtime/widgets/terminal.js), driven through its
// gallery (examples/kit/terminal.mote):
//
//   mote dev examples/kit/terminal.mote --port 5007 &
//   node tests/real.mjs http://localhost:5007/ tests/kit_terminal.real.mjs
//
// Sequences are fed to the fixed 40x10 terminal and the grid is read back
// (node.hkScreen(), node.hkCell(row, col), node.hkState()). Keys, paste and
// the mouse are real ones sent over the DevTools protocol. One line per check.
const E = "\x1b";
const N = (id) => `document.querySelector('#${id}')`;

export default async (page) => {
  const out = [];
  let bad = 0;
  const say = (name, ok, got) => {
    if (!ok) bad++;
    out.push(`${ok ? "ok  " : "FAIL"} ${name}${ok ? "" : "  got " + JSON.stringify(got)}`);
  };
  const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
  await page.size(1100, 900);
  const wait = async (js, tries = 100) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  await wait(`!!(${N("fixed")} && ${N("fixed")}.hkState && ${N("fit")}.hkState().cols > 2 && ${N("sh")}.hkScreen().join("").includes("$"))`);
  await page.eval(`(()=>{window.sent=[];for(const id of ["fixed","fit"])${"document.querySelector('#'+id)"}.addEventListener("input",e=>{e.target.id===id&&window.sent.push(e.target.value)})})()`);

  // Feed a fresh screen (several writes if given a list); read everything back.
  const feed = (seq, cells = [], id = "fixed") =>
    page.eval(`(()=>{const n=${N(id)};n.hkReset();window.sent.length=0;for(const s of ${JSON.stringify([].concat(seq))})n.hkWrite(s);
      return {s:n.hkScreen(),st:n.hkState(),sb:n.hkScrollback(),c:${JSON.stringify(cells)}.map(p=>n.hkCell(p[0],p[1])),sent:window.sent.slice(),title:n.title}})()`);
  const rows = (r, n) => r.s.slice(0, n);
  const fill = Array.from({ length: 10 }, (_, i) => `${E}[${i + 1};1Hr${i}`).join("");
  const A40 = "A".repeat(40);
  let r;

  // ---- cursor movement
  r = await feed(`${E}[3;5HX`);
  say("CUP row;col", r.s[2] === "    X" && r.st.x === 5 && r.st.y === 2, r);
  r = await feed(`${E}[5;5H${E}[2A${E}[3C${E}[B${E}[4DX`);
  say("CUU CUF CUD CUB", r.s[3] === "   X", rows(r, 5));
  r = await feed(`${E}[5;5H${E}[2EA${E}[3FB`);
  say("CNL CPL go to column one", r.s[6] === "A" && r.s[3] === "B", r.s);
  r = await feed(`${E}[10G${E}[4dA${E}[2;3fB`);
  say("CHA VPA HVP", r.s[3] === "         A" && r.s[1] === "  B", rows(r, 4));
  r = await feed(`${E}[99;99HX${E}[H${E}[99A${E}[99DY`);
  say("movement stops at the edges", r.s[9] === " ".repeat(39) + "X" && r.s[0] === "Y", r.s);
  r = await feed(`abc\b\bX\r\nY\tZ`);
  say("BS CR LF HT", same(rows(r, 2), ["aXc", "Y       Z"]), rows(r, 2));
  r = await feed(`ab\ncd\x0bef\x0cgh`);
  say("LF VT FF go down and keep the column", same(rows(r, 4), ["ab", "  cd", "    ef", "      gh"]), rows(r, 4));
  r = await feed(`${E}[20hab\ncd`);
  say("newline mode (CSI 20 h) makes LF return too", same(rows(r, 2), ["ab", "cd"]), rows(r, 2));

  // ---- erase
  r = await feed(`abcdef${E}[3D${E}[K`);
  say("EL 0 to the end of the line", r.s[0] === "abc", r.s[0]);
  r = await feed(`abcdef${E}[3D${E}[1K`);
  say("EL 1 to the cursor, inclusive", r.s[0] === "    ef", r.s[0]);
  r = await feed(`abcdef${E}[3D${E}[2K`);
  say("EL 2 the whole line", r.s[0] === "" && r.st.x === 3, r.s[0]);
  r = await feed(`aaa\r\nbbb\r\nccc${E}[2;2H${E}[J`);
  say("ED 0 below", same(rows(r, 3), ["aaa", "b", ""]), rows(r, 3));
  r = await feed(`aaa\r\nbbb\r\nccc${E}[2;2H${E}[1J`);
  say("ED 1 above", same(rows(r, 3), ["", "  b", "ccc"]), rows(r, 3));
  r = await feed(`aaa\r\nbbb\r\nccc${E}[2;2H${E}[2J`);
  say("ED 2 everything, the cursor stays", r.s.join("") === "" && r.st.x === 1 && r.st.y === 1, r);
  const many = Array.from({ length: 15 }, (_, i) => "L" + (i + 1)).join("\r\n");
  r = await feed(many);
  const hadSb = r.st.scrollback;
  r = await feed(many + `${E}[3J`);
  say("ED 3 empties the scrollback only", hadSb === 5 && r.st.scrollback === 0 && r.s[9] === "L15", [hadSb, r.st.scrollback]);
  r = await feed(`abcdef\r${E}[2C${E}[2X`);
  say("ECH", r.s[0] === "ab  ef", r.s[0]);
  r = await feed(`${E}[44m${E}[K${E}[2;1H${E}[41mab${E}[4X`, [[0, 20], [1, 3], [1, 8]]);
  say("erasing paints the current background", r.c[0].bg === 4 && r.c[1].bg === 1 && r.c[2].bg === "default", r.c.map((c) => c.bg));

  // ---- insert and delete
  r = await feed(`abcdef\r${E}[2C${E}[2@`);
  say("ICH", r.s[0] === "ab  cdef", r.s[0]);
  r = await feed(`abcdef\r${E}[2C${E}[2P`);
  say("DCH", r.s[0] === "abef", r.s[0]);
  r = await feed(`a\r\nb\r\nc${E}[2;1H${E}[L`);
  say("IL", same(rows(r, 4), ["a", "", "b", "c"]), rows(r, 4));
  r = await feed(`a\r\nb\r\nc${E}[2;1H${E}[M`);
  say("DL", same(rows(r, 3), ["a", "c", ""]), rows(r, 3));
  r = await feed(`abc\r${E}[4hXY${E}[4lZ`);
  say("insert mode (CSI 4 h) and back", r.s[0] === "XYZbc", r.s[0]);
  r = await feed(`x${E}[3b`);
  say("REP repeats the last character", r.s[0] === "xxxx", r.s[0]);
  r = await feed(`${A40}\r${E}[5C${E}[3@`);
  say("ICH pushes text off the right edge", r.s[0] === "AAAAA   " + "A".repeat(32) && r.s[1] === "", rows(r, 2));

  // ---- scrolling and regions
  r = await feed(Array.from({ length: 12 }, (_, i) => "L" + (i + 1)).join("\r\n"));
  say("a full screen scrolls into the scrollback", r.s[0] === "L3" && r.s[9] === "L12" && same(r.sb, ["L1", "L2"]), [r.s[0], r.sb]);
  r = await feed(fill + `${E}[3;5r${E}[5;1H\nX`);
  say("DECSTBM: LF at the region's foot scrolls only the region", same(rows(r, 7), ["r0", "r1", "r3", "r4", "X", "r5", "r6"]) && r.st.scrollback === 0, r.s);
  r = await feed(fill + `${E}[3;5r${E}[3;1H${E}MX`);
  say("RI at the region's head scrolls it down", same(rows(r, 6), ["r0", "r1", "X", "r2", "r3", "r5"]), r.s);
  r = await feed(fill + `${E}[2S`);
  say("SU", r.s[0] === "r2" && r.s[7] === "r9" && r.s[8] === "", r.s);
  r = await feed(fill + `${E}[2T`);
  say("SD", r.s[0] === "" && r.s[2] === "r0" && r.s[9] === "r7", r.s);
  r = await feed(fill + `${E}[3;6r${E}[4;1H${E}[2M`);
  say("DL inside a region leaves what is under it", same(rows(r, 8), ["r0", "r1", "r2", "r5", "", "", "r6", "r7"]), r.s);
  r = await feed(`ab${E}Dc${E}Ed`);
  say("IND and NEL", same(rows(r, 3), ["ab", "  c", "d"]), rows(r, 3));
  r = await feed(`${E}[3;5r${E}[?6h${E}[1;1HX${E}[99;1HY${E}[6n`);
  say("origin mode: rows count from the region, and stay in it", r.s[2] === "X" && r.s[4] === "Y" && same(r.sent, [`${E}[3;2R`]), [r.s, r.sent]);
  r = await feed(`${E}[3;5r${E}[?6h${E}[?6l${E}[1;1HX`);
  say("origin mode off: rows count from the top", r.s[0] === "X", r.s);

  // ---- wrapping
  r = await feed(A40, [[1, 0]]);
  say("deferred wrap: 40 characters stay on a 40-column line", r.s[1] === "" && r.st.x === 39 && r.st.y === 0 && r.st.wrap, r.st);
  r = await feed(A40 + "B", [[1, 0]]);
  say("the 41st wraps, and the line is marked as wrapped", r.s[1] === "B" && r.c[0].wrapped && r.st.x === 1, r.s);
  r = await feed(A40 + "\rB");
  say("CR after the last column cancels the wrap", r.s[0] === "B" + "A".repeat(39) && r.s[1] === "", rows(r, 2));
  r = await feed(A40 + `${E}[DB`);
  say("CUB after the last column moves from it", r.s[0] === "A".repeat(38) + "BA" && r.s[1] === "", rows(r, 2));
  r = await feed(`${E}[?7l` + "0123456789".repeat(4) + "abcde");
  say("DECAWM off: the last column is overwritten", r.s[0] === "0123456789".repeat(3) + "012345678e" && r.s[1] === "", rows(r, 2));
  r = await feed(`${E}[10;1H${A40}B`);
  say("a wrap on the last row scrolls", r.st.scrollback === 1 && r.s[8] === A40 && r.s[9] === "B", [r.st.scrollback, r.s[8], r.s[9]]);

  // ---- wide characters and marks
  r = await feed(`漢字x`, [[0, 0], [0, 1], [0, 4]]);
  say("CJK takes two cells", r.c[0].wide && r.c[1].tail && r.c[2].ch === "x" && r.st.x === 5 && r.s[0] === "漢字x", r.c);
  r = await feed("a".repeat(39) + "漢");
  say("a wide character that does not fit wraps whole", r.s[0] === "a".repeat(39) && r.s[1] === "漢", rows(r, 2));
  r = await feed(`漢\rx`, [[0, 0], [0, 1]]);
  say("writing over half of one removes both halves", r.c[0].ch === "x" && !r.c[1].tail && r.c[1].ch === "" && r.s[0] === "x", r.c);
  r = await feed(`éx`, [[0, 0], [0, 1]]);
  say("a combining mark joins the cell before it", r.c[0].ch === "é" && r.c[1].ch === "x" && r.st.x === 2, r.c);
  r = await feed(`😀x\r\n👩‍💻y\r\n🇫🇷z`, [[0, 0], [0, 2], [1, 0], [1, 2], [2, 0], [2, 2]]);
  say("emoji: two cells; a joined sequence and a flag are one", r.c[0].wide && r.c[1].ch === "x" && r.c[2].ch === "👩‍💻" && r.c[3].ch === "y" && r.c[4].ch === "🇫🇷" && r.c[5].ch === "z", r.c.map((c) => c.ch));
  r = await feed(["a\ud83d", "\ude00b"], [[0, 1], [0, 3]]);
  say("a character split between two writes", r.c[0].ch === "😀" && r.c[1].ch === "b", r.c.map((c) => c.ch));

  // ---- SGR
  r = await feed(`${E}[31;42mA${E}[91;102mB${E}[39;49mC`, [[0, 0], [0, 1], [0, 2]]);
  say("the 16 colours and their defaults", same(r.c.map((c) => [c.fg, c.bg]), [[1, 2], [9, 10], ["default", "default"]]), r.c.map((c) => [c.fg, c.bg]));
  r = await feed(`${E}[38;5;196;48;5;21mA`, [[0, 0]]);
  say("256 colours (38;5 / 48;5)", r.c[0].fg === 196 && r.c[0].bg === 21, r.c[0]);
  r = await feed(`${E}[38;2;1;2;3;48;2;255;128;0mA`, [[0, 0]]);
  say("24-bit colour (38;2;r;g;b)", r.c[0].fg === "#010203" && r.c[0].bg === "#ff8000", r.c[0]);
  r = await feed(`${E}[38:2::10:20:30mA${E}[38:2:40:50:60mB${E}[48:5:99mC`, [[0, 0], [0, 1], [0, 2]]);
  say("the colon forms (38:2::r:g:b, 38:2:r:g:b, 48:5:n)", r.c[0].fg === "#0a141e" && r.c[1].fg === "#28323c" && r.c[2].bg === 99, r.c.map((c) => [c.fg, c.bg]));
  r = await feed(`${E}[1;2;3;4;5;7;8;9;53mA${E}[22;23;24;25;27;28;29;55mB`, [[0, 0], [0, 1]]);
  const flags = (c) => [c.bold, c.dim, c.italic, c.underline > 0, c.blink, c.inverse, c.hidden, c.strike, c.overline];
  say("bold dim italic underline blink inverse hidden strike overline, and each reset", flags(r.c[0]).every(Boolean) && !flags(r.c[1]).some(Boolean), r.c.map(flags));
  r = await feed(`${E}[4:3mA${E}[21mB${E}[4:0mC${E}[4mD`, [[0, 0], [0, 1], [0, 2], [0, 3]]);
  say("underline styles (4:3 curly, 21 double, 4:0 off)", same(r.c.map((c) => c.underline), [3, 2, 0, 1]), r.c.map((c) => c.underline));
  r = await feed(`${E}[1;31;44mA${E}[mB${E}[1;38;5;9mC${E}[0;4mD`, [[0, 1], [0, 2], [0, 3]]);
  say("SGR 0 resets all of it", !r.c[0].bold && r.c[0].fg === "default" && r.c[0].bg === "default" && r.c[1].bold && r.c[1].fg === 9 && !r.c[2].bold && r.c[2].fg === "default" && r.c[2].underline === 1, r.c);

  // ---- the alternate screen
  r = await feed(`main${E}[?1049h${E}[2J${E}[Halt`);
  const inAlt = r.s[0] === "alt" && r.st.alt;
  r = await feed(`main${E}[?1049h${E}[2J${E}[Halt${E}[?1049l`);
  say("1049: to the alternate screen and back, cursor restored", inAlt && r.s[0] === "main" && !r.st.alt && r.st.x === 4 && r.st.y === 0, r);
  r = await feed(`main${E}[?1049h` + Array.from({ length: 30 }, (_, i) => "x" + i).join("\r\n"));
  say("the alternate screen has no scrollback", r.st.scrollback === 0 && r.s[9] === "x29", r.st);
  r = await feed(`one${E}[?47htwo${E}[?47lthree`);
  say("47 switches screens too", r.s[0] === "one   three", r.s[0]);

  // ---- tabs
  r = await feed(`\tA\tB`);
  say("tab stops every 8", r.s[0] === " ".repeat(8) + "A" + " ".repeat(7) + "B", r.s[0]);
  r = await feed(`${E}[3g${E}[1;5H${E}H\r\tA\tB`);
  say("TBC 3 clears them, HTS sets one", r.s[0] === "    A" + " ".repeat(34) + "B", r.s[0]);
  r = await feed(`${E}[1;20H${E}[ZA${E}[1;1H${E}[3IB`);
  say("CBT back, CHT forward", r.s[0] === " ".repeat(16) + "A" + " ".repeat(7) + "B", r.s[0]);

  // ---- save and restore
  r = await feed(`${E}[2;3H${E}[31m${E}7${E}[5;5H${E}[0mX${E}8Y`, [[1, 2]]);
  say("DECSC / DECRC keep the place and the colours", r.c[0].ch === "Y" && r.c[0].fg === 1, r.c[0]);
  r = await feed(`${E}[2;3H${E}[s${E}[5;5HX${E}[uY`);
  say("CSI s / CSI u", r.s[1] === "  Y" && r.s[4] === "    X", rows(r, 5));

  // ---- what the program asks, answered as input
  r = await feed(`${E}[4;7H${E}[6n`);
  say("DSR 6 reports the cursor", same(r.sent, [`${E}[4;7R`]), r.sent);
  r = await feed(`${E}[5n${E}[c${E}[>c`);
  say("DSR 5, DA and secondary DA", same(r.sent, [`${E}[0n`, `${E}[?1;2c`, `${E}[>0;276;0c`]), r.sent);
  r = await feed(`${E}[?2004h${E}[?2004$p${E}[18t`);
  say("DECRQM and the size report", same(r.sent, [`${E}[?2004;1$y`, `${E}[8;10;40t`]), r.sent);

  // ---- the parser
  r = await feed(`${E}]0;hello\x07a${E}]2;two${E}\\b`);
  say("OSC 0 / 2 set node.title, ended by BEL or ST", r.title === "two" && r.s[0] === "ab", [r.title, r.s[0]]);
  r = await feed(`a${E}Pqsixel;junk${E}\\b${E}_app${E}\\c${E}^pm\x9cd`);
  say("DCS, APC and PM strings are skipped whole", r.s[0] === "abcd", r.s[0]);
  r = await feed([`${E}[3`, `1mA${E}`, `[0`, `mB`, `${E}]0;sp`, `lit\x07C`], [[0, 0], [0, 1]]);
  say("a sequence split across writes", r.c[0].fg === 1 && r.c[1].fg === "default" && r.title === "split" && r.s[0] === "ABC", [r.c, r.title]);
  r = await feed(`a${E}[?9999hb${E}[5~c${E}[>4;2md${E}[=1ue${E}[1;2;3;4;5;6;7;8;9;10;11;12;13;14;15;16;17;18;19;20;21;22;23;24;25;26;27;28;29;30;31;32;33;34;35mf`);
  say("unknown and oversized sequences do no harm", r.s.join("").replace(/\s/g, "") === "abcdef", r.s);
  r = await feed(`ab${E}[2\rXc\x18d${E}[3\x1a1e`);
  say("a control inside CSI acts; CAN and SUB abandon it", r.s[0] === "cd1e", r.s[0]);
  r = await feed(`${E}]8;;https://example.com/a\x07link${E}]8;;\x07 ${E}]8;;javascript:alert(1)\x07bad${E}]8;;\x07`, [[0, 0], [0, 3], [0, 4], [0, 5]]);
  say("OSC 8 links: http kept, javascript: dropped", r.c[0].link === "https://example.com/a" && r.c[1].link === "https://example.com/a" && r.c[2].link === "" && r.c[3].link === "", r.c.map((c) => c.link));
  r = await feed(`${E}(0lqk${E}(Bx\x0e${E})0x\x0fq`);
  say("DEC line drawing (ESC ( 0, SO / SI)", r.s[0] === "┌─┐x│q", r.s[0]);
  r = await feed(`${E}[6 q${E}[?25l`);
  say("DECSCUSR shape and DECTCEM hide", r.st.shape === 2 && !r.st.visible && !r.st.blink, r.st);
  r = await feed(`junk${E}[31m${E}[?1049h${E}cA`, [[0, 0]]);
  say("RIS (ESC c) starts again", r.s[0] === "A" && r.c[0].fg === "default" && !r.st.alt, r);
  r = await feed(`${E}#8`);
  say("DECALN fills the screen", r.s.every((l) => l === "E".repeat(40)), r.s[0]);

  // ---- keys: real ones, to the fixed terminal
  await page.eval(`${N("fixed")}.scrollIntoView({block:"center"})`);
  await page.sleep(100);
  await page.eval(`${N("fixed")}.hkReset()`);
  await page.click("#fixed");
  r = await page.eval(`(()=>{const n=${N("fixed")};return [n.contains(document.activeElement)&&document.activeElement.tagName,n.hkState().focused,getComputedStyle(n).outlineStyle]})()`);
  say("a click focuses its hidden field; the element shows a ring", same(r, ["TEXTAREA", true, "solid"]), r);
  const VK = { ArrowUp: 38, ArrowDown: 40, ArrowLeft: 37, ArrowRight: 39, Home: 36, End: 35, PageUp: 33, PageDown: 34, Insert: 45, Delete: 46, Enter: 13, Backspace: 8, Tab: 9, Escape: 27, F1: 112, F2: 113, F3: 114, F4: 115, F5: 116, F6: 117, F7: 118, F8: 119, F9: 120, F10: 121, F11: 122, F12: 123 };
  const key = async (k, mods = 0, code) => {
    const p = { key: k, code: code || (k.length === 1 ? "Key" + k.toUpperCase() : k), windowsVirtualKeyCode: VK[k] || k.toUpperCase().charCodeAt(0), modifiers: mods };
    await page.send("Input.dispatchKeyEvent", { type: "rawKeyDown", ...p });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", ...p });
  };
  const keys = async (list) => {
    await page.eval(`window.sent.length=0`);
    for (const k of list) await key(...[].concat(k));
    await page.sleep(60);
    return page.eval(`window.sent.slice()`);
  };
  const ALT = 1, CTRL = 2, SHIFT = 8;
  await page.eval(`window.sent.length=0`);
  await page.type("ls -l");
  r = await page.eval(`window.sent.join("")`);
  say("typed text arrives as typed", r === "ls -l", r);
  r = await keys(["Enter", "Backspace", "Tab", "Escape"]);
  say("Enter CR, Backspace DEL, Tab, Escape", same(r, ["\r", "\x7f", "\t", E]), r);
  r = await keys(["ArrowUp", "ArrowDown", "ArrowRight", "ArrowLeft", "Home", "End"]);
  say("arrows, Home, End as CSI", same(r, ["A", "B", "C", "D", "H", "F"].map((c) => `${E}[${c}`)), r);
  await page.eval(`${N("fixed")}.hkWrite("\\x1b[?1h")`);
  r = await keys(["ArrowUp", "ArrowDown", "ArrowRight", "ArrowLeft", "Home", "End"]);
  say("in application-cursor mode (DECCKM) as SS3", same(r, ["A", "B", "C", "D", "H", "F"].map((c) => `${E}O${c}`)), r);
  await page.eval(`${N("fixed")}.hkWrite("\\x1b[?1l")`);
  r = await keys(["Insert", "Delete", "PageUp", "PageDown"]);
  say("Insert Delete PageUp PageDown", same(r, [2, 3, 5, 6].map((n) => `${E}[${n}~`)), r);
  r = await keys(["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"]);
  say("F1 to F12", same(r, [`${E}OP`, `${E}OQ`, `${E}OR`, `${E}OS`, ...[15, 17, 18, 19, 20, 21, 23, 24].map((n) => `${E}[${n}~`)]), r);
  r = await keys([["c", CTRL], ["a", CTRL], ["z", CTRL], ["[", CTRL, "BracketLeft"], [" ", CTRL, "Space"]]);
  say("Ctrl+letter is its control code", same(r, ["\x03", "\x01", "\x1a", "\x1b", "\x00"]), r);
  r = await keys([["x", ALT], ["B", ALT | SHIFT], ["Backspace", ALT], ["Enter", ALT]]);
  say("Alt+key is ESC then the key", same(r, [`${E}x`, `${E}B`, `${E}\x7f`, `${E}\r`]), r);
  r = await keys([["Tab", SHIFT], ["ArrowRight", CTRL], ["ArrowUp", SHIFT], ["ArrowLeft", ALT], ["Delete", CTRL], ["F5", SHIFT]]);
  say("modified keys carry the modifier", same(r, [`${E}[Z`, `${E}[1;5C`, `${E}[1;2A`, `${E}[1;3D`, `${E}[3;5~`, `${E}[15;2~`]), r);
  const paste = (text) =>
    page.eval(`(()=>{window.sent.length=0;const d=new DataTransfer();d.setData("text/plain",${JSON.stringify(text)});document.activeElement.dispatchEvent(new ClipboardEvent("paste",{clipboardData:d,bubbles:true,cancelable:true}));return window.sent.slice()})()`);
  r = await paste("one\ntwo");
  say("pasted text, newlines as CR", same(r, ["one\rtwo"]), r);
  await page.eval(`${N("fixed")}.hkWrite("\\x1b[?2004h")`);
  r = await paste("one\r\ntwo");
  say("bracketed paste wraps it in markers", same(r, [`${E}[200~one\rtwo${E}[201~`]), r);
  await page.eval(`${N("fixed")}.hkWrite("\\x1b[?2004l\\x1b[?1004h")`);
  await page.eval(`window.sent.length=0`);
  await page.eval(`document.activeElement.blur()`);
  await page.click("#fixed");
  r = await page.eval(`window.sent.slice()`);
  say("focus reporting (1004)", same(r, [`${E}[O`, `${E}[I`]), r);

  // ---- selection and the mouse
  r = await page.eval(`(()=>{const n=${N("fixed")};n.hkReset();n.hkWrite("hello   \\r\\nworld\\r\\n"+"0123456789".repeat(5));return [n.hkSelect(0,0,1,5),n.hkSelect(2,0,3,40),n.hkSelect(0,1,0,4)]})()`);
  say("selected text: rows joined by newlines, trailing blanks trimmed, wrapped rows joined", same(r, ["hello\nworld", "0123456789".repeat(5), "ell"]), r);
  const at = (id, row, col) =>
    page.eval(`(()=>{const n=${N(id)},c=n.querySelector("canvas").getBoundingClientRect(),s=n.hkState();return [c.left+(${col})*s.cw,c.top+(${row}+0.5)*s.ch]})()`);
  const mouse = (type, p, extra = {}) => page.send("Input.dispatchMouseEvent", { type, x: p[0], y: p[1], button: "left", buttons: 1, clickCount: 1, ...extra });
  await page.eval(`${N("fixed")}.hkSelect()`);
  let p0 = await at("fixed", 0, 0), p1 = await at("fixed", 1, 5);
  await mouse("mousePressed", p0);
  await mouse("mouseMoved", [(p0[0] + p1[0]) / 2, p1[1]]);
  await mouse("mouseMoved", p1);
  await mouse("mouseReleased", p1);
  await page.sleep(60);
  r = await page.eval(`${N("fixed")}.hkSelection()`);
  say("a drag with the mouse selects across rows", r === "hello\nworld", r);
  r = await page.eval(`(()=>{const d=new DataTransfer();const e=new ClipboardEvent("copy",{clipboardData:d,bubbles:true,cancelable:true});document.activeElement.dispatchEvent(e);return [d.getData("text/plain"),e.defaultPrevented]})()`);
  say("copy puts the selection on the clipboard", same(r, ["hello\nworld", true]), r);
  p0 = await at("fixed", 1, 2.5);
  await mouse("mousePressed", p0, { clickCount: 1 });
  await mouse("mouseReleased", p0, { clickCount: 1 });
  await mouse("mousePressed", p0, { clickCount: 2 });
  await mouse("mouseReleased", p0, { clickCount: 2 });
  r = await page.eval(`${N("fixed")}.hkSelection()`);
  await mouse("mousePressed", p0, { clickCount: 3 });
  await mouse("mouseReleased", p0, { clickCount: 3 });
  const tri = await page.eval(`${N("fixed")}.hkSelection()`);
  say("double click takes a word, triple the line", r === "world" && tri === "world", [r, tri]);
  await page.eval(`(()=>{const n=${N("fixed")};n.hkWrite("\\x1b[?1000h\\x1b[?1006h");window.sent.length=0})()`);
  p0 = await at("fixed", 2, 3.5);
  await mouse("mousePressed", p0);
  await mouse("mouseReleased", p0);
  await page.sleep(60);
  r = await page.eval(`window.sent.slice()`);
  say("mouse reporting (1000 with 1006): press and release at row;col", same(r, [`${E}[<0;4;3M`, `${E}[<0;4;3m`]), r);
  await page.eval(`${N("fixed")}.hkReset()`);

  // ---- `output`: a string the page appends to
  const setRaw = async (v) => {
    await page.eval(`(()=>{const t=${N("raw")};t.value=${JSON.stringify(v)};t.dispatchEvent(new Event("input",{bubbles:true}))})()`);
    await page.sleep(120);
  };
  await setRaw("abc");
  r = await page.eval(`${N("fixed")}.hkScreen()[0]`);
  const first = r;
  await page.eval(`${N("fixed")}.hkWrite("\\x1b[5;1Hmark\\x1b[1;4H")`);
  await setRaw("abcdef");
  r = await page.eval(`${N("fixed")}.hkScreen()`);
  say("output: a value that extends the last writes only the new part", first === "abc" && r[0] === "abcdef" && r[4] === "mark", [first, r[0], r[4]]);
  await setRaw("xyz");
  r = await page.eval(`${N("fixed")}.hkScreen()`);
  say("output: a value that does not is a reset, then written whole", r[0] === "xyz" && r[4] === "", [r[0], r[4]]);
  await setRaw("xyz\nsecond");
  await page.eval(`${N("fixed")}.hkWrite("\\x1b[5;1Hmark\\x1b[2;7H")`);
  await setRaw("second");
  r = await page.eval(`${N("fixed")}.hkScreen()`);
  say("output: trimmed from the front, it starts again from what is left", r[0] === "second" && r[1] === "" && r[4] === "", r.slice(0, 5));
  await setRaw("second" + E + "cthird");
  r = await page.eval(`${N("fixed")}.hkScreen()`);
  say("output: ESC c in the stream is a full reset", r[0] === "third" && r[1] === "", r.slice(0, 2));
  await setRaw("");
  r = await page.eval(`[${N("fixed")}.hkScreen().join(""),${N("fit")}.hkScreen().join("")]`);
  say("output: the empty string clears", same(r, ["", ""]), r);

  // ---- scrollback limits
  const lots = (n) => Array.from({ length: n }, (_, i) => "L" + (i + 1)).join("\r\n");
  r = await feed(lots(200));
  say("scrollback=50 keeps the last 50 lines", r.sb.length === 50 && r.sb[0] === "L141" && r.s[9] === "L200", [r.sb.length, r.sb[0]]);
  r = await page.eval(`(()=>{const n=${N("fit")};n.hkReset();n.hkWrite(${JSON.stringify(lots(1500))});const s=n.hkState(),b=n.hkScrollback();return [b.length,b[0]==="L"+(1500-s.rows-999),s.stuck]})()`);
  say("the default keeps 1000", same(r, [1000, true, true]), r);
  r = await page.eval(`(async()=>{const n=${N("fit")},s=n.firstChild;s.scrollTop=0;await new Promise(r=>setTimeout(r,120));const up=n.hkState().stuck;n.hkWrite("\\r\\nmore");await new Promise(r=>setTimeout(r,120));const stay=s.scrollTop<50;s.scrollTop=s.scrollHeight;await new Promise(r=>setTimeout(r,120));return [up,stay,n.hkState().stuck]})()`);
  say("scrolled up, new output does not pull the view down; at the end it follows again", same(r, [false, true, true]), r);

  // ---- size
  r = await page.eval(`(()=>{const n=${N("fit")},s=n.hkState();return [document.querySelector("#fitsize").textContent.startsWith(s.cols+"x"+s.rows),s.cols>20,${N("fixed")}.hkState().cols,${N("fixed")}.hkState().rows]})()`);
  say("fitted: `change` told the page COLSxROWS; fixed is 40x10", same(r, [true, true, 40, 10]), r);
  const digits = "0123456789".repeat(10);
  r = await page.eval(`(async()=>{const n=${N("fit")};n.hkReset();n.hkWrite("first\\r\\n${digits}\\r\\nlast");const a=n.hkState().cols;
    n.style.width="300px";n.style.height="260px";await new Promise(r=>setTimeout(r,300));const s1=n.hkState(),t1=n.hkScreen(),said1=document.querySelector("#fitsize").textContent;
    n.hkSelect(0,0,s1.rows-1,s1.cols);const sel=n.hkSelection();n.hkSelect();
    n.style.width="";n.style.height="";await new Promise(r=>setTimeout(r,300));const s2=n.hkState(),t2=n.hkScreen();
    return {a,c1:s1.cols,c2:s2.cols,said1,t1:t1.filter(Boolean),t2:t2.filter(Boolean),sel,cur:[s2.x,s2.y]}})()`);
  say(
    "resize: narrower, the wrapped line is laid out again; wider, it is one line as before",
    r.c1 < r.a && r.c2 === r.a && r.t1[0] === "first" && r.t1.slice(1, -1).join("") === digits && r.t1.length > 4 && r.t1.at(-1) === "last" && r.sel === "first\n" + digits + "\nlast" && same(r.t2.slice(0, 1), ["first"]) && r.t2.slice(1, -1).join("") === digits && r.t2.length === (r.a >= 100 ? 3 : 4) && r.said1.startsWith(r.c1 + "x") && r.cur[0] === 4,
    r,
  );

  // ---- the gallery's shell, by hand
  await page.eval(`${N("sh")}.scrollIntoView({block:"center"})`);
  await page.sleep(100);
  await page.click("#sh");
  await page.type("echo hi there");
  await key("Enter");
  await page.sleep(150);
  r = await page.eval(`${N("sh")}.hkScreen().filter(Boolean)`);
  say("shell: echo answers", r.at(-2) === "hi there" && r.at(-1).startsWith("mote:~/demo$"), r.slice(-3));
  await key("ArrowUp");
  await key("ArrowLeft");
  await key("ArrowLeft");
  await key("ArrowLeft");
  await key("ArrowLeft");
  await key("ArrowLeft");
  await page.type("you ");
  await page.sleep(100);
  await key("Enter");
  await page.sleep(150);
  r = await page.eval(`${N("sh")}.hkScreen().filter(Boolean)`);
  say("shell: history with the arrows, editing inside the line", r.at(-2) === "hi you there", r.slice(-3));
  await page.type("vim");
  await key("Enter");
  await page.sleep(200);
  r = await page.eval(`(()=>{const n=${N("sh")},s=n.hkState(),t=n.hkScreen();return [s.alt,t[0].startsWith("  1 This screen"),t[s.rows-2].includes("demo.txt"),s.shape]})()`);
  say("shell: vim draws on the alternate screen with cursor addressing", same(r, [true, true, true, 0]), r);
  await page.type("iHey ");
  await page.sleep(100);
  r = await page.eval(`(()=>{const n=${N("sh")},s=n.hkState(),t=n.hkScreen();return [t[0].startsWith("  1 Hey This"),s.shape,s.x,s.y,t[s.rows-1]]})()`);
  say("shell: vim inserts at a bar cursor", same(r, [true, 2, 8, 0, "-- INSERT --"]), r);
  await key("Escape");
  await page.type(":q");
  await key("Enter");
  await page.sleep(200);
  r = await page.eval(`(()=>{const n=${N("sh")},s=n.hkState(),t=n.hkScreen().filter(Boolean);return [s.alt,t.at(-2),t.at(-1).startsWith("mote:~/demo$")]})()`);
  say("shell: :q brings the shell's screen back", same(r, [false, "mote:~/demo$ vim", true]), r);
  await page.type("progress");
  await key("Enter");
  r = await wait(`${N("sh")}.hkScreen().includes("Done.")`, 200);
  const barLine = await page.eval(`${N("sh")}.hkScreen().filter(l=>l.includes("Working")).length`);
  say("shell: the progress bar redraws one line with CR", r === true && barLine === 1, [r, barLine]);
  r = await wait(`${N("replay")}.hkScreen().concat(${N("replay")}.hkScrollback()).some(l=>l.startsWith("test result: ok"))`, 300);
  const spin = await page.eval(`${N("replay")}.hkScreen().concat(${N("replay")}.hkScrollback()).filter(l=>l.includes("Building")).length`);
  say("replay: the build log plays to its end, the spinner leaving nothing behind", r === true && spin === 0, [r, spin]);

  // ---- throughput: a megabyte, in slices
  r = await page.eval(`(async()=>{
    const n=${N("fit")};n.hkReset();
    let chunk="";
    for(let i=0;chunk.length<16384;i++)chunk+="\\x1b[38;5;"+(i%256)+"mline "+i+" \\x1b[1mbold\\x1b[0m \\x1b[48;2;"+(i%255)+";40;80m bg \\x1b[0m 漢字 "+"the quick brown fox jumps over the lazy dog ".repeat(i%3+1)+"\\r\\n"+(i%7?"":"\\x1b[2A\\x1b[10Cup\\x1b[2B\\r");
    let data="";while(data.length<1048576)data+=chunk;
    let max=0,last=performance.now(),on=true,frames=0;
    const tick=()=>{const t=performance.now();max=Math.max(max,t-last);last=t;frames++;on&&requestAnimationFrame(tick)};
    await new Promise(r=>requestAnimationFrame(r));last=performance.now();requestAnimationFrame(tick);
    const t0=performance.now();n.hkFeed(data);
    while(!n.hkIdle())await new Promise(r=>setTimeout(r,10));
    await new Promise(r=>requestAnimationFrame(r));on=false;
    return {len:data.length,max,ms:performance.now()-t0,frames,sb:n.hkState().scrollback}})()`);
  say(`throughput: ${(r.len / 1048576).toFixed(1)} MB of mixed output, scrollback full, no frame over 50 ms`, r.max < 50 && r.sb === 1000 && r.frames > 2, r);
  await page.eval(`${N("fit")}.hkReset()`);

  out.push(bad ? `${bad} FAILED` : `all ${out.length} checks passed`);
  return out;
};
