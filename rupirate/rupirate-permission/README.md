# rupirate-permission

Database-backed roles and permissions for Laravel Rust. Inspired by
spatie/laravel-permission, rebuilt natively in Rust. This package is not
affiliated with Spatie or with Laravel.

## Install

From crates.io:

```toml
[dependencies]
rupirate-permission = "0.2.0"
```

Or from a local checkout of <https://github.com/SaadMajeed565/rupirate>:

```toml
[dependencies]
rupirate-permission = { path = "../rupirate-permission" }
```

Register the provider:

```rust
use laravel::Application;
use rupirate_permission::PermissionServiceProvider;

Application::configure().with_providers(|providers| {
    providers.add(PermissionServiceProvider);
});
```

Then run `migrate` once. The package ships 3 migration files
(`2026_12_02_000001_create_permission_tables.rs`,
`2026_12_05_000001_add_model_uuid.rs`,
`2026_12_05_000002_add_team_id.rs`). The first creates the `roles`,
`permissions`, `model_has_roles`, `model_has_permissions`, and
`role_has_permissions` tables (composite primary keys and cascading
foreign keys on the pivots). The second adds a nullable `model_uuid`
column to both model pivots, for string model ids. The third adds a
nullable `team_id` to `roles` and both model pivots, for teams. Both
are backward compatible: existing rows get `NULL` in the new columns,
which means the global scope (see Teams below).

## Usage

Models are identified by type plus id (`"user"`, `42`), so any model can
hold roles and permissions. The id is a `ModelId`: an integer primary
key, or a string primary key such as a UUID or ULID (see UUID and
ULID model ids below). Every method that takes a model id accepts
either, so existing integer callers do not change. Every helper takes
an optional `guard` (`None` means the default guard,
`PERMISSION_DEFAULT_GUARD`):

```rust
use laravel::resolve;
use rupirate_permission::Permissions;

let permissions = resolve::<Permissions>().await?;

permissions.create_role("editor", None).await?;
permissions.create_permission("edit posts", None).await?;
permissions.assign_permission_to_role("editor", "edit posts", None).await?;

permissions.give_role("user", user.id, "editor", None).await?;
permissions.give_permission("user", user.id, "delete posts", None).await?;

if permissions.can("user", user.id, "edit posts", None).await? {
    // ...
}

permissions.has_role("user", user.id, "editor", None).await?;
permissions.has_any_role("user", user.id, &["admin", "editor"], None).await?;
permissions.has_all_roles("user", user.id, &["admin", "editor"], None).await?;
permissions.has_permission("user", user.id, "edit posts", None).await?;
permissions.has_direct_permission("user", user.id, "edit posts", None).await?;
permissions.has_any_permission("user", user.id, &["edit posts", "delete posts"], None).await?;
permissions.has_all_permissions("user", user.id, &["edit posts"], None).await?;

permissions.revoke_role("user", user.id, "editor", None).await?;
permissions.sync_roles("user", user.id, &["viewer"], None).await?;
permissions.sync_permissions("user", user.id, &[], None).await?;
permissions.delete_role("viewer", None).await?;
permissions.delete_permission("edit posts", None).await?;
```

List everything, or look one up by name and guard:

```rust
let roles = permissions.roles().await?; // all guards, ordered by name
let all = permissions.permissions().await?;

let role = permissions.find_role("editor", "web").await?; // Option<Role>
let permission = permissions.find_permission("edit posts", "web").await?;
```

`Role` and `Permission` both carry `id`, `name`, `guard_name`,
`created_at`, and `updated_at`. `Role` also carries `team_id`
(`Option<i64>`, `None` for a global role, see Teams below).

## UUID and ULID model ids

Apps with string primary keys pass the id as a string. The crate
stores it in the `model_uuid` column of the pivot tables and never
confuses it with an integer id: the integer model `42` and the
string model `"42"` are different models, with separate roles,
permissions, and cache entries.

```rust
let uuid = "550e8400-e29b-41d4-a716-446655440000";

permissions.give_role("user", uuid, "editor", None).await?;
permissions.can("user", uuid, "edit posts", None).await?;
permissions.can("user", 42, "edit posts", None).await?; // false

// The `ModelId` enum is there when you need it explicitly:
use rupirate_permission::ModelId;
let id = ModelId::Text(uuid.to_string());
```

The string is stored as-is and is not validated as a UUID, so ULIDs
and any other string key work too. Integer ids keep working exactly
as before.

## Teams

Set `PERMISSION_ENABLE_TEAMS=true` to scope roles and permissions
per team, in the shape of upstream Spatie's teams feature. Teams are
off by default, and with teams off every query behaves exactly as
before. With teams on, every check, assignment, sync, and revoke is
scoped to the active team, and the cache key gains a team segment,
so a cached list for one team is never served to another.

The active team lives in the per-request context. Set it with the
`SetTeam` middleware, attached **before** the role or permission
middleware, or set it in code:

```rust
use rupirate_permission::{RequireRole, SetTeam};

// From a request header (for example `X-Team-Id: 1`):
web.middleware(SetTeam::from_header("X-Team-Id"))
    .middleware(Authenticate::new())
    .middleware(RequireRole::<User>::new(["admin"]))
    .get("/admin", index);

// From the session (set the key on login):
web.middleware(SetTeam::from_session("team_id"))
    .middleware(Authenticate::new())
    .middleware(RequireRole::<User>::new(["admin"]))
    .get("/admin", index);

// A fixed team, for a route that only serves one team:
web.middleware(SetTeam::fixed(1))
    .middleware(Authenticate::new())
    .middleware(RequireRole::<User>::new(["admin"]))
    .get("/admin", index);
```

In service code, the same context is available through
`Permissions::set_team_id` / `clear_team_id` /
`current_team_id`, or the free functions
`set_permissions_team_id` / `clear_permissions_team_id` /
`get_permissions_team_id`. `Permissions::with_teams(true)` enables
teams on a service built in code instead of from config.

Semantics, matching upstream Spatie:

- A role created while a team is active belongs to that team
  (`create_role` uses the active team; `create_role_in_team`
  takes an explicit `Option<i64>`). The same name can exist as a
  different role on each team, and the unique index is
  `(team_id, name, guard_name)`.
- A role created with no team set is **global**: it can be assigned
  in any team. `find_role` prefers the team role over the global
  role with the same name, and falls back to the global role when
  the team has none.
- An **assignment** is always scoped to the team it was made in,
  and the pivot team is an exact match. A role assigned in team 1
  is visible only in team 1. A role assigned with no team set is
  visible only when no team is set: it does not apply across
  teams. This is the fail-closed reading of upstream Spatie, whose
  pivot filter is an exact match, so a forgotten team set can never
  silently grant access in every team.
- `sync_roles` and `sync_permissions` only touch the active team's
  rows. `delete_role` removes only the role `find_role` resolves
  (the team role when one exists, else the global role).
- `permission:show` prints the team of each role when teams are
  enabled.

The team id comes from the session or the header as an integer. An
unparsable header value is logged and ignored (the request keeps
the global scope), and a missing session is left unset: `SetTeam`
never fails a request on its own. Attach it before
`RequireRole` / `RequirePermission` / `RequireRoleOrPermission`,
or the check runs before the team is set.

## Route middleware

Attach `RequireRole`, `RequirePermission`, or
`RequireRoleOrPermission` after the authentication
middleware, so guests never reach them (a guest that does reach them
gets a `403`, not a login redirect; the redirect is `Authenticate`'s
job). The user type must implement `Authenticatable`:

```rust
use laravel::auth::Authenticate;
use rupirate_permission::{RequirePermission, RequireRole};

web.middleware(Authenticate::new())
    .get("/admin", index)
    .middleware(RequireRole::<User>::new(["admin"]));

web.middleware(Authenticate::new())
    .get("/posts", store)
    .middleware(RequirePermission::<User>::new(["edit posts"]));
```

`new(["admin", "editor"])` passes when the user holds **any** of the
listed roles or permissions. Chain `.all()` to require **every** one,
`.model_type("team")` when the model type is not `"user"`, and
`.guard("api")` when the guard is not the default:

```rust
RequireRole::<User>::new(["admin", "editor"]).all()
RequirePermission::<User>::new(["edit posts"]).guard("api")
```

`RequireRoleOrPermission` passes when the user holds any listed name
as a role **or** as a permission (upstream Spatie's
`role_or_permission` middleware), with the same `.all()` /
`.model_type()` / `.guard()` API:

```rust
use rupirate_permission::RequireRoleOrPermission;

RequireRoleOrPermission::<User>::new(["admin", "edit posts"])
```

A user without the role or permission gets a `403`. A database error
fails closed with a `500`, never a pass. An empty list denies.

## Wildcards

Set `PERMISSION_ENABLE_WILDCARD=true` to turn on Spatie-style
wildcard matching on permission checks. A granted permission name
becomes a pattern: parts are separated by dots, subparts by commas,
and `*` means ALL (not ANY).

```rust
permissions.create_permission("posts.*", None).await?;
permissions.give_permission("user", user.id, "posts.*", None).await?;

// All of these are now true:
permissions.can("user", user.id, "posts.create", None).await?;
permissions.can("user", user.id, "posts.edit", None).await?;
permissions.can("user", user.id, "posts.delete", None).await?;
// But these are false: a different resource is not covered, and
// `posts.*` covers things under posts, not the bare name itself.
permissions.can("user", user.id, "comments.create", None).await?;
permissions.can("user", user.id, "posts", None).await?;
```

`*.create` matches any `*.create`. `posts.create,edit` matches
`posts.create` and `posts.edit`. A granted permission implies
everything below it, so granting `posts` also implies
`posts.create`. Wildcards apply in `can`, `has_permission`,
`has_any_permission`, `has_all_permissions`,
`has_direct_permission`, and the middleware. Roles never use
wildcards. Wildcards are off by default, so checks are exact name
matches unless you opt in. A granted permission with an empty part
(for example `posts..create`) is malformed and the check errors
instead of matching silently.

## Guards

A `web` role named `admin` is **not** the same as an `api` role named
`admin`. Assignment and checks always scope by guard.

## Assign is strict by default

`give_role`, `give_permission`, and `assign_permission_to_role` **do
not** create missing names (a typo like `"admn"` errors). Create roles
and permissions explicitly first, or set
`PERMISSION_CREATE_ON_ASSIGN=true` to opt back into auto-create.

## Revokes are strict too

`revoke_role`, `revoke_permission`, and `revoke_permission_from_role`
error when the named role or permission does not exist, instead of
silently succeeding while the caller believes the access was removed.
Revoking a role the model holds, or a permission it does not hold,
still succeeds.

## Sync dedupes duplicates

`sync_roles` and `sync_permissions` dedupe repeated names before they
run, so `sync_roles("user", 1, &["admin", "admin"], None)` assigns the
role once instead of failing on a duplicate. Both syncs run inside one
transaction: a failure partway through leaves the old set untouched.

## Empty lists deny

`has_all_roles(&[])` and `has_all_permissions(&[])` return `false`.
An empty check must never pass just because there was nothing to check.
This is a deliberate break from upstream Spatie, which returns `true`
for an empty list. The middleware behaves the same way: an empty list
denies.

## Cache (read this)

Permissions are cached in the framework's **shared cache store**
(the store `CACHE_STORE` names), keyed per `(model, guard)`, plus a
team segment when teams are enabled (`:team:{id}`, or
`:team:global`), so a cached list for one team is never served to
another. A
revoke on one instance is visible to every other instance sharing
the store: every write bumps a shared generation counter, and a
cached entry is only trusted while the generation it was stored
under still matches. A cached entry also expires after
`PERMISSION_CACHE_TTL_SECONDS` (default 3600, one hour), so a stale
entry cannot survive an invalidation that was missed. The
generation counter lives 30 days; if it expires, the counter resets
and every entry becomes a miss (a re-query, never a stale read).

The store must be shared and durable for this to work: set
`CACHE_STORE=database` (the default store for apps that run the
framework's cache tables migration, which creates the `cache` and
`cache_locks` tables) or `redis`. With the default `memory` store
the cache is per-process, and a revoke on one instance does not
reach the others; the crate logs a warning once per process when it
sees `memory` or `discard`. A cache failure never fails a check:
the database is queried instead, and the entry is simply not
stored. Call `forget_cached_permissions()` (or the
`permission:cache-reset` command) after out-of-band database
changes: it bumps the shared generation, so every stored entry
becomes a miss on its next read on every instance sharing the
store. It never flushes the whole cache store, so other data in the
store is untouched.

## Audit logging

Grants, revokes, syncs, and deletes are logged through the `log`
facade, with the model type and id, the action, and the role or
permission name. Failed checks are logged too. No secrets are ever
logged. Enable a logger in your app to see them, for example:

```text
permission: role `admin` given to user 42 (guard `web`)
permission: role `admin` revoked from user 42 (guard `web`)
```

## Commands

- `permission:create-role <name> [--guard <guard>]` - create a role.
- `permission:create-permission <name> [--guard <guard>]` - create a permission.
- `permission:show` - list all roles and permissions, with their guards
  (and their team, when teams are enabled).
- `permission:cache-reset` - clear the cached permissions on every
  instance sharing the store (it bumps the shared generation).

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `PERMISSION_DEFAULT_GUARD` | `web` | Guard used when callers pass `None` |
| `PERMISSION_CREATE_ON_ASSIGN` | `false` | Auto-create missing roles/permissions on assign |
| `PERMISSION_ENABLE_WILDCARD` | `false` | Spatie-style wildcard matching on permission checks |
| `PERMISSION_ENABLE_TEAMS` | `false` | Scope roles and permissions per team (see Teams) |
| `PERMISSION_CACHE_TTL_SECONDS` | `3600` | How long a cached permission list lives in the shared cache store, in seconds |

## Limits

- The two model pivots no longer have a composite primary key. The
  key had to go: it cannot hold the nullable `model_uuid` column,
  and it blocked the same role in two teams. The service prevents
  duplicate rows with an existence check before insert, so a
  duplicate only appears when two requests assign the same role at
  the same instant. A duplicate row is harmless: checks are
  set-based, reads dedupe by id, and sync and revoke delete every
  matching row.
- The shared cache is verified on the `database` store only; the
  `redis` store is untested, though the code path is the same for
  every driver.
- The migrations are verified on SQLite only. Postgres and MySQL
  run the same schema-builder calls, but the table rebuilds (used to
  drop the pivot primary keys and to make `model_id` nullable) have
  not been run live against either. Existing rows are preserved by
  the rebuild: a manual check on a populated SQLite database
  confirmed every row survives both new migrations with the new
  columns `NULL`.
