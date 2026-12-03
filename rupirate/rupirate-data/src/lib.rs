//! Typed data objects (DTOs) in the shape of spatie/laravel-data: a
//! struct, serde, validation rules, and transformers — with Laravel's
//! messages.
//!
//! ```rust
//! use rupirate_data::{Data, Rule, Rules};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize)]
//! struct UserData {
//!     name: String,
//!     email: String,
//!     age: Option<u8>,
//! }
//!
//! impl Data for UserData {
//!     fn rules() -> Rules {
//!         Rules::new()
//!             .field("name", [Rule::Required, Rule::MinLength(2)])
//!             .field("email", [Rule::Required, Rule::Email])
//!             .field("age", [Rule::Nullable, Rule::Min(0.0), Rule::Max(150.0)])
//!     }
//! }
//!
//! let user = UserData::from_json(r#"{"name": "Simon", "email": "simon@incorp.example"}"#).unwrap();
//! user.validate().unwrap();
//! assert_eq!(user.to_value()["name"], "Simon");
//! ```

mod collection;
mod config;
mod data;
mod provider;
mod service;
mod transform;
mod validation;

pub use collection::DataCollection;
pub use config::DataConfig;
pub use data::Data;
pub use provider::DataServiceProvider;
pub use service::{DataError, DataService};
pub use transform::{Object, Transform};
pub use validation::{Rule, Rules, ValidationErrors, Validator};
