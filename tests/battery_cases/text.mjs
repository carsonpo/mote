import fs from 'node:fs';
import { read, readText, enc, latin, cat, u32, f32, f64s, len32, hex, lits, by, pack, ls } from './lib.mjs';
export const S = {};
const txt = p => readText(p);

// ---------------------------------------------------------------- xlsx
const xread = (t, l, b, o) => t.std(l, [b, enc(typeof o == 'string' ? o : JSON.stringify(o))], (x, [a, p]) => x.run(0, a, b.length, p, enc(typeof o == 'string' ? o : JSON.stringify(o)).length));
const xwrite = (t, l, doc, stamp = 0x5b6c0000) => { const b = doc instanceof Uint8Array ? doc : enc(typeof doc == 'string' ? doc : JSON.stringify(doc)); return t.std(l, [b], (x, [a]) => x.run(1, a, b.length, stamp, 0)); };
const NS = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"', RT = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
function book({ d1904 = false, fmts = [], sheet, sheet2, sst, styles, extra = [] } = {}) {
  sst ??= `<sst ${NS} count="3" uniqueCount="3"><si><t>Name</t></si><si><r><rPr><b/></rPr><t>Ri</t></r><r><t xml:space="preserve">ch </t></r><rPh><t>ignored</t></rPh></si><si><t>line_x000D_two &lt;3</t></si></sst>`;
  styles ??= `<styleSheet ${NS}><numFmts count="1"><numFmt numFmtId="164" formatCode="yyyy\\-mm\\-dd\\ hh:mm"/></numFmts><cellXfs count="6"><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="164"/><xf numFmtId="2"/><xf numFmtId="20"/><xf numFmtId="10"/></cellXfs></styleSheet>`;
  sheet ??= `<worksheet ${NS}><dimension ref="A1:F6"/><cols><col min="6" max="6" hidden="1"/></cols><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="C1" t="inlineStr"><is><t>Inline</t></is></c></row><row r="2"><c r="A2"><v>42.5</v></c><c r="B2" t="b"><v>1</v></c><c r="C2" t="e"><v>#DIV/0!</v></c><c r="D2" s="1"><v>45000</v></c><c r="E2" s="2"><v>45000.75</v></c></row><row r="4" hidden="1"><c r="A4" s="3"><f>A2*2</f><v>85</v></c><c r="B4" t="str"><f>"a"&amp;"b"</f><v>ab</v></c><c r="C4" t="s"><v>2</v></c><c r="D4" s="4"><v>0.5</v></c><c r="E4" s="5"><v>0.125</v></c></row><row r="5"><c r="A5"><f t="shared" ref="A5:A6" si="0">A2+$B$1+C2</f><v>1</v></c><c r="B5" s="3"/></row><row r="6"><c r="A6"><f t="shared" si="0"/><v>2</v></c></row></sheetData><mergeCells count="1"><mergeCell ref="A1:B1"/></mergeCells><hyperlinks><hyperlink ref="A1" r:id="rId1"/><hyperlink ref="B2" location="Secret!A1"/></hyperlinks></worksheet>`;
  sheet2 ??= `<x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:sheetData><x:row><x:c><x:v>7</x:v></x:c><x:c t="inlineStr"><x:is><x:t>seven</x:t></x:is></x:c></x:row></x:sheetData></x:worksheet>`;
  return [['[Content_Types].xml', '<Types/>'], ['_rels/.rels', `<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${RT}/officeDocument" Target="xl/workbook.xml"/></Relationships>`],
  ['xl/workbook.xml', `<?xml version="1.0" encoding="UTF-8"?><workbook ${NS}><workbookPr${d1904 ? ' date1904="1"' : ''}/><sheets><sheet name="Data &amp; more" sheetId="1" r:id="rId1"/><sheet name="Secret" sheetId="2" state="hidden" r:id="rId2"/></sheets></workbook>`],
  ['xl/_rels/workbook.xml.rels', `<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${RT}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="${RT}/worksheet" Target="/xl/worksheets/sheet2.xml"/><Relationship Id="rId3" Type="${RT}/sharedStrings" Target="sharedStrings.xml"/><Relationship Id="rId4" Type="${RT}/styles" Target="styles.xml"/></Relationships>`],
  ['xl/sharedStrings.xml', sst], ['xl/styles.xml', styles], ['xl/worksheets/sheet1.xml', sheet], ['xl/worksheets/_rels/sheet1.xml.rels', `<Relationships><Relationship Id="rId1" Type="${RT}/hyperlink" Target="https://example.com/?a=1&amp;b=2" TargetMode="External"/></Relationships>`], ['xl/worksheets/sheet2.xml', sheet2], ['xl/vbaProject.bin', 'macro'], ['xl/media/image1.png', 'png'], ...extra];
}
const zipb = files => pack(files.map(([n, d]) => [n, typeof d == 'string' ? enc(d) : d]));
const MODES = [{}, { mode: 'values' }, { mode: 'shown' }, { mode: 'cells' }, { mode: 'list' }, { sheet: 'Secret' }, { sheet: 1 }, { sheet: 'Nope' }, { sheet: 9 }, { sheet: -1, mode: 'cells' }];
const odsText = () => /let content = r#"([\s\S]*?)"#;/.exec(txt('compiler/src/tests_xlsx.rs'))[1];
const FMT = () => lits('compiler/src/tests_xlsx.rs').filter(s => s.length < 60 && /[0#?@ymdhs%]/.test(s) && !/[{}<]/.test(s)).concat(['General', '0', '0.00', '#,##0.00_);[Red](#,##0.00)', '# ??/??', '# ?/8', '0.0E+0', '##0.0E+0', '[<1]0.00;[>=100]0;General', '@', '"x"@"y"', 'yyyy"年"m"月"d"日"', '[$-F800]dddd\\,\\ mmmm\\ dd\\,\\ yyyy', '[hh]:mm', '[mm]:ss', '[ss].000', 'h:mm:ss.00 AM/PM', 'mmm-yy', '_(* #,##0.00_);_(* \\(#,##0.00\\);_(* "-"??_);_(@_)', '0.00%', '0,000', '#,', '#,##0.0,', '00-00', '0 0 0', '.00', '[Blue]0', '[Color 5]0', '\\', '"', '0"', 'e', 'yy m d', '0;;', ';;;', '0;0;0;0;0', '*x0', '_x0', '-0', '$0', '0.0.0', '#/#', '?', '??/??', 'AM/PM', 'mm/ss', 's.0', 'ss.0000', '[h]', '[m]', '[x]0', '']);
S.xlsx = {
  formats(t) { // number formats: each on many values
    const F = FMT(), bits = ['0', '#', '?', '.', ',', '%', 'E+', 'E-', '"a"', '\\', '_', '*', '@', ';', '[Red]', '[>=5]', '[h]', '[mm]', '[$€-407]', 'y', 'yyyy', 'm', 'mmm', 'mmmmm', 'd', 'dddd', 'h', 's', 'ss.00', 'AM/PM', 'a/p', '/', ':', ' ', '-', 'General', '(', ')', '年', '"', '[', ']'];
    const vals = () => [0, 1, -1, .5, -.5, 1.5, 2.5, .1 + .2, 1234.5678, -1234567.891, 1e10, 123456789012, 1e15, 1e16, 1e20, 1.23e-10, 1e-300, 1e300, 45000, 45000.75, 60, 59.999999, 61, .999999, .99999999, 2958465.99999, 2958466, -.1, .75, .333333333, 5551234567, 99.995, 1.005, 0.045, 9.5, 99999.5, .000011574];
    const x = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;').replace(/[\0-\x08]/g, '');
    const go = (list, vs, d1904) => {
      const styles = `<styleSheet ${NS}><numFmts>${list.map((f, i) => `<numFmt numFmtId="${164 + i}" formatCode="${x(f)}"/>`).join('')}</numFmts><cellXfs>${list.map((_, i) => `<xf numFmtId="${164 + i}"/>`).join('')}</cellXfs></styleSheet>`;
      const sheet = `<worksheet ${NS}><sheetData>${list.map((_, i) => `<row>${vs.map(v => `<c s="${i}"><v>${v}</v></c>`).join('')}<c s="${i}" t="inlineStr"><is><t>te&lt;xt</t></is></c></row>`).join('')}</sheetData></worksheet>`;
      const b = zipb(book({ styles, sheet, d1904 })); xread(t, 'formats', b, { mode: 'cells' });
    };
    for (const f of F) { go([f], vals(), false); go([f], vals(), true); }
    const ids = Array.from({ length: 60 }, (_, i) => i), sty = `<styleSheet><cellXfs>${ids.map(i => `<xf numFmtId="${i}"/>`).join('')}</cellXfs></styleSheet>`;
    xread(t, 'formats', zipb(book({ styles: sty, sheet: `<worksheet><sheetData>${ids.map(i => `<row>${vals().map(v => `<c s="${i}"><v>${v}</v></c>`).join('')}</row>`).join('')}</sheetData></worksheet>` })), { mode: 'cells' });
    for (let k = t.n_(500); k--;) { const list = Array.from({ length: 12 }, () => t.chance(.4) ? t.remix(F, bits) : Array.from({ length: 1 + t.i(6) }, () => t.pick(bits)).join('')); go(list, [...Array.from({ length: 5 }, () => t.pick(vals())), (t.r() - .5) * 10 ** t.i(12), t.r() * 60000, t.i(1e6) / 1000, t.i(1e9) / 1e4], t.chance(.2)); }
  },
  numbers(t) { // the text of numbers, both ways
    const go = (vs, raw) => { const sheet = `<worksheet><sheetData>${vs.map(v => `<row><c s="0"><v>${v}</v></c><c s="1"><v>${v}</v></c><c s="2"><v>${v}</v></c></row>`).join('')}</sheetData></worksheet>`; for (const mode of ['values', 'cells']) xread(t, 'numbers', zipb(book({ sheet })), { mode }); };
    const odd = ['', ' 1 ', '+1.50', '-.5E+3', '007', 'NaN', 'inf', '1e400', '-1e400', '1e-400', '1.2.3', '.', '-', '1e', '1e+', '0x10', '1,5', '4.9e-324', '1.7976931348623157e308', '123456789012345678901234567890', '0.' + '0'.repeat(400) + '1', '9'.repeat(400), '-0', '1E5', '1_0', '٣', '1 2', '1e99999999999'];
    go(odd);
    for (let k = t.n_(150); k--;) go(Array.from({ length: 40 }, () => { const v = new DataView(new ArrayBuffer(8)); v.setUint32(0, t.i(2 ** 32)); v.setUint32(4, t.i(2 ** 32)); const d = v.getFloat64(0); return t.pick([() => String(d), () => String((t.r() - .5) * 10 ** (t.i(40) - 20)), () => (t.r() * 1e6).toFixed(t.i(12)), () => String(t.i(1e9)), () => t.mutate(enc(String(d)), 1).reduce((s, c) => s + (c > 32 && c < 127 && c != 60 && c != 38 ? String.fromCharCode(c) : ''), '')])(); }));
    for (let k = t.n_(200); k--;) xwrite(t, 'write.numbers', { sheets: [{ rows: Array.from({ length: 30 }, () => [(t.r() - .5) * 10 ** (t.i(40) - 20), t.i(1e9) / 100, { v: t.r() * 4e12 - 2e12, t: 'd' }, { v: t.i(1e6) / 7, s: { format: t.pick(['decimal', 'percent', 'currency', '0.000', '# ?/?']) } }]) }] });
  },
  read(t) {
    const B = [zipb(book()), zipb(book({ d1904: true }))], ods = zipb([['mimetype', 'application/vnd.oasis.opendocument.spreadsheet'], ['content.xml', odsText()], ['Pictures/a.png', 'x']]);
    B.push(ods);
    for (const b of B) for (const o of [...MODES, '', 'x', '{"sheet":"Two"}']) xread(t, 'read', b, o);
    const cfb = latin('\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1' + '\0'.repeat(600)); for (const b of [cfb, cat(cfb, latin([...'EncryptedPackage'].join('\0') + '\0')), enc('name,age\n'), new Uint8Array(0), zipb([['mimetype', 'application/vnd.oasis.opendocument.text'], ['content.xml', '<x/>']]), zipb([['xl/workbook.bin', '']]), zipb([['a.txt', 'hi']]), cfb.slice(0, 8), cfb.slice(0, 100)]) xread(t, 'refused', b, {});
    // each part changed, as text; and the zip, as bytes
    const parts = [book(), book({ d1904: true })], O = [['mimetype', 'application/vnd.oasis.opendocument.spreadsheet'], ['content.xml', odsText()]];
    const bits = ['<', '>', '"', '&amp;', '&#65;', '&#x1F600;', '_x0041_', '<v>', '</v>', '<c>', '<row r="9">', '<row r="1048577">', 'r="ZZZ1"', 'r="XFD9"', 't="s"', 't="b"', 't="d"', 's="99"', '<![CDATA[x]]>', '<!-- -->', '/>', ' ', '\n', '1e5', '-5', '99999', 'é', '😀', '<f>', '</f>', 'table:number-rows-repeated="5"', 'office:value-type="percentage"', '<text:p>', '<text:span>', '</text:p>'];
    for (let k = t.n_(5000); k--;) { const p = t.chance(.3) ? O.map(x => [...x]) : t.pick(parts).map(x => [...x]); const n = p.length > 3 ? 2 + t.i(7) : t.i(2); p[n] = [p[n][0], t.remix([p[n][1]], bits)]; if (t.chance(.05)) p.splice(t.i(p.length), 1); xread(t, 'read.changed', zipb(p), t.pick(MODES)); }
    for (let k = t.n_(4000); k--;) xread(t, 'read.bad', t.mutate(t.pick(B)), t.pick(MODES));
    // large
    const rows = 20000, big = zipb(book({ sheet: `<worksheet ${NS}><sheetData>${Array.from({ length: rows }, (_, i) => `<row r="${i + 1}"><c r="A${i + 1}"><v>${i}</v></c><c r="B${i + 1}" t="s"><v>${i % 3}</v></c><c r="C${i + 1}" s="2"><v>${45000 + i / 7}</v></c><c r="D${i + 1}" s="3"><v>${i * 1.37}</v></c><c r="E${i + 1}" t="inlineStr"><is><t>row ${i}</t></is></c></row>`).join('')}</sheetData></worksheet>` }));
    for (const mode of ['values', 'shown', 'cells', 'list']) { xread(t, 'read.big', big, { mode }); const o = enc(JSON.stringify({ mode })); t.stdperf(`read 100,000 cells, ${mode}`, [big, o], (x, [a, p]) => x.run(0, a, big.length, p, o.length), 3); }
    t.grow('read', (x, s) => { x.reset(); x.run(0, s.put(B[0]), B[0].length, s.put('{}'), 2); }, 200);
  },
  write(t) {
    const L = lits('compiler/src/tests_xlsx.rs').filter(s => s.startsWith('{') && s.includes('sheets'));
    for (const d of [...L, '', '{', '[]', '{}', 'null', '{"sheets":{}}', '{"sheets":[1]}', '{"sheets":[{}]}', '{"sheets":[{"rows":1}]}']) xwrite(t, 'write', d);
    const made = [], S_ = ['', 'plain', 'a & <b> "c"', '=SUM(A1)', '+1', '-2', '@x', ' lead', 'trail ', 'line\none', '_x000D_', '\x01', 'é😀', "'q", 'x'.repeat(300), '\t', 'http://x'];
    const style = () => { const s = {}; for (const [k, v] of Object.entries({ format: ['', 'general', 'integer', 'decimal', 'currency', 'percent', 'date', 'time', 'datetime', 'text', '0.0##', 'yyyy', '"a"0', 5], bold: [true, false, 1], italic: [true], underline: [true], color: ['#f00', '#ff0000', 'red', '#ff000080', 'zz', 3], fill: ['#ffeeaa', '#abc', ''], align: ['left', 'center', 'right', 'fill', 'justify', 'up'], valign: ['top', 'middle', 'center', 'bottom', 'x'], wrap: [true], border: [true, 'thin', 'medium', 'dashed', 'thick', '#123456', { color: '#f00' }], size: [8, 14.5, 0, 500, '9'], font: ['Arial', 'A&B', '']})) if (t.chance(.25)) s[k] = t.pick(v); return s; };
    const cell = () => t.pick([() => null, () => t.i(1000), () => t.r() * 1e5, () => t.pick(S_), () => t.chance(.5), () => { const c = { v: t.pick([t.i(1e5), t.pick(S_), true, null, 1700000000000, [1], {}]) }; if (t.chance(.3)) c.t = t.pick(['d', 'e', 'x']); if (t.chance(.3)) c.f = t.pick(['A1+1', '=B2', '', 'SUM(A1:A3)&"<"']); if (t.chance(.5)) c.s = style(); if (t.chance(.3)) c.link = t.pick(['https://e.com/?a&b', "#'S 1'!A1", 'mailto:a@b', '', 'x'.repeat(3000)]); return c; }])();
    const doc = () => ({ formulas: t.chance(.3), sheets: Array.from({ length: t.i(4) }, () => ({ name: t.pick([undefined, 'A', 'a', 'x/y:z', 'History', '', 'n'.repeat(40), "'q'", 'é'.repeat(31), '😀'.repeat(20)]), rows: Array.from({ length: t.i(12) }, () => t.chance(.95) ? Array.from({ length: t.i(8) }, cell) : t.pick([null, 5, 'x'])), cols: Array.from({ length: t.i(5) }, () => ({ width: t.pick([undefined, 10, 0, 12.5, 300]), hidden: t.chance(.2), s: t.chance(.4) ? style() : undefined })), freeze: t.pick([undefined, [1, 0], [0, 1], [2, 3], [], 1, [-1, 1.5]]), filter: t.pick([undefined, true, false, 'A1:C3', 'zz', 5]), merge: t.pick([undefined, undefined, ['A1:B2'], ['A1:B2', 'C3:D4'], ['A1:B2', 'B2:C3'], ['A1'], ['B2:A1'], ['a1:b2'], [5], ['A1:XFD1048576'], ['A0:B1']]) })) });
    for (let k = t.n_(5000); k--;) { const d = JSON.stringify(doc()); if (made.length < 300) made.push(d); const r = xwrite(t, 'write', d, t.i(2 ** 32)); if (r && r[0] == 0 && t.chance(.2)) xread(t, 'write, read back', r[1], t.pick(MODES)); }
    const bits = ['"', '{', '}', '[', ']', ',', ':', 'null', 'true', '\\u0041', '\\ud83d\\ude00', '\\ud83d', '\\x', '1e5', '-', '"s":', '"v":', '"t":"d"', '"f":"A1"', '"merge":["A1:B1"]', '\\n', '\\'];
    for (let k = t.n_(4000); k--;) xwrite(t, 'write.changed', t.remix(made, bits)); for (let k = t.n_(1000); k--;) xwrite(t, 'write.bad', t.mutate(enc(t.pick(made))));
    xwrite(t, 'write.edge', { sheets: [{ rows: [['x'.repeat(32768)]] }] }); xwrite(t, 'write.edge', { sheets: [{ rows: [['é'.repeat(32767)]] }] }); xwrite(t, 'write.edge', { sheets: [{ rows: [['😀'.repeat(16384)]] }] }); xwrite(t, 'write.edge', { sheets: [{ rows: [Array(16385).fill(1)] }] }); xwrite(t, 'write.edge', { sheets: [{ rows: [Array(16384).fill(1)] }] }); xwrite(t, 'write.edge', { sheets: [{ rows: Array(1048577).fill([]) }] });
    xwrite(t, 'write.edge', '['.repeat(100)); xwrite(t, 'write.edge', '{"sheets":'.repeat(70));
    const big = enc(JSON.stringify({ sheets: [{ name: 'Big', rows: Array.from({ length: 20000 }, (_, i) => [i, 'row ' + i, i * 1.37, { v: 1.7e12 + i * 1e6, t: 'd' }, i % 2 == 0]), cols: [], freeze: [1, 0], filter: true }] }));
    xwrite(t, 'write.big', big); t.stdperf('write 100,000 cells', [big], (x, [a]) => x.run(1, a, big.length, 0, 0), 3); const one = enc(L[0]); t.grow('write', (x, s) => { x.reset(); x.run(1, s.put(one), one.length, 0, 0); }, 200);
  },
};

// ---------------------------------------------------------------- html
S.html = (() => {
  const corpus = () => [...lits('compiler/src/tests_html.rs').filter(s => /[<&]/.test(s) && !s.startsWith('| ')), ...txt('tests/html/cases.txt').split('\n----\n'), ...ls('tests/html/letters', /html$/).map(txt), ...txt('tests/html/corpus/owasp-xss-filter-evasion.md').split('\n').filter(l => l.includes('<')).slice(0, 200)];
  const TAGS = 'a b i p div span table tbody thead tr td th caption colgroup col ul ol li dl dt dd h1 h2 h6 pre code br hr img svg math mi mtext annotation-xml foreignObject desc title style script template select option optgroup button form input textarea iframe noscript body html head frameset frame font center blockquote nobr applet marquee object ruby rt rp main section details summary plaintext xmp listing image isindex video audio source keygen base link meta'.split(' ');
  const ATTR = ['', ' id=x', ' class="a b"', " style='color:red;background:url(https://e.com/x)'", ' href="https://e.com/?a=1&amp;b=2"', ' href="javascript:x"', ' src=cid:logo', ' onclick=x', ' width=1 height=1', ' colspan=2', ' align=center', ' bgcolor="#ccc"', ' type=hidden', ' encoding="text/html"', ' hidden', ' data-x="&lt;&copy;&notit;"', ' a=1 a=2', ' xlink:href=x', ' definitionurl=x', ' start=5', ' name=n', ' =x', ' "', " '", '/'];
  const bits = [...TAGS.flatMap(x => [`<${x}>`, `</${x}>`]), ...['&amp;', '&lt', '&#65;', '&#x1F600;', '&#0;', '&#x80;', '&#99999999;', '&notin;', '&noti', '&CounterClockwiseContourIntegral;', '&', '<!--', '-->', '--!>', '<!-->', '<!doctype html>', '<!DOCTYPE html PUBLIC "-//W3C//DTD HTML 4.01//EN">', '<![CDATA[', ']]>', '<?x?>', '</', '<', '>', '\0', '\r\n', '\r', '\n', '\f', ' ', '\t', '\u00a0', 'é', '😀', '\u200b', 'text', '@media', '{', '}', '/*', '*/', ';', ':', '!important', 'url(', ')', '"', "'", '\\', '\\72 ']];
  const tagsoup = t => { let s = ''; for (let n = 1 + t.i(14); n--;) { const g = t.pick(TAGS); s += t.pick([() => `<${g}${t.pick(ATTR)}${t.pick(ATTR)}>`, () => `</${t.pick(TAGS)}>`, () => t.pick(['x', ' ', 'word word', '\n', '&amp;', 'é'])])(); } return s; };
  const dec = b => typeof b == 'string' ? enc(b) : b;
  const tree = (t, b, l = 'tree') => (b = dec(b), t.std(l, [b], (x, [a]) => x.tree(a, b.length)));
  const text = (t, b, links, l = 'text') => (b = dec(b), t.std(l, [b], (x, [a]) => x.text(a, b.length, links)));
  const PROXY = 'https://img.example/p?u={url}';
  const pk = (b, mode, flags, cid = [['logo@x', 'data:image/png;base64,AA=='], ['logo', '/l.png']], proxy = PROXY) => cat(Uint8Array.from([mode, flags]), len32(proxy), u32(cid.length), ...cid.flatMap(([k, v]) => [len32(k), len32(v)]), len32(dec(b)));
  const clean = (t, p, l = 'clean') => t.std(l, [p], (x, [a]) => x.clean(a, p.length));
  const every = (t, b) => { tree(t, b); text(t, b, t.i(2)); clean(t, pk(b, t.i(3), t.i(4))); };
  return {
    corpus(t) {
      for (const s of ['', ...corpus()]) { tree(t, s); text(t, s, 0); text(t, s, 1); for (const m of [0, 1, 2]) for (const f of [0, 1, 2, 3]) clean(t, pk(s, m, f)); }
      for (const s of corpus().slice(0, 60)) for (let c = 0; c < Math.min(300, s.length); c += 2) tree(t, s.slice(0, c), 'tree.cut');
      // every named entity, with and without its `;`
      const names = lits('batteries/html/entities.rs').join(' ').match(/[A-Za-z][A-Za-z0-9]*;?/g) ?? []; for (let i = 0; i < names.length; i += 40) { const g = names.slice(i, i + 40); tree(t, g.map(n => `&${n.replace(';', '')}; `).join(''), 'entities'); tree(t, g.map(n => `&${n.replace(';', '')} <a b="&${n.replace(';', '')}=" c="&${n.replace(';', '')}">`).join(''), 'entities'); }
      for (let i = 0; i < 0x120; i++) tree(t, `&#${i};&#x${(i * 0x111).toString(16)};&#${i}x`, 'entities');
      for (const b of [new Uint8Array(0), Uint8Array.from([0]), Uint8Array.from([0, 0]), cat(Uint8Array.from([0, 1]), u32(5)), cat(Uint8Array.from([9, 255]), u32(0), u32(0), u32(0)), cat(Uint8Array.from([0, 1]), u32(0), u32(0xffffffff))]) clean(t, b, 'clean.bad');
      const page = ls('tests/html/letters', /html$/).map(txt).join('\n'), big = page.repeat(Math.ceil(1e6 / page.length)), B = enc(big), P = pk(big, 0, 3); tree(t, big, 'big'); text(t, big, 1, 'big'); clean(t, P, 'big');
      t.stdperf('tree 1 MB', [B], (x, [a]) => x.tree(a, B.length), 3); t.stdperf('text 1 MB', [B], (x, [a]) => x.text(a, B.length, 1), 3); t.stdperf('clean 1 MB', [P], (x, [a]) => x.clean(a, P.length), 3);
      const L = enc(page.slice(0, 30000)), LP = pk(page.slice(0, 30000), 0, 3); t.stdperf('clean 30 KB', [LP], (x, [a]) => x.clean(a, LP.length)); t.stdperf('text 30 KB', [L], (x, [a]) => x.text(a, L.length, 1));
      for (const s of ['<div>'.repeat(3000), '<b>'.repeat(600) + '<p>'.repeat(600), '<table>'.repeat(1000), '<a>'.repeat(1000), '<svg>'.repeat(2000), '<ul><li>'.repeat(1500), '<blockquote>'.repeat(1000) + 'x', '<font>'.repeat(200) + '</p>'.repeat(200)]) { tree(t, s, 'deep'); text(t, s, 1, 'deep'); clean(t, pk(s, 0, 3), 'deep'); }
      t.grow('clean', (x, s) => { x.reset(); x.clean(s.put(LP), LP.length); }, 100);
    },
    soup(t) { for (let k = t.n_(12000); k--;) every(t, tagsoup(t)); },
    changed(t) { const C = corpus().filter(s => s.length < 4000); for (let k = t.n_(9000); k--;) every(t, t.remix(C, bits)); for (let k = t.n_(3000); k--;) every(t, t.mutate(enc(t.pick(C)))); for (let k = t.n_(2000); k--;) clean(t, t.mutate(pk(t.pick(C).slice(0, 200), t.i(3), t.i(4))), 'clean.bad'); },
    css(t) {
      const C = lits('batteries/html/css.rs').concat(lits('batteries/html/clean.rs')).filter(s => s.length < 200), props = C.filter(s => /^[a-z-]+$/.test(s));
      const vals = ['red', '#fff', 'rgb(1,2,3)', 'rgba(1, 2, 3, .5)', 'url(https://e.com/a)', 'url("x")', 'expression(1)', '1px', 'calc(1px + 2%)', '1px solid red', 'var(--x)', '"a;b"', "'\\'x'", 'u\\72l(x)', 'image-set("a" 1x)', 'fixed', 'none', '10%', '-moz-x', 'attr(x)', '', '\\', '}', '/*', '!important', ' ! important', 'linear-gradient(red, blue)', 'Arial, "B C"', '1e5px'];
      const decl = () => `${t.pick([...props, 'color', 'background', 'background-image', 'position', '--x', 'COLOR', '-webkit-x', 'colo\\72', 'behavior', 'font'])}${t.pick([':', ' : ', '', '::'])}${t.pick(vals)}${t.pick([' ', '', ' ' + t.pick(vals)])}${t.pick([';', ';;', '', ' !important;'])}`;
      const sel = () => t.pick(['p', '.a', '#b', 'a:hover', 'a::before', '*', 'a > b', 'a,b', '[x="y"]', 'a[href^=x]', ':root', 'body', 'html', '\\31 x', 'p:not(.x)', 'x|y', '@x', '"', ':host', '.a#b.c', '']);
      const rule = d => t.pick([() => `${sel()}{${Array.from({ length: t.i(4) }, decl).join('')}}`, () => `@media ${t.pick(['screen', '(max-width:600px)', 'print and (color)', 'x{'])}{${d ? rule(d - 1) : ''}${rule(0)}}`, () => `@${t.pick(['import url(x);', 'font-face{src:url(x)}', 'charset "x";', 'supports (a:b){p{color:red}}', 'keyframes k{from{color:red}50%{left:1px}}', 'x y;', 'media{'])}`, () => t.pick(['<!--', '-->', '/* c */', '/*', '}', ';', '\0', '\n'])])();
      for (let k = t.n_(9000); k--;) { const s = `<style>${Array.from({ length: 1 + t.i(4) }, () => rule(2)).join(t.pick(['', ' ', '\n']))}</style><p style='${Array.from({ length: t.i(4) }, decl).join('').replace(/'/g, '&#39;')}' class=a id=b>x`; clean(t, pk(s, t.i(3), 1 + t.i(2) * 2), 'css'); if (t.chance(.2)) text(t, s, 1, 'css text'); }
    },
  };
})();

// ---------------------------------------------------------------- re
S.re = (() => {
  const run = (t, l, p, f, texts, starts) => t.case(l, [enc(p), enc(f), ...texts.map(enc)], (x, s) => {
    const P = enc(p), F = enc(f), at = x.buf(P.length + F.length); const m = new Uint8Array(x.memory.buffer); m.set(P, at); m.set(F, at + P.length);
    const h = x.compile(P.length, F.length), out = [h ? 1 : 0, s.out()]; if (!h) { out.push(s.bytes(x.slots(), 8)); return out; }
    out.push(x.groups(h), x.names(h), s.out()); const g = 2 * x.groups(h) + 2;
    for (const [k, T] of texts.entries()) {
      const b = enc(T), tp = x.text(b.length); new Uint8Array(x.memory.buffer).set(b, tp); const ascii = x.set_text(b.length); out.push(ascii); if (!ascii) { let units = T.length; out.push(s.bytes(x.b2u(), 4 * (b.length + 1)), s.bytes(x.u2b(), 4 * (units + 1))); }
      for (const at of starts ?? [0, 1, b.length]) for (let how = 0; how < 5; how++) { const c = x.exec(h, at, how); out.push(c); if (c && how) out.push(s.bytes(x.slots(), how < 3 ? 8 : 4 * g)); }
      const n = x.all(h, 0, 1000); out.push(n, s.bytes(x.slots(), n * 4 * g)); const n2 = x.all(h, 0, 2); out.push(n2, s.bytes(x.slots(), n2 * 4 * g));
    }
    x.release(h); return out;
  });
  const table = () => { const src = txt('compiler/src/tests_re_table.rs'), out = []; for (const m of src.matchAll(/^ {4}\("((?:\\.|[^"\\])*)", "((?:\\.|[^"\\])*)", "((?:\\.|[^"\\])*)", /gm)) out.push(m.slice(1, 4).map(s => s.replace(/\\(u\{([0-9a-f]+)\}|[\s\S])/g, (_, e, u) => u ? String.fromCodePoint(parseInt(u, 16)) : ({ n: '\n', t: '\t', r: '\r' })[e] ?? e))); return out; };
  const BITS = ['a', 'b', 'é', '😀', '.', '\\', '\\d', '\\w', '\\s', '\\b', '\\B', '\\p{L}', '\\u{41}', '\\x4', '\\c', '\\1', '\\k<a>', '[', ']', '[^', '-', '(', ')', '(?:', '(?<a>', '(?=', '(?<!', '|', '*', '+', '?', '*?', '{', '}', '{2}', '{1,3}', '{2,}', '{,2}', '^', '$', '\\0', '\\u00e9', '\\uD83D', '\\uDE00', 'z-a', 'a-z', '&', ''];
  const TX = ['', 'a', 'ab', 'aaa', 'é😀b', 'a\nb', 'abcabc', ' a1_ ', 'ſKÅß', 'Ünï\u2028x'], FL = ['', 'i', 'u', 'm', 's', 'iu', 'imsuy', 'x', 'gg', 'y', 'g', 'iy'];
  const gen = (t, d = 3) => { const atom = () => t.pick([() => t.pick(['a', 'b', 'c', 'x', '1', ' ', 'é', '😀', 'K', 'ſ']), () => t.pick(['.', '\\d', '\\w', '\\s', '\\D', '\\W', '\\S', '\\b', '\\B', '^', '$', '[a-c]', '[^b]', '[\\d_]', '[é-ü]', '\\p{Lu}', '\\P{L}', '\\p{sc=Greek}', '\\p{Script=Han}', '\\p{Alphabetic}', '\\x61', '\\u0062']), () => d ? `(${t.pick(['', '?:', `?<n${t.i(9)}>`])}${gen(t, d - 1)})` : 'a'])(); let s = ''; for (let n = 1 + t.i(3); n--;) { s += atom() + t.pick(['', '', '', '*', '+', '?', '*?', '+?', '??', '{2}', '{1,3}', '{0,2}?', '{2,}']); if (t.chance(.2)) s += '|'; } return s; };
  return {
    table(t) {
      for (const [p, f, x] of table()) run(t, 'table', p, f, [x]); for (const s of lits('compiler/src/tests_re.rs').filter(s => s.length < 80)) run(t, 'table', s, '', TX);
      const props = lits('batteries/re/core.rs').concat(lits('batteries/re/tables.rs')).filter(s => /^[A-Za-z_=]+$/.test(s) && s.length < 50); const uni = []; for (let c = 0; c < 0x30000; c += c < 0x3000 ? 7 : 331) if (c < 0xd800 || c > 0xdfff) uni.push(String.fromCodePoint(c)); const U = uni.join('');
      for (const p of new Set(props)) for (const q of [`\\p{${p}}`, `\\P{${p}}`, `\\p{sc=${p}}`, `\\p{scx=${p}}`, `\\p{gc=${p}}`]) run(t, 'properties', q, '', [U], [0]);
      for (const p of ['\\w', '\\W', '\\s', '\\S', '\\d', '[a-z]', '[^a-z]', '[à-ÿ]', '\\b', '[\\w-ʼ]', 'ß', 'K', 'ſ', 'Σ', 'ı', '[Ⴀ-Ⴥ]']) for (const f of ['', 'i', 'iu', 'u', 'm']) run(t, 'classes', p, f, [U], [0]);
      for (let c = 0; c < 0x1f000; c += c < 0x600 ? 1 : c < 0x2000 ? 3 : 97) if (c < 0xd800 || c > 0xdfff) { const ch = String.fromCodePoint(c); if (!/[\\^$.*+?()[\]{}|]/.test(ch)) run(t, 'fold', ch, c & 1 ? 'iu' : 'i', [ch + ch.toLowerCase() + ch.toUpperCase()], [0]); }
      for (const p of ['(ab){99999}', '(((a{10}){10}){10}){10}', 'a{1000}', 'a{1001}', '(a{100}){100}', '('.repeat(300), '('.repeat(200) + ')'.repeat(200), '(?:'.repeat(1000) + ')'.repeat(1000), 'a|'.repeat(5000), '[' + 'ab'.repeat(3000) + ']', 'a{0}', 'a{2,1}', 'a{99999999999}', '(?<a>x)(?<a>y)', '(?<1>x)', '(?<é>x)', '(?<a', '(?i:a)', '(?P<a>x)', '\\p{', '\\p{}', '\\u{110000}', '\\u{}', '[\\b-\\d]', '\\cA', '[\\c_]', '\\ud800', 'x**', 'x{2}{3}', '\0']) for (const f of ['', 'u', 'i']) run(t, 'edge', p, f, TX);
    },
    names(t) { for (let c = 0x80; c < 0x34000; c += c < 0x3400 || c >= 0xa000 && c < 0xac00 || c > 0xf900 && c < 0x20000 ? 3 : 61) if (c < 0xd800 || c > 0xdfff) run(t, 'group names', `(?<a${String.fromCodePoint(c)}>x)|(?<${String.fromCodePoint(c + 1 & 0xfffff)}>x)`, '', ['x'], [0]); },
    random(t) { for (let k = t.n_(22000); k--;) run(t, 'random', Array.from({ length: t.i(8) }, () => t.pick(BITS)).join(''), t.pick(FL), TX.slice(0, 8), [0, 1, 2]); },
    grammar(t) { for (let k = t.n_(9000); k--;) run(t, 'made', gen(t), t.pick(['', '', 'i', 'u', 'm', 's', 'y', 'iu']), [t.pick(TX), Array.from({ length: t.i(30) }, () => t.pick(['a', 'b', 'c', 'x', '1', ' ', '\n', 'é', '😀', 'K', 'Σ', '漢'])).join('')]); },
    time(t) {
      const P = [['(a+)+$', 'a'.repeat(64000) + 'b'], ['(a|a)*b', 'a'.repeat(64000)], ['^(\\w+\\s?)*$', 'ab '.repeat(20000) + '!'], ['(.*a){12}', 'a'.repeat(20000)]]; const doc = ls('docs', /\.md$/).map(txt).join('').slice(0, 1000000);
      const P2 = [['\\w+', doc.slice(0, 200000)], ['https?://[^\\s)]+', doc], ['(\\w+)@(\\w+)\\.com', doc], ['\\b(?:the|and|of)\\b', doc.slice(0, 300000)], ['[A-Z][a-z]+\\s+[A-Z][a-z]+', doc], ['zzzqqq', doc], ['é', doc], ['(?<k>\\w+)\\s*=\\s*(?<v>[^\\n]+)', doc.slice(0, 200000)], ['hello', doc.toLowerCase()], ['THE', doc, 'i']];
      const prep = (x, p, f, T) => { const P = enc(p), F = enc(f ?? ''), at = x.buf(P.length + F.length); const m = new Uint8Array(x.memory.buffer); m.set(P, at); m.set(F, at + P.length); const h = x.compile(P.length, F.length); const b = enc(T), tp = x.text(b.length); new Uint8Array(x.memory.buffer).set(b, tp); x.set_text(b.length); return h; };
      for (const [p, T, f] of [...P, ...P2]) { run(t, 'long', p, f ?? '', [T], [0]); let h = {}; t.perf(`all /${p}/ over ${T.length >> 10} K`, [], x => { const h = prep(x, p, f, T); const n = x.all(h, 0, 1 << 20); x.release(h); return n; }, 3); t.perf(`groups /${p}/`, [], x => { const h = prep(x, p, f, T); const n = x.exec(h, 0, 3); x.release(h); return n; }, 3); }
      for (const p of ['^[\\w.+-]+@[\\w-]+\\.[\\w.]+$', '(\\d{4})-(\\d\\d)-(\\d\\d)', '\\p{L}+', '[\\p{Lu}\\p{Nd}]{1,20}']) t.perf(`compile /${p}/`, [], x => { const h = prep(x, p, 'u', 'ada@example.com 2026-11-27'); const c = x.exec(h, 0, 3); x.release(h); return c; });
      // a tokeniser's step, over and over, with the pattern and text kept
      t.perf('match_at ×20,000', [], x => { const h = prep(x, '[A-Za-z_]\\w*|\\s+|\\d+|.', 's', doc.slice(0, 100000)); let at = 0, n = 0; while (at < 100000 && n < 20000 && x.exec(h, at, 2)) { at = new Uint32Array(x.memory.buffer, x.slots(), 2)[1]; n++; } x.release(h); return n; }, 3);
      t.grow('compile, run, release', (x) => { const h = prep(x, '(a|b)+\\w{3}(?<x>z)?', '', 'abababab zz'); x.all(h, 0, 50); x.release(h); }, 3000);
      t.grow('one pattern, many texts', (() => { const m = new WeakMap(); return x => { let h = m.get(x); if (!h) m.set(x, h = prep(x, '(\\w+)\\s(\\w+)', '', 'x')); const b = enc(doc.slice(1000, 9000)); new Uint8Array(x.memory.buffer).set(b, x.text(b.length)); x.set_text(b.length); x.all(h, 0, 5000); x.exec(h, 0, 3); }; })(), 500);
      // handles are given again, a wrong one is no pattern
      t.case('handles', [], (x, s) => { const a = prep(x, 'a', '', 'aab'), b = prep(x, 'b', '', 'aab'); x.release(a); const c = prep(x, '(x)', '', 'aab'); const r = [a, b, c, x.exec(99, 0, 1), x.groups(99), x.names(99), x.exec(b, 0, 1), x.exec(b, 50, 1), x.exec(b, 3, 1), x.all(b, 9, 5)]; x.release(77); x.release(b); x.release(c); x.release(c); return r; });
      t.case('exec past the end', [], x => { const h = prep(x, '', '', 'é'); const r = [0, 1, 2, 3, 4, 100].flatMap(a => [0, 1, 2, 3, 4].map(k => x.exec(h, a, k))); x.release(h); return r; });
    },
  };
})();

// ---------------------------------------------------------------- grammar
S.grammar = {
  all(t) {
    const L = lits('compiler/src/tests_grammar.rs').filter(s => s.length > 1), G = L.filter(s => / = |=/.test(s) && s.includes('\n')).concat([txt('tests/grammar/calc.grammar')], L.filter(s => /^[a-z]+ += /.test(s))), X = L.filter(s => !G.includes(s) && s.length < 100).concat(['1 + 2 * (3 - 4) / 5', 'let x = "a"\nprint x\n', '']);
    const check = (g, l = 'gcheck') => { const b = enc(g); return t.std(l, [b], (x, [a]) => x.gcheck(a, b.length)); }, parse = (g, s, f, l = 'gparse') => { const b = enc(g), c = enc(s); return t.std(l, [c, b], (x, [a, p]) => x.gparse(a, c.length, p, b.length, f)); };
    for (const g of [...L, ...lits('batteries/syntax/grammar.rs').filter(s => s.length < 200)]) check(g); for (const g of G) for (const x of X) for (const f of [0, 1]) parse(g, x, f);
    const bits = ['"x"', "'y'", '[a-z]', '[^0-9]', '[z-a]', '|', '*', '+', '?', '(', ')', '=', '\n', ' ', 'token ', 'skip = ', '@number', '@string', '/[a-z]+/', '/(/', '/a/i', '\\n', '\\u{41}', '_x', 'expr', 'term', 'op:', '#', '//', '"', '[', ']', '$', 'é', '😀', '""', ':', '\r\n', '&', '!', '.', '{', '}', '"if"', '\t'];
    const xb = ['1', '+', '(', ')', ' ', '\n', 'let', 'x', '"', '=', 'print', '😀', 'é', '*', '3.5', '//c\n', ','];
    for (let k = t.n_(12000); k--;) { const g = t.remix(G, bits); const r = check(g, 'gcheck.changed'); if (r && r[0] == 0) for (let j = 2; j--;) parse(g, t.remix(X, xb), t.i(2), 'gparse.changed'); }
    for (let k = t.n_(8000); k--;) parse(t.pick(G), t.remix(X, xb), t.i(2));
    for (let k = t.n_(1500); k--;) { const b = t.mutate(enc(t.pick(G))); t.std('gcheck.bad', [b], (x, [a]) => x.gcheck(a, b.length)); const c = t.mutate(enc(t.pick(X)));const g = enc(G[0]); t.std('gparse.bad', [c, g], (x, [a, p]) => x.gparse(a, c.length, p, g.length, 1)); }
    const calc = G[0], long = Array.from({ length: 4000 }, (_, i) => `(${i} + ${i * 3}.5 * -${i % 9})`).join(' + '), C = enc(calc), B = enc(long); parse(calc, long, 0, 'big'); parse(calc, '('.repeat(500) + '1' + ')'.repeat(500), 0, 'deep'); parse(calc, '('.repeat(5000), 0, 'deep'); parse(calc, '('.repeat(5000), 1, 'deep'); parse(calc, '-'.repeat(20000) + '1', 0, 'deep');
    t.stdperf('gparse 100 KB', [B, C], (x, [a, g]) => x.gparse(a, B.length, g, C.length, 0), 3); t.stdperf('gcheck', [C], (x, [g]) => x.gcheck(g, C.length));
    const pg = G.find(g => g.includes('/\\s+')) ?? G[0], P = enc(pg), pt = enc('let Total = 1.5e3 // much\nprint "a b"\n'.repeat(1500)); t.std('big', [pt, P], (x, [a, g]) => x.gparse(a, pt.length, g, P.length, 0)); t.stdperf('gparse 60 KB by patterns', [pt, P], (x, [a, g]) => x.gparse(a, pt.length, g, P.length, 0), 3);
    t.grow('gparse', (x, s) => { x.reset(); const c = enc('1 + 2 * 3'); x.gparse(s.put(c), c.length, s.put(C), C.length, 0); });
  },
};

// ---------------------------------------------------------------- syntax
S.syntax = (() => {
  const go = (t, l, s, lang, f = 0) => { const b = typeof s == 'string' ? enc(s) : s, n = typeof lang == 'string' ? enc(lang) : lang; return t.std(l, [b, n], (x, [a, p]) => x.parse(a, b.length, p, n.length, f)); };
  const langs = () => [...new Set([...txt('batteries/syntax/lib.rs').matchAll(/^ {8}((?:"[^"]+" ?\|? ?)+) => /gm)].flatMap(m => [...m[1].matchAll(/"([^"]+)"/g)].map(x => x[1])))].concat(['', 'nope', 'JS']);
  const files = () => ({ rust: txt('batteries/re/core.rs'), js: txt('tests/re_diff.mjs'), markdown: txt('docs/language.md'), mote: txt('runtime/shared/batteries.mote'), swift: txt('tests/fixtures/pdf/check.swift'), python: txt('tests/fixtures/make-scan.py'), sh: txt('build.sh'), html: txt('tests/html/letters/product.html'), toml: txt('compiler/Cargo.toml'), json: JSON.stringify({ a: [1, 2, { b: 'x' }], c: null }, null, 2).repeat(20) });
  const code = ['function f(a, b) { return a + b; }', 'const x = `t ${a + `n`} e`;', 'class A extends B { m() {} }', '/* c */ // d\n', '/* open', '"str\\"x', "'a'", '`b', 'let s = 0x1F + 1e-5 - .5;', 'fn main() { let x: Vec<u8> = vec![1]; }', "impl<'a> T for X<'a> {}", 'def f(x):\n    return x\n\nclass C:\n  pass\n', '"""doc\nmore"""', '# comment', '<div class="a">x</div>', '<!-- c -->', '<br/>', '<script>let a = "</script>', 'SELECT * FROM t WHERE a = \'x\' -- c', '.a:hover { color: #fff; width: calc(1px + 2%) }', 'key: value\n- a\n- b: [1, 2]', '[sec]\nk = "v"', 'FROM x AS y\nRUN z', '$a = @{b=1}', 'all: dep\n\t$(CC) -o x', '--- a\n+++ b\n@@ -1,2 +1,3 @@\n-x\n+y\n z', 'diff --git a/x b/x\nindex 1..2', '{ "a": [1, true, null] }', 'r#"raw "x" "#', 'import x from "y"', 'package main\nfunc (r *R) M() {}', 'type T = { a: string }', 'é😀 = 1', '))}]', '((([[[{{{', 'a.b.c(d)(e)[f]', 'fun x() = 1', '--[[ lua\n]] x', '<# ps #>', 'struct S { int x; };', '\t\n \r\n', '\0'];
  const md = ['# Title', '## A *b* `c`', 'Setext\n===', 'Two\n---', 'a **b** _c_ ~~d~~ ***e***', '- a\n- b\n  - c', '1. x\n2. y', '3) z', '- [ ] t\n- [x] u', '> q\n> r\n>> s', '```js\nlet a = 1\n```', '~~~\nx', '    indented', '---', '* * *', '| a | b |\n|---|:-:|\n| 1 | 2 |', '[l](https://e.com "t")', '[l](<a b>)', '![i](x.png)', '[r][id]\n\n[id]: https://e.com \'t\'', '<https://e.com>', 'https://e.com/x_y?z=1.', 'www.e.com', 'a@b.com', 'x[^1]\n\n[^1]: note\n    more', '&amp; &copy; &#65; &nope;', '\\* \\a', 'a  \nb', 'a\\\nb', '<div>\n*x*\n</div>', '<b>i</b>', '``a`b``', '**a*b**c*', '_a__b_', '***', '[a](b', '[a', '![', '`', '**open', '~~', '\t- tab', '1. a\n\n   b\n\n2. c', '- a\n\n- b', 'é😀 **ü**', '\u00a0', '| a |', '|a|b\n-|-\nc', '#not', '#', '####### 7', '# x #', '***a** b*', '"a"', 'a*b*c', '[[x]](y)', '[x]: y', '[x]:', '[^x]:', '$x$', ':smile:', '<!-- c -->', '<x y="z">', '<?a?>'];
  return {
    code(t) {
      const N = langs(), F = files(); for (const n of N) { for (const c of [...code, ...md]) go(t, 'code', c, n); go(t, 'code', code.join('\n'), n); }
      for (const [k, s] of Object.entries(F)) for (const n of N.filter((_, i) => i % 5 == 0).concat([k])) go(t, 'files', s.slice(0, 40000), n);
      for (let k = t.n_(14000); k--;) go(t, 'code.changed', t.remix(code, code), t.pick(N)); for (let k = t.n_(2500); k--;) { const s = F[t.pick(Object.keys(F))], a = t.i(s.length); go(t, 'files.changed', t.remix([s.slice(a, a + t.i(1500)).toWellFormed()], code), t.pick(N)); }
      for (let k = t.n_(500); k--;) go(t, 'bytes', t.mutate(enc(t.pick(code))), t.pick(N)); go(t, 'bytes', 'x', Uint8Array.from([255])); go(t, 'bytes', 'x', 'x'.repeat(500));
      for (const c of '([{') for (const n of ['js', 'rust', 'python', 'html', 'json']) { go(t, 'deep', c.repeat(300), n); go(t, 'deep', c.repeat(20000), n); } go(t, 'deep', '<a>'.repeat(3000), 'html');
      for (const [k, s] of Object.entries(F)) if (k != 'markdown') { const b = enc(s), n = enc(k); go(t, 'files', s, k); t.stdperf(`${k}, ${b.length >> 10} KB`, [b, n], (x, [a, p]) => x.parse(a, b.length, p, n.length, 0)); }
      const b = enc(F.rust.slice(0, 5000)), n = enc('rust'); t.grow('parse', (x, s) => { x.reset(); x.parse(s.put(b), b.length, s.put(n), 4, 0); });
    },
    markdown(t) {
      const docs = ls('docs', /\.md$/).map(txt); for (const d of docs) for (const f of [0, 1]) go(t, 'docs', d, 'markdown', f); for (const c of md) for (const f of [0, 1]) go(t, 'md', c, 'md', f);
      for (const a of md) for (const b of md) go(t, 'md.pairs', a + '\n' + b, 'markdown', 0); for (const a of md) for (const b of md) go(t, 'md.pairs', a + '\n\n' + b, 'markdown', 1);
      const doc = docs[0].slice(0, 3000); for (let c = 0; c < doc.length; c += 7) go(t, 'streaming', doc.slice(0, c).toWellFormed(), 'markdown', 1); const all = md.join('\n\n'); for (let c = 0; c < all.length; c++) go(t, 'streaming', all.slice(0, c).toWellFormed(), 'markdown', 1);
      for (const c of ['*', '_', '[', '`', '>', '- ', '![', '~', '|', '<', '&', '\\', '(', '[^', '**a ', '> - ', '1. ', '    ', '#', '[a](', '\t']) for (const n of [100, 3000]) for (const f of [0, 1]) { go(t, 'deep', c.repeat(n), 'markdown', f); go(t, 'deep', c.repeat(n) + 'x' + c.repeat(n), 'markdown', f); }
      const big = docs.join('\n').slice(0, 1000000), b = enc(big), n = enc('markdown'); go(t, 'docs', big, 'markdown'); t.stdperf('markdown 1 MB', [b, n], (x, [a, p]) => x.parse(a, b.length, p, n.length, 0), 3); const s = b.slice(0, 10000); t.stdperf('markdown 10 KB', [s, n], (x, [a, p]) => x.parse(a, s.length, p, n.length, 1));
    },
    mdfuzz(t) { const inl = ['*', '**', '_', '__', '~~', '`', '``', '[', ']', '(', ')', '<', '>', '!', '&', ';', '\\', '\n', '\n\n', ' ', '  ', '    ', '- ', '1. ', '> ', '# ', '|', ':', '-', '=', '\t', 'a', 'b c', 'é', '😀', 'http://x.y', '.', '"', '[^1]', '^']; for (let k = t.n_(20000); k--;) go(t, 'md.changed', t.remix(md, md), 'markdown', t.i(2)); for (let k = t.n_(20000); k--;) go(t, 'md.noise', Array.from({ length: 1 + t.i(24) }, () => t.pick(inl)).join(''), 'markdown', t.i(2)); },
  };
})();

// ---------------------------------------------------------------- search
S.search = (() => {
  const W = 'oak door maple Ünïcödé straße don’t東京都 東京 京都 ﬁne ①② ada@example.com the of and a I ıİ øre Łódź 한국어 คน 漢字かな the the oak oaken doors x1 2026 naïve é e\u0301 æon ｆｕｌｌ 😀 _ - "'.split(' ');
  const Q = ['oak', 'oak door', '"oak door"', 'oa*', 'subject:oak', 'subject:"a door"', '東', '東京', '東京都', "don't", 'UNICODE', 'ada@example.com', '*', '"', '""', 'nofield:oak', 'the', 'body:oa* maple', '', ' ', 'text:', ':', 'fi*', '한', 'STRASSE', 'oak oak oak', '"the the"', '-oak', '😀', 'a*'];
  const docpack = (names, docs) => cat(u32(names.length), ...names.map(len32), u32(docs.length), ...docs.flatMap(d => [len32(d.id), ...names.map(n => len32(d.f[n] ?? ''))]));
  const sent = (t, n) => Array.from({ length: n }, () => t.pick(W)).join(t.pick([' ', ' ', ', ', '-', '']));
  const mk = (t, n, names, len = 12) => docpack(names, Array.from({ length: n }, (_, i) => ({ id: t.pick(['', 'd' + i, 'd' + t.i(5), 'é' + i, 'x'.repeat(t.i(20)) + i]), f: Object.fromEntries(names.map(k => [k, sent(t, t.i(len))])) })));
  const rm = ids => cat(u32(ids.length), ...ids.map(len32));
  const opts = (limit, prefix, all, w = []) => cat(u32(limit), Uint8Array.from([prefix, all, w.length]), ...w.flatMap(([n, v]) => [Uint8Array.from([enc(n).length]), enc(n), f64s([v])]));
  const index = (t, p, l = 'index') => t.std(l, [p], (x, [a]) => x.index(a, p.length));
  const tab = (at, segs) => new Uint8Array(new Uint32Array(segs.flatMap((s, i) => [at[i], s.length])).buffer);
  const query = (t, l, segs, removed, q, o) => t.case(l, [...segs, removed, enc(q), o], (x, s) => { x.reset(); const at = segs.map(b => s.put(b)); const T = s.put(tab(at, segs)), r = s.put(removed), qa = s.put(q), oa = s.put(o); return [x.query(T, segs.length, r, removed.length, qa, enc(q).length, oa, o.length), s.out()]; });
  const join = (t, l, segs, removed) => t.case(l, [...segs, removed], (x, s) => { x.reset(); const at = segs.map(b => s.put(b)); const T = s.put(tab(at, segs)), r = s.put(removed); return [x.join(T, segs.length, r, removed.length), s.out()]; });
  const chk = (t, b) => t.case('check, count', [b], (x, s) => { x.reset(); const a = s.put(b); return [x.check(a, b.length), x.count(a, b.length)]; });
  const mark = (t, l, a, q, f, p) => { const A = enc(a), B = enc(q), C = enc(f); t.std(l, [A, B, C], (x, at) => x.mark(at[0], A.length, at[1], B.length, at[2], C.length, p)); };
  const F2 = [['text'], ['subject', 'body'], ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'], []];
  return {
    all(t) {
      const segs = []; const allq = (l, ss) => { for (const q of Q) query(t, l, ss, rm([]), q, opts(10, 0, 0)); };
      for (const p of [docpack([], []), docpack(['text'], []), docpack(['text'], [{ id: 'a', f: { text: '' } }])]) { const r = index(t, p); segs.push(r[1]); allq('query', [r[1]]); }
      for (let k = t.n_(300); k--;) { const names = t.pick(F2), p = mk(t, t.i(t.chance(.1) ? 300 : 20), names, t.pick([5, 30, 200])); const r = index(t, p); if (r && r[0] == 0) { segs.push(r[1]); chk(t, r[1]); } if (segs.length % 10 == 0) allq('query', [r[1]]); }
      const o = () => opts(t.pick([10, 0, 1, 3, 1000, 0xffffffff]), t.i(2), t.i(2), t.pick([[], [['subject', 2]], [['text', 0], ['body', -1]], [['a', NaN], ['subject', 1e300]]])), some = () => Array.from({ length: t.i(4) }, () => t.pick(['d0', 'd1', 'd2', '', 'zz']));
      for (let k = t.n_(3500); k--;) { const ss = Array.from({ length: t.i(4) }, () => t.pick(segs)); query(t, 'query', ss, rm(some()), t.chance(.5) ? t.pick(Q) : t.remix(Q, [...W, '"', '*', ':', 'subject:', ' ']), o()); if (k % 4 == 0) { const r = join(t, 'join', ss, rm(some())); if (r && r[0] == 0 && r[1].length < 1e5) { chk(t, r[1]); query(t, 'query joined', [r[1]], rm([]), t.pick(Q), o()); } } }
      const small = segs.filter(s => s.length < 20000); for (let k = t.n_(5000); k--;) { const b = t.mutate(t.pick(small)); chk(t, b); /* (A header that says it has a thousand million documents or terms, whose tables' ends wrap round to within it: a join walks them all, for seconds in Rust.) */ const ok = b.length >= 48 && new DataView(b.buffer, b.byteOffset).getUint32(4, true) < 1e8 && new DataView(b.buffer, b.byteOffset).getUint32(8, true) < 1e8; if (ok) { query(t, 'query.bad', [b], rm([]), t.pick(Q), opts(10, 0, 0)); join(t, 'join.bad', [b, t.pick(small)], rm([])); } }
      for (let k = t.n_(1500); k--;) index(t, t.mutate(mk(t, 5, t.pick(F2))), 'index.bad'); for (let k = t.n_(500); k--;) query(t, 'query.badopts', [t.pick(small)], t.mutate(rm(some())), t.pick(Q), t.mutate(o()));
      for (let k = t.n_(5000); k--;) mark(t, 'mark', sent(t, t.i(40)), t.chance(.6) ? t.pick(Q) : t.remix(Q, W), t.pick(['', 'subject', 'text', 'body']), t.i(2));
      // every character folded
      for (let c = 0; c < 0x30000; c += 400) { let s = ''; for (let i = c; i < c + 400; i++) if (i < 0xd800 || i > 0xdfff) s += String.fromCodePoint(i) + ' '; index(t, docpack(['text'], [{ id: 'a', f: { text: s } }]), 'fold'); mark(t, 'fold', s, 'a* e* i* o*', '', 0); }
      for (let c = 0xe0000; c < 0xe0200; c += 128) index(t, docpack(['text'], [{ id: 'a', f: { text: Array.from({ length: 128 }, (_, i) => 'a' + String.fromCodePoint(c + i)).join(' ') } }]), 'fold');
    },
    big(t) {
      const words = [...new Set(ls('docs', /\.md$/).map(txt).join(' ').split(/\s+/))], docs = n => docpack(['subject', 'body'], Array.from({ length: n }, (_, i) => ({ id: 'doc' + i, f: { subject: Array.from({ length: 6 }, () => t.pick(words)).join(' '), body: Array.from({ length: 100 }, () => t.pick(words)).join(' ') } })));
      const A = docs(3000), B = docs(500), r = index(t, A), r2 = index(t, B), a = r[1], b = r2[1]; join(t, 'join', [a, b], rm(['doc3', 'doc400'])); for (const q of ['the', 'state action', '"the page"', 'a* b*', 'sta* pag*', 'subject:the']) { query(t, 'query', [a, b], rm(['doc1']), q, opts(20, 0, 0)); query(t, 'query', [a, b], rm([]), q, opts(20, 1, 1)); }
      t.stdperf('index 3000 docs', [A], (x, [p]) => x.index(p, A.length), 3); t.perf('join 3500 docs', [], (x, s) => { x.reset(); const at = [a, b].map(v => s.put(v)); const T = s.put(tab(at, [a, b])), e = s.put(rm([])); return [x.join(T, 2, e, 4), x.out_len()]; }, 3);
      // a searcher: its segments kept below a mark, each query above it
      const held = new WeakMap(); const lay = (x, s) => { let h = held.get(x); if (!h) { const at = [a, b].map(v => s.put(v)); const e = s.put(rm([])); held.set(x, h = { at, e, mark: x.top() }); } return h; };
      const qs = (x, s, q, o) => { const h = lay(x, s), T = s.put(tab(h.at, [a, b])), qa = s.put(q), oa = s.put(o); const c = x.query(T, 2, h.e, 4, qa, enc(q).length, oa, o.length), out = s.out(); x.back_to(h.mark); return [c, out]; };
      t.side.make(); for (let k = 0; k < 400; k++) t.case('searcher', [enc('q' + k)], (x, s) => qs(x, s, Q[k % Q.length] + ' ' + words[(k * 37) % words.length], opts(10, k & 1, k >> 1 & 1)));
      t.grow('searcher', (x, s) => qs(x, s, 'state the pag*', opts(10, 0, 0)), 1500);
      const long = words.slice(0, 20000).join(' '); mark(t, 'mark', long, 'state "the page" a*', '', 1); t.perf('mark 130 KB', [], (x, s) => { x.reset(); const L = enc(long), at = [s.put(L), s.put('state the')]; return [x.mark(at[0], L.length, at[1], 9, at[0], 0, 0), x.out_len()]; });
    },
  };
})();
