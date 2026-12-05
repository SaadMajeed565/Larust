//! The Facebook driver: OAuth login with a Facebook account.
//!
//! Set `FACEBOOK_CLIENT_ID`, `FACEBOOK_CLIENT_SECRET`, and
//! `FACEBOOK_REDIRECT_URI` in the environment, then send users to
//! `/auth/facebook`.

use laravel::auth::social::{Driver, Email, Error, Profile, Tokens};
use laravel::http::client::Client;
use serde_json::Value;

/// The Facebook Graph API version every URL in this driver pins.
/// Meta removes old versions on a public clock (v19.0 went in May
/// 2026), so the pin lives in one place and the tests assert it, the
/// next sunset should break a test, not a login.
pub const GRAPH_API_VERSION: &str = "v26.0";

/// Facebook login, through the Graph API.
#[derive(Debug, Clone, Copy, Default)]
pub struct Facebook;

impl Driver for Facebook {
    fn authorize_url(&self) -> String {
        format!("https://www.facebook.com/{GRAPH_API_VERSION}/dialog/oauth")
    }

    fn token_url(&self) -> String {
        format!("https://graph.facebook.com/{GRAPH_API_VERSION}/oauth/access_token")
    }

    fn scopes(&self) -> &[&str] {
        &["email", "public_profile"]
    }

    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, Error> {
        // Facebook's `/me` isn't an OpenID Connect userinfo endpoint,
        // it answers `id`, `name`, `email`, and `picture.data.url`, so
        // it is read directly instead of through `Tokens::user_info`.
        // The provider client follows no redirects, like the
        // framework's token exchange: credentials only reach the
        // provider.
        let claims: Value = Client::for_provider()
            .get(format!(
                "https://graph.facebook.com/{GRAPH_API_VERSION}/me?fields=id,name,email,picture.type(large)"
            ))
            .token(tokens.access_token())
            .accept_json()
            .ensure_successful()
            .send()
            .await
            .and_then(|response| response.json())
            .map_err(|error| {
                Error::Provider(format!("couldn't fetch Facebook's user info: {error}"))
            })?;
        if !claims.is_object() {
            return Err(Error::Provider(
                "Facebook's user info isn't a JSON object".into(),
            ));
        }

        let id = claims
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let avatar = claims
            .get("picture")
            .and_then(|picture| picture.get("data"))
            .and_then(|data| data.get("url"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        Ok(Profile {
            id,
            name: claims
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_owned),
            nickname: None,
            // Facebook's `/me` response carries no `email_verified`
            // field, so nothing here attests the address. Mark it
            // unverified and let the app decide: `verified_email()`
            // filters it out, so a Facebook login never links an
            // account by email on its own. (Facebook does require
            // email confirmation at signup, but that is the account
            // process, not an attestation in this response.)
            email: claims
                .get("email")
                .and_then(Value::as_str)
                .map(|address| Email {
                    address: address.to_owned(),
                    verified: false,
                }),
            avatar,
            raw: claims,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facebook_endpoints() {
        let driver = Facebook;
        assert_eq!(GRAPH_API_VERSION, "v26.0");
        assert_eq!(
            driver.authorize_url(),
            "https://www.facebook.com/v26.0/dialog/oauth"
        );
        assert_eq!(
            driver.token_url(),
            "https://graph.facebook.com/v26.0/oauth/access_token"
        );
        assert_eq!(driver.scopes(), ["email", "public_profile"]);
    }
}
