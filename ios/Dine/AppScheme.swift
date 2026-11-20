import UniformTypeIdentifiers
import WebKit

/// Serves the bundled web app (copied into the app as `web/` by
/// bundle-web.sh) at dine-app://app/. A path without a file extension is a
/// route of the app and gets index.html.
final class AppScheme: NSObject, WKURLSchemeHandler {
    private let root: URL

    init(root: URL) {
        self.root = root.standardizedFileURL
    }

    func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
        guard let url = task.request.url, let file = file(for: url), let data = try? Data(contentsOf: file) else {
            task.didFailWithError(URLError(.fileDoesNotExist))
            return
        }
        let headers = ["Content-Type": mime(file), "Content-Length": String(data.count), "Cache-Control": "no-store"]
        guard let response = HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: headers) else {
            task.didFailWithError(URLError(.badServerResponse))
            return
        }
        task.didReceive(response)
        task.didReceive(data)
        task.didFinish()
    }

    func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {}

    /// The bundled file for a URL, or nil when the path leaves the bundle.
    private func file(for url: URL) -> URL? {
        guard url.host == appHost else { return nil }
        let last = url.path.split(separator: "/").last.map(String.init) ?? ""
        let path = last.contains(".") ? String(url.path.dropFirst()) : "index.html"
        let file = root.appendingPathComponent(path).standardizedFileURL
        return file.path.hasPrefix(root.path + "/") ? file : nil
    }

    private func mime(_ file: URL) -> String {
        let ext = file.pathExtension.lowercased()
        if ext == "wasm" { return "application/wasm" }
        let type = UTType(filenameExtension: ext)
        let mime = type?.preferredMIMEType ?? "application/octet-stream"
        let text = type.map { $0.conforms(to: .text) || $0.conforms(to: .json) || $0.conforms(to: .javaScript) } ?? false
        return text ? "\(mime); charset=utf-8" : mime
    }
}
