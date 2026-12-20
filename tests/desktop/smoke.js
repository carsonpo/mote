// Test-only helper for reporting automated macOS WKWebView smoke results back to `mote-desktop --smoke`.
export function reportSmoke(payload) {
  if (typeof window !== "undefined" && window.webkit?.messageHandlers?.moteShell) {
    window.webkit.messageHandlers.moteShell.postMessage(
      JSON.stringify({ id: 0, cmd: "smokeDone", payload })
    );
  }
}
