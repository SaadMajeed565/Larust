//! Mailcoach Mailer — transactional mail through Mailcoach.
//!
//! A `mailcoach` mail transport that posts rendered email to Mailcoach's
//! `POST /api/transactional-mails/send` endpoint, in the shape of
//! Spatie's Mailcoach Mailer. Mailables can name a saved Mailcoach
//! template with `MailcoachOptions`.

pub mod commands;
pub mod config;
pub mod provider;
pub mod transport;

pub use config::MailcoachMailerConfig;
pub use provider::MailcoachMailerServiceProvider;
pub use transport::{MailcoachOptions, MailcoachTransport};
