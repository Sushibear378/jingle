use anyhow::{bail, Result};
use serde::Deserialize;

const BASE: &str = "https://tasks.googleapis.com/tasks/v1";
pub const DEFAULT_LIST: &str = "@default";

#[derive(Debug, Deserialize)]
pub struct Task {
    pub id: String,
    #[serde(default)]
    pub title: String,
    pub notes: Option<String>,
    pub due: Option<String>,
    #[serde(default)]
    pub status: String,
    pub position: Option<String>,
    pub parent: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TasksPage {
    #[serde(default)]
    items: Vec<Task>,
    #[serde(rename = "nextPageToken")]
    next_page_token: Option<String>,
}

pub async fn fetch_all_tasks(access_token: &str, list_id: &str) -> Result<Vec<Task>> {
    let client = reqwest::Client::new();
    let mut all = Vec::new();
    let mut page_token: Option<String> = None;
    loop {
        let mut req = client
            .get(format!("{BASE}/lists/{list_id}/tasks"))
            .bearer_auth(access_token)
            .query(&[
                ("showCompleted", "false"),
                ("showHidden", "false"),
                ("maxResults", "100"),
            ]);
        if let Some(t) = &page_token {
            req = req.query(&[("pageToken", t.as_str())]);
        }
        let resp = req.send().await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            bail!("tasks fetch failed for list {list_id}: {status} {body}");
        }
        let page: TasksPage = resp.json().await?;
        all.extend(page.items);
        match page.next_page_token {
            Some(t) => page_token = Some(t),
            None => break,
        }
    }
    Ok(all)
}

async fn patch_task(
    access_token: &str,
    list_id: &str,
    task_id: &str,
    body: serde_json::Value,
) -> Result<()> {
    let client = reqwest::Client::new();
    let resp = client
        .patch(format!("{BASE}/lists/{list_id}/tasks/{task_id}"))
        .bearer_auth(access_token)
        .json(&body)
        .send()
        .await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        bail!("task update failed: {status} {text}");
    }
    Ok(())
}

pub async fn mark_task_completed(
    access_token: &str,
    list_id: &str,
    task_id: &str,
) -> Result<()> {
    patch_task(
        access_token,
        list_id,
        task_id,
        serde_json::json!({ "status": "completed" }),
    )
    .await
}

pub async fn update_task_details(
    access_token: &str,
    list_id: &str,
    task_id: &str,
    title: &str,
    notes: Option<&str>,
    due: Option<&str>,
) -> Result<()> {
    patch_task(
        access_token,
        list_id,
        task_id,
        serde_json::json!({ "title": title, "notes": notes, "due": due }),
    )
    .await
}
