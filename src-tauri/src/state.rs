use crate::oauth::{self, RefreshError, Tokens};
use crate::tokens as keychain;
use anyhow::Result;
use chrono::Utc;
use parking_lot::Mutex;

/// Message returned when the stored refresh token is no longer valid.
/// The frontend keys off this substring to bounce back to the sign-in view.
pub const SESSION_EXPIRED_MSG: &str = "session expired — please sign in again";

#[derive(Default)]
pub struct AppState {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    tokens: Option<Tokens>,
}

impl AppState {
    pub fn set_tokens(&self, t: Tokens) {
        self.inner.lock().tokens = Some(t);
    }

    pub fn clear(&self) {
        self.inner.lock().tokens = None;
    }

    pub fn has_refresh_token(&self) -> bool {
        keychain::load_refresh_token().ok().flatten().is_some()
    }

    /// Returns a usable access token, refreshing it from the stored refresh
    /// token when the current one has expired or doesn't exist yet.
    pub async fn access_token(&self) -> Result<String> {
        let cached = self.inner.lock().tokens.clone();
        if let Some(t) = cached {
            if t.expires_at > Utc::now() {
                return Ok(t.access_token);
            }
        }
        let rt = keychain::load_refresh_token()?
            .ok_or_else(|| anyhow::anyhow!("not signed in"))?;
        let fresh = match oauth::refresh_access_token(&rt).await {
            Ok(t) => t,
            Err(RefreshError::InvalidGrant) => {
                // Google has revoked or expired the refresh token; drop it so
                // the UI can transition back to the signed-out state instead
                // of retrying with a dead credential forever.
                let _ = keychain::delete_refresh_token();
                self.clear();
                return Err(anyhow::anyhow!(SESSION_EXPIRED_MSG));
            }
            Err(RefreshError::Other(msg)) => return Err(anyhow::anyhow!(msg)),
        };
        if let Some(new_rt) = &fresh.refresh_token {
            if new_rt.as_str() != rt.as_str() {
                keychain::save_refresh_token(new_rt)?;
            }
        }
        let access = fresh.access_token.clone();
        self.set_tokens(fresh);
        Ok(access)
    }
}
