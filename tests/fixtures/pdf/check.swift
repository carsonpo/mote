// What macOS's own PDF reader (PDFKit, the one Preview uses) makes of PDF
// files: whether it opens each, its pages and their sizes, the text of
// each page, the outline, and the form's fields with their values. Used to
// check what the pdf battery writes against a reader that is not ours:
//
//     swiftc -O tests/fixtures/pdf/check.swift -o /tmp/pdfcheck
//     /tmp/pdfcheck a.pdf b.pdf …
//
// (With --png folder, each first page is also drawn to a PNG there.)
import Foundation
import PDFKit
import AppKit

var args = Array(CommandLine.arguments.dropFirst())
var pngDir: String? = nil
if let i = args.firstIndex(of: "--png"), i + 1 < args.count {
    pngDir = args[i + 1]
    args.removeSubrange(i...(i + 1))
}
var failed = false
for path in args {
    let name = (path as NSString).lastPathComponent
    guard let doc = PDFDocument(url: URL(fileURLWithPath: path)) else {
        print("\(name): NOT OPENED")
        failed = true
        continue
    }
    print("\(name): \(doc.pageCount) page(s), locked \(doc.isLocked)")
    if let attrs = doc.documentAttributes {
        let keys = [PDFDocumentAttribute.titleAttribute, .authorAttribute, .producerAttribute]
        let said = keys.compactMap { k in attrs[k].map { "\(k.rawValue)=\($0)" } }
        if !said.isEmpty { print("  " + said.joined(separator: ", ")) }
    }
    for i in 0..<doc.pageCount {
        guard let page = doc.page(at: i) else { continue }
        let b = page.bounds(for: .mediaBox)
        let text = (page.string ?? "").replacingOccurrences(of: "\n", with: " | ")
        print("  page \(i): \(Int(b.width))x\(Int(b.height)) rotation \(page.rotation): \(text.prefix(300))")
        for a in page.annotations where a.widgetFieldType != .init(rawValue: "") {
            if let field = a.fieldName {
                print("    field \(field) [\(a.widgetFieldType.rawValue)] = \(a.widgetStringValue ?? "") state \(a.buttonWidgetState.rawValue)")
            } else if a.type == "Link" {
                print("    link \(a.url?.absoluteString ?? a.destination.map { "page \(doc.index(for: $0.page!))" } ?? "?")")
            }
        }
    }
    if let root = doc.outlineRoot {
        var titles: [String] = []
        func walk(_ o: PDFOutline, _ depth: Int) {
            for k in 0..<o.numberOfChildren {
                let c = o.child(at: k)!
                let page = c.destination?.page.map { doc.index(for: $0) } ?? -1
                titles.append(String(repeating: "  ", count: depth) + "\(c.label ?? "") → \(page)")
                walk(c, depth + 1)
            }
        }
        walk(root, 0)
        if !titles.isEmpty { print("  outline: " + titles.joined(separator: "; ")) }
    }
    if let dir = pngDir, let page = doc.page(at: 0) {
        let b = page.bounds(for: .mediaBox)
        let img = page.thumbnail(of: NSSize(width: b.width * 1.5, height: b.height * 1.5), for: .mediaBox)
        if let tiff = img.tiffRepresentation, let rep = NSBitmapImageRep(data: tiff), let png = rep.representation(using: .png, properties: [:]) {
            try? png.write(to: URL(fileURLWithPath: dir).appendingPathComponent(name + ".png"))
        }
    }
}
exit(failed ? 1 : 0)
