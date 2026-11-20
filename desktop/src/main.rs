//! dine-desktop: the dine web app, bundled, in a native window.

#[cfg(target_os = "macos")]
mod keychain;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod notify;

use dine_desktop::appimage;
use dine_desktop::nav::{Route, route};
use dine_desktop::single::{self, Claim};
use dine_desktop::window_state::{MIN, WindowState};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::webview::{NewWindowResponse, PermissionKind, PermissionResponse};
use tauri::window::Color;
use tauri::{
    AppHandle, Manager, Theme, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

const MAIN: &str = "main";

fn main() {
    let dir = config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let listener = match single::claim(&socket_path(&dir)) {
        Ok(Claim::Forwarded) => return,
        Ok(Claim::First(l)) => Some(l),
        // Still start: a second window is better than no window.
        Err(e) => {
            eprintln!("dine-desktop: running without the single-instance socket: {e}");
            None
        }
    };
    if let Some(path) = std::env::var_os("APPIMAGE") {
        register_appimage(&path.to_string_lossy());
    }

    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = macos::app(builder);
    #[cfg(target_os = "macos")]
    let builder = builder.invoke_handler(tauri::generate_handler![
        open_external,
        focus,
        desktop_config,
        keychain::keychain_get,
        keychain::keychain_set,
        keychain::keychain_remove,
        notify::notify_permission,
        notify::notify
    ]);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        open_external,
        focus,
        desktop_config
    ]);
    builder
        .setup(move |app| {
            main_window(app.handle())?;
            #[cfg(target_os = "macos")]
            notify::init(app.handle());
            if let Some(listener) = listener {
                let app = app.handle().clone();
                std::thread::spawn(move || {
                    while single::receive(&listener).is_ok() {
                        let app = app.clone();
                        let _ = app.clone().run_on_main_thread(move || {
                            if let Some(w) = app.get_webview_window(MAIN) {
                                raise(&w);
                            }
                        });
                    }
                });
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("dine-desktop failed to start")
        .run(|_app, _event| {
            // The Dock icon clicked with the window closed brings it back.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event
                && let Some(w) = _app.get_webview_window(MAIN)
            {
                raise(&w);
            }
        });
}

fn main_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let state_file = config_dir().join("window.json");
    let saved = WindowState::load(std::fs::read(&state_file).ok().as_deref());
    let builder = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("index.html".into()))
        .title("dine")
        .inner_size(saved.width, saved.height)
        .min_inner_size(MIN.0, MIN.1)
        .maximized(saved.maximized)
        .zoom_hotkeys_enabled(false)
        // Only the bundled app shows in this window; web pages go to the browser.
        .on_navigation(|url| match route(url.as_str()) {
            Route::App => true,
            Route::Browser => {
                open_in_browser(url.as_str());
                false
            }
            Route::Drop => false,
        })
        .on_new_window(|url, _| {
            if route(url.as_str()) == Route::Browser {
                open_in_browser(url.as_str());
            }
            NewWindowResponse::Deny
        })
        // The app asks for notifications, after the user turns them on, and
        // the microphone, for voice. Only the bundled app loads here.
        .on_permission_request(|_, kind| match kind {
            PermissionKind::Notifications | PermissionKind::Microphone => PermissionResponse::Allow,
            _ => PermissionResponse::Deny,
        });
    #[cfg(target_os = "macos")]
    let builder = macos::window(builder, &saved, app);
    let window = builder.build()?;
    // The app's canvas colour before its stylesheet loads, so a dark desktop
    // never flashes white.
    let canvas = match window.theme() {
        Ok(Theme::Dark) => Color(0x0e, 0x10, 0x13, 0xff),
        _ => Color(0xf6, 0xf7, 0xf9, 0xff),
    };
    let _ = window.set_background_color(Some(canvas));
    // WebKitGTK ships with getUserMedia off, and wry leaves it so.
    #[cfg(target_os = "linux")]
    let _ = window.with_webview(|w| {
        use webkit2gtk::{SettingsExt, WebViewExt};
        if let Some(s) = w.inner().settings() {
            s.set_enable_media_stream(true);
        }
    });
    window.on_window_event({
        let w = window.clone();
        let resizes = std::sync::Arc::new(AtomicU64::new(0));
        move |e| match e {
            // A Mac app stays open with its window closed (Cmd+W): hidden,
            // it keeps its connections, and the Dock icon brings it back.
            #[cfg(target_os = "macos")]
            WindowEvent::CloseRequested { api, .. } => {
                save_state(&w, &state_file);
                api.prevent_close();
                let _ = w.hide();
            }
            #[cfg(not(target_os = "macos"))]
            WindowEvent::CloseRequested { .. } => save_state(&w, &state_file),
            // Saved once a resize (or, on a Mac, a move) settles too, so a
            // crash, Cmd+Q or logout keeps it.
            e if settles(e) => {
                let n = resizes.fetch_add(1, Ordering::SeqCst) + 1;
                let (w, file, resizes) = (w.clone(), state_file.clone(), resizes.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    if resizes.load(Ordering::SeqCst) == n {
                        save_state(&w, &file);
                    }
                });
            }
            _ => {}
        }
    });
    Ok(window)
}

/// Window changes that are saved once they settle. Only the Mac app keeps
/// the window's place, so only there does a move count.
fn settles(e: &WindowEvent) -> bool {
    matches!(e, WindowEvent::Resized(_))
        || cfg!(target_os = "macos") && matches!(e, WindowEvent::Moved(_))
}

fn save_state(w: &WebviewWindow, file: &std::path::Path) {
    let maximized = w.is_maximized().unwrap_or(false);
    let mut state = WindowState::load(std::fs::read(file).ok().as_deref());
    state.maximized = maximized;
    // A maximized window keeps the size it had before, for when it is restored.
    if !maximized && let (Ok(size), Ok(scale)) = (w.inner_size(), w.scale_factor()) {
        let size = size.to_logical::<f64>(scale);
        state.width = size.width;
        state.height = size.height;
    }
    #[cfg(target_os = "macos")]
    if !maximized && let (Ok(at), Ok(scale)) = (w.outer_position(), w.scale_factor()) {
        let at = at.to_logical::<f64>(scale);
        (state.x, state.y) = (Some(at.x), Some(at.y));
    }
    let _ = std::fs::write(file, state.to_json());
}

fn raise(w: &WebviewWindow) {
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
}

/// Opens a web page or preview in the user's browser.
#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    if route(&url) != Route::Browser {
        return Err("only web links open in the browser".into());
    }
    open_in_browser(&url);
    Ok(())
}

/// Brings the window to the front, for a clicked notification.
#[tauri::command]
fn focus(window: WebviewWindow) {
    raise(&window);
}

/// The desktop's own `config.json` (the same shape as the web app's), from
/// `~/.config/dine-desktop/config.json`, or null.
#[cfg(not(target_os = "macos"))]
#[tauri::command]
fn desktop_config() -> Option<serde_json::Value> {
    let bytes = std::fs::read(config_dir().join("config.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// On a Mac, `config.json` in Application Support when there is one, else
/// what `dine web-config` says when this Mac runs dine. Async, so waiting
/// for dine never holds up the window.
#[cfg(target_os = "macos")]
#[tauri::command]
async fn desktop_config() -> Option<serde_json::Value> {
    let file = std::fs::read(config_dir().join("config.json")).ok();
    match file.and_then(|b| serde_json::from_slice(&b).ok()) {
        Some(config) => Some(config),
        None => macos::fleet_from_dine(),
    }
}

/// Variables the AppImage's launcher sets for its bundled libraries. The
/// browser must not inherit them, or it loads the wrong GTK.
const APPIMAGE_ENV: &[&str] = &[
    "LD_LIBRARY_PATH",
    "GDK_PIXBUF_MODULE_FILE",
    "GIO_MODULE_DIR",
    "GIO_EXTRA_MODULES",
    "GTK_PATH",
    "GTK_DATA_PREFIX",
    "GTK_EXE_PREFIX",
    "GSETTINGS_SCHEMA_DIR",
    "WEBKIT_EXEC_PATH",
];

fn open_in_browser(url: &str) {
    #[cfg(target_os = "macos")]
    run_host("/usr/bin/open", &[url]);
    #[cfg(not(target_os = "macos"))]
    run_host("xdg-open", &[url]);
}

/// Adds this AppImage to the application menu, wherever the file now is.
fn register_appimage(path: &str) {
    let Some(data) = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    else {
        return;
    };
    let entry = data.join("applications/dine-desktop.desktop");
    let text = appimage::desktop_entry(path);
    if std::fs::read_to_string(&entry).ok().as_deref() == Some(text.as_str()) {
        return;
    }
    let icon = data.join("icons/hicolor/512x512/apps/dine-desktop.png");
    let _ = (|| {
        std::fs::create_dir_all(entry.parent()?).ok()?;
        std::fs::create_dir_all(icon.parent()?).ok()?;
        std::fs::write(&icon, include_bytes!("../../web/public/brand/icon-512.png")).ok()?;
        std::fs::write(&entry, &text).ok()
    })();
}

/// Runs a desktop tool (xdg-open, or open on a Mac) with the user's own environment.
fn run_host(program: &str, args: &[&str]) {
    let mut cmd = std::process::Command::new(program);
    cmd.args(args);
    if std::env::var_os("APPIMAGE").is_some() {
        for v in APPIMAGE_ENV {
            cmd.env_remove(v);
        }
        if let Some(orig) = std::env::var_os("DINE_ORIG_XDG_DATA_DIRS") {
            cmd.env("XDG_DATA_DIRS", orig);
        }
    }
    match cmd.spawn() {
        // Reap it so no zombie is left behind.
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(e) => eprintln!("dine-desktop: cannot run {program}: {e}"),
    }
}

/// `~/Library/Application Support/dine-desktop` on a Mac.
#[cfg(target_os = "macos")]
fn config_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library/Application Support"))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("dine-desktop")
}

#[cfg(not(target_os = "macos"))]
fn config_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("dine-desktop")
}

fn socket_path(config: &std::path::Path) -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(run) => PathBuf::from(run).join("dine-desktop.sock"),
        None => config.join("instance.sock"),
    }
}
