import UIKit
import WebKit

/// One WKWebView on the bundled app. The native side answers a few messages
/// (web/src/shell.ts, `ios`) and sends every web page to Safari.
final class WebViewController: UIViewController, WKNavigationDelegate, WKUIDelegate, WKScriptMessageHandlerWithReply {
    private let push: Push
    private var web: WKWebView!
    /// Tabs the app opened (`window.open` during a tap, its address set
    /// later): kept until they navigate, which goes to Safari.
    private var tabs: [WKWebView] = []

    init(push: Push) {
        self.push = push
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    override func loadView() {
        let config = WKWebViewConfiguration()
        let root = Bundle.main.resourceURL!.appendingPathComponent("web")
        config.setURLSchemeHandler(AppScheme(root: root), forURLScheme: appScheme)
        config.allowsInlineMediaPlayback = true
        config.mediaTypesRequiringUserActionForPlayback = []
        config.userContentController.addScriptMessageHandler(self, contentWorld: .page, name: "dine")
        web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = self
        web.uiDelegate = self
        // The app pads itself with env(safe-area-inset-*) (viewport-fit=cover).
        web.scrollView.contentInsetAdjustmentBehavior = .never
        web.allowsBackForwardNavigationGestures = false
        web.hideInputAccessoryView()
        // The app's canvas (Assets.xcassets, from web/src/styles.css) until
        // the page paints, as on the launch screen: no white flash.
        web.isOpaque = false
        web.backgroundColor = UIColor(named: "LaunchBackground")
        web.scrollView.backgroundColor = web.backgroundColor
        #if DEBUG
        web.isInspectable = true
        #endif
        view = web
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        push.onOpen = { [weak self] path in self?.open(path: path) }
        web.load(URLRequest(url: startURL()))
    }

    /// The app, or in the Simulator with `-demo <query>` the app on its built-in demo data, for recordings and
    /// screenshots of the real app on a real iOS screen. The value is the rest of the query after `?demo=`, as is:
    /// `-demo agents` shows the demo, `-demo "agents&tour=agent"` also plays a tour (web/src/demo-tour.ts:
    /// fleet, agent or start; `&loop=1` over and over).
    private func startURL() -> URL {
        #if targetEnvironment(simulator)
        let args = ProcessInfo.processInfo.arguments
        if let i = args.firstIndex(of: "-demo"), i + 1 < args.count,
           let url = URL(string: "?demo=\(args[i + 1])", relativeTo: appURL) {
            return url.absoluteURL
        }
        #endif
        return appURL
    }

    /// Opens a `dinery://pair` link (`pairPage`); false when it is not one.
    func openPair(_ link: URL) -> Bool {
        guard let page = pairPage(link) else { return false }
        web.load(URLRequest(url: page))
        return true
    }

    private func open(path: String) {
        guard path.hasPrefix("/"), let url = URL(string: path, relativeTo: appURL), route(url) == .app else { return }
        web.load(URLRequest(url: url))
    }

    // MARK: messages from the web app

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage, replyHandler: @escaping (Any?, String?) -> Void) {
        // Only the bundled app's own page may ask, never a frame inside it.
        guard message.frameInfo.isMainFrame, message.frameInfo.securityOrigin.protocol == appScheme,
              let body = message.body as? [String: Any], let op = body["op"] as? String
        else { return replyHandler(nil, "not allowed") }
        switch op {
        case "key.get":
            replyHandler(Keychain.get(), nil)
        case "key.set":
            guard let secret = body["secret"] as? String, !secret.isEmpty else { return replyHandler(nil, "no key") }
            reply(replyHandler) { try Keychain.set(secret) }
        case "key.remove":
            reply(replyHandler) { try Keychain.remove() }
        case "push.enable":
            push.enable { result in
                switch result {
                case let .success(token): replyHandler(token, nil)
                case let .failure(error): replyHandler(nil, error.localizedDescription)
                }
            }
        default:
            replyHandler(nil, "unknown request \(op)")
        }
    }

    private func reply(_ handler: (Any?, String?) -> Void, _ work: () throws -> Void) {
        do {
            try work()
            handler(nil, nil)
        } catch {
            handler(nil, error.localizedDescription)
        }
    }

    // MARK: navigation

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        guard let url = action.request.url else { return decisionHandler(.cancel) }
        if webView !== web {
            // A tab the app opened: about:blank stays, a page goes to Safari.
            if url.absoluteString == "about:blank" { return decisionHandler(.allow) }
            if route(url) == .browser { UIApplication.shared.open(url) }
            close(tab: webView)
            return decisionHandler(.cancel)
        }
        // Frames inside the app stay inside it (its CSP decides what loads).
        if let frame = action.targetFrame, !frame.isMainFrame { return decisionHandler(.allow) }
        switch route(url) {
        case .app:
            decisionHandler(.allow)
        case .browser:
            UIApplication.shared.open(url)
            decisionHandler(.cancel)
        case .drop:
            decisionHandler(.cancel)
        }
    }

    func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? {
        if let url = action.request.url, route(url) == .browser {
            UIApplication.shared.open(url)
            return nil
        }
        // window.open("about:blank") now, the address later: an off-screen tab
        // that hands its first real page to Safari.
        let tab = WKWebView(frame: .zero, configuration: configuration)
        tab.navigationDelegate = self
        tab.uiDelegate = self
        tabs.append(tab)
        return tab
    }

    func webViewDidClose(_ webView: WKWebView) {
        close(tab: webView)
    }

    private func close(tab: WKWebView) {
        tabs.removeAll { $0 === tab }
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        if webView === web { web.load(URLRequest(url: appURL)) }
    }

    // MARK: microphone, for voice (docs/voice.md)

    func webView(_ webView: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin, initiatedByFrame frame: WKFrameInfo, type: WKMediaCaptureType, decisionHandler: @escaping (WKPermissionDecision) -> Void) {
        let ours = webView === web && frame.isMainFrame && origin.protocol == appScheme
        decisionHandler(ours && type == .microphone ? .grant : .deny)
    }
}

extension WKWebView {
    /// Drops the up/down/Done bar iOS puts above the keyboard for a focused
    /// web field: on the terminal it costs a row or two of text. WebKit
    /// offers no switch, so the web view's content view (a private
    /// WKContentView) gets a runtime subclass whose `inputAccessoryView` is nil.
    func hideInputAccessoryView() {
        guard let content = scrollView.subviews.first(where: { NSStringFromClass(type(of: $0)).hasPrefix("WKContent") }),
              let base = object_getClass(content)
        else { return }
        let suffix = "_NoAccessoryBar"
        let baseName = NSStringFromClass(base)
        if baseName.hasSuffix(suffix) { return }
        let name = baseName + suffix
        var subclass: AnyClass? = NSClassFromString(name)
        if subclass == nil, let made = objc_allocateClassPair(base, name, 0) {
            let getter: @convention(block) (AnyObject) -> AnyObject? = { _ in nil }
            class_addMethod(made, #selector(getter: UIResponder.inputAccessoryView), imp_implementationWithBlock(getter), "@@:")
            objc_registerClassPair(made)
            subclass = made
        }
        if let subclass { object_setClass(content, subclass) }
    }
}
