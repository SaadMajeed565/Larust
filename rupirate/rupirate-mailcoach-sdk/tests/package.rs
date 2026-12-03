use laravel::http::client;
use laravel::Application;
use rupirate_mailcoach_sdk::{Mailcoach, MailcoachSdkServiceProvider, Paginated, Subscriber};
use serde_json::json;

/// Minimal test application: testing env, Mailcoach credentials, and
/// the SDK provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("MAILCOACH_URL", "https://my-app.mailcoach.app/api")
        .with_env("MAILCOACH_API_TOKEN", "test-token")
        .with_providers(|providers| {
            providers.add(MailcoachSdkServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn email_lists_are_paginated(app: Application) {
    let _http = client::fake().with(
        "my-app.mailcoach.app/*",
        client::response().json(json!({
            "data": [
                { "uuid": "list-1", "name": "Newsletter" },
                { "uuid": "list-2", "name": "Product updates" }
            ],
            "links": { "next": "https://my-app.mailcoach.app/api/email-lists?page=2" },
            "meta": { "current_page": 1, "last_page": 2, "per_page": 15, "total": 16 }
        })),
    );

    let mailcoach = app.resolve::<Mailcoach>().await;
    let lists = mailcoach.email_lists().await.unwrap();
    assert_eq!(lists.data.len(), 2);
    assert_eq!(lists.data[0].name, "Newsletter");
    assert_eq!(lists.meta.total, 16);
    assert_eq!(
        lists.next_url(),
        Some("https://my-app.mailcoach.app/api/email-lists?page=2")
    );
}

#[laravel::test(app = create)]
async fn create_and_fetch_subscriber(app: Application) {
    let _http = client::fake().with(
        "my-app.mailcoach.app/*",
        client::response().json(json!({
            "data": {
                "uuid": "sub-1",
                "email": "john@example.com",
                "first_name": "John",
                "status": "subscribed",
                "tags": ["newsletter"]
            }
        })),
    );

    let mailcoach = app.resolve::<Mailcoach>().await;
    let subscriber = mailcoach
        .create_subscriber(
            "list-1",
            json!({ "email": "john@example.com", "first_name": "John" }),
        )
        .await
        .unwrap();
    assert_eq!(subscriber.email, "john@example.com");
    assert_eq!(subscriber.status.as_deref(), Some("subscribed"));
    assert_eq!(subscriber.tags, vec!["newsletter"]);

    let fetched = mailcoach.subscriber("sub-1").await.unwrap();
    assert_eq!(fetched.uuid, "sub-1");
}

#[laravel::test(app = create)]
async fn campaign_lifecycle(app: Application) {
    let _http = client::fake().with(
        "my-app.mailcoach.app/*",
        client::response().json(json!({
            "data": {
                "uuid": "camp-1",
                "name": "November newsletter",
                "subject": "News from us",
                "status": "draft"
            }
        })),
    );

    let mailcoach = app.resolve::<Mailcoach>().await;
    let campaign = mailcoach
        .create_campaign(json!({
            "email_list_uuid": "list-1",
            "name": "November newsletter",
            "subject": "News from us"
        }))
        .await
        .unwrap();
    assert_eq!(campaign.name, "November newsletter");
    assert_eq!(campaign.status.as_deref(), Some("draft"));

    // Test-send and send both complete without error against the fake.
    mailcoach
        .send_test_campaign("camp-1", "john@example.com")
        .await
        .unwrap();
    mailcoach.send_campaign("camp-1").await.unwrap();
}

#[test]
fn pagination_next_url_is_none_without_link() {
    let page: Paginated<Subscriber> = Paginated::default();
    assert!(page.next_url().is_none());
    assert!(page.data.is_empty());
}
