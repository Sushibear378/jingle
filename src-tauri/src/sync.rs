use crate::db::{CachedTask, Db};
use crate::tasks::{self, DEFAULT_LIST};
use anyhow::Result;
use std::sync::Arc;

pub async fn run_sync(access_token: &str, db: Arc<Db>) -> Result<()> {
    let items = tasks::fetch_all_tasks(access_token, DEFAULT_LIST).await?;
    let snapshot: Vec<CachedTask> = items
        .into_iter()
        .map(|t| CachedTask {
            id: t.id,
            title: t.title,
            notes: t.notes,
            due: t.due,
            status: t.status,
            position: t.position,
            parent: t.parent,
        })
        .collect();
    tokio::task::spawn_blocking(move || db.replace_all(&snapshot)).await??;
    Ok(())
}
