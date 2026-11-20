//! Notifications through the Mac's Notification Center. WKWebView has no web
//! notifications, so macos/shell.js gives the page a `Notification` that
//! calls these commands; the page uses it as on Linux (web/src/dine.ts).
//! A click raises the window and runs the notification's onclick.

// Objective-C needs unsafe for the delegate class only (define_class!).
#![allow(unsafe_code)]

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSObject, NSObjectProtocol, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use tauri::{AppHandle, Manager};

define_class!(
    // SAFETY: NSObject has no subclassing requirements; Delegate has no Drop.
    #[unsafe(super(NSObject))]
    #[name = "DineNotificationDelegate"]
    #[ivars = AppHandle]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        // Shown while dine is in front too, as on Linux.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            handler: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            handler.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            handler: &DynBlock<dyn Fn()>,
        ) {
            let tag = response.notification().request().identifier().to_string();
            clicked(self.ivars(), &tag);
            handler.call(());
        }
    }
);

impl Delegate {
    fn new(app: AppHandle) -> Retained<Self> {
        let this = Self::alloc().set_ivars(app);
        // SAFETY: NSObject's init on a freshly allocated object.
        unsafe { msg_send![super(this), init] }
    }
}

/// The Notification Center only serves an app bundle; a bare binary (cargo
/// run) has none and would be ended by it.
fn center() -> Option<Retained<UNUserNotificationCenter>> {
    NSBundle::mainBundle().bundleIdentifier()?;
    Some(UNUserNotificationCenter::currentNotificationCenter())
}

/// Called once at start: clicks and notifications while in front reach the app.
pub fn init(app: &AppHandle) {
    let Some(center) = center() else { return };
    let delegate = Delegate::new(app.clone());
    center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    // The center holds its delegate weakly; this one lives as long as the app.
    std::mem::forget(delegate);
}

fn clicked(app: &AppHandle, tag: &str) {
    let Some(w) = app.get_webview_window(crate::MAIN) else {
        return;
    };
    crate::raise(&w);
    let tag = serde_json::to_string(tag).expect("a string serializes");
    let _ = w.eval(format!("window.__dineNotificationClick?.({tag})"));
}

/// Asks the Mac whether dine may notify (it asks the user the first time):
/// "granted" or "denied", as the web's Notification.requestPermission().
#[tauri::command]
pub async fn notify_permission() -> &'static str {
    let Some(answer) = ask_permission() else {
        return "denied";
    };
    let granted = tauri::async_runtime::spawn_blocking(move || answer.recv().unwrap_or(false))
        .await
        .unwrap_or(false);
    if granted { "granted" } else { "denied" }
}

/// Starts the request; the answer arrives on the receiver, from whatever
/// thread the Notification Center calls back on.
fn ask_permission() -> Option<std::sync::mpsc::Receiver<bool>> {
    let center = center()?;
    let (tx, rx) = std::sync::mpsc::channel();
    let done = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
        let _ = tx.send(granted.as_bool());
    });
    center.requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
        &done,
    );
    Some(rx)
}

/// Shows a notification. One with the same tag replaces it, as on the web.
#[tauri::command]
pub fn notify(title: String, body: String, tag: String) {
    let Some(center) = center() else { return };
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&title));
    content.setBody(&NSString::from_str(&body));
    content.setSound(Some(&UNNotificationSound::defaultSound()));
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(&tag),
        &content,
        None,
    );
    center.addNotificationRequest_withCompletionHandler(&request, None);
}
