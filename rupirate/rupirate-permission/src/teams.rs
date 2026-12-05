//! Team scoping (upstream Spatie's teams feature).
//!
//! When teams are enabled (`PERMISSION_ENABLE_TEAMS=true`), every
//! role and permission assignment belongs to a team: the team active
//! in the current request. Set it with [`set_permissions_team_id`],
//! usually from a middleware that reads it from the session (where
//! login stored it) or a header. [`SetTeam`] does that wiring.
//!
//! The team lives in the framework's per-request context, so it never
//! leaks between requests: each request, console command, and job
//! starts without one. The service reads it on every call, so
//! switching teams mid-request takes effect immediately (the shared
//! cache is keyed per team, so no reset is needed).
//!
//! Semantics, following upstream Spatie's `HasRoles::roles()`
//! relation exactly:
//!
//! - The **pivot** team is an exact match: an assignment made in team
//!   1 is visible only in team 1. An assignment made with no team set
//!   (`team_id` NULL) is visible only when no team is set. A global
//!   assignment does **not** apply across teams: to give a user a
//!   role in a team, assign it in that team.
//! - The **role** team is global-or-current: a role with `team_id`
//!   NULL is global and can be assigned in any team; a role with a
//!   team id is visible only in that team. The same role name can
//!   exist as a global role and as a team role, and on different
//!   teams.
//!
//! When teams are off, all of this is inert: the service ignores the
//! context team, every row is global, and behaviour is unchanged.

use laravel::context;
use laravel::http::{Middleware, Next, Request, Response};

/// The framework-context key holding the active team id.
const TEAM_CONTEXT_KEY: &str = "permission.team_id";

/// Set the active team id for the current request, upstream Spatie's
/// `setPermissionsTeamId()`. Assignments and checks from here on use
/// this team, until [`clear_permissions_team_id`] or the request
/// ends. Only takes effect when teams are enabled.
pub fn set_permissions_team_id(team_id: i64) {
    context::add_hidden(TEAM_CONTEXT_KEY, team_id);
}

/// The active team id for the current request, or `None` when none
/// is set. Never panics: outside a request context there is no team.
pub fn get_permissions_team_id() -> Option<i64> {
    laravel::context::Context::current()?;
    context::get_hidden::<i64>(TEAM_CONTEXT_KEY)
}

/// Clear the active team id for the current request, back to the
/// global scope.
pub fn clear_permissions_team_id() {
    context::forget_hidden(TEAM_CONTEXT_KEY);
}

/// Where `SetTeam` reads the team id from.
#[derive(Clone, Debug)]
pub enum TeamSource {
    /// The session key holding the team id (set on login, e.g.
    /// `session(['team_id' => $team->id])`). The value may be stored
    /// as a number or as a string.
    Session(String),
    /// A request header holding the team id (e.g. `X-Team-Id`).
    Header(String),
    /// Always this team.
    Fixed(i64),
}

/// Set the active team id for the request, from the session, a header,
/// or a fixed id. Attach it before the `RequireRole` /
/// `RequirePermission` middleware, so the checks see the team:
///
/// ```no_run
/// # use laravel::Application;
/// # use rupirate_permission::SetTeam;
/// # Application::configure().with_routing(|routing, _| {
/// #     routing.web(|route| {
/// route.middleware(SetTeam::from_session("team_id")).group(|route| {
///     // routes whose checks use the session's team
/// });
/// #     });
/// # });
/// ```
///
/// A request where the source yields no team id (no session value, no
/// header, an unparsable header) keeps whatever team was already set,
/// usually none: checks then see only the global scope. The
/// middleware never fails the request itself; if a route requires a
/// team, enforce that in the app.
#[derive(Clone, Debug)]
pub struct SetTeam {
    source: TeamSource,
}

impl SetTeam {
    /// Read the team id from the session key (e.g. `"team_id"`).
    pub fn from_session(key: impl Into<String>) -> Self {
        Self {
            source: TeamSource::Session(key.into()),
        }
    }

    /// Read the team id from the request header (e.g. `"X-Team-Id"`).
    pub fn from_header(name: impl Into<String>) -> Self {
        Self {
            source: TeamSource::Header(name.into()),
        }
    }

    /// Always use this team id.
    pub fn fixed(team_id: i64) -> Self {
        Self {
            source: TeamSource::Fixed(team_id),
        }
    }
}

impl Middleware for SetTeam {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let team_id = match &self.source {
            TeamSource::Session(key) => request.session().ok().and_then(|session| {
                session.get::<i64>(key).or_else(|| {
                    session
                        .get::<String>(key)
                        .and_then(|value| value.trim().parse::<i64>().ok())
                })
            }),
            TeamSource::Header(name) => request.header(name.as_str()).and_then(|value| {
                value.trim().parse::<i64>().ok().or_else(|| {
                    log::warn!("permission: ignoring unparsable team header `{name}`: `{value}`");
                    None
                })
            }),
            TeamSource::Fixed(team_id) => Some(*team_id),
        };
        if let Some(team_id) = team_id {
            set_permissions_team_id(team_id);
        }
        Ok(next.run(request).await)
    }
}
