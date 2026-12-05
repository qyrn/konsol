use crate::commands::library::list_games;
use crate::state::{AppState, lock};
use std::process::Command;
use std::sync::atomic::Ordering;
use std::thread;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, WebviewWindowBuilder};

const MAIN_WINDOW: &str = "main";
const HIDDEN_ARGUMENT: &str = "--hidden";

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    if let Some(config) = app.config().app.windows.first()
        && let Ok(builder) = WebviewWindowBuilder::from_config(app, config)
        && builder.build().is_ok()
    {
        app.state::<AppState>()
            .webview_loaded
            .store(true, Ordering::SeqCst);
    }
}

pub fn relaunch_hidden(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Ok(binary) = tauri::process::current_binary(&app.env()) else {
        return;
    };
    if !state.webview_loaded.swap(false, Ordering::SeqCst) {
        return;
    }
    if Command::new(binary).arg(HIDDEN_ARGUMENT).spawn().is_ok() {
        app.exit(0);
    }
}

pub fn main_window_open(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN_WINDOW).is_some()
}

pub fn refresh_library_without_window(app: &AppHandle) {
    let _ = list_games(app.clone(), app.state::<AppState>());
}

fn keep_running_in_background(app: &AppHandle) -> bool {
    lock(&app.state::<AppState>().config)
        .load()
        .is_ok_and(|config| config.preferences.keep_running_in_background)
}

pub fn handle_run_event(app: &AppHandle, event: RunEvent) {
    if let RunEvent::ExitRequested {
        code: None, api, ..
    } = event
        && keep_running_in_background(app)
    {
        api.prevent_exit();
    }
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Ouvrir Konsol", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    let mut builder = TrayIconBuilder::with_id("konsol")
        .tooltip("Konsol")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;

    if std::env::args().any(|argument| argument == HIDDEN_ARGUMENT) {
        let handle = app.clone();
        thread::spawn(move || refresh_library_without_window(&handle));
    } else {
        show_main_window(app);
    }
    Ok(())
}

pub fn autostart_arguments() -> &'static str {
    HIDDEN_ARGUMENT
}
