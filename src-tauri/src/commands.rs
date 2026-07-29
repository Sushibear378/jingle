use crate::db::{CachedTask, Db};
use crate::oauth;
use crate::state::AppState;
use crate::sync;
use crate::tasks::{self, DEFAULT_LIST};
use crate::tokens as keychain;
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

const EDITOR_LABEL: &str = "editor";

#[derive(Serialize)]
pub struct AuthStatus {
    pub signed_in: bool,
}

#[tauri::command]
pub fn auth_status(state: State<'_, AppState>) -> AuthStatus {
    AuthStatus {
        signed_in: state.has_refresh_token(),
    }
}

#[tauri::command]
pub async fn sign_in(state: State<'_, AppState>) -> Result<AuthStatus, String> {
    let tokens = oauth::perform_pkce_flow()
        .await
        .map_err(|e| e.to_string())?;
    if let Some(rt) = &tokens.refresh_token {
        keychain::save_refresh_token(rt).map_err(|e| e.to_string())?;
    } else {
        return Err("no refresh token returned (try removing the app from your Google account and signing in again)".into());
    }
    state.set_tokens(tokens);
    Ok(AuthStatus { signed_in: true })
}

#[tauri::command]
pub fn sign_out(state: State<'_, AppState>, db: State<'_, Arc<Db>>) -> Result<(), String> {
    keychain::delete_refresh_token().map_err(|e| e.to_string())?;
    state.clear();
    db.replace_all(&[]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn sync_now(
    state: State<'_, AppState>,
    db: State<'_, Arc<Db>>,
) -> Result<(), String> {
    let token = state.access_token().await.map_err(|e| e.to_string())?;
    let db = db.inner().clone();
    sync::run_sync(&token, db).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_tasks(db: State<'_, Arc<Db>>) -> Result<Vec<CachedTask>, String> {
    let db = db.inner().clone();
    tokio::task::spawn_blocking(move || db.list_active_sorted())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn complete_task(
    state: State<'_, AppState>,
    db: State<'_, Arc<Db>>,
    task_id: String,
) -> Result<(), String> {
    let token = state.access_token().await.map_err(|e| e.to_string())?;
    tasks::mark_task_completed(&token, DEFAULT_LIST, &task_id)
        .await
        .map_err(|e| e.to_string())?;
    let db = db.inner().clone();
    let id = task_id;
    tokio::task::spawn_blocking(move || db.delete_task(&id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_task(
    db: State<'_, Arc<Db>>,
    task_id: String,
) -> Result<Option<CachedTask>, String> {
    let db = db.inner().clone();
    tokio::task::spawn_blocking(move || db.get_task(&task_id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_task(
    app: AppHandle,
    state: State<'_, AppState>,
    db: State<'_, Arc<Db>>,
    task_id: String,
    title: String,
    notes: Option<String>,
    due: Option<String>,
) -> Result<(), String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("title cannot be empty".into());
    }
    let notes = notes.filter(|s| !s.trim().is_empty());
    let due = due.filter(|s| !s.is_empty());

    let token = state.access_token().await.map_err(|e| e.to_string())?;
    tasks::update_task_details(
        &token,
        DEFAULT_LIST,
        &task_id,
        &title,
        notes.as_deref(),
        due.as_deref(),
    )
    .await
    .map_err(|e| e.to_string())?;

    let db = db.inner().clone();
    tokio::task::spawn_blocking(move || {
        db.update_fields(&task_id, &title, notes.as_deref(), due.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    app.emit("tasks-updated", ()).map_err(|e| e.to_string())
}

/// Must stay `async`: sync commands run on the main thread, where
/// `WebviewWindowBuilder::build` blocks forever waiting on the event loop.
#[tauri::command]
pub async fn open_task_editor(app: AppHandle, task_id: String) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(EDITOR_LABEL) {
        w.emit_to(EDITOR_LABEL, "load-task", &task_id)
            .map_err(|e| e.to_string())?;
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let json_id = serde_json::to_string(&task_id).map_err(|e| e.to_string())?;
    WebviewWindowBuilder::new(&app, EDITOR_LABEL, WebviewUrl::App("edit.html".into()))
        .initialization_script(&format!("window.__TASK_ID__ = {json_id};"))
        .title("Task")
        .inner_size(340.0, 420.0)
        .min_inner_size(280.0, 320.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .center()
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}
