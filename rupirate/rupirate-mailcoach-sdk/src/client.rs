//! The Mailcoach API client.

use laravel::http::client;
use serde_json::Value;

use crate::resources::{Campaign, EmailList, Paginated, Single, Subscriber};

/// A client for the Mailcoach API, in the shape of
/// Spatie's `mailcoach-sdk-php`.
///
/// Create one with the API token and the API base URL
/// (`https://<team>.mailcoach.app/api` for Mailcoach Cloud):
///
/// ```ignore
/// let mailcoach = Mailcoach::new("token", "https://my-app.mailcoach.app/api");
/// let lists = mailcoach.email_lists().await?;
/// ```
pub struct Mailcoach {
    token: String,
    base_url: String,
}

impl Mailcoach {
    pub fn new(token: impl Into<String>, base_url: impl Into<String>) -> Self {
        Self {
            token: token.into(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }

    fn url(&self, path: &str) -> Result<String, laravel::Error> {
        if self.token.is_empty() {
            return Err(laravel::Error::msg(
                "Mailcoach API token is not configured (MAILCOACH_API_TOKEN)",
            ));
        }
        if self.base_url.is_empty() {
            return Err(laravel::Error::msg(
                "Mailcoach API URL is not configured (MAILCOACH_URL)",
            ));
        }
        Ok(format!(
            "{}/{}",
            self.base_url,
            path.trim_start_matches('/')
        ))
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> laravel::Result<T> {
        let response = client::get(self.url(path)?)
            .token(&self.token)
            .send()
            .await
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        let response = response
            .ensure_successful()
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        response
            .json::<T>()
            .map_err(|e| laravel::Error::msg(e.to_string()))
    }

    async fn send_json<T: serde::de::DeserializeOwned>(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> laravel::Result<T> {
        let mut request = match method {
            "POST" => client::post(self.url(path)?),
            "PUT" => client::put(self.url(path)?),
            "PATCH" => client::patch(self.url(path)?),
            "DELETE" => client::delete(self.url(path)?),
            _ => return Err(laravel::Error::msg(format!("Unsupported method {method}"))),
        };
        request = request.token(&self.token);
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = request
            .send()
            .await
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        let response = response
            .ensure_successful()
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        response
            .json::<T>()
            .map_err(|e| laravel::Error::msg(e.to_string()))
    }

    /// Follow a `Paginated` response's `links.next` URL.
    pub async fn next_page<T: serde::de::DeserializeOwned + Default>(
        &self,
        page: &Paginated<T>,
    ) -> laravel::Result<Option<Paginated<T>>> {
        let Some(next) = page.next_url() else {
            return Ok(None);
        };
        let response = client::get(next.to_string())
            .token(&self.token)
            .send()
            .await
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        let response = response
            .ensure_successful()
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        Ok(Some(
            response
                .json::<Paginated<T>>()
                .map_err(|e| laravel::Error::msg(e.to_string()))?,
        ))
    }

    // -- Email lists ------------------------------------------------------

    /// All email lists.
    pub async fn email_lists(&self) -> laravel::Result<Paginated<EmailList>> {
        self.get("email-lists").await
    }

    /// One email list by UUID.
    pub async fn email_list(&self, uuid: &str) -> laravel::Result<EmailList> {
        let single: Single<EmailList> = self.get(&format!("email-lists/{uuid}")).await?;
        Ok(single.data)
    }

    /// Create an email list. `fields` is the JSON body, e.g.
    /// `{"name": "Newsletter"}`.
    pub async fn create_email_list(&self, fields: Value) -> laravel::Result<EmailList> {
        let single: Single<EmailList> = self.send_json("POST", "email-lists", Some(fields)).await?;
        Ok(single.data)
    }

    /// Update an email list by UUID.
    pub async fn update_email_list(&self, uuid: &str, fields: Value) -> laravel::Result<EmailList> {
        let single: Single<EmailList> = self
            .send_json("PUT", &format!("email-lists/{uuid}"), Some(fields))
            .await?;
        Ok(single.data)
    }

    /// Delete an email list by UUID.
    pub async fn delete_email_list(&self, uuid: &str) -> laravel::Result<()> {
        let _: Value = self
            .send_json("DELETE", &format!("email-lists/{uuid}"), None)
            .await?;
        Ok(())
    }

    // -- Subscribers ------------------------------------------------------

    /// All subscribers of an email list.
    pub async fn subscribers(&self, list_uuid: &str) -> laravel::Result<Paginated<Subscriber>> {
        self.get(&format!("email-lists/{list_uuid}/subscribers"))
            .await
    }

    /// One subscriber by UUID.
    pub async fn subscriber(&self, uuid: &str) -> laravel::Result<Subscriber> {
        let single: Single<Subscriber> = self.get(&format!("subscribers/{uuid}")).await?;
        Ok(single.data)
    }

    /// Subscribe (or update) an address on a list. `fields` needs at least
    /// `{"email": "..."}`.
    pub async fn create_subscriber(
        &self,
        list_uuid: &str,
        fields: Value,
    ) -> laravel::Result<Subscriber> {
        let single: Single<Subscriber> = self
            .send_json(
                "POST",
                &format!("email-lists/{list_uuid}/subscribers"),
                Some(fields),
            )
            .await?;
        Ok(single.data)
    }

    /// Update a subscriber by UUID.
    pub async fn update_subscriber(
        &self,
        uuid: &str,
        fields: Value,
    ) -> laravel::Result<Subscriber> {
        let single: Single<Subscriber> = self
            .send_json("PATCH", &format!("subscribers/{uuid}"), Some(fields))
            .await?;
        Ok(single.data)
    }

    /// Confirm a subscriber by UUID.
    pub async fn confirm_subscriber(&self, uuid: &str) -> laravel::Result<Subscriber> {
        let single: Single<Subscriber> = self
            .send_json("POST", &format!("subscribers/{uuid}/confirm"), None)
            .await?;
        Ok(single.data)
    }

    /// Unsubscribe a subscriber by UUID.
    pub async fn unsubscribe_subscriber(&self, uuid: &str) -> laravel::Result<Subscriber> {
        let single: Single<Subscriber> = self
            .send_json("POST", &format!("subscribers/{uuid}/unsubscribe"), None)
            .await?;
        Ok(single.data)
    }

    /// Resubscribe a subscriber by UUID.
    pub async fn resubscribe_subscriber(&self, uuid: &str) -> laravel::Result<Subscriber> {
        let single: Single<Subscriber> = self
            .send_json("POST", &format!("subscribers/{uuid}/resubscribe"), None)
            .await?;
        Ok(single.data)
    }

    /// Delete a subscriber by UUID.
    pub async fn delete_subscriber(&self, uuid: &str) -> laravel::Result<()> {
        let _: Value = self
            .send_json("DELETE", &format!("subscribers/{uuid}"), None)
            .await?;
        Ok(())
    }

    /// Add tags to a subscriber.
    pub async fn add_tags(&self, uuid: &str, tags: &[&str]) -> laravel::Result<Subscriber> {
        let single: Single<Subscriber> = self
            .send_json(
                "POST",
                &format!("subscribers/{uuid}/add-tags"),
                Some(serde_json::json!({ "tags": tags })),
            )
            .await?;
        Ok(single.data)
    }

    /// Remove tags from a subscriber.
    pub async fn remove_tags(&self, uuid: &str, tags: &[&str]) -> laravel::Result<Subscriber> {
        let single: Single<Subscriber> = self
            .send_json(
                "POST",
                &format!("subscribers/{uuid}/remove-tags"),
                Some(serde_json::json!({ "tags": tags })),
            )
            .await?;
        Ok(single.data)
    }

    // -- Campaigns --------------------------------------------------------

    /// All campaigns.
    pub async fn campaigns(&self) -> laravel::Result<Paginated<Campaign>> {
        self.get("campaigns").await
    }

    /// One campaign by UUID.
    pub async fn campaign(&self, uuid: &str) -> laravel::Result<Campaign> {
        let single: Single<Campaign> = self.get(&format!("campaigns/{uuid}")).await?;
        Ok(single.data)
    }

    /// Create a campaign draft. `fields` needs at least
    /// `{"email_list_uuid": "...", "name": "..."}`.
    pub async fn create_campaign(&self, fields: Value) -> laravel::Result<Campaign> {
        let single: Single<Campaign> = self.send_json("POST", "campaigns", Some(fields)).await?;
        Ok(single.data)
    }

    /// Update a campaign draft by UUID.
    pub async fn update_campaign(&self, uuid: &str, fields: Value) -> laravel::Result<Campaign> {
        let single: Single<Campaign> = self
            .send_json("PUT", &format!("campaigns/{uuid}"), Some(fields))
            .await?;
        Ok(single.data)
    }

    /// Send a test of a campaign to an email address.
    pub async fn send_test_campaign(&self, uuid: &str, email: &str) -> laravel::Result<()> {
        let _: Value = self
            .send_json(
                "POST",
                &format!("campaigns/{uuid}/send-test"),
                Some(serde_json::json!({ "email": email })),
            )
            .await?;
        Ok(())
    }

    /// Send a campaign to its real audience.
    pub async fn send_campaign(&self, uuid: &str) -> laravel::Result<()> {
        let _: Value = self
            .send_json("POST", &format!("campaigns/{uuid}/send"), None)
            .await?;
        Ok(())
    }

    // -- Automations ------------------------------------------------------

    /// Trigger an automation for the given subscriber UUIDs.
    pub async fn trigger_automation(
        &self,
        uuid: &str,
        subscriber_uuids: &[&str],
    ) -> laravel::Result<()> {
        let _: Value = self
            .send_json(
                "POST",
                &format!("automations/{uuid}/trigger"),
                Some(serde_json::json!({ "subscribers": subscriber_uuids })),
            )
            .await?;
        Ok(())
    }
}
