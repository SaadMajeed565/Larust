//! The [`Passport`] service: clients, codes, tokens, and scopes.
//!
//! Tokens are opaque random strings. Only their SHA-256 is stored, so
//! a stolen database dump doesn't hand out live tokens. An access
//! token's ID *is* that hash; refresh tokens and auth codes work the
//! same way.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use laravel::db;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::config::PassportConfig;
use crate::models::{
    AccessToken, AccessTokenRow, AuthCodeRow, Client, ClientRow, RefreshTokenRow, TokenPair,
};

/// Seconds since the Unix epoch, right now.
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// The SHA-256 of a token, hex-encoded — what is stored and looked up.
pub fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// Compare two byte strings without leaking, through timing, where
/// they first differ: every byte is always examined (XOR-accumulate).
/// Used for client secrets and PKCE verifiers.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Split a scope string on spaces or commas, dropping empties and
/// duplicates, in first-seen order.
pub fn split_scopes(scopes: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for scope in scopes.split([' ', ',']) {
        let scope = scope.trim();
        if !scope.is_empty() && !out.iter().any(|held| held == scope) {
            out.push(scope.to_owned());
        }
    }
    out
}

/// Why an OAuth request failed, with the error code the token endpoint
/// answers with (RFC 6749 §5.2).
#[derive(Debug, thiserror::Error)]
pub enum PassportError {
    /// The client is unknown, revoked, or its secret doesn't match.
    #[error("invalid client: the client is unknown, revoked, or its secret doesn't match")]
    InvalidClient,
    /// The grant (code, refresh token) is unknown, used, or expired.
    #[error("invalid grant: {0}")]
    InvalidGrant(String),
    /// A requested scope isn't one the server grants.
    #[error("invalid scope: {0}")]
    InvalidScope(String),
    /// The grant type isn't one the server supports.
    #[error("unsupported grant type: {0}")]
    UnsupportedGrantType(String),
    /// A required parameter is missing or malformed.
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    /// The client isn't allowed this grant.
    #[error("unauthorized client: {0}")]
    UnauthorizedClient(String),
    /// The database (or another dependency) failed.
    #[error("storage error: {0}")]
    Storage(String),
}

impl From<laravel::Error> for PassportError {
    fn from(error: laravel::Error) -> Self {
        PassportError::Storage(error.to_string())
    }
}

impl PassportError {
    /// The HTTP status and OAuth error code for this failure.
    pub fn oauth_error(&self) -> (u16, &'static str) {
        match self {
            PassportError::InvalidClient => (401, "invalid_client"),
            PassportError::InvalidGrant(_) => (400, "invalid_grant"),
            PassportError::InvalidScope(_) => (400, "invalid_scope"),
            PassportError::UnsupportedGrantType(_) => (400, "unsupported_grant_type"),
            PassportError::InvalidRequest(_) => (400, "invalid_request"),
            PassportError::UnauthorizedClient(_) => (400, "unauthorized_client"),
            PassportError::Storage(_) => (500, "server_error"),
        }
    }
}

/// Token introspection, as the introspect endpoint returns it
/// (RFC 7662).
#[derive(Debug, Clone, Serialize)]
pub struct Introspection {
    /// Whether the token is currently valid.
    pub active: bool,
    /// The client the token was issued to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_id: Option<i64>,
    /// The user the token acts for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<i64>,
    /// The token's scopes, space-delimited.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// Unix seconds when the token expires.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exp: Option<i64>,
    /// Always `Bearer` when the token is active.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_type: Option<String>,
}

/// The OAuth2 server. Resolve it from the container:
///
/// ```ignore
/// use laravel::container::Inject;
/// use rupirate_passport::Passport;
///
/// pub async fn create_token(passport: Inject<Passport>) -> laravel::Result<String> {
///     let pair = passport.personal_access_token(1, 1, "api", &[]).await?;
///     Ok(pair.access_token)
/// }
/// ```
pub struct Passport {
    login_url: String,
    prefix: String,
    access_token_minutes: u64,
    refresh_token_minutes: u64,
    auth_code_minutes: u64,
    personal_token_minutes: u64,
    scopes: Vec<String>,
}

impl Passport {
    /// Build from the package config.
    pub fn new(config: PassportConfig) -> Self {
        Self {
            login_url: config.login_url,
            prefix: config.prefix,
            access_token_minutes: config.access_token_minutes,
            refresh_token_minutes: config.refresh_token_minutes,
            auth_code_minutes: config.auth_code_minutes,
            personal_token_minutes: config.personal_token_minutes,
            scopes: split_scopes(&config.scopes),
        }
    }

    /// Where guests are sent to sign in before authorizing a client.
    pub fn login_url(&self) -> &str {
        &self.login_url
    }

    /// The URL prefix the OAuth routes live under.
    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// The scopes this server grants.
    pub fn configured_scopes(&self) -> &[String] {
        &self.scopes
    }

    /// Whether `scope` is one this server grants.
    pub fn scope_is_valid(&self, scope: &str) -> bool {
        self.scopes.iter().any(|held| held == scope)
    }

    /// Fail when any of `scopes` isn't one this server grants.
    pub fn validate_scopes(&self, scopes: &[String]) -> Result<(), PassportError> {
        for scope in scopes {
            if !self.scope_is_valid(scope) {
                return Err(PassportError::InvalidScope(format!(
                    "`{scope}` isn't a scope this server grants"
                )));
            }
        }
        Ok(())
    }

    // -- clients -------------------------------------------------------

    /// Create a confidential client (one with a secret). Returns the
    /// client and its plaintext secret — the secret is shown once, at
    /// creation, and only its hash is stored.
    pub async fn create_client(
        &self,
        name: &str,
        user_id: Option<i64>,
        redirect_uris: &[String],
        personal_access: bool,
    ) -> laravel::Result<(Client, String)> {
        let secret = laravel::str::random(40);
        let secret_hash = hash_token(&secret);
        let id = db::table("oauth_clients")
            .insert_get_id(
                db::values! {
                    user_id: user_id,
                    name: name,
                    secret: secret_hash,
                    redirect_uris: serde_json::to_string(redirect_uris).unwrap_or_else(|_| "[]".into()),
                    personal_access_client: personal_access,
                    revoked: false,
                },
                "id",
            )
            .await?;
        Ok((
            Client {
                id,
                user_id,
                name: name.to_owned(),
                redirect_uris: redirect_uris.to_vec(),
                personal_access_client: personal_access,
                revoked: false,
                has_secret: true,
            },
            secret,
        ))
    }

    /// Create a public client (no secret — it authenticates with PKCE).
    pub async fn create_public_client(
        &self,
        name: &str,
        user_id: Option<i64>,
        redirect_uris: &[String],
    ) -> laravel::Result<Client> {
        let id = db::table("oauth_clients")
            .insert_get_id(
                db::values! {
                    user_id: user_id,
                    name: name,
                    secret: Option::<String>::None,
                    redirect_uris: serde_json::to_string(redirect_uris).unwrap_or_else(|_| "[]".into()),
                    personal_access_client: false,
                    revoked: false,
                },
                "id",
            )
            .await?;
        Ok(Client {
            id,
            user_id,
            name: name.to_owned(),
            redirect_uris: redirect_uris.to_vec(),
            personal_access_client: false,
            revoked: false,
            has_secret: false,
        })
    }

    /// The client with this ID, or `None`.
    pub async fn find_client(&self, id: i64) -> laravel::Result<Option<Client>> {
        Ok(self.find_client_row(id).await?.map(Client::from))
    }

    async fn find_client_row(&self, id: i64) -> laravel::Result<Option<ClientRow>> {
        db::table("oauth_clients")
            .filter(db::col("id").eq(id))
            .first::<ClientRow>()
            .await
    }

    /// Check a client's credentials: the client must exist, not be
    /// revoked, and — when it has a secret — the secret must match.
    /// Public clients pass with no secret.
    pub async fn authenticate_client(
        &self,
        id: i64,
        secret: Option<&str>,
    ) -> Result<Client, PassportError> {
        let row = self.find_client_row(id).await?;
        let Some(row) = row else {
            return Err(PassportError::InvalidClient);
        };
        if row.revoked {
            return Err(PassportError::InvalidClient);
        }
        if let Some(stored) = row.secret.as_deref() {
            let Some(secret) = secret else {
                return Err(PassportError::InvalidClient);
            };
            if !constant_time_eq(hash_token(secret).as_bytes(), stored.as_bytes()) {
                return Err(PassportError::InvalidClient);
            }
        }
        Ok(Client::from(row))
    }

    /// Revoke a client. Its tokens keep working until they expire —
    /// revoke those with [`revoke_token`](Self::revoke_token) or
    /// [`purge_expired`](Self::purge_expired) as needed.
    pub async fn revoke_client(&self, id: i64) -> laravel::Result<()> {
        db::table("oauth_clients")
            .filter(db::col("id").eq(id))
            .update(db::values! { revoked: true })
            .await?;
        Ok(())
    }

    // -- authorization codes -------------------------------------------

    /// Create an authorization code for a user who approved a client.
    /// Returns the plaintext code, once.
    pub async fn create_auth_code(
        &self,
        user_id: i64,
        client_id: i64,
        scopes: &[String],
        redirect_uri: Option<String>,
        code_challenge: Option<String>,
        code_challenge_method: Option<String>,
    ) -> laravel::Result<String> {
        let code = laravel::str::random(40);
        let expires_at = now_unix() + (self.auth_code_minutes as i64) * 60;
        db::table("oauth_auth_codes")
            .insert(db::values! {
                id: hash_token(&code),
                user_id: user_id,
                client_id: client_id,
                scopes: serde_json::to_string(scopes).unwrap_or_else(|_| "[]".into()),
                redirect_uri: redirect_uri,
                code_challenge: code_challenge,
                code_challenge_method: code_challenge_method,
                expires_at: expires_at,
                revoked: false,
            })
            .await?;
        Ok(code)
    }

    /// Exchange an authorization code for tokens. The code works once:
    /// it is revoked here whether the exchange succeeds or not, so a
    /// stolen code can't be replayed.
    pub async fn exchange_code(
        &self,
        code: &str,
        client: &Client,
        redirect_uri: Option<&str>,
        code_verifier: Option<&str>,
    ) -> Result<TokenPair, PassportError> {
        let row = db::table("oauth_auth_codes")
            .filter(db::col("id").eq(hash_token(code)))
            .first::<AuthCodeRow>()
            .await?;
        let Some(row) = row else {
            return Err(PassportError::InvalidGrant(
                "the authorization code is unknown".into(),
            ));
        };
        // Single use: revoke it before checking anything else.
        db::table("oauth_auth_codes")
            .filter(db::col("id").eq(row.id.clone()))
            .update(db::values! { revoked: true })
            .await?;
        if row.revoked {
            return Err(PassportError::InvalidGrant(
                "the authorization code was already used".into(),
            ));
        }
        if row.expires_at <= now_unix() {
            return Err(PassportError::InvalidGrant(
                "the authorization code has expired".into(),
            ));
        }
        if row.client_id != client.id {
            return Err(PassportError::InvalidGrant(
                "the authorization code belongs to another client".into(),
            ));
        }
        if row.redirect_uri.as_deref() != redirect_uri {
            return Err(PassportError::InvalidGrant(
                "redirect_uri doesn't match the authorization request".into(),
            ));
        }
        if let Some(challenge) = row.code_challenge.as_deref() {
            let Some(verifier) = code_verifier else {
                return Err(PassportError::InvalidGrant(
                    "this code needs a PKCE verifier".into(),
                ));
            };
            let matches = match row.code_challenge_method.as_deref() {
                Some("plain") => constant_time_eq(verifier.as_bytes(), challenge.as_bytes()),
                _ => constant_time_eq(
                    URL_SAFE_NO_PAD
                        .encode(Sha256::digest(verifier.as_bytes()))
                        .as_bytes(),
                    challenge.as_bytes(),
                ),
            };
            if !matches {
                return Err(PassportError::InvalidGrant(
                    "the PKCE verifier doesn't match the challenge".into(),
                ));
            }
        }
        let scopes: Vec<String> = serde_json::from_str(&row.scopes).unwrap_or_default();
        Ok(self
            .issue_token(Some(row.user_id), client.id, None, &scopes, true, false)
            .await?)
    }

    // -- tokens ----------------------------------------------------------

    /// Issue a token pair: an access token, and a refresh token when
    /// `with_refresh` is true. `personal` selects the personal-access
    /// lifetime instead of the regular access-token lifetime.
    async fn issue_token(
        &self,
        user_id: Option<i64>,
        client_id: i64,
        name: Option<&str>,
        scopes: &[String],
        with_refresh: bool,
        personal: bool,
    ) -> laravel::Result<TokenPair> {
        let access_token = laravel::str::random(64);
        let lifetime_minutes = if personal {
            self.personal_token_minutes
        } else {
            self.access_token_minutes
        };
        let expires_in = lifetime_minutes * 60;
        let expires_at = now_unix() + expires_in as i64;
        db::table("oauth_access_tokens")
            .insert(db::values! {
                id: hash_token(&access_token),
                user_id: user_id,
                client_id: client_id,
                name: name,
                scopes: serde_json::to_string(scopes).unwrap_or_else(|_| "[]".into()),
                revoked: false,
                expires_at: expires_at,
            })
            .await?;
        let refresh_token = if with_refresh {
            let refresh_token = laravel::str::random(64);
            let refresh_expires_at = now_unix() + (self.refresh_token_minutes as i64) * 60;
            db::table("oauth_refresh_tokens")
                .insert(db::values! {
                    id: hash_token(&refresh_token),
                    access_token_id: hash_token(&access_token),
                    revoked: false,
                    expires_at: refresh_expires_at,
                })
                .await?;
            Some(refresh_token)
        } else {
            None
        };
        Ok(TokenPair {
            access_token,
            token_type: "Bearer".into(),
            expires_in,
            refresh_token,
            scope: if scopes.is_empty() {
                None
            } else {
                Some(scopes.join(" "))
            },
        })
    }

    /// The client-credentials grant: a token for the client itself, with
    /// no user and no refresh token.
    pub async fn client_credentials(
        &self,
        client: &Client,
        scopes: &[String],
    ) -> Result<TokenPair, PassportError> {
        self.validate_scopes(scopes)?;
        Ok(self
            .issue_token(None, client.id, None, scopes, false, false)
            .await?)
    }

    /// A personal access token for a user, from a personal-access
    /// client. Long-lived, and with no refresh token.
    pub async fn personal_access_token(
        &self,
        user_id: i64,
        client_id: i64,
        name: &str,
        scopes: &[String],
    ) -> Result<TokenPair, PassportError> {
        let client = self.find_client(client_id).await?.ok_or_else(|| {
            PassportError::InvalidRequest(format!("no client with ID {client_id}"))
        })?;
        if !client.personal_access_client {
            return Err(PassportError::UnauthorizedClient(format!(
                "client {client_id} isn't a personal access client"
            )));
        }
        if client.revoked {
            return Err(PassportError::InvalidClient);
        }
        self.validate_scopes(scopes)?;
        Ok(self
            .issue_token(Some(user_id), client_id, Some(name), scopes, false, true)
            .await?)
    }

    /// The refresh-token grant: rotate the refresh token (the old one
    /// and its access token are revoked) and issue a fresh pair.
    pub async fn refresh(
        &self,
        refresh_token: &str,
        client: &Client,
    ) -> Result<TokenPair, PassportError> {
        let row = db::table("oauth_refresh_tokens")
            .filter(db::col("id").eq(hash_token(refresh_token)))
            .first::<RefreshTokenRow>()
            .await?;
        let Some(row) = row else {
            return Err(PassportError::InvalidGrant(
                "the refresh token is unknown".into(),
            ));
        };
        // Rotate: revoke the old refresh token whatever happens next.
        db::table("oauth_refresh_tokens")
            .filter(db::col("id").eq(row.id.clone()))
            .update(db::values! { revoked: true })
            .await?;
        if row.revoked {
            return Err(PassportError::InvalidGrant(
                "the refresh token was already used".into(),
            ));
        }
        if row
            .expires_at
            .is_some_and(|expires_at| expires_at <= now_unix())
        {
            return Err(PassportError::InvalidGrant(
                "the refresh token has expired".into(),
            ));
        }
        let access = db::table("oauth_access_tokens")
            .filter(db::col("id").eq(row.access_token_id.clone()))
            .first::<AccessTokenRow>()
            .await?;
        let Some(access) = access else {
            return Err(PassportError::InvalidGrant(
                "the refresh token's access token is gone".into(),
            ));
        };
        if access.client_id != client.id {
            return Err(PassportError::InvalidGrant(
                "the refresh token belongs to another client".into(),
            ));
        }
        // Revoke the old access token too, so only the new pair works.
        db::table("oauth_access_tokens")
            .filter(db::col("id").eq(access.id.clone()))
            .update(db::values! { revoked: true })
            .await?;
        let scopes: Vec<String> = serde_json::from_str(&access.scopes).unwrap_or_default();
        Ok(self
            .issue_token(
                access.user_id,
                client.id,
                access.name.as_deref(),
                &scopes,
                true,
                false,
            )
            .await?)
    }

    /// The access token for a bearer token string, when it exists, isn't
    /// revoked, and hasn't expired. `None` otherwise.
    pub async fn validate_token(&self, token: &str) -> laravel::Result<Option<AccessToken>> {
        let row = db::table("oauth_access_tokens")
            .filter(db::col("id").eq(hash_token(token)))
            .first::<AccessTokenRow>()
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        if row.revoked {
            return Ok(None);
        }
        let token = AccessToken::from(row);
        if token.is_expired() {
            return Ok(None);
        }
        Ok(Some(token))
    }

    /// Revoke an access token, and the refresh tokens issued with it.
    /// Returns whether a token was there.
    pub async fn revoke_token(&self, token: &str) -> laravel::Result<bool> {
        let id = hash_token(token);
        let revoked = db::table("oauth_access_tokens")
            .filter(db::col("id").eq(id.clone()))
            .update(db::values! { revoked: true })
            .await?;
        if revoked == 0 {
            return Ok(false);
        }
        db::table("oauth_refresh_tokens")
            .filter(db::col("access_token_id").eq(id))
            .update(db::values! { revoked: true })
            .await?;
        Ok(true)
    }

    /// Revoke a refresh token. Returns whether a token was there.
    pub async fn revoke_refresh_token(&self, token: &str) -> laravel::Result<bool> {
        let revoked = db::table("oauth_refresh_tokens")
            .filter(db::col("id").eq(hash_token(token)))
            .update(db::values! { revoked: true })
            .await?;
        Ok(revoked > 0)
    }

    /// Introspect a token (RFC 7662): `active` plus its client, user,
    /// scopes, and expiry when it is valid.
    pub async fn introspect(&self, token: &str) -> laravel::Result<Introspection> {
        match self.validate_token(token).await? {
            Some(access) => Ok(Introspection {
                active: true,
                client_id: Some(access.client_id),
                user_id: access.user_id,
                scope: if access.scopes.is_empty() {
                    None
                } else {
                    Some(access.scopes.join(" "))
                },
                exp: access.expires_at,
                token_type: Some("Bearer".into()),
            }),
            None => Ok(Introspection {
                active: false,
                client_id: None,
                user_id: None,
                scope: None,
                exp: None,
                token_type: None,
            }),
        }
    }

    /// Delete expired auth codes and expired or revoked tokens. Returns
    /// how many rows were removed.
    pub async fn purge_expired(&self) -> laravel::Result<u64> {
        let now = now_unix();
        let mut removed = 0;
        removed += db::table("oauth_auth_codes")
            .filter(db::col("expires_at").lt(now))
            .delete()
            .await?;
        removed += db::table("oauth_auth_codes")
            .filter(db::col("revoked").eq(true))
            .delete()
            .await?;
        removed += db::table("oauth_access_tokens")
            .filter(db::col("expires_at").lt(now))
            .delete()
            .await?;
        removed += db::table("oauth_access_tokens")
            .filter(db::col("revoked").eq(true))
            .delete()
            .await?;
        removed += db::table("oauth_refresh_tokens")
            .filter(db::col("expires_at").lt(now))
            .delete()
            .await?;
        removed += db::table("oauth_refresh_tokens")
            .filter(db::col("revoked").eq(true))
            .delete()
            .await?;
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_split_on_spaces_and_commas() {
        assert_eq!(split_scopes("read write"), vec!["read", "write"]);
        assert_eq!(split_scopes("read,write, read"), vec!["read", "write"]);
        assert_eq!(split_scopes(""), Vec::<String>::new());
    }

    #[test]
    fn token_hashes_are_stable() {
        assert_eq!(hash_token("abc"), hash_token("abc"));
        assert_ne!(hash_token("abc"), hash_token("abd"));
        assert_eq!(hash_token("abc").len(), 64);
    }

    #[test]
    fn pkce_s256_matches_rfc7636() {
        // The RFC 7636 Appendix B example.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn scope_validation() {
        let passport = Passport::new(PassportConfig {
            routes: true,
            prefix: "/oauth".into(),
            login_url: "/login".into(),
            access_token_minutes: 60,
            refresh_token_minutes: 20160,
            auth_code_minutes: 10,
            personal_token_minutes: 525600,
            scopes: "read,write".into(),
        });
        assert!(passport.validate_scopes(&["read".to_owned()]).is_ok());
        assert!(passport.validate_scopes(&["admin".to_owned()]).is_err());
    }

    #[test]
    fn secret_comparison_is_constant_time_and_full_length() {
        // SECURITY (Phase 3): client secrets and PKCE verifiers must be
        // compared without leaking where they first differ (timing
        // oracle), and over their full length.
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(constant_time_eq(b"", b""));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"xbc"));
        assert!(!constant_time_eq(b"abc", b"ab"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
        assert!(!constant_time_eq(b"", b"a"));
    }
}
