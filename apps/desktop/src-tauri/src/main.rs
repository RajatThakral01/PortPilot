//! PortPilot desktop app.
//!
//! - A small always-on-top **ports widget** (toggle: tray click or Ctrl+Alt+L).
//! - The **full PortPilot window** (tray menu, or "Open PortPilot" in the widget).
//! - Both windows show the UI served by the local PortPilot service on 127.0.0.1.
//!   The service is this same executable run as `lpm-desktop serve` in the
//!   background, shared with the `lpm` terminal tool; it keeps running when
//!   the app quits unless "Stop PortPilot service and quit" is chosen.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Mutex;

use lpm_server::config::Config;
use lpm_server::daemon::Daemon;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, PhysicalPosition, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as _};
use tauri_plugin_global_shortcut::{GlobalShortcutExt as _, ShortcutState};
use tauri_plugin_dialog::DialogExt as _;
use tauri_plugin_opener::OpenerExt as _;

const WIDGET: &str = "widget";
const MAIN: &str = "main";
/// Passed by "Start at login": start in the tray without showing the widget.
const AUTOSTART_ARG: &str = "--autostart";
#[cfg(target_os = "macos")]
const HOTKEY: &str = "super+alt+l";
#[cfg(not(target_os = "macos"))]
const HOTKEY: &str = "ctrl+alt+l";

/// Shared app state.
struct State {
    /// `http://127.0.0.1:<port>` once the PortPilot service answers.
    base: Mutex<Option<String>>,
    /// Last startup error, shown again when the widget reloads.
    error: Mutex<Option<String>>,
}

fn main() -> std::process::ExitCode {
    // The background PortPilot service is this executable run as `serve`.
    if std::env::args().nth(1).as_deref() == Some("serve") {
        return match Config::from_env() {
            Ok(config) => lpm_server::serve_blocking(config),
            Err(e) => {
                eprintln!("lpm: {e}");
                std::process::ExitCode::from(2)
            }
        };
    }
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("PortPilot desktop failed: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> tauri::Result<()> {
    let start_hidden = std::env::args().any(|a| a == AUTOSTART_ARG);
    tauri::Builder::default()
        // A second launch just shows the widget of the running app.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_widget(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![AUTOSTART_ARG])))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        toggle_widget(app);
                    }
                })
                .build(),
        )
        .manage(State { base: Mutex::new(None), error: Mutex::new(None) })
        .invoke_handler(tauri::generate_handler![open_main, open_url, restart_daemon, pick_folder])
        .setup(move |app| {
            let handle = app.handle().clone();
            create_widget(&handle, !start_hidden)?;
            build_tray(&handle)?;
            if let Err(e) = handle.global_shortcut().register(HOTKEY) {
                // Another app owns the shortcut; the tray still works.
                eprintln!("PortPilot: couldn't register {HOTKEY}: {e}");
            }
            connect(handle, false);
            Ok(())
        })
        .run(tauri::generate_context!())
}

// ---------------------------------------------------------------- windows ---

/// The widget's fixed size (logical px). It never resizes, maximizes or goes full screen.
const WIDGET_SIZE: (f64, f64) = (400.0, 520.0);

fn create_widget(app: &AppHandle, visible: bool) -> tauri::Result<()> {
    let (w, h) = WIDGET_SIZE;
    let window = WebviewWindowBuilder::new(app, WIDGET, WebviewUrl::App("index.html".into()))
        .title("PortPilot")
        .inner_size(w, h)
        .min_inner_size(w, h)
        .max_inner_size(w, h)
        .resizable(false)
        .maximizable(false)
        .fullscreen(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .on_navigation(navigation_guard(app))
        .build()?;
    place_bottom_right(&window);
    hide_on_close(&window);
    keep_widget_size(&window);
    if visible {
        window.show()?;
        window.set_focus()?;
    }
    Ok(())
}

/// Bottom-right corner of the work area of the screen the widget is on.
fn place_bottom_right(window: &WebviewWindow) {
    let (Ok(Some(monitor)), Ok(size)) = (window.current_monitor(), window.outer_size()) else {
        return;
    };
    let area = monitor.work_area();
    let margin = (16.0 * monitor.scale_factor()) as i32;
    let x = area.position.x + area.size.width as i32 - size.width as i32 - margin;
    let y = area.position.y + area.size.height as i32 - size.height as i32 - margin;
    let _ = window.set_position(PhysicalPosition::new(x.max(area.position.x), y.max(area.position.y)));
}

/// Undoes any maximize / full screen that slips past the window flags
/// (title-bar double-click, Win+Up, snap layouts, macOS green button).
fn keep_widget_size(window: &WebviewWindow) {
    let w = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::Resized(_) = event {
            // Minimizing reports a 0×0 size on Windows: leave that alone.
            if w.is_minimized().unwrap_or(false) {
                return;
            }
            if w.is_fullscreen().unwrap_or(false) {
                let _ = w.set_fullscreen(false);
            }
            if w.is_maximized().unwrap_or(false) {
                let _ = w.unmaximize();
            }
            let (width, height) = WIDGET_SIZE;
            let want = tauri::LogicalSize::new(width, height);
            let scale = w.scale_factor().unwrap_or(1.0);
            if let Ok(now) = w.inner_size() {
                let now = now.to_logical::<f64>(scale);
                if (now.width - width).abs() > 1.0 || (now.height - height).abs() > 1.0 {
                    let _ = w.set_size(want);
                }
            }
        }
    });
}

/// Closing a window hides it; the app keeps running in the tray.
fn hide_on_close(window: &WebviewWindow) {
    let w = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = w.hide();
        }
    });
}

fn show_widget(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(WIDGET) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn toggle_widget(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(WIDGET) {
        if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) {
            let _ = w.hide();
        } else {
            show_widget(app);
        }
    }
}

/// Shows the full PortPilot window, creating it on first use.
fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let base = app.state::<State>().base.lock().ok().and_then(|b| b.clone());
    let url = match base.as_deref().map(Url::parse) {
        Some(Ok(u)) => WebviewUrl::External(u),
        // Not connected yet: the loading page; `connect` navigates it later.
        _ => WebviewUrl::App("index.html".into()),
    };
    match WebviewWindowBuilder::new(app, MAIN, url)
        .title("PortPilot")
        .inner_size(1280.0, 820.0)
        .min_inner_size(720.0, 480.0)
        .center()
        .on_navigation(navigation_guard(app))
        .build()
    {
        Ok(w) => {
            hide_on_close(&w);
            let _ = w.set_focus();
        }
        Err(e) => eprintln!("PortPilot: opening the main window failed: {e}"),
    }
}

// ---------------------------------------------------------------- service ---

/// Starts (or finds) the PortPilot service in the background, then points the
/// windows at it. `restart` stops a running service first (e.g. an older
/// `lpm` without the bundled UI).
fn connect(app: AppHandle, restart: bool) {
    std::thread::spawn(move || {
        let result = Config::from_env()
            .map_err(|e| (e.to_string(), false))
            .and_then(|config| {
                let daemon = Daemon::from_config(&config);
                if restart {
                    daemon.stop().map_err(|e| (format!("{e:#}"), true))?;
                }
                daemon.ensure_running().map_err(|e| (format!("{e:#}"), true))?;
                let base = daemon.base();
                check_ui(&base)?;
                Ok(base)
            });
        match result {
            Ok(base) => {
                if let Ok(mut b) = app.state::<State>().base.lock() {
                    *b = Some(base.clone());
                }
                if let Ok(mut e) = app.state::<State>().error.lock() {
                    *e = None;
                }
                navigate(&app, WIDGET, &format!("{base}/widget"));
                navigate(&app, MAIN, &format!("{base}/"));
            }
            Err((message, can_restart)) => {
                if let Ok(mut e) = app.state::<State>().error.lock() {
                    *e = Some(message.clone());
                }
                show_error(&app, &message, can_restart);
            }
        }
    });
}

/// The running service must serve the web UI with the token injected.
fn check_ui(base: &str) -> Result<(), (String, bool)> {
    let not_served = || {
        (
            format!(
                "The PortPilot service on {base} doesn't serve the PortPilot window. It is probably an older \
                 `lpm` (terminal tool) started before the desktop app. Restart the service to \
                 use the one bundled with this app."
            ),
            true,
        )
    };
    let body = ureq::get(&format!("{base}/widget"))
        .timeout(std::time::Duration::from_secs(5))
        .call()
        .map_err(|_| not_served())?
        .into_string()
        .map_err(|_| not_served())?;
    if serves_ui(&body) {
        Ok(())
    } else {
        Err(not_served())
    }
}

/// The page is the PortPilot UI with the install token filled in.
fn serves_ui(body: &str) -> bool {
    body.contains("name=\"lpm-token\"") && !body.contains("__LPM_TOKEN__")
}

/// Only http(s) links may be opened in the system browser.
fn external_link(url: &str) -> Result<Url, String> {
    let parsed = Url::parse(url).map_err(|e| e.to_string())?;
    if matches!(parsed.scheme(), "http" | "https") {
        Ok(parsed)
    } else {
        Err("only http and https links can be opened".into())
    }
}

/// Windows show only the app's own pages and the PortPilot service. Pages
/// on other local ports (your dev servers) would otherwise match the
/// `http://127.0.0.1:*` capability and could call the app's commands, so any
/// other http(s) link opens in the system browser instead.
fn navigation_guard(app: &AppHandle) -> impl Fn(&Url) -> bool + Send + 'static {
    let app = app.clone();
    move |url| {
        let base = app.state::<State>().base.lock().ok().and_then(|b| b.clone());
        if allowed_page(url, base.as_deref()) {
            return true;
        }
        if let Ok(link) = external_link(url.as_str()) {
            let _ = app.opener().open_url(link.as_str(), None::<&str>);
        }
        false
    }
}

/// The app's bundled pages, or a page of the PortPilot service at `base`.
fn allowed_page(url: &Url, base: Option<&str>) -> bool {
    let bundled = url.scheme() == "tauri"
        || url.as_str() == "about:blank"
        || (matches!(url.scheme(), "http" | "https") && url.host_str() == Some("tauri.localhost"));
    let service = base.and_then(|b| Url::parse(b).ok()).is_some_and(|b| {
        b.scheme() == url.scheme()
            && b.host_str() == url.host_str()
            && b.port_or_known_default() == url.port_or_known_default()
    });
    bundled || service
}

fn navigate(app: &AppHandle, label: &str, url: &str) {
    if let (Some(w), Ok(u)) = (app.get_webview_window(label), Url::parse(url)) {
        let _ = w.navigate(u);
    }
}

fn show_error(app: &AppHandle, message: &str, can_restart: bool) {
    let js = format!(
        "window.lpmError && window.lpmError({}, {})",
        serde_json::Value::String(message.to_string()),
        can_restart
    );
    for label in [WIDGET, MAIN] {
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.eval(&js);
        }
    }
    show_widget(app);
}

// ------------------------------------------------------------------- tray ---

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let autostart = app.autolaunch().is_enabled().unwrap_or(false);
    let show = MenuItem::with_id(app, "show", "Show ports widget", true, Some(HOTKEY))?;
    let open = MenuItem::with_id(app, "open", "Open PortPilot", true, None::<&str>)?;
    let on_top = CheckMenuItem::with_id(app, "on_top", "Keep widget on top", true, true, None::<&str>)?;
    let login = CheckMenuItem::with_id(app, "login", "Start at login", true, autostart, None::<&str>)?;
    let restart = MenuItem::with_id(app, "restart", "Restart PortPilot service", true, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop_quit", "Stop PortPilot service and quit", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit (service keeps running)", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &open, &sep1, &on_top, &login, &restart, &sep2, &stop, &quit])?;

    let on_top_item = on_top.clone();
    let login_item = login.clone();
    let mut tray = TrayIconBuilder::with_id("lpm")
        .tooltip(format!("PortPilot ({HOTKEY})"))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "show" => show_widget(app),
            "open" => show_main(app),
            "on_top" => {
                let checked = on_top_item.is_checked().unwrap_or(true);
                if let Some(w) = app.get_webview_window(WIDGET) {
                    let _ = w.set_always_on_top(checked);
                }
            }
            "login" => {
                let auto = app.autolaunch();
                let want = login_item.is_checked().unwrap_or(false);
                let _ = if want { auto.enable() } else { auto.disable() };
                let _ = login_item.set_checked(auto.is_enabled().unwrap_or(want));
            }
            "restart" => restart_service(app),
            "stop_quit" => {
                let app = app.clone();
                std::thread::spawn(move || {
                    if let Ok(config) = Config::from_env() {
                        let _ = Daemon::from_config(&config).stop();
                    }
                    app.exit(0);
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                toggle_widget(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn restart_service(app: &AppHandle) {
    // Dim the pages while the service restarts; `connect` reloads them.
    for label in [WIDGET, MAIN] {
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.eval("document.body && (document.body.style.opacity = '0.6')");
        }
    }
    connect(app.clone(), true);
}

// --------------------------------------------------------------- commands ---

/// Opens (or focuses) the full PortPilot window. Async: building a window inside a
/// synchronous command deadlocks on Windows.
#[tauri::command]
async fn open_main(app: AppHandle) {
    show_main(&app);
}

/// Opens an http(s) URL in the system browser.
#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    let parsed = external_link(&url)?;
    app.opener().open_url(parsed.as_str(), None::<&str>).map_err(|e| e.to_string())
}

/// Native folder dialog; the chosen folder's absolute path, or `None`.
#[tauri::command]
async fn pick_folder(app: AppHandle, window: tauri::WebviewWindow) -> Result<Option<String>, String> {
    // The blocking dialog on a worker thread, owned by the calling window so
    // it opens in front of it.
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Choose the project folder")
            .set_parent(&window)
            .blocking_pick_folder()
    })
    .await
    .map_err(|e| e.to_string())?;
    match picked {
        Some(p) => p.into_path().map(|p| Some(p.display().to_string())).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

/// Stops the running PortPilot service and starts the one bundled with this app.
#[tauri::command]
fn restart_daemon(app: AppHandle) {
    restart_service(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_ui_needs_filled_token() {
        assert!(serves_ui(r#"<meta name="lpm-token" content="abc123" />"#));
        assert!(!serves_ui(r#"<meta name="lpm-token" content="__LPM_TOKEN__" />"#));
        assert!(!serves_ui(r#"{"error":{"code":"not_found"}}"#));
    }

    #[test]
    fn windows_stay_on_the_app_and_its_service() {
        let base = Some("http://127.0.0.1:7878");
        let ok = |u: &str, b| allowed_page(&Url::parse(u).unwrap(), b);
        assert!(ok("http://127.0.0.1:7878/widget", base));
        assert!(ok("http://127.0.0.1:7878/projects/1?x=2", base));
        assert!(ok("tauri://localhost/index.html", None));
        assert!(ok("http://tauri.localhost/index.html", None));
        assert!(ok("about:blank", None));
        // Another local app (a dev server) or the same port on another host.
        assert!(!ok("http://127.0.0.1:3000/", base));
        assert!(!ok("http://localhost:7878/", base));
        assert!(!ok("https://127.0.0.1:7878/", base));
        assert!(!ok("https://example.com/", base));
        assert!(!ok("http://127.0.0.1:7878/", None));
        assert!(!ok("file:///C:/Windows/System32/calc.exe", base));
    }

    #[test]
    fn external_link_allows_only_http() {
        assert!(external_link("http://localhost:3000").is_ok());
        assert!(external_link("https://example.com/a?b=1").is_ok());
        assert!(external_link("file:///C:/Windows/System32/calc.exe").is_err());
        assert!(external_link("javascript:alert(1)").is_err());
        assert!(external_link("not a url").is_err());
    }
}
