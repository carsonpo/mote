// Makes the PDF files tests/pdf reads that the pdf battery itself does not
// write, byte by byte: node tests/fixtures/pdf/make.mjs
//
//   form.pdf       a form: a text field (Name), a check box (Agree), two radio
//                  buttons (Size: S and M), a combo box (Colour: Red, Green,
//                  and Blue whose export value is b), on one page of 400 by 400
//   encrypted.pdf  a file that says it is encrypted (an /Encrypt in its trailer)
//   damaged.pdf    a one-page file whose cross-reference offsets are all wrong
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));

// A file from its objects' bodies (numbered from 1), with a table of where each is.
function file(objects, trailer, offsetsWrong = false) {
  let out = "%PDF-1.7\n%\xe2\xe3\xcf\xd3\n";
  const at = [];
  objects.forEach((body, i) => {
    at.push(out.length);
    out += `${i + 1} 0 obj\n${body}\nendobj\n`;
  });
  const xref = out.length;
  out += `xref\n0 ${objects.length + 1}\n0000000000 65535 f\r\n`;
  for (const o of at) out += `${String(offsetsWrong ? o + 7 : o).padStart(10, "0")} 00000 n\r\n`;
  out += `trailer\n<< /Size ${objects.length + 1} ${trailer} >>\nstartxref\n${offsetsWrong ? 3 : xref}\n%%EOF\n`;
  return Buffer.from(out, "latin1");
}

const stream = (dict, data) => `<< ${dict} /Length ${Buffer.byteLength(data, "latin1")} >>\nstream\n${data}\nendstream`;
const box = "0 g 4 4 12 12 re f";

writeFileSync(
  join(here, "form.pdf"),
  file(
    [
      "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R 6 0 R 9 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 10 0 R >> >> >> >>",
      "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
      "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Annots [4 0 R 5 0 R 7 0 R 8 0 R 9 0 R] /Contents 13 0 R /Resources << /Font << /F1 10 0 R >> >> >>",
      "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Name) /Rect [50 300 250 324] /P 3 0 R /DA (/Helv 12 Tf 0 0 1 rg) /MK << /BC [0] >> >>",
      "<< /Type /Annot /Subtype /Widget /FT /Btn /T (Agree) /Rect [50 250 70 270] /P 3 0 R /V /Off /AS /Off /AP << /N << /Yes 11 0 R /Off 12 0 R >> >> >>",
      "<< /FT /Btn /Ff 49152 /T (Size) /V /Off /Kids [7 0 R 8 0 R] >>",
      "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [50 200 70 220] /P 3 0 R /AS /Off /AP << /N << /S 11 0 R /Off 12 0 R >> >> >>",
      "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [80 200 100 220] /P 3 0 R /AS /Off /AP << /N << /M 11 0 R /Off 12 0 R >> >> >>",
      "<< /Type /Annot /Subtype /Widget /FT /Ch /Ff 131072 /T (Colour) /Opt [(Red) (Green) [(b) (Blue)]] /Rect [50 150 200 170] /P 3 0 R /DA (/Helv 10 Tf 0 g) >>",
      "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
      stream("/Type /XObject /Subtype /Form /BBox [0 0 20 20]", box),
      stream("/Type /XObject /Subtype /Form /BBox [0 0 20 20]", ""),
      stream("", "BT /F1 12 Tf 50 340 Td (A form) Tj ET"),
    ],
    "/Root 1 0 R",
  ),
);

writeFileSync(
  join(here, "encrypted.pdf"),
  file(
    [
      "<< /Type /Catalog /Pages 2 0 R >>",
      "<< /Type /Pages /Kids [] /Count 0 >>",
      "<< /Filter /Standard /V 2 /R 3 /Length 128 /O (0123456789abcdef0123456789abcdef) /U (0123456789abcdef0123456789abcdef) /P -4 >>",
    ],
    "/Root 1 0 R /Encrypt 3 0 R /ID [<00112233445566778899aabbccddeeff> <00112233445566778899aabbccddeeff>]",
  ),
);

writeFileSync(
  join(here, "damaged.pdf"),
  file(
    [
      "<< /Type /Catalog /Pages 2 0 R >>",
      "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
      "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>",
      "<< /Length 999 >>\nstream\nBT /F1 12 Tf 10 50 Td (Found again) Tj ET\nendstream",
    ],
    "/Root 1 0 R",
    true,
  ),
);
