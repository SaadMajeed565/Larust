//! Scramble — auto-generated OpenAPI documentation for Laravel Rust.
//!
//! In the spirit of dedoc/scramble for Laravel PHP: the package reads the
//! application's route table and turns it into an OpenAPI 3.1 document.
//! Routes appear automatically, with their path parameters; an app adds
//! summaries, request/response schemas (via `schemars`-derived types),
//! tags, and security by registering [`Operation`] metadata for a handler
//! on the [`Scramble`] service.
//!
//! ```ignore
//! app.resolve::<Scramble>().await.operation(
//!     "app::http::handlers::users::store",
//!     Operation::new()
//!         .summary("Create a user")
//!         .request_body::<CreateUser>()
//!         .responds::<User>(201, "Created"),
//! );
//! ```
//!
//! Export the document with `scramble:export` (add `--ui` for a Scalar
//! docs page), or build it in code with [`Scramble::document`]. There is
//! no live `GET /docs/api.json` route in this version: Laravel Rust 0.1.4
//! exposes the route table on `Application` but not to request handlers,
//! so the package ships the document through the export command instead.

pub mod commands;
pub mod config;
pub mod document;
pub mod generator;
pub mod provider;
pub mod schema;
pub mod service;
pub mod ui;

pub use config::ScrambleConfig;
pub use document::{OpenApi, Operation, Parameter};
pub use generator::{generate, DocumentedRoute};
pub use provider::ScrambleServiceProvider;
pub use service::Scramble;
