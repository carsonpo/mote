# tests/html

`html.clean`, `html.text` and `htmlframe` (docs/text.md#html), in a browser.

- `app.mote`: a page under `policy=strict` with an `htmlframe`, what cleaning reported, the
  same letter as text, and an `off fn` that cleans many. Driven by `tests/html.real.mjs`
  (`tests/all.sh real_html`, ports 8150 and 8151).
- `fetch.sh`: fetches the published sets of sanitizer bypasses into `corpus/`, which git ignores,
  each at a pinned commit and held to its SHA-256: DOMPurify's fixtures (`test/fixtures/expect.mjs`)
  and OWASP's XSS Filter Evasion Cheat Sheet. Neither is run: the fixtures are read as data (a
  JavaScript array of plain records), and the cheat sheet's payloads are its fenced code blocks.
  The entry fails, saying why, if they cannot be fetched.
- `cases.txt`: hand-written cases, one after another with `----` between: a tracking picture,
  `srcset` and `picture`, CSS `url()` (plain, quoted, escaped, in properties that are not
  backgrounds), `expression()`, `behavior`, `-moz-binding`, `position: fixed`, `@import`,
  `@font-face`, a sheet's attribute selectors, `<style>` breaking out, `<link>` (sheet, prefetch,
  dns-prefetch), `<meta http-equiv=refresh>`, `<base>`, forms and `formaction`, `javascript:`
  (cased, spaced, with a tab, as entities, with a line break), `data:` and `vbscript:` links, an
  SVG `data:` picture, SVG `image`, `use` and `xlink:href`, the mutation classics (MathML
  `mglyph`/`style`, SVG `style`, `noscript` with a closing tag in an attribute), `iframe` and
  `srcdoc`, `object`, `embed`, `applet`, `video` and `audio`, `input type=image`, `isindex`,
  table and body `background=`, `ping`, event handlers on `details`, `marquee` and focus, `dynsrc`
  and `lowsrc`, `bgsound`, `keygen`, `template`, `textarea`, `title`, `xmp`, `plaintext`,
  comments, names that would clobber the page's, an escaped `;` and a `}` in a style, and `cid:`.
- `letters/`: six letters written by hand for this test (no real mail): a shop's newsletter
  (an XHTML transitional doctype, a 600-wide table, a button made of a table cell, two columns
  that stack under 620 pixels, a hidden preheader, a tracking picture), release notes on a dark
  background with gradients and rounded cards, a receipt with no doctype (`font`, `bgcolor`), a
  digest (headings, a quote, lists, `center`), an invitation (an HTML 4 transitional doctype, a
  cell with a `background` picture, nested tables) and a reply with the quoted letter.
- `proxy.mjs`: the picture proxy for `images: "proxy"`.

What the run checks, for every case of the three sets: no script compiled in a frame, no dialog,
no request, nothing refused by the policy; the cleaner's text read again by the browser's own
parser (in a tab with no policy, so `style=` is read) and the frame's document, both held to the
allow-list; and the battery's tree of the case held to the browser's own (`DOMParser`; a case with
`noscript` is not compared, as `DOMParser` reads with scripts off). Then: pictures through the
proxy and nowhere else; `html.text`; the `off fn`; each letter's report and the frame's height; a
press on a link; a narrower window; and each letter drawn as written (pictures refused by a
policy) and as cleaned, the two pictures compared pixel by pixel. The long account
(each tree compared, each picture's numbers) is `tests/out/html.log`; the pictures are in
`tests/out/html-shots/`.
