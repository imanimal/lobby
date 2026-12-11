//! nogames: one place for every game on this PC, whatever launcher or Steam account it belongs to.

mod art;
mod browser;
mod commands;
mod hidden;
mod launch;
mod legendary;
mod library;
mod model;
mod press;
mod mods;
mod signin;
mod sources;
mod steam;
mod steam_auth;
mod up_riot;
mod storage;
mod store;
mod up_modrinth;
mod updates;
mod up_bnet;
mod up_gryph;
mod up_hoyo;
mod vdf;
mod win;

use library::App;
use std::sync::{Arc, Mutex};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Listener, Manager, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// A game asked for with `--play <id>` before the library was read.
static PENDING_PLAY: Mutex<Option<String>> = Mutex::new(None);

fn play_arg(args: &[String]) -> Option<String> {
    args.iter().position(|a| a == "--play").and_then(|i| args.get(i + 1)).cloned()
}

pub fn show_main(handle: &AppHandle) {
    if let Some(w) = handle.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn toggle_main(handle: &AppHandle) {
    if let Some(w) = handle.get_webview_window("main") {
        let shown = w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false) && w.is_focused().unwrap_or(false);
        if shown {
            let _ = w.hide();
        } else {
            show_main(handle);
        }
    }
}

pub fn apply_autostart(handle: &AppHandle, on: bool) {
    if cfg!(debug_assertions) {
        return;
    }
    let a = handle.autolaunch();
    let _ = if on { a.enable() } else { a.disable() };
    // copies from before the rename wrote their entry as "Lobby"; left there, it would start the old copy as well
    use winreg::{enums::{HKEY_CURRENT_USER, KEY_SET_VALUE}, RegKey};
    if let Ok(run) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Run", KEY_SET_VALUE) {
        let _ = run.delete_value("Lobby");
    }
}

pub fn apply_summon_key(handle: &AppHandle, before: &str, after: &str) -> Result<(), String> {
    let gs = handle.global_shortcut();
    if !before.trim().is_empty() {
        let _ = gs.unregister(before);
    }
    if after.trim().is_empty() {
        return Ok(());
    }
    gs.register(after).map_err(|e| format!("Couldn't use {after} as the shortcut: {e}"))
}

fn play_from_outside(handle: &AppHandle, id: String) {
    let Some(app) = handle.try_state::<Arc<App>>().map(|s| s.inner().clone()) else { return };
    if app.games.read().unwrap().is_empty() {
        *PENDING_PLAY.lock().unwrap() = Some(id);
        return;
    }
    std::thread::spawn(move || {
        if let Err(e) = launch::play(&app, &id, Default::default()) {
            app.warn(e);
            show_main(&app.handle);
        }
    });
}

/// The tray menu: open Lobby, the five games played last, quit.
fn tray_menu(handle: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(handle)?;
    menu.append(&MenuItem::with_id(handle, "open", "Open nogames", true, None::<&str>)?)?;
    if let Some(app) = handle.try_state::<Arc<App>>() {
        let mut recent: Vec<_> = app.games.read().unwrap().iter().filter(|g| g.installed && g.last_played.is_some() && !g.user.hidden).cloned().collect();
        recent.sort_by_key(|g| std::cmp::Reverse(g.last_played));
        if !recent.is_empty() {
            menu.append(&PredefinedMenuItem::separator(handle)?)?;
            for g in recent.iter().take(5) {
                let name = g.user.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| g.name.clone());
                menu.append(&MenuItem::with_id(handle, format!("play:{}", g.id), name, true, None::<&str>)?)?;
            }
        }
    }
    menu.append(&PredefinedMenuItem::separator(handle)?)?;
    menu.append(&MenuItem::with_id(handle, "quit", "Quit nogames", true, None::<&str>)?)?;
    Ok(menu)
}

fn refresh_tray(handle: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (handle.tray_by_id("main"), tray_menu(handle)) {
        let _ = tray.set_menu(Some(menu));
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // started as administrator to press one button in a launcher's hidden window: do that and leave
    if let Some(code) = press::helper(&std::env::args().collect::<Vec<_>>()) {
        std::process::exit(code);
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|handle, argv, _cwd| match play_arg(&argv) {
            Some(id) => play_from_outside(handle, id),
            None => show_main(handle),
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|handle, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        toggle_main(handle);
                    }
                })
                .build(),
        )
        .register_asynchronous_uri_scheme_protocol("art", |ctx, req, responder| {
            let Some(app) = ctx.app_handle().try_state::<Arc<App>>().map(|s| s.inner().clone()) else {
                responder.respond(tauri::http::Response::builder().status(503).body(Vec::new()).unwrap());
                return;
            };
            tauri::async_runtime::spawn(async move { responder.respond(art::respond(app, req).await) });
        })
        .setup(|tauri_app| {
            let handle = tauri_app.handle().clone();
            let paths = handle.path();
            let data_dir = paths.app_data_dir()?;
            let cache_dir = paths.app_cache_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            std::fs::create_dir_all(&cache_dir)?;
            let app = Arc::new(App::new(handle.clone(), data_dir, cache_dir));
            tauri_app.manage(app.clone());
            let settings = app.store.settings();

            // the main window, hidden when Windows started Lobby and the user wants it out of the way
            let args: Vec<String> = std::env::args().collect();
            let hidden = args.iter().any(|a| a == "--hidden") && settings.start_hidden;
            let conf = tauri_app.config().app.windows.iter().find(|w| w.label == "main").cloned().ok_or("no main window in tauri.conf.json")?;
            let main = WebviewWindowBuilder::from_config(&handle, &conf)?.visible(!hidden).build()?;
            #[cfg(windows)]
            if let Ok(hwnd) = main.hwnd() {
                win::set_big_icon(hwnd.0 as _);
            }
            let h = handle.clone();
            main.on_window_event(move |e| {
                if let WindowEvent::CloseRequested { api, .. } = e {
                    let app = h.state::<Arc<App>>();
                    if app.store.settings().close_to_tray {
                        api.prevent_close();
                        if let Some(w) = h.get_webview_window("main") {
                            let _ = w.hide();
                        }
                    } else {
                        h.exit(0);
                    }
                }
            });

            TrayIconBuilder::with_id("main")
                .icon(tauri_app.default_window_icon().cloned().ok_or("no app icon")?)
                .tooltip("nogames")
                .menu(&tray_menu(&handle)?)
                .show_menu_on_left_click(false)
                .on_menu_event(|handle, e| match e.id.as_ref() {
                    "open" => show_main(handle),
                    "quit" => handle.exit(0),
                    id => {
                        if let Some(g) = id.strip_prefix("play:") {
                            play_from_outside(handle, g.to_string());
                        }
                    }
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        show_main(tray.app_handle());
                    }
                })
                .build(tauri_app)?;
            let h = handle.clone();
            handle.listen_any("library", move |_| refresh_tray(&h));

            // keep the Windows startup entry in step with the setting, written again each start so it names this copy
            // of Lobby even after another copy (a moved install, a test build) wrote its own path there. A dev build
            // never adds itself.
            if settings.start_with_windows || handle.autolaunch().is_enabled().unwrap_or(false) {
                apply_autostart(&handle, settings.start_with_windows);
            }
            let _ = apply_summon_key(&handle, "", &settings.summon_key);
            if let Some(id) = play_arg(&args) {
                *PENDING_PLAY.lock().unwrap() = Some(id);
            }

            // read the library, then follow Steam and the launchers' files for changes
            let a = app.clone();
            std::thread::spawn(move || {
                legendary::load(&a);
                a.full_scan();
                launch::watch_steam(a.clone());
                launch::watch_files(a.clone());
                launch::watch_programs(a.clone());
                launch::watch_games(a.clone());
                legendary::start(a.clone());
                updates::start(a.clone());
                if let Some(id) = PENDING_PLAY.lock().unwrap().take() {
                    let a2 = a.clone();
                    std::thread::spawn(move || {
                        if let Err(e) = launch::play(&a2, &id, Default::default()) {
                            a2.warn(e);
                            show_main(&a2.handle);
                        }
                    });
                }
                // then the sizes no launcher reports, so the library can show and sort by them
                if storage::measure_games(&a) {
                    a.assemble();
                }
            });

            if settings.auto_update && !cfg!(debug_assertions) {
                let h = handle.clone();
                tauri::async_runtime::spawn(async move {
                    use tauri_plugin_updater::UpdaterExt;
                    let Ok(updater) = h.updater() else { return };
                    if let Ok(Some(u)) = updater.check().await {
                        let _ = tauri::Emitter::emit(&h, "update", serde_json::json!({ "version": u.version, "notes": u.body }));
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::library_get,
            commands::library_refresh,
            commands::running_get,
            commands::candidates_get,
            commands::candidates_add,
            commands::game_add,
            commands::game_remove,
            commands::removed_get,
            commands::game_restore,
            commands::game_stop,
            commands::game_play,
            commands::game_action,
            commands::steam_update,
            commands::epic_account,
            commands::epic_sign_in_import,
            commands::epic_sign_in_web,
            commands::epic_sign_out,
            commands::epic_check,
            commands::epic_update,
            commands::epic_install_info,
            commands::epic_install,
            commands::disk_free,
            commands::game_set,
            commands::collections_set,
            commands::game_art_set,
            commands::game_art_reset,
            commands::steam_switch,
            commands::steam_switch_stop,
            commands::steam_guard_code,
            commands::steam_password_save,
            commands::steam_sign_in_forget,
            commands::steam_sign_in_keep,
            commands::steam_owned_fetch,
            commands::settings_get,
            commands::settings_set,
            commands::storage_get,
            commands::storage_clear,
            commands::open_path,
            commands::open_url,
            commands::open_program,
            commands::bookmarks_get,
            commands::browser_open,
            commands::browser_state,
            commands::browser_tab,
            commands::browser_close_tab,
            commands::browser_nav,
            commands::browser_add,
            commands::app_info,
            commands::update_check,
            commands::update_install,
            commands::quit,
            commands::main_window,
        ])
        .run(tauri::generate_context!())
        .expect("nogames couldn't start");
}
