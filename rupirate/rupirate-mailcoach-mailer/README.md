# rupirate-mailcoach-mailer

Transactional mail through Mailcoach, for Laravel Rust.
A port of `spatie/laravel-mailcoach-mailer`.

## Install

```toml
[dependencies]
rupirate-mailcoach-mailer = "0.1"
```

```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_mailcoach_mailer::MailcoachMailerServiceProvider);
})
```

## Usage

Send any mailable through Mailcoach with `.mailer("mailcoach")`, or
make it the default mailer (`MAIL_MAILER=mailcoach`):

```rust
use laravel::mail::Mail;

Mail::to("john@example.com")
    .mailer("mailcoach")
    .send(OrderShippedMail { order })
    .await?;
```

Use a saved Mailcoach template instead of the mailable's own HTML by
attaching `MailcoachOptions` to the message:

```rust
use rupirate_mailcoach_mailer::MailcoachOptions;

MailMessage::new()
    .subject("Welcome!")
    .with(MailcoachOptions {
        mail_name: Some("welcome".into()),
        ..Default::default()
    })
```

`MailcoachOptions` also supports `fake: true` (log without sending),
`store: false` (skip the transactional log), and `mailer` (the
Mailcoach mailer to send with).

## Commands

- `mailcoach-mailer:send-test <email>` — send a test mail through Mailcoach.

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `MAILCOACH_DOMAIN` | _(empty)_ | Mailcoach domain, e.g. `my-app.mailcoach.app` |
| `MAILCOACH_API_TOKEN` | _(empty)_ | Mailcoach API token |
| `MAILCOACH_API_BASE_URL` | _(empty)_ | Full base URL of a self-hosted Mailcoach (overrides the domain) |

Mails are posted to `{base}/api/transactional-mails/send` with the
token as a bearer token. A successful send returns the send UUID.
