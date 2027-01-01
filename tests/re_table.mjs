// The `re` engine's cases: a pattern, its flags and a text. The engine
// (build/wasm/re.wasm) must give what JavaScript's RegExp gives, worked out
// here by the RegExp of the Node that runs this.
//
//   node tests/re_table.mjs
//
// Each answer is every match in order, as JavaScript's matchAll finds them
// (after an empty match the search goes on one character later), each as
// `start-end` and then each group's `start-end` or `_` for one that took no
// part, in UTF-8 byte offsets; "none" for no match, "error" for a pattern
// JavaScript refuses. A case marked `refused` is one JavaScript runs and this
// engine refuses on purpose (backreferences, lookaround).
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));

// [pattern, flags, text], or with a fourth: "refused", or the answer written out.
const cases = [
  // Literals and concatenation.
  ["abc", "", "xxabcxxabc"],
  ["abc", "", "ab"],
  ["", "", "abc"],
  ["a", "", ""],
  ["", "", ""],
  ["hello world", "", "say hello world!"],
  ["aaa", "", "aaaaaaa"],
  ["x", "", "xxxx"],
  // Dot.
  [".", "", "ab\ncd"],
  [".+", "", "ab\ncd\r\nef"],
  [".+", "s", "ab\ncd\r\nef"],
  ["a.c", "", "abc a\nc a\u2028c axc"],
  ["a.c", "s", "a\nc a\u2028c"],
  // (A character beyond U+FFFF is whole here even without "u": JavaScript takes half of it then.)
  [".", "", "é😀z", "0-2, 2-6, 6-7"],
  // Alternation, in order.
  ["a|ab", "", "abab"],
  ["ab|a", "", "abab"],
  ["cat|dog|bird", "", "a dog and a cat and a bird"],
  ["|a", "", "aa"],
  ["a|", "", "aa"],
  ["(a|b|c)+", "", "abcabcx"],
  ["(?:x|xy)z", "", "xyz xz"],
  // Classes.
  ["[abc]+", "", "xxbcaay"],
  ["[^abc]+", "", "abxyzcd"],
  ["[a-z]+", "", "Hello World"],
  ["[A-Za-z0-9_]+", "", "foo_bar-123 baz"],
  ["[-a]", "", "x-a"],
  ["[a-]", "", "x-a"],
  ["[]a]", "", "a]b"],
  ["[^]", "", "a\nb"],
  ["[]", "", "abc"],
  ["[\\d\\s]+", "", "ab 12 3c"],
  ["[\\w.]+", "", "a.b c_d"],
  ["[\\b]", "", "a\bb"],
  ["[\\-]", "u", "a-b"],
  ["[\\]]", "", "a]b"],
  ["[a\\-z]+", "", "a-z b"],
  ["[.*+?]+", "", "a.*+?b"],
  ["[\\^a]", "", "x^a"],
  ["[a^]", "", "x^"],
  ["[\\x41-\\x43]+", "", "xABCDx"],
  ["[\\u00e0-\\u00ff]+", "", "café naïve"],
  ["[é]", "", "e é"],
  ["[😀-😂]", "u", "a😁b"],
  ["[\\d-z]+", "", "1-z"],
  ["[%--]", "", "+,-"],
  // Escapes.
  ["\\d+", "", "abc 123 45"],
  ["\\D+", "", "12ab34"],
  ["\\w+", "", "hello, world_1!"],
  ["\\W+", "", "hello, world!"],
  ["\\s+", "", "a \t\n\u00a0\u2003\ufeffb"],
  ["\\S+", "", "  ab  cd "],
  ["\\t\\n\\r\\v\\f", "", "x\t\n\r\v\fy"],
  ["\\x41\\u0042\\u{43}", "u", "ABC"],
  ["\\u{1F600}", "", "a😀b"],
  ["\\uD83D\\uDE00", "", "a😀b"],
  ["\\0", "", "a\0b"],
  ["\\cJ", "", "a\nb"],
  ["\\.\\*\\+\\?\\(\\)\\[\\]\\{\\}\\|\\\\\\/\\^\\$", "", "x.*+?()[]{}|\\/^$y"],
  ["\\-", "", "a-b"],
  ["\\:", "", "a:b"],
  ["\\q", "", "aqb"],
  ["\\8", "", "a8b"],
  ["\\12", "", "a\nb"],
  ["\\101", "", "xAx"],
  ["[\\101]", "", "xAx"],
  ["\\c", "", "\\c"],
  ["\\x4", "", "x4"],
  ["\\u12", "", "u12"],
  ["\\p", "", "p"],
  ["\\k", "", "k"],
  ["a{", "", "a{"],
  ["a{1", "", "a{1"],
  ["a{,3}", "", "a{,3}"],
  ["}", "", "a}b"],
  ["]", "", "a]b"],
  ["x{1}{1}", "", "x"],
  // Anchors.
  ["^abc", "", "abcabc"],
  ["^abc", "", "xabc"],
  ["abc$", "", "abcabc"],
  ["abc$", "", "abc\n"],
  ["^$", "", ""],
  ["^$", "", "a"],
  ["^", "", "abc"],
  ["$", "", "abc"],
  ["^\\w+", "m", "one\ntwo\r\nthree\u2028four"],
  ["\\w+$", "m", "one\ntwo\r\nthree\u2028four"],
  ["^$", "m", "a\n\nb\n"],
  ["^", "m", "a\nb\n"],
  ["^a|b", "", "ab"],
  ["\\b\\S|$A", "", "-b é"],
  ["\\bb|$|x", "", "-b"],
  ["(?:^a|b)+", "", "aab"],
  // Word boundaries.
  ["\\bfoo\\b", "", "foo food afoo foo"],
  ["\\Boo\\B", "", "foo good oo"],
  ["\\b", "", "ab cd"],
  ["\\B", "", "ab cd"],
  ["\\b\\w", "", "é ab"],
  ["\\bé", "", "é"],
  ["\\b", "", ""],
  ["\\B", "", ""],
  // Quantifiers.
  ["a*", "", "aaab"],
  ["a+", "", "baaab"],
  ["a?", "", "ab"],
  ["a*?", "", "aaa"],
  ["a+?", "", "aaa"],
  ["a??b", "", "ab b"],
  ["a{2}", "", "aaaaa"],
  ["a{2,}", "", "a aa aaaaa"],
  ["a{2,3}", "", "aaaaaaa"],
  ["a{2,3}?", "", "aaaaaaa"],
  ["a{0}", "", "aaa"],
  ["a{0,0}b", "", "ab"],
  ["(ab){2}", "", "abababab"],
  ["(?:ab){1,2}c", "", "abababc"],
  ["<.*>", "", "<a><b>"],
  ["<.*?>", "", "<a><b>"],
  ["\\d{3}-\\d{4}", "", "call 555-1234 or 555-99999"],
  ["x*y*z*", "", "xxyzzq"],
  ["(a|b)*c", "", "ababcab"],
  ["(a*)*", "", "b"],
  ["(a*)+", "", "b"],
  ["(a*)*b", "", "aab"],
  ["(a|)*b", "", "aab"],
  ["(|a)*b", "", "aab"],
  ["(?:a|())*b", "", "ab"],
  ["(a?)*?b", "", "aab"],
  ["(a*?)*b", "", "aab"],
  ["(?:(a)|b)*", "", "ab"],
  ["(?:(a)|(b))+", "", "aba"],
  ["(a)*", "", "aaa"],
  ["(?:(a)|b|())*c", "", "abc"],
  ["(z)((a+)?(b+)?(c))*", "", "zaacbbbcac"],
  ["((a)|b)+", "", "ab"],
  ["(a{0,2})*", "", "aaaaa"],
  ["(?:a{0,2}){2,}", "", "aaa"],
  ["(?:()|a)*", "", "aa"],
  ["(?:a|()){2}", "", "a"],
  ["(()|a){3}", "", "aa"],
  ["(a||b)*", "", "ab"],
  ["(?:(?:a|)b?)*", "", "aab"],
  ["(?:a*)*?b", "", "aab"],
  ["((a)|(b))*?c", "", "abc"],
  ["(\\w+\\s?)*$", "", "a few words here"],
  // Groups.
  ["(\\d+)-(\\d+)", "", "x 12-345 y"],
  ["(a)(b)?(c)", "", "ac"],
  ["((a)(b))", "", "ab"],
  ["(?:a)(b)", "", "ab"],
  ["(?<year>\\d{4})-(?<month>\\d{2})", "", "on 2026-11 and 2025-01"],
  ["(?<a>x)|(?<b>y)", "", "yx"],
  ["()", "", "ab"],
  ["(a|b)(c|d)", "", "xbcz ad"],
  ["(.)(.)(.)(.)(.)(.)(.)(.)(.)(.)(.)", "", "abcdefghijkl"],
  // Case.
  ["hello", "i", "Say HELLO and HeLLo"],
  ["[a-z]+", "i", "MiXeD"],
  ["[^a-z]+", "i", "abcXYZ123"],
  ["\\w+", "i", "Hello"],
  ["ß", "i", "ẞ ß"],
  ["ß", "iu", "ẞ ß"],
  ["s", "i", "ſ S s"],
  ["s", "iu", "ſ S s"],
  ["k", "i", "K k K"],
  ["k", "iu", "K k K"],
  ["\\w", "iu", "ſK"],
  ["\\W", "iu", "ſK!"],
  ["\\bſ", "iu", "ſ"],
  ["σ", "i", "Σ ς σ"],
  ["σ", "iu", "Σ ς σ"],
  ["é", "i", "É"],
  ["[à-ÿ]+", "i", "ÀÉÎ"],
  ["ǆ", "i", "Ǆ ǅ ǆ"],
  ["ǆ", "iu", "Ǆ ǅ ǆ"],
  ["θ", "iu", "ϑ Θ θ ϴ"],
  ["θ", "i", "ϑ Θ θ ϴ"],
  ["ΐ", "iu", "ΐ ΐ"],
  ["ﬀ", "iu", "ff ﬀ"],
  ["𐐀", "iu", "𐐨𐐀"],
  ["[^k]", "iu", "kKK"],
  ["\\u212a", "i", "k K"],
  ["İ", "i", "i İ I"],
  ["ı", "iu", "i ı I"],
  // Unicode properties.
  ["\\p{L}+", "", "naïve café 123"],
  ["\\p{Lu}", "u", "aBcD"],
  ["\\p{Ll}+", "u", "aBcd"],
  ["\\P{L}+", "u", "ab12!c"],
  ["\\p{N}+", "u", "x١٢٣y"],
  ["\\p{Nd}+", "u", "x١٢٣y½"],
  ["\\p{No}", "u", "x½y"],
  ["\\p{P}+", "u", "a,.!?b"],
  ["\\p{S}+", "u", "a+$€b"],
  ["\\p{Sc}", "u", "5€"],
  ["\\p{Z}+", "u", "a \u00a0\u2003b"],
  ["\\p{Zs}", "u", "a\u3000b"],
  ["\\p{C}", "u", "a\u0000b"],
  ["\\p{Cn}", "u", "a\u0378b"],
  ["\\p{Letter}+", "u", "Wörter"],
  ["\\p{Uppercase_Letter}", "u", "aÄ"],
  ["\\p{gc=Lu}", "u", "aÄ"],
  ["\\p{General_Category=Decimal_Number}+", "u", "x42"],
  ["\\p{digit}", "u", "a5"],
  ["\\p{punct}", "u", "a!"],
  ["\\p{Script=Greek}+", "u", "abc αβγ def"],
  ["\\p{sc=Cyrillic}+", "u", "hi привет"],
  ["\\p{sc=Latn}+", "u", "ελ latin"],
  ["\\p{sc=Han}+", "u", "汉字 kana かな"],
  ["\\p{sc=Hiragana}+", "u", "汉字 かな"],
  ["\\p{scx=Hira}", "u", "ー"],
  ["\\p{sc=Hira}", "u", "ー"],
  ["\\p{Script_Extensions=Arabic}+", "u", "x ، y"],
  ["\\p{sc=Common}+", "u", "a 1! b"],
  ["\\p{Alphabetic}+", "u", "Ab1 Ⅻ"],
  ["\\p{Alpha}", "u", "1a"],
  ["\\p{White_Space}+", "u", "a \u0085b"],
  ["\\p{Emoji}", "u", "hi 😀"],
  ["\\p{Emoji_Presentation}", "u", "#😀"],
  ["\\p{Extended_Pictographic}+", "u", "ok 😀🎉!"],
  ["\\p{Regional_Indicator}{2}", "u", "flag 🇩🇪"],
  ["\\p{ASCII}+", "u", "abc é"],
  ["\\p{Any}", "u", "😀"],
  ["\\p{Assigned}", "u", "\u0378a"],
  ["\\p{ASCII_Hex_Digit}+", "u", "xyz 0fA9 g"],
  ["\\p{ID_Start}\\p{ID_Continue}*", "u", "1 foo_bar2 ok"],
  ["\\p{Lowercase}", "u", "Aª"],
  ["\\p{Math}", "u", "a+b"],
  ["[\\p{L}\\p{N}]+", "u", "ab12 ¾ !"],
  ["[^\\p{L}]+", "u", "ab12 !c"],
  ["\\p{Lu}", "iu", "ab"],
  ["\\P{Lu}", "iu", "AB"],
  ["\\p{L}", "", "é"],
  // Flags without "u" that read the same with it.
  ["\\w+", "u", "abc def"],
  [".", "u", "😀a"],
  ["^.$", "u", "😀"],
  ["^.$", "", "😀", "0-4"],
  // Things JavaScript refuses.
  ["(", "", "a"],
  [")", "", "a"],
  ["[a", "", "a"],
  ["a**", "", "a"],
  ["*a", "", "a"],
  ["+", "", "a"],
  ["?", "", "a"],
  ["{2}", "", "a"],
  ["a{2,1}", "", "a"],
  ["[z-a]", "", "a"],
  ["\\", "", "a"],
  ["(?<n>a)(?<n>b)", "", "ab"],
  ["(?<1>a)", "", "a"],
  ["(?x)", "", "a"],
  ["^*", "", "a"],
  ["\\b+", "", "a"],
  ["\\-", "u", "-"],
  ["\\:", "u", ":"],
  ["\\q", "u", "q"],
  ["\\c", "u", "c"],
  ["\\x4", "u", "x4"],
  ["\\u12", "u", "u12"],
  ["\\u{110000}", "u", "a"],
  ["a{", "u", "a{"],
  ["}", "u", "}"],
  ["]", "u", "]"],
  ["[\\d-z]", "u", "a"],
  ["\\p{Foo}", "u", "a"],
  ["\\p{Greek}", "u", "a"],
  ["\\p{sc=Foo}", "u", "a"],
  ["\\p", "u", "p"],
  ["\\p{L", "u", "a"],
  ["a", "q", "a"],
  ["a", "ii", "a"],
  ["\\01", "u", "a"],
  // Refused on purpose: what makes matching non-linear.
  ["(a)\\1", "", "aa", "refused"],
  ["(?<x>a)\\k<x>", "", "aa", "refused"],
  ["a(?=b)", "", "ab", "refused"],
  ["a(?!b)", "", "ac", "refused"],
  ["(?<=a)b", "", "ab", "refused"],
  ["(?<!a)b", "", "cb", "refused"],
  ["^(.)\\1+$", "", "aaaa", "refused"],
  ["\\1(a)", "", "aa", "refused"],
  ["(?i:a)", "", "A", "refused"],
  ["a", "v", "a", "refused"],
  ["(?<![a-z0-9])(foo)", "i", "a foo", "refused"],
  // Patterns from the tree's own programs.
  ["#\\d+", "", "order #4471"],
  ["(\\d{3})(\\d{2})", "", "ship to 90210 today"],
  ["[a-z](\\d+)", "", "a1 b22 c333"],
  ["(\\d+)-(\\d+)-(\\d+)", "", "2026-11-15"],
  ["[,;]\\s*", "", "a, b;c"],
  ["\\d+(\\.\\d+)?", "", "1.0825 + 2"],
  ["[A-Za-z_]\\w*", "", "price * tax"],
  ["'[^']*'", "", "x 'tax' y"],
  ["^[a-z][a-z0-9+.\\-]*:", "i", "HTTPS://x"],
  ["^(https?:|data:image/(png|gif|jpe?g|webp|avif|bmp|x-icon|svg\\+xml)[;,])", "i", "data:image/png;base64,xx"],
  ["\\b(db|sql|fs)\\.", "", "let x = db.find()"],
  ["^\\s*use\\s", "m", "x\n  use kit\n"],
  ["[^a-z0-9]+", "", "hello, world 42!"],
  ["```[a-z]*|// docs: whole", "", "```mote\ncode\n```"],
  ["\\]\\([^)]*\\)", "", "[a](http://x) b"],
  ["[`*#>|\\[\\]]+", "", "# **bold** `x`"],
  ["[\\x00-\\x20\\x7f]", "", "a b"],
  ["max-age=(\\d+)", "", "public, max-age=3600"],
  ["^[0-9a-f]{64}$", "", "a".repeat(64)],
  ["^https?://([^/?#]+)", "", "https://example.com/path?q"],
  ["(?:^|;\\s*)mote_oidc_x=([0-9a-f]{64})(?:;|$)", "", "a=1; mote_oidc_x=" + "b".repeat(64) + "; c=2"],
  ["bot\\b|bot/|spider|crawl|slurp", "", "Googlebot/2.1"],
  ["Tablet|Kindle|Silk/|PlayBook", "i", "Mozilla (Kindle Fire)"],
  ["^[A-Z]{2}$", "", "DE"],
  ["^[A-Za-z0-9_.:-]{0,60}$", "", "my.app:1"],
  ["^[^@ ]+@[^@ ]+[.][^@ ]+$", "", "ada@example.com"],
  ["[^A-Za-z0-9\\u00AA-\\uFFFF]+", "", "héllo, wörld!"],
  ["([A-Za-z0-9\\u00AA-\\uFFFF]+)", "", "héllo, wörld!"],
  ["(..)", "", "a1b2c3d"],
  ["[/\\\\]", "", "a/b\\c"],
  ["^digest\\s+(?:at\\s+)?(\\d{1,2})(?::00)?\\s*(am|pm)?$", "", "digest at 9:00 pm"],
  ["^(?:\\p{Extended_Pictographic}|\\p{Emoji_Modifier}|\\p{Regional_Indicator}|[\ufe0f\u200d\\s]|:[a-z0-9_+-]+:)+$", "u", "👍🏽 :tada:"],
  ["^\\d{1,3}[.)] ", "", "12) item"],
  ["^[a-z][a-z0-9_]{0,30}$", "", "field_1"],
  ["^_+|_+$", "", "__a_b__"],
  ["[\\s#@,.:;!?/\\\\'\\x22()]+", "", "Hello, World! (x)"],
  ["-?\\x22[^\\x22]*\\x22?|\\S+", "", 'find "two words" -"not" this'],
  ["^([A-Za-z]+):(.*)$", "", "from:ada"],
  ["[^\\p{L}\\p{N}]+", "u", "Größe: 12cm!"],
  ["\\*\\*|~~|\\x60", "", "**a** ~~b~~ `c`"],
  ["#/[^/]+/c/([^/]+)/m/([A-Za-z0-9-]+)", "", "https://x/#/ws/c/general/m/abc-123"],
  ["^(javascript|data|vbscript|file|blob):", "", "javascript:alert(1)"],
  ["^https?://(www\\.)?", "", "https://www.example.com"],
  ["\\.[a-z0-9]+$", "", "photo.final.png"],
  ["^(https?)://([^/?#]*)", "i", "HTTP://Host:80/x"],
  [":\\d+$", "", "host:8080"],
  ["^\\[|\\]$", "", "[::1]"],
  ["<title[^>]*>([\\s\\S]*?)</title>", "i", "<head><TITLE>Hi\nthere</title></head>"],
  ["content=\"([^\"]*)\"|content='([^']*)'", "i", "<meta content='x y'>"],
  ["^/([A-Za-z0-9_-]*)$", "", "/remind"],
  ["(^|\\s)([@#:])([A-Za-z0-9._+-]*)$", "", "hi @ad"],
  ["^(\\s*)(?:[-*•]|\\d{1,3}[.)]) ", "", "  - item"],
  ["^(\\s*)([-*•]) (.*)$", "", "  • point"],
  ["^(https?://|mailto:)\\S+$", "", "mailto:a@b.c"],
  ["^\\s*(const|let|var|fn|def|function|import|from|class|if|for|while|return)\\b", "", "  return x"],
  ["^\\n+|\\n+$", "", "\n\ncode\n"],
  ["^(25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)(\\.(25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)){3}$", "", "192.168.0.255"],
  ["^(25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)(\\.(25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)){3}$", "", "256.1.1.1"],
  ["^[a-z0-9]([a-z0-9.-]*[a-z0-9])?$", "", "a.b-c"],
  ["(^|[^\\p{L}\\p{N}_])word($|[^\\p{L}\\p{N}_])", "iu", "a Word!"],
  ["^(\\d{1,2}):(\\d{2})", "", "9:30 am"],
  ["^/[A-Za-z][A-Za-z0-9_-]*(\\s|$)", "", "/remind me"],
  ["^/([A-Za-z0-9_-]*)\\s*([\\s\\S]*)$", "", "/remind me\nlater"],
  ["^(.*?)\\s*\\bin\\s+(\\d+)\\s*(m|min|minutes?)$", "i", "call ada in 10 min"],
  ["^(.*?)\\s*\\b(tomorrow|today)(?:\\s+(?:at\\s+)?(\\d{1,2})(?::(\\d{2}))?\\s*(am|pm)?)?$", "i", "ship it tomorrow at 9:30 am"],
  ["\"([^\"]+)\"|“([^”]+)”", "", 'say "hi" or “there”'],
  ["<(https?://[^|>\\s]+)\\|([^>]+)>", "", "see <https://x.y|this>"],
  ["[\\x00-\\x1f\\x7f<>:\\x22|?*]+", "", 'a<b>:"c'],
  ["^data:image/(jpeg|png);base64,[A-Za-z0-9+/=]+$", "", "data:image/png;base64,iVBOR="],
  ["[\\w'’À-ɏ]", "", "é"],
  ["^(-?[\\d.]+)\\s*([+\\-*/])\\s*(-?[\\d.]+)\\s*([a-z]*)$", "", "12.5 * 2 mm"],
  ["^(\\d+)p(\\d*\\.?\\d*)$", "", "3p6"],
  ["^(-?[\\d.]+)\\s*([a-z%°]*)$", "", "45°"],
  ["^[^aeiouy]+e[sd]?$", "", "thes"],
  ["([0-9]+) × ([0-9]+)", "", "1920 × 1080"],
  ["[-+]?(?:[0-9]*\\.[0-9]+|[0-9]+\\.?)(?:[eE][-+]?[0-9]+)?", "", "M10-20.5e3,.5 1."],
  ["([a-zA-Z]+)\\s*\\(([^)]*)\\)", "", "translate(10 20) scale(2)"],
  ["<!--[\\s\\S]*?-->", "", "a<!-- x\n -->b<!--y-->"],
  ["<!DOCTYPE[^>\\[]*(\\[[^\\]]*\\])?[^>]*>", "", "<!DOCTYPE svg [ <!ENTITY x 'y'> ]><svg/>"],
  ["<(/?)([A-Za-z_][A-Za-z0-9_:.-]*)((?:\"[^\"]*\"|'[^']*'|[^'\">])*)>", "", '<svg a="1>2" b=\'3\'><g/></svg>'],
  ["([A-Za-z_][A-Za-z0-9_:.-]*)\\s*=\\s*(?:\"([^\"]*)\"|'([^']*)')", "", " a=\"1\" b = '2'"],
  ["([^{}]+)\\{([^}]*)\\}", "", ".a{fill:red} .b{x:y}"],
  ["1/(\\d+)", "", "1/250 s"],
  ["^#?[0-9a-fA-F]{6}$", "", "#A0b1C2"],
  ["\\b", "", "hello world"],
  // Long and pathological: JavaScript takes minutes or more on these (it backtracks), so the answer
  // is written here: none of them matches.
  ["(a+)+$", "", "a".repeat(30) + "b", "none"],
  ["(a|a)*b", "", "a".repeat(30), "none"],
  ["(x+x+)+y", "", "x".repeat(40), "none"],
  ["^(\\w+\\s?)*$", "", "an example of a sentence that will not match!", "none"],
  ["(.*a){10}", "", "a".repeat(9), "none"],
  ["(a*)*b", "", "a".repeat(40), "none"],
  ["\\d+", "", "x".repeat(200) + "42"],
  ["needle", "", "hay ".repeat(100) + "needle"],
];

const enc = new TextEncoder();
const bytesAt = (s, i) => enc.encode(s.slice(0, i)).length;

function answer(pattern, flags, text) {
  let f = flags;
  if (!/[uv]/.test(f) && /\\[pP]\{|\\u\{/.test(pattern)) f += "u";
  let re;
  try {
    re = new RegExp(pattern, f + "dg");
  } catch {
    return "error";
  }
  const out = [];
  re.lastIndex = 0;
  for (let n = 0; n < 1000; n++) {
    const m = re.exec(text);
    if (!m) break;
    const parts = [];
    let at = m.index;
    parts.push(`${bytesAt(text, at)}-${bytesAt(text, at + m[0].length)}`);
    // (A group's place is in `indices`, from the flag "d".)
    for (let k = 1; k < m.length; k++) {
      const ix = m.indices?.[k];
      parts.push(ix ? `${bytesAt(text, ix[0])}-${bytesAt(text, ix[1])}` : "_");
    }
    out.push(parts.join(" "));
    if (m[0].length == 0) {
      // On by one character (whole: the engine's text is UTF-8).
      const c = text.codePointAt(re.lastIndex);
      re.lastIndex += c > 0xffff ? 2 : 1;
      if (re.lastIndex > text.length) break;
    }
  }
  return out.length ? out.join(", ") : "none";
}

// The engine, asked the same: `compile`, then `all` from the start; each match's spans as above.
const re = new WebAssembly.Instance(new WebAssembly.Module(readFileSync(join(here, "../build/wasm/re.wasm")))).exports;
const put = (at, b) => new Uint8Array(re.memory.buffer).set(b, at >>> 0);
function engine(p, f, t) {
  const [P, F, X] = [p, f, t].map((s) => enc.encode(s));
  const at = re.buf(P.length + F.length);
  put(at, P);
  put((at >>> 0) + P.length, F);
  const h = re.compile(P.length, F.length);
  if (!h) return "refused";
  const g = 2 * re.groups(h) + 2;
  put(re.text(X.length), X);
  re.set_text(X.length);
  const n = re.all(h, 0, 100000), all = new Int32Array(re.memory.buffer, re.slots() >>> 0, n * g), out = [];
  for (let i = 0; i < n; i++) {
    const spans = [];
    for (let k = 0; k < g; k += 2) spans.push(all[i * g + k] < 0 ? "_" : `${all[i * g + k]}-${all[i * g + k + 1]}`);
    out.push(spans.join(" "));
  }
  re.release(h);
  return out.length ? out.join(", ") : "none";
}

let bad = 0;
for (const [p, f, t, given] of cases) {
  const want = given ?? answer(p, f, t), got = engine(p, f, t);
  // (A pattern JavaScript refuses, the engine refuses; why is in its message, not asked here.)
  if (got === (want === "error" ? "refused" : want)) continue;
  if (bad++ < 10) console.log(`FAILED /${p}/${f} on ${JSON.stringify(t)}\n  < ${want}\n  > ${got}`);
}
console.log(`${cases.length} cases, ${bad} failed`);
process.exit(bad ? 1 : 0);
