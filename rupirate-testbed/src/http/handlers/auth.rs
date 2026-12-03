use laravel::auth::Auth;
use laravel::auth::social::{self, Provider};
use laravel::hash::Password;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use laravel::view::View;
use rupirate_suspicious_login::{LoginContext, SuspiciousLogin};
use tracing::info;

use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    pub email: String,
    #[validate(required)]
    pub password: Password,
    #[serde(default)]
    pub remember: bool,
}

#[laravel::input(fills = User)]
#[validate(anyone)]
pub struct Register {
    #[validate(required, max_length(255))]
    pub name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    pub email: String,
    #[validate(required)]
    pub password: Password,
}

pub async fn login_form() -> View {
    view("auth.login", ())
}

pub async fn register_form() -> View {
    view("auth.register", ())
}

/// Log in, then run the suspicious-login check on the request context.
pub async fn login(
    auth: Auth<User>,
    suspicious: Inject<SuspiciousLogin>,
    input: ValidRequest<Login>,
) -> laravel::Result<Redirect> {
    let (form, request) = input.into_parts();
    let user = auth
        .attempt(&form.email, &form.password)
        .remember(form.remember)
        .await?;
    let verdict =
        suspicious.check_and_record(&user.id.to_string(), &LoginContext::from_request(&request));
    if verdict.is_suspicious() {
        info!(user_id = user.id, reason = verdict.reason(), "suspicious login");
    }
    Ok(Redirect::to("/dashboard"))
}

pub async fn register(auth: Auth<User>, Valid(input): Valid<Register>) -> laravel::Result<Redirect> {
    let user = create!(User {
        email_verified_at: laravel::now(),
        ..input
    })
    .await?;
    auth.login(&user).await?;
    // Start the onboarding workflow (welcome mail now, tips after 3 days).
    crate::workflows::OnboardUser { user_id: user.id }
        .start()
        .await?;
    Ok(Redirect::to("/dashboard"))
}

pub async fn logout(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;
    Ok(Redirect::to("/"))
}

/// Redirect to the OAuth provider (framework social flow). `social::redirect`
/// is a plain function, not a handler, so it needs this wrapper.
pub async fn social_redirect(
    Params(provider): Params<Provider>,
) -> laravel::Result<Redirect> {
    social::redirect(provider)
}

/// Social login callback (framework flow): find-or-create by provider id,
/// link by verified email, log in. The mock provider is at
/// /login/mock/redirect -> mock OAuth server -> /login/mock/callback.
pub async fn social_callback(
    Params(provider): Params<Provider>,
    auth: Auth<User>,
) -> laravel::Result<Redirect> {
    let profile = social::user(provider).await?;

    if let Some(user) = User::first_where(
        User::provider.eq(profile.provider.as_str())
            & User::provider_id.eq(&profile.id),
    )
    .await?
    {
        auth.login(&user).await?;
        return Ok(Redirect::to("/dashboard"));
    }

    let Some(email) = profile.verified_email() else {
        return Ok(Redirect::to("/login"));
    };

    if let Some(mut user) = User::first_where(User::email.eq(email)).await? {
        if user.provider.is_none() {
            update!(user { provider: profile.provider.as_str(), provider_id: &profile.id }).await?;
        }
        auth.login(&user).await?;
        return Ok(Redirect::to("/dashboard"));
    }

    let user = create!(User {
        name: profile.name.as_deref().unwrap_or(email),
        email,
        email_verified_at: laravel::now(),
        provider: profile.provider.as_str(),
        provider_id: &profile.id,
        password: format!("social-{}-{}", profile.provider, profile.id),
    })
    .await?;
    auth.login(&user).await?;
    Ok(Redirect::to("/dashboard"))
}
