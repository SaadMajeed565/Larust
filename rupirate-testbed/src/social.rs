use laravel::auth::social::{self, Driver, Profile, Tokens};
use laravel::config::Section;
use serde_json::Value;

/// Configuration for the local mock OAuth provider (fake credentials only).
#[derive(Debug, Clone, Section)]
pub struct MockOAuthConfig {
    #[env("MOCK_OAUTH_URL", default = "http://127.0.0.1:18080")]
    pub url: String,
    #[env("MOCK_OAUTH_CLIENT_ID", default = "testbed-client")]
    pub client_id: String,
    #[env("MOCK_OAUTH_CLIENT_SECRET", default = "testbed-secret")]
    pub client_secret: String,
}

/// OAuth driver for the local mock provider. The mock server lives in
/// services/mock-oauth.py and returns a fixed fake user for any code.
pub struct MockDriver {
    pub url: String,
}

impl Driver for MockDriver {
    fn authorize_url(&self) -> String {
        format!("{}/oauth/authorize", self.url)
    }

    fn token_url(&self) -> String {
        format!("{}/oauth/token", self.url)
    }

    fn scopes(&self) -> &[&str] {
        &["openid", "profile", "email"]
    }

    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, social::Error> {
        tokens.user_info(format!("{}/oauth/userinfo", self.url)).await
    }
}

/// The socialite package's mock driver is the same mock server; its
/// `mock` driver is registered in app.rs from this config.
pub fn mock_user_from_raw(raw: &Value) -> Profile {
    Profile {
        id: raw["sub"].as_str().unwrap_or_default().to_owned(),
        name: raw["name"].as_str().map(str::to_owned),
        nickname: raw["preferred_username"].as_str().map(str::to_owned),
        email: raw["email"].as_str().map(|address| social::Email {
            address: address.to_owned(),
            verified: raw["email_verified"].as_bool().unwrap_or(false),
        }),
        avatar: raw["picture"].as_str().map(str::to_owned),
        raw: raw.clone(),
    }
}
