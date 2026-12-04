//! The `Sanctum` service: personal access tokens.
//!
//! A token's plaintext is `{id}|{secret}`. Only the SHA-256 hash of the
//! secret is stored, so a leaked database never reveals a usable token,
//! and the plaintext is shown exactly once, when the token is created.
//! The guard ([`crate::SanctumGuard`]) and the abilities middleware
//! ([`crate::CheckAbilities`]) build on this service.

use rand::distr::Alphanumeric;
use rand::Rng;
use serde::de::DeserializeOwned;
use serde::Serialize;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use laravel::auth::Authenticatable;
use laravel::context;
use laravel::model::{create, update};
use laravel::time::{Span, Timestamp};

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
    /// authenticated one. Expiry is re-checked on every call: the guard
    /// validated it at auth time, but the token may have expired since,
    /// and a caller must never be handed a dead token.
    pub async fn current_token(&self) -> laravel::Result<Option<PersonalAccessToken>> {
        match Self::current_token_id() {
            Some(id) => {
                let token = PersonalAccessToken::find(id).await?;
                Ok(token.filter(|token| !token.is_expired()))
            }
            None => Ok(None),
        }
    }

    /// Create a token for a user. `abilities` are names like `["read",
    /// "write"]`, or `["*"]` for every ability. `expires_at` overrides
    /// the configured `SANCTUM_EXPIRATION` (minutes); `None` means the
    /// configured default, or no expiry when that is `0`.
    ///
    /// Inputs are validated: the name is capped at 255 characters,
    /// at most 100 abilities, each at most 255 characters and never
    /// empty. Abilities are stored verbatim — exact, case-sensitive
    /// strings, so `"read"`, `"Read"` and `"read "` are three different
    /// abilities. Never pass user input through as abilities.
    pub async fn create_token<U: Authenticatable>(
        &self,
        user: &U,
        name: &str,
        abilities: &[&str],
        expires_at: Option<Timestamp>,
    ) -> laravel::Result<NewAccessToken> {
        validate_token_inputs(name, abilities)?;
        let secret = generate_secret();
        let expires_at = match expires_at {
            Some(at) => Some(at),
            None if self.config.expiration_minutes > 0 => {
                Some(expiry_from_now(self.config.expiration_minutes)?)
            }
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
        log::info!(
            "sanctum: token {} created for {} id {} (name {:?})",
            token.id,
            std::any::type_name::<U>(),
            token.tokenable_id,
            name
        );
        Ok(NewAccessToken {
            plain_text_token: format!("{}|{}", token.id, secret),
            token,
        })
    }

    /// Find the token a plaintext token names, or `None` when the id is
    /// unknown, the secret does not match, or the token has expired.
    /// A found token's `last_used_at` is refreshed (best effort — a
    /// failed refresh never rejects a valid token), unless the
    /// `refresh_last_used_at` config is off. Failures are logged
    /// (warn) with the token id and the reason — never the secret —
    /// so a leaked token being probed is detectable; successes log at
    /// debug so normal traffic stays quiet.
    pub async fn find_token(
        &self,
        plain_text_token: &str,
    ) -> laravel::Result<Option<PersonalAccessToken>> {
        // A real token is `{id}|{secret}` — a few digits, a `|`, and
        // 40 secret characters. Anything longer cannot be one of ours,
        // so it is rejected before the hash (and before the database
        // lookup) instead of hashing an unbounded attacker string.
        if plain_text_token.len() > MAX_PLAIN_TEXT_TOKEN_LEN {
            log::debug!("sanctum: bearer token over {MAX_PLAIN_TEXT_TOKEN_LEN} chars rejected");
            return Ok(None);
        }
        let Some((id, secret)) = plain_text_token.split_once('|') else {
            return Ok(None);
        };
        let Ok(id) = id.parse::<i64>() else {
            return Ok(None);
        };
        let Some(mut token) = PersonalAccessToken::find(id).await? else {
            log::warn!("sanctum: authentication failed for unknown token id {id}");
            return Ok(None);
        };
        if !verify_hash(&token.token, secret) {
            log::warn!("sanctum: authentication failed for token {id} (wrong secret)");
            return Ok(None);
        }
        if token.is_expired() {
            log::warn!("sanctum: authentication failed for token {id} (expired)");
            return Ok(None);
        }
        if self.config.refresh_last_used_at {
            let _ = update!(token {
                last_used_at: Timestamp::now()
            })
            .await;
        }
        log::debug!("sanctum: token {id} authenticated");
        Ok(Some(token))
    }

    /// Revoke one token.
    pub async fn revoke(&self, token: PersonalAccessToken) -> laravel::Result<()> {
        let id = token.id;
        token.delete().await?;
        log::info!("sanctum: token {id} revoked");
        Ok(())
    }

    /// Revoke every token belonging to a user. Returns how many were revoked.
    pub async fn revoke_all_for<U: Authenticatable>(&self, user: &U) -> laravel::Result<u64> {
        let count = PersonalAccessToken::query()
            .filter(
                PersonalAccessToken::tokenable_type.eq(std::any::type_name::<U>().to_owned())
                    & PersonalAccessToken::tokenable_id.eq(id_string(&user.auth_id())),
            )
            .delete()
            .await?;
        log::info!(
            "sanctum: revoked {count} token(s) for {} id {}",
            std::any::type_name::<U>(),
            id_string(&user.auth_id())
        );
        Ok(count)
    }

    /// Every token belonging to a user, oldest first. The rows carry
    /// only the stored hash, never the plaintext, so they are safe to
    /// show to the user — this is how an operator finds the leaked
    /// token to revoke, instead of nuking all of the user's tokens.
    pub async fn list_tokens_for<U: Authenticatable>(
        &self,
        user: &U,
    ) -> laravel::Result<Vec<PersonalAccessToken>> {
        PersonalAccessToken::query()
            .filter(
                PersonalAccessToken::tokenable_type.eq(std::any::type_name::<U>().to_owned())
                    & PersonalAccessToken::tokenable_id.eq(id_string(&user.auth_id())),
            )
            .order_by(PersonalAccessToken::id.asc())
            .get()
            .await
    }

    /// Revoke one of a user's tokens by id. Scoped to the user, so it
    /// cannot touch another user's token. Returns whether a token was
    /// revoked.
    pub async fn revoke_for_user<U: Authenticatable>(
        &self,
        user: &U,
        token_id: i64,
    ) -> laravel::Result<bool> {
        let deleted = PersonalAccessToken::query()
            .filter(
                PersonalAccessToken::id.eq(token_id)
                    & PersonalAccessToken::tokenable_type.eq(std::any::type_name::<U>().to_owned())
                    & PersonalAccessToken::tokenable_id.eq(id_string(&user.auth_id())),
            )
            .delete()
            .await?;
        if deleted > 0 {
            log::info!(
                "sanctum: token {token_id} revoked for {} id {}",
                std::any::type_name::<U>(),
                id_string(&user.auth_id())
            );
        }
        Ok(deleted > 0)
    }

    /// Revoke every token stored under a given type name and id — the
    /// escape hatch for tokens orphaned by a user-model move (the
    /// stored type name no longer matches the model's current path)
    /// or by a deleted user. Prefer `revoke_all_for` when the user
    /// object still exists.
    pub async fn revoke_all_for_type(
        &self,
        tokenable_type: &str,
        tokenable_id: &str,
    ) -> laravel::Result<u64> {
        let count = PersonalAccessToken::query()
            .filter(
                PersonalAccessToken::tokenable_type.eq(tokenable_type.to_owned())
                    & PersonalAccessToken::tokenable_id.eq(tokenable_id.to_owned()),
            )
            .delete()
            .await?;
        log::info!("sanctum: revoked {count} token(s) for {tokenable_type} id {tokenable_id}");
        Ok(count)
    }

    /// Delete every expired token. Returns how many were deleted.
    pub async fn prune_expired(&self) -> laravel::Result<u64> {
        let pruned = PersonalAccessToken::query()
            .filter(PersonalAccessToken::expires_at.lt(Timestamp::now()))
            .delete()
            .await?;
        log::info!("sanctum: pruned {pruned} expired token(s)");
        Ok(pruned)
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

/// Limits for `create_token` inputs. Names and abilities are stored
/// verbatim, so these caps keep a programming error from writing an
/// unbounded row.
const MAX_TOKEN_NAME_LEN: usize = 255;
const MAX_ABILITIES: usize = 100;
const MAX_ABILITY_LEN: usize = 255;

/// The longest bearer token `find_token` will hash. A real token is
/// `{id}|{secret}` — a few digits, a `|`, and 40 secret characters.
const MAX_PLAIN_TEXT_TOKEN_LEN: usize = 256;

fn validate_token_inputs(name: &str, abilities: &[&str]) -> laravel::Result<()> {
    if name.len() > MAX_TOKEN_NAME_LEN {
        return Err(laravel::Error::msg(format!(
            "token name is too long ({} chars, max {MAX_TOKEN_NAME_LEN})",
            name.len()
        )));
    }
    if abilities.len() > MAX_ABILITIES {
        return Err(laravel::Error::msg(format!(
            "too many abilities ({} given, max {MAX_ABILITIES})",
            abilities.len()
        )));
    }
    for ability in abilities {
        if ability.is_empty() {
            return Err(laravel::Error::msg("abilities must not be empty strings"));
        }
        if ability.len() > MAX_ABILITY_LEN {
            return Err(laravel::Error::msg(format!(
                "ability is too long ({} chars, max {MAX_ABILITY_LEN})",
                ability.len()
            )));
        }
    }
    Ok(())
}

/// `now + minutes`, or an error when the result is out of range.
/// The `u64` config value is converted checked (a cast would wrap
/// negative past `i64::MAX`), the span is built checked (`Span::
/// minutes` panics outside ±10,518,456,960), and the addition is
/// checked too (jiff panics on overflow) — so an absurd
/// `SANCTUM_EXPIRATION` fails the call with a clear error, never a
/// 500.
fn expiry_from_now(minutes: u64) -> laravel::Result<Timestamp> {
    let minutes = i64::try_from(minutes)
        .map_err(|_| laravel::Error::msg("SANCTUM_EXPIRATION is too large"))?;
    let span = Span::new()
        .try_minutes(minutes)
        .map_err(|_| laravel::Error::msg("SANCTUM_EXPIRATION is too large"))?;
    Timestamp::now()
        .checked_add(span)
        .map_err(|_| laravel::Error::msg("SANCTUM_EXPIRATION is too large"))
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
