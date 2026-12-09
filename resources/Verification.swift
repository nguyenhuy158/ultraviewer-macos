import AppKit
import WebKit

private let verificationHost = "www.ultraviewer.net"
private let verificationPath = "/api/enter_captcha.aspx"
private let callback = "verificationComplete"
private let clientVersion = "6.6.133"
private let separator: Character = ":"
private let answerLimit = 4096

final class Verification: NSObject, WKScriptMessageHandler, WKNavigationDelegate, WKUIDelegate, NSWindowDelegate {
    private let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 640, height: 520),
                                  styleMask: [.titled, .closable, .resizable], backing: .buffered, defer: false)

    func open(_ url: URL) {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        let bridge = """
        Object.defineProperty(window, 'external', {value: {
          FromJS_CaptchaCorrect: (_, answer) => window.webkit.messageHandlers.\(callback).postMessage(answer)
        }, configurable: true});
        """
        config.userContentController.addUserScript(WKUserScript(source: bridge, injectionTime: .atDocumentStart, forMainFrameOnly: true))
        config.userContentController.add(self, name: callback)
        let web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = self
        web.uiDelegate = self
        window.contentView = web
        window.title = "Verify this Mac with UltraViewer"
        window.delegate = self
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        web.load(URLRequest(url: url))
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        let origin = message.frameInfo.securityOrigin
        guard message.frameInfo.isMainFrame, origin.protocol == "https", origin.host == verificationHost,
              [0, 443].contains(origin.port), message.frameInfo.request.url?.path == verificationPath,
              let answer = message.body as? String, !answer.isEmpty, answer.utf8.count <= answerLimit,
              answer.utf8.allSatisfy({ (32...126).contains($0) && $0 != separator.asciiValue }) else { return }
        FileHandle.standardOutput.write(Data(answer.utf8))
        NSApp.terminate(nil)
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        guard let url = action.request.url, url.scheme == "https",
              action.targetFrame?.isMainFrame == false || (url.host == verificationHost && (url.port ?? 443) == 443)
        else { decisionHandler(.cancel); return }
        decisionHandler(.allow)
    }

    func webView(_ webView: WKWebView, runJavaScriptAlertPanelWithMessage message: String,
                 initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping () -> Void) {
        let origin = frame.securityOrigin
        if frame.isMainFrame && origin.protocol == "https" && origin.host == verificationHost && [0, 443].contains(origin.port) {
            let alert = NSAlert()
            alert.messageText = "UltraViewer verification"
            alert.informativeText = message
            alert.runModal()
        }
        completionHandler()
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        window.title = "Verification page could not load. Close and try again."
    }

    func windowWillClose(_ notification: Notification) { NSApp.terminate(nil) }
}

let input = String(decoding: FileHandle.standardInput.readDataToEndOfFile(), as: UTF8.self)
let fields = input.split(separator: separator, omittingEmptySubsequences: false)
guard fields.first == "60" else { exit(EXIT_FAILURE) }
var components = URLComponents()
components.scheme = "https"
components.host = verificationHost
components.path = verificationPath
components.queryItems = [
    URLQueryItem(name: "lang", value: Locale.preferredLanguages.first?.hasPrefix("vi") == true ? "vi" : "en"),
    URLQueryItem(name: "version", value: clientVersion),
    URLQueryItem(name: "esc", value: fields.count > 1 ? String(fields[1]) : ""),
    URLQueryItem(name: "extra", value: fields.count > 2 ? String(fields[2]) : "")
]
let literalPlus = "+"
let encodedPlus = "%2B"
components.percentEncodedQuery = components.percentEncodedQuery?.replacingOccurrences(of: literalPlus, with: encodedPlus)
guard let url = components.url else { exit(EXIT_FAILURE) }
let owner = getppid()
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let verification = Verification()
verification.open(url)
let ownerCheckInterval: TimeInterval = 1
let ownerCheck = Timer.scheduledTimer(withTimeInterval: ownerCheckInterval, repeats: true) { _ in
    if getppid() != owner { NSApp.terminate(nil) }
}
app.run()
