//! The types a Passport server stores and hands out: OAuth clients,
//! access tokens, and token responses.

use std::fmt;

use laravel::db;
use serde::Serialize;

/// An OAuth client: an application that asks users to authorize it.
#[derive(Debug, Clone)]
pub struct Client {
    /// The client's ID.
    pub id: i64,
    /// The user who owns the client, when clients belong to users.
    pub user_id: Option<i64>,
    /// The client's display name.
    pub name: String,
    /// The redirect URIs the client may use, exactly as registered.
    pub redirect_uris: Vec<String>,
    /// Whether this client issues personal access tokens.
    pub personal_access_client: bool,
    /// Whether the client was revoked.
    pub revoked: bool,
    /// Whether the row holds a secret (i.e. the client is confidential).
    pub(crate) has_secret: bool,
}

impl Client {
    /// Whether `redirect_uri` is one of the client's registered URIs.
    /// An exact match is required — no prefix or pattern matching.
    pub fn allows_redirect_uri(&self, redirect_uri: &str) -> bool {
        self.redirect_uris.iter().any(|uri| uri == redirect_uri)
    }

    /// Whether the client is confidential (has a secret). Public
    /// clients authenticate with PKCE instead.
    pub fn is_confidential(&self) -> bool {
        self.has_secret
    }
}

/// A bearer token that was issued and is still valid.
#[derive(Debug, Clone)]
pub struct AccessToken {
    /// The token's ID (the SHA-256 of the token string itself).
    pub id: String,
    /// The user the token acts for, or `None` for client-credentials
    /// tokens.
    pub user_id: Option<i64>,
    /// The client the token was issued to.
    pub client_id: i64,
    /// The token's name, for personal access tokens.
    pub name: Option<String>,
    /// The scopes the token carries.
    pub scopes: Vec<String>,
    /// Unix seconds when the token expires, or `None` when it never does.
    pub expires_at: Option<i64>,
}

impl AccessToken {
    /// Whether the token carries `scope`.
    pub fn token_can(&self, scope: &str) -> bool {
        self.scopes.iter().any(|held| held == scope)
    }

    /// Whether the token carries every scope in `scopes`.
    pub fn token_can_all(&self, scopes: &[&str]) -> bool {
        scopes.iter().all(|scope| self.token_can(scope))
    }

    /// Whether the token has expired.
    pub fn is_expired(&self) -> bool {
        match self.expires_at {
            Some(expires_at) => expires_at <= crate::passport::now_unix(),
            None => false,
        }
    }
}

/// A token response, as the token endpoint returns it (RFC 6749 §5.1).
#[derive(Debug, Clone, Serialize)]
pub struct TokenPair {
    /// The bearer token.
    pub access_token: String,
    /// Always `Bearer`.
    pub token_type: String,
    /// Seconds until the access token expires.
    pub expires_in: u64,
    /// The refresh token, when the grant issues one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    /// The granted scopes, space-delimited, when any were granted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

/// A row of the `oauth_clients` table.
///
/// `Debug` is hand-written: the row holds the client secret, which
/// must never appear in logs or panic output (same redaction pattern
/// as the other secret-bearing types in this workspace).
#[derive(db::FromRow)]
pub(crate) struct ClientRow {
    pub id: i64,
    pub user_id: Option<i64>,
    pub name: String,
    pub secret: Option<String>,
    pub redirect_uris: String,
    pub personal_access_client: bool,
    pub revoked: bool,
}

impl fmt::Debug for ClientRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientRow")
            .field("id", &self.id)
            .field("user_id", &self.user_id)
            .field("name", &self.name)
            .field("secret", &self.secret.as_ref().map(|_| "[redacted]"))
            .field("redirect_uris", &self.redirect_uris)
            .field("personal_access_client", &self.personal_access_client)
            .field("revoked", &self.revoked)
            .finish()
    }
}

impl From<ClientRow> for Client {
    fn from(row: ClientRow) -> Self {
        let redirect_uris = serde_json::from_str(&row.redirect_uris).unwrap_or_default();
        let has_secret = row
            .secret
            .as_deref()
            .is_some_and(|secret| !secret.is_empty());
        Self {
            id: row.id,
            user_id: row.user_id,
            name: row.name,
            redirect_uris,
            personal_access_client: row.personal_access_client,
            revoked: row.revoked,
            has_secret,
        }
    }
}

/// A row of the `oauth_access_tokens` table.
#[derive(Debug, db::FromRow)]
pub(crate) struct AccessTokenRow {
    pub id: String,
    pub user_id: Option<i64>,
    pub client_id: i64,
    pub name: Option<String>,
    pub scopes: String,
    pub revoked: bool,
    pub expires_at: Option<i64>,
}

impl From<AccessTokenRow> for AccessToken {
    fn from(row: AccessTokenRow) -> Self {
        Self {
            id: row.id,
            user_id: row.user_id,
            client_id: row.client_id,
            name: row.name,
            scopes: serde_json::from_str(&row.scopes).unwrap_or_default(),
            expires_at: row.expires_at,
        }
    }
}

/// A row of the `oauth_refresh_tokens` table.
#[derive(Debug, db::FromRow)]
pub(crate) struct RefreshTokenRow {
    pub id: String,
    pub access_token_id: String,
    pub revoked: bool,
    pub expires_at: Option<i64>,
}

/// A row of the `oauth_auth_codes` table.
#[derive(Debug, db::FromRow)]
pub(crate) struct AuthCodeRow {
    pub id: String,
    pub user_id: i64,
    pub client_id: i64,
    pub scopes: String,
    pub redirect_uri: Option<String>,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
    pub expires_at: i64,
    pub revoked: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_row_debug_redacts_the_secret() {
        // L5 (QA): ClientRow holds the client secret; its Debug output
        // must never leak it (same hand-written redaction as the other
        // five secret-bearing types fixed in QA Phase 4).
        let row = ClientRow {
            id: 1,
            user_id: Some(2),
            name: "test-client".to_string(),
            secret: Some("SECRET_CLIENT_VALUE_123".to_string()),
            redirect_uris: "[\"https://example.com/callback\"]".to_string(),
            personal_access_client: false,
            revoked: false,
        };
        let debug = format!("{row:?}");
        assert!(
            !debug.contains("SECRET_CLIENT_VALUE_123"),
            "Debug output leaked the client secret: {debug}"
        );
        assert!(debug.contains("test-client"));
    }
}
