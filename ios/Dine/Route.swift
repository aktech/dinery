import Foundation

/// The bundled app is served from this scheme and host (AppScheme).
let appScheme = "dine-app"
let appHost = "app"
let appURL = URL(string: "\(appScheme)://\(appHost)/")!

/// Where a link goes: the window only ever shows the bundled app. Previews and
/// other web pages open in Safari, so a page from a sandbox never shares the
/// app's origin (and its device key).
enum Route: Equatable {
    case app
    case browser
    case drop
}

func route(_ url: URL) -> Route {
    switch url.scheme?.lowercased() {
    case appScheme:
        return url.host == appHost ? .app : .drop
    case "http", "https":
        return (url.host ?? "").isEmpty ? .drop : .browser
    default:
        return .drop
    }
}

/// The app page a `dinery://pair#t=<code>&m=<machine>` link opens: the QR
/// code "Add a device" shows (docs/pairing.md). Only that host, no path or
/// query, and a fragment of lowercase letters, digits, `=` and `&`; the
/// page checks the code and that its machine is one config.json names.
func pairPage(_ link: URL) -> URL? {
    guard link.scheme?.lowercased() == "dinery", link.host == "pair",
          link.path.isEmpty || link.path == "/", link.query == nil,
          let fragment = link.fragment, !fragment.isEmpty, fragment.count <= 200,
          fragment.unicodeScalars.allSatisfy({ ("a"..."z").contains($0) || ("0"..."9").contains($0) || $0 == "=" || $0 == "&" })
    else { return nil }
    return URL(string: "\(appScheme)://\(appHost)/pair#\(fragment)")
}
