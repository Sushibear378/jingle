use anyhow::{anyhow, bail, Result};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use oauth2::basic::{BasicClient, BasicErrorResponseType};
use oauth2::{
    AuthUrl, AuthorizationCode, ClientId, ClientSecret, CsrfToken, EndpointNotSet, EndpointSet,
    PkceCodeChallenge, RedirectUrl, RefreshToken, RequestTokenError, Scope, TokenResponse, TokenUrl,
};
use std::net::TcpListener;
use std::time::Duration;
use tiny_http::{Response, Server};
use url::Url;

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const SCOPE: &str = "https://www.googleapis.com/auth/tasks";

const CLIENT_ID: &str = env!("GOOGLE_CLIENT_ID");
const CLIENT_SECRET: &str = env!("GOOGLE_CLIENT_SECRET");

#[derive(Debug, Clone)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: DateTime<Utc>,
}

type ConfiguredClient = BasicClient<EndpointSet, EndpointNotSet, EndpointNotSet, EndpointNotSet, EndpointSet>;

fn base_client() -> Result<ConfiguredClient> {
    Ok(BasicClient::new(ClientId::new(CLIENT_ID.to_string()))
        .set_client_secret(ClientSecret::new(CLIENT_SECRET.to_string()))
        .set_auth_uri(AuthUrl::new(AUTH_URL.to_string())?)
        .set_token_uri(TokenUrl::new(TOKEN_URL.to_string())?))
}

fn http_client() -> Result<reqwest::Client> {
    Ok(reqwest::ClientBuilder::new()
        .redirect(reqwest::redirect::Policy::none())
        .build()?)
}

/// Run the PKCE flow with a loopback redirect. Blocks until the user
/// completes the browser handshake (or the 5-minute timeout).
pub async fn perform_pkce_flow() -> Result<Tokens> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let redirect = format!("http://127.0.0.1:{port}/callback");

    let client = base_client()?.set_redirect_uri(RedirectUrl::new(redirect)?);

    let (pkce_challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();

    let (auth_url, csrf_token) = client
        .authorize_url(CsrfToken::new_random)
        .add_scope(Scope::new(SCOPE.to_string()))
        .add_extra_param("access_type", "offline")
        .add_extra_param("prompt", "consent")
        .set_pkce_challenge(pkce_challenge)
        .url();

    webbrowser::open(auth_url.as_str())?;

    let (code, state) = tokio::task::spawn_blocking(move || -> Result<(String, String)> {
        let server = Server::from_listener(listener, None)
            .map_err(|e| anyhow!("failed to start loopback server: {e}"))?;
        let deadline = std::time::Instant::now() + Duration::from_secs(300);

        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                bail!("authorization timed out");
            }
            let req = match server.recv_timeout(remaining)? {
                Some(r) => r,
                None => bail!("authorization timed out"),
            };

            let parsed = Url::parse(&format!("http://127.0.0.1{}", req.url()))?;
            let code = parsed
                .query_pairs()
                .find(|(k, _)| k == "code")
                .map(|(_, v)| v.into_owned());
            let state = parsed
                .query_pairs()
                .find(|(k, _)| k == "state")
                .map(|(_, v)| v.into_owned());
            let error = parsed
                .query_pairs()
                .find(|(k, _)| k == "error")
                .map(|(_, v)| v.into_owned());

            let body = if error.is_some() {
                "<html><body style=\"font-family:system-ui;padding:2em\">\
                 <h2>jingle: sign-in failed</h2>\
                 <p>You can close this tab and try again.</p></body></html>"
            } else {
                "<html><body style=\"font-family:system-ui;padding:2em\">\
                 <h2>jingle: signed in</h2>\
                 <p>You can close this tab.</p></body></html>"
            };
            let _ = req.respond(
                Response::from_string(body).with_header(
                    "Content-Type: text/html; charset=utf-8"
                        .parse::<tiny_http::Header>()
                        .unwrap(),
                ),
            );

            if let Some(err) = error {
                bail!("oauth error: {err}");
            }
            match (code, state) {
                (Some(c), Some(s)) => return Ok((c, s)),
                _ => continue,
            }
        }
    })
    .await??;

    if state != *csrf_token.secret() {
        bail!("CSRF state mismatch");
    }

    let http = http_client()?;
    let token = client
        .exchange_code(AuthorizationCode::new(code))
        .set_pkce_verifier(pkce_verifier)
        .request_async(&http)
        .await?;

    let expires_in = token
        .expires_in()
        .map(|d| d.as_secs() as i64)
        .unwrap_or(3600);

    Ok(Tokens {
        access_token: token.access_token().secret().clone(),
        refresh_token: token.refresh_token().map(|t| t.secret().clone()),
        expires_at: Utc::now() + ChronoDuration::seconds(expires_in.saturating_sub(60)),
    })
}

#[derive(Debug, thiserror::Error)]
pub enum RefreshError {
    #[error("refresh token is invalid or revoked")]
    InvalidGrant,
    #[error("{0}")]
    Other(String),
}

/// Exchange a stored refresh token for a fresh access token.
pub async fn refresh_access_token(refresh_token: &str) -> Result<Tokens, RefreshError> {
    let client = base_client().map_err(|e| RefreshError::Other(e.to_string()))?;
    let http = http_client().map_err(|e| RefreshError::Other(e.to_string()))?;
    let token = client
        .exchange_refresh_token(&RefreshToken::new(refresh_token.to_string()))
        .request_async(&http)
        .await
        .map_err(|e| match &e {
            RequestTokenError::ServerResponse(resp)
                if matches!(resp.error(), BasicErrorResponseType::InvalidGrant) =>
            {
                RefreshError::InvalidGrant
            }
            _ => RefreshError::Other(e.to_string()),
        })?;

    let expires_in = token
        .expires_in()
        .map(|d| d.as_secs() as i64)
        .unwrap_or(3600);

    Ok(Tokens {
        access_token: token.access_token().secret().clone(),
        // Google sometimes rotates refresh tokens; keep the new one if returned.
        refresh_token: token
            .refresh_token()
            .map(|t| t.secret().clone())
            .or_else(|| Some(refresh_token.to_string())),
        expires_at: Utc::now() + ChronoDuration::seconds(expires_in.saturating_sub(60)),
    })
}
