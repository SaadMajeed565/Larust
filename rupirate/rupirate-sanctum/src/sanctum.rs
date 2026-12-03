//! The `Sanctum` service: personal access tokens.
//!
//! A token's plaintext is `{id}|{secret}`. Only the SHA-256 hash of the
//! secret is stored, so a leaked database never reveals a usable token,
//! and the plaintext is shown exactly once, when the token is created.
//! The guard ([`crate::SanctumGuard`]) and the abilities middleware
//! ([`crate::CheckAbilities`]) build on this service.

use rand::distr::Alphanumeric;
use rand::Rng;
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use laravel::auth::Authenticatable;
use laravel::context;
use laravel::model::{create, update};
use laravel::time::{Timestamp, ToSpan};

use crate::config::SanctumConfig;
use crate::models::PersonalAccessToken;

/// The context key the current token's id is stored under.
pub const SANCTUM_TOKEN_ID_KEY: &str = "sanctum_token_id";

/// The token as created: the row, plus the plaintext shown once.
pub struct NewAccessToken {
    /// The stored token row.
    pub token: PersonalAccessToken,
    /// The plaintext token (`{id}|{secret}`) — show it now; it cannot
    /// be recovered later.
    pub plain_text_token: String,
}

/// The sanctum service, registered as a singleton by the provider.
pub struct Sanctum {
    config: SanctumConfig,
}

impl Sanctum {
    pub fn new(config: SanctumConfig) -> Self {
        Self { config }
    }

    /// The package's configuration.
    pub fn config(&self) -> &SanctumConfig {
        &self.config
    }

    /// The current request's token id, from the context, if the guard
    /// authenticated one.
    pub fn current_token_id() -> Option<i64> {
        context::get::<i64>(SANCTUM_TOKEN_ID_KEY)
    }

    /// The current request's token, from the context, if the guard
    /// authenticated one.
    pub async fn current_token(&self) -> laravel::Result<Option<PersonalAccessToken>> {
        match Self::current_token_id() {
            Some(id) => Ok(PersonalAccessToken::find(id).await?),
            None => Ok(None),
        }
    }

    /// Create a token for a user. `abilities` are names like `["read",
    /// "write"]`, or `["*"]` for every ability. `expires_at` overrides
    /// the configured `SANCTUM_EXPIRATION` (minutes); `None` means the
    /// configured default, or no expiry when that is `0`.
    pub async fn create_token<U: Authenticatable>(
        &self,
        user: &U,
        name: &str,
        abilities: &[&str],
        expires_at: Option<Timestamp>,
    ) -> laravel::Result<NewAccessToken> {
        let secret = generate_secret();
        let expires_at = match expires_at {
            Some(at) => Some(at),
            None if self.config.expiration_minutes > 0 => Some(
                Timestamp::now() + (self.config.expiration_minutes as i64).minutes(),
            ),
            None => None,
        };
        let token = create!(PersonalAccessToken {
            tokenable_type: std::any::type_name::<U>().to_owned(),
            tokenable_id: id_string(&user.auth_id()),
            name: name.to_owned(),
            token: hash_secret(&secret),
            abilities: serde_json::to_string(abilities)?,
            last_used_at: None,
            expires_at,
        })
        .await?;
        Ok(NewAccessToken {
            plain_text_token: format!("{}|{}", token.id, secret),
            token,
        })
    }

    /// Find the token a plaintext token names, or `None` when the id is
    /// unknown, the secret does not match, or the token has expired.
    /// A found token's `last_used_at` is refreshed (best effort — a
    /// failed refresh never rejects a valid token).
    pub async fn find_token(
        &self,
        plain_text_token: &str,
    ) -> laravel::Result<Option<PersonalAccessToken>> {
        let Some((id, secret)) = plain_text_token.split_once('|') else {
            return Ok(None);
        };
        let Ok(id) = id.parse::<i64>() else {
            return Ok(None);
        };
        let Some(mut token) = PersonalAccessToken::find(id).await? else {
            return Ok(None);
        };
        if !verify_hash(&token.token, secret) || token.is_expired() {
            return Ok(None);
        }
        let _ = update!(token { last_used_at: Timestamp::now() }).await;
        Ok(Some(token))
    }

    /// Revoke one token.
    pub async fn revoke(&self, token: PersonalAccessToken) -> laravel::Result<()> {
        token.delete().await?;
        Ok(())
    }

    /// Revoke every token belonging to a user. Returns how many were revoked.
    pub async fn revoke_all_for<U: Authenticatable>(&self, user: &U) -> laravel::Result<u64> {
        Ok(PersonalAccessToken::query()
            .filter(
                PersonalAccessToken::tokenable_type
                    .eq(std::any::type_name::<U>().to_owned())
                    & PersonalAccessToken::tokenable_id.eq(id_string(&user.auth_id())),
            )
            .delete()
            .await?)
    }

    /// Delete every expired token. Returns how many were deleted.
    pub async fn prune_expired(&self) -> laravel::Result<u64> {
        Ok(PersonalAccessToken::query()
            .filter(PersonalAccessToken::expires_at.lt(Timestamp::now()))
            .delete()
            .await?)
    }
}

/// A 40-character random secret, like Laravel Sanctum's.
fn generate_secret() -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(40)
        .map(char::from)
        .collect()
}

/// The SHA-256 hex of a token secret — what the database stores.
fn hash_secret(secret: &str) -> String {
    let digest = Sha256::digest(secret.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Whether `secret` hashes to the stored hash, in constant time.
fn verify_hash(stored: &str, secret: &str) -> bool {
    stored
        .as_bytes()
        .ct_eq(hash_secret(secret).as_bytes())
        .unwrap_u8()
        == 1
}

/// Serialize a user id the way the framework's session stores it: a
/// plain string for string ids, JSON for anything else.
fn id_string<Id: Serialize>(id: &Id) -> String {
    match serde_json::to_value(id) {
        Ok(serde_json::Value::String(id)) => id,
        Ok(id) => id.to_string(),
        Err(_) => String::new(),
    }
}

/// Parse an id back from [`id_string`]: JSON first, then a bare string.
pub(crate) fn id_from_string<Id: DeserializeOwned>(value: &str) -> laravel::Result<Id> {
    match serde_json::from_str(value) {
        Ok(id) => Ok(id),
        Err(_) => Ok(serde_json::from_value(serde_json::Value::String(
            value.to_owned(),
        ))?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_is_40_alphanumeric_chars() {
        let secret = generate_secret();
        assert_eq!(secret.len(), 40);
        assert!(secret.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(secret, generate_secret(), "secrets are random");
    }

    #[test]
    fn hash_and_verify_round_trip() {
        let hash = hash_secret("correct horse battery staple");
        assert_eq!(hash.len(), 64);
        assert!(verify_hash(&hash, "correct horse battery staple"));
        assert!(!verify_hash(&hash, "wrong"));
        assert!(!verify_hash(&hash, ""));
        assert!(!verify_hash("short", "correct horse battery staple"));
    }

    #[test]
    fn id_string_round_trip() {
        assert_eq!(id_string(&42i64), "42");
        assert_eq!(id_string(&"abc".to_owned()), "abc");
        assert_eq!(id_from_string::<i64>("42").unwrap(), 42);
        assert_eq!(id_from_string::<String>("abc").unwrap(), "abc");
        // a string id that looks numeric stays a string
        assert_eq!(id_from_string::<String>("42").unwrap(), "42");
    }
}
