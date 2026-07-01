use crate::db::{CachedTask, Db};
use crate::oauth;
use crate::state::AppState;
use crate::sync;
use crate::tasks::{self, DEFAULT_LIST};
use crate::tokens as keychain;
use serde::Serialize;
use std::sync::Arc;
use tauri::State;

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
