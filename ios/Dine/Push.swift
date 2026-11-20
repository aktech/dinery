import UIKit
import UserNotifications

/// APNs registration. dined cannot send to APNs yet (docs/ios.md), so the
/// device token goes no further than the web app for now. Registering needs
/// the Push Notifications capability, which a free Apple account lacks: then
/// `failed` reports why.
final class Push: NSObject, UNUserNotificationCenterDelegate {
    private var waiting: [(Result<String, Error>) -> Void] = []
    /// Called with the app path a tapped notification is about.
    var onOpen: ((String) -> Void)?

    func enable(_ done: @escaping (Result<String, Error>) -> Void) {
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { granted, error in
            DispatchQueue.main.async {
                if let error { return done(.failure(error)) }
                guard granted else { return done(.failure(PushError.denied)) }
                self.waiting.append(done)
                UIApplication.shared.registerForRemoteNotifications()
            }
        }
    }

    func registered(token: Data) {
        finish(.success(token.map { String(format: "%02x", $0) }.joined()))
    }

    func failed(_ error: Error) {
        finish(.failure(error))
    }

    private func finish(_ result: Result<String, Error>) {
        let done = waiting
        waiting = []
        done.forEach { $0(result) }
    }

    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification, withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void) {
        completionHandler([.banner, .sound])
    }

    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse, withCompletionHandler completionHandler: @escaping () -> Void) {
        if let path = response.notification.request.content.userInfo["path"] as? String {
            onOpen?(path)
        }
        completionHandler()
    }
}

enum PushError: LocalizedError {
    case denied
    var errorDescription: String? { "Notifications are off for dine in the iPhone's Settings." }
}
