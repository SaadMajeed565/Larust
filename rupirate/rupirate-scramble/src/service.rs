//! The `Scramble` service: the package's in-memory state.
//!
//! It holds the configuration and the operation metadata the application
//! registers for its handlers. The service is framework-free apart from
//! [`Scramble::document`], which reads the application's route table.

use std::collections::HashMap;
use std::sync::RwLock;

use laravel::Application;
use laravel::routing::RouteTable;

use crate::config::ScrambleConfig;
use crate::document::{OpenApi, Operation};
use crate::generator::{DocumentedRoute, generate};

/// The scramble service, registered as a singleton by the provider.
///
/// Register metadata for a handler with [`Scramble::operation`]:
///
/// ```ignore
/// app.resolve::<Scramble>().await.operation(
///     "app::http::handlers::users::store",
///     Operation::new()
///         .summary("Create a user")
///         .request_body::<CreateUser>()
///         .responds::<User>(201, "Created"),
/// );
/// ```
///
/// Then run `scramble:export` (or call [`Scramble::document`]) to get the
/// OpenAPI document for every route the application registered.
pub struct Scramble {
    config: ScrambleConfig,
    operations: RwLock<HashMap<String, Operation>>,
}

impl Scramble {
    pub fn new(config: ScrambleConfig) -> Self {
        Self {
            config,
            operations: RwLock::new(HashMap::new()),
        }
    }

    /// The package's configuration.
    pub fn config(&self) -> &ScrambleConfig {
        &self.config
    }

    /// Register (or replace) the metadata for the handler at `handler`
    /// (the path `RouteInfo::handler` reports, e.g.
    /// `app::http::handlers::users::store`).
    pub fn operation(&self, handler: &str, operation: Operation) {
        self.operations
            .write()
            .expect("the scramble operation registry is not poisoned")
            .insert(handler.to_owned(), operation);
    }

    /// The registered metadata, by handler path.
    pub fn operations(&self) -> HashMap<String, Operation> {
        self.operations
            .read()
            .expect("the scramble operation registry is not poisoned")
            .clone()
    }

    /// Build the OpenAPI document for the application's routes.
    ///
    /// This is the piece a live docs endpoint would call. Laravel Rust
    /// 0.1.4 exposes the route table on [`Application`] (as `route:list`
    /// uses it) but not to request handlers, so the package ships the
    /// document through the `scramble:export` command and this helper
    /// instead of a `GET /docs/api.json` route.
    pub fn document(&self, app: &Application) -> OpenApi {
        self.document_from(app.routes())
    }

    /// Build the OpenAPI document from a route table.
    pub fn document_from(&self, routes: &RouteTable) -> OpenApi {
        let routes: Vec<DocumentedRoute> = routes.iter().map(DocumentedRoute::from).collect();
        generate(&routes, &self.operations(), &self.config)
    }
}
