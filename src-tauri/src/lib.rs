mod commands;
mod db;
mod oauth;
mod state;
mod sync;
mod tasks;
mod tokens;

use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager};

const SYNC_INTERVAL: Duration = Duration::from_secs(300);

#[cfg(target_os = "windows")]
fn pin_to_desktop(hwnd_raw: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SetParent};
    // "Progman\0" as UTF-16
    let class: [u16; 8] = [
        b'P' as u16, b'r' as u16, b'o' as u16, b'g' as u16,
        b'm' as u16, b'a' as u16, b'n' as u16, 0,
    ];
    unsafe {
        let progman = FindWindowW(class.as_ptr(), std::ptr::null());
        if !progman.is_null() {
            let _ = SetParent(hwnd_raw as _, progman);
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .manage(state::AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::auth_status,
            commands::sign_in,
            commands::sign_out,
            commands::sync_now,
            commands::list_tasks,
            commands::complete_task,
            commands::get_task,
            commands::update_task,
            commands::open_task_editor,
        ])
        .setup(|app| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_skip_taskbar(true);
                #[cfg(target_os = "windows")]
                if let Ok(h) = w.hwnd() {
                    pin_to_desktop(h.0 as isize);
                }
            }
            let path = app.path().app_data_dir()?.join("jingle.db");
            let database = db::Db::open(&path)?;
            app.manage(Arc::new(database));

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut ticker = tokio::time::interval(SYNC_INTERVAL);
                ticker.tick().await; // skip the immediate first tick
                loop {
                    ticker.tick().await;
                    let state = handle.state::<state::AppState>();
                    if !state.has_refresh_token() {
                        continue;
                    }
                    let token = match state.access_token().await {
                        Ok(t) => t,
                        Err(e) => {
                            eprintln!("background sync: token refresh failed: {e}");
                            if !state.has_refresh_token() {
                                let _ = handle.emit("auth-required", ());
                            }
                            continue;
                        }
                    };
                    let db = handle.state::<Arc<db::Db>>().inner().clone();
                    if let Err(e) = sync::run_sync(&token, db).await {
                        eprintln!("background sync failed: {e}");
                        continue;
                    }
                    let _ = handle.emit("tasks-updated", ());
                }
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
