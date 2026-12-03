//! Resources returned by the Mailcoach API: email lists, subscribers,
//! and campaigns. Unknown fields are kept in `extra` so the API can grow
//! without breaking the client.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// An email list in Mailcoach.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EmailList {
    pub uuid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub default_from_email: Option<String>,
    #[serde(default)]
    pub default_from_name: Option<String>,
    #[serde(default)]
    pub default_reply_to_email: Option<String>,
    #[serde(default)]
    pub requires_confirmation: bool,
    #[serde(default, flatten)]
    pub extra: HashMap<String, Value>,
}

/// A subscriber of an email list.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Subscriber {
    pub uuid: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub first_name: Option<String>,
    #[serde(default)]
    pub last_name: Option<String>,
    /// `subscribed`, `unsubscribed`, `unconfirmed`, ...
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, flatten)]
    pub extra: HashMap<String, Value>,
}

/// A campaign (one email message sent to a list or segment).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Campaign {
    pub uuid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub subject: Option<String>,
    /// `draft`, `sending`, `sent`, ...
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub email_list_uuid: Option<String>,
    #[serde(default, flatten)]
    pub extra: HashMap<String, Value>,
}

/// A paginated list response from the Mailcoach API, in the shape the
/// API returns (`data` + `links.next` + `meta`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Paginated<T> {
    #[serde(default)]
    pub data: Vec<T>,
    #[serde(default)]
    pub links: Links,
    #[serde(default)]
    pub meta: Meta,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Links {
    #[serde(default)]
    pub first: Option<String>,
    #[serde(default)]
    pub last: Option<String>,
    #[serde(default)]
    pub prev: Option<String>,
    #[serde(default)]
    pub next: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Meta {
    #[serde(default)]
    pub current_page: u32,
    #[serde(default)]
    pub last_page: u32,
    #[serde(default)]
    pub per_page: u32,
    #[serde(default)]
    pub total: u32,
}

impl<T> Paginated<T> {
    /// The URL of the next page, if the API reports one.
    pub fn next_url(&self) -> Option<&str> {
        self.links.next.as_deref()
    }
}

/// A single resource response from the Mailcoach API (`{ "data": ... }`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Single<T> {
    pub data: T,
}
