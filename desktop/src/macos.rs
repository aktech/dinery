//! The Mac app's window: no title bar, the traffic lights on the page.

use dine_desktop::window_state::{Screen, WindowState};
use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{
    AppHandle, LogicalPosition, Manager, Runtime, TitleBarStyle, WebviewWindowBuilder, Wry,
};

/// Where the traffic lights sit: 20px in, level with the page header's 60px
/// row. web/src/mac-app.css leaves room for them there.
const TRAFFIC_LIGHTS: LogicalPosition<f64> = LogicalPosition::new(20.0, 23.0);

/// Also opens the window where it was closed, when a screen still shows it.
pub fn window<'a, R: Runtime, M: Manager<R>>(
    b: WebviewWindowBuilder<'a, R, M>,
    saved: &WindowState,
    app: &AppHandle,
) -> WebviewWindowBuilder<'a, R, M> {
    let screens: Vec<Screen> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let area = m.work_area();
            let (at, size) = (
                area.position.to_logical::<f64>(m.scale_factor()),
                area.size.to_logical::<f64>(m.scale_factor()),
            );
            Screen {
                x: at.x,
                y: at.y,
                width: size.width,
                height: size.height,
            }
        })
        .collect();
    let b = match saved.place(&screens) {
        Some((x, y)) => b.position(x, y),
        None => b.center(),
    };
    b.title_bar_style(TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(TRAFFIC_LIGHTS)
        .initialization_script(include_str!("../macos/shell.js"))
}

/// The app's own menu commands; each reaches the page as a `dine:command`
/// event (web/src/main.tsx), except Help.
const NEW_AGENT: &str = "new-agent";
const COMMAND_BAR: &str = "command-bar";
const SETTINGS: &str = "settings";
const HELP: &str = "help";
const DOCS: &str = "https://github.com/aktech/dinery/tree/main/docs";

/// The Mac menu bar: the standard dine, File, Edit, View, Window and Help
/// menus. Edit is what makes copy and paste reach the page and the terminal.
pub fn app(b: tauri::Builder<Wry>) -> tauri::Builder<Wry> {
    b.menu(menu).on_menu_event(|app, e| {
        let id = e.id().as_ref();
        if id == HELP {
            crate::open_in_browser(DOCS);
            return;
        }
        if ![NEW_AGENT, COMMAND_BAR, SETTINGS].contains(&id) {
            return;
        }
        if let Some(w) = app.get_webview_window(crate::MAIN) {
            crate::raise(&w);
            let detail = serde_json::to_string(id).expect("a string serializes");
            let _ = w.eval(format!(
                "window.dispatchEvent(new CustomEvent('dine:command', {{ detail: {detail} }}))"
            ));
        }
    })
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let sep = || PredefinedMenuItem::separator(app);
    let about = AboutMetadata {
        name: Some("dine".into()),
        version: Some(env!("CARGO_PKG_VERSION").into()),
        license: Some("Apache-2.0".into()),
        website: Some("https://github.com/aktech/dinery".into()),
        ..Default::default()
    };
    let dine = Submenu::with_items(
        app,
        "dine",
        true,
        &[
            &PredefinedMenuItem::about(app, Some("About dine"), Some(about))?,
            &sep()?,
            &MenuItem::with_id(app, SETTINGS, "Settings…", true, Some("CmdOrCtrl+,"))?,
            &sep()?,
            &PredefinedMenuItem::services(app, None)?,
            &sep()?,
            &PredefinedMenuItem::hide(app, Some("Hide dine"))?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &sep()?,
            &PredefinedMenuItem::quit(app, Some("Quit dine"))?,
        ],
    )?;
    let file = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &MenuItem::with_id(app, NEW_AGENT, "New Agent", true, Some("CmdOrCtrl+N"))?,
            &sep()?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &sep()?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let view = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &MenuItem::with_id(app, COMMAND_BAR, "Command Bar", true, Some("CmdOrCtrl+K"))?,
            &sep()?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, Some("Zoom"))?,
            &sep()?,
            &PredefinedMenuItem::bring_all_to_front(app, None)?,
        ],
    )?;
    window.set_as_windows_menu_for_nsapp()?;
    let help = Submenu::with_items(
        app,
        "Help",
        true,
        &[&MenuItem::with_id(
            app,
            HELP,
            "dine Help",
            true,
            None::<&str>,
        )?],
    )?;
    help.set_as_help_menu_for_nsapp()?;
    Menu::with_items(app, &[&dine, &file, &edit, &view, &window, &help])
}

/// The fleet from `dine web-config`, when this Mac runs dine itself, so a
/// Mac that already runs dined needs no config.json. Null when no `dine` is
/// found, dined does not answer within 10 seconds, or it names no machine.
pub fn fleet_from_dine() -> Option<serde_json::Value> {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let path = std::env::var_os("PATH");
    let dine = dine_desktop::fleet::dine_candidates(home.as_deref(), path.as_deref())
        .into_iter()
        .find(|p| p.is_file())?;
    let mut child = Command::new(&dine)
        .arg("web-config")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < Duration::from_secs(10) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut out = Vec::new();
    std::io::Read::read_to_end(&mut child.stdout.take()?, &mut out).ok()?;
    dine_desktop::fleet::web_config(&out)
}
