# rupirate-mailcoach-sdk

Mailcoach API client for Laravel Rust. A port of `spatie/mailcoach-sdk-php`.

## Install

```toml
[dependencies]
rupirate-mailcoach-sdk = "0.1"
```

```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_mailcoach_sdk::MailcoachSdkServiceProvider);
})
```

## Usage

Inject `Mailcoach` wherever it is needed, or build one directly:

```rust
use rupirate_mailcoach_sdk::Mailcoach;

let mailcoach = Mailcoach::new("api-token", "https://my-app.mailcoach.app/api");

// Email lists
let lists = mailcoach.email_lists().await?;
let list = mailcoach.email_list("list-uuid").await?;
let list = mailcoach.create_email_list(serde_json::json!({ "name": "Newsletter" })).await?;

// Subscribers
let subscribers = mailcoach.subscribers("list-uuid").await?;
let subscriber = mailcoach.create_subscriber("list-uuid", serde_json::json!({
    "email": "john@example.com",
    "first_name": "John",
})).await?;
mailcoach.confirm_subscriber("subscriber-uuid").await?;
mailcoach.add_tags("subscriber-uuid", &["newsletter"]).await?;

// Campaigns
let campaign = mailcoach.create_campaign(serde_json::json!({
    "email_list_uuid": "list-uuid",
    "name": "November newsletter",
    "subject": "News from us",
})).await?;
mailcoach.send_test_campaign(&campaign.uuid, "john@example.com").await?;
mailcoach.send_campaign(&campaign.uuid).await?;

// Automations
mailcoach.trigger_automation("automation-uuid", &["subscriber-uuid"]).await?;
```

List endpoints return `Paginated<T>` (`data` + `links.next` + `meta`);
follow the next page with `mailcoach.next_page(&page).await?`.

Works with both Mailcoach Cloud and self-hosted Mailcoach v6+.

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `MAILCOACH_URL` | _(empty)_ | Mailcoach API base URL, e.g. `https://my-app.mailcoach.app/api` |
| `MAILCOACH_API_TOKEN` | _(empty)_ | Mailcoach API token |
