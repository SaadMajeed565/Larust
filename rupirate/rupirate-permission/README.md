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

## The example in this guide

We use one example through this whole guide: a blog app. Two roles,
`admin` and `editor`. Three permissions: `edit posts`, `delete posts`,
and `publish posts`. One user, Ada, with id `42`. Swap in your own
names and ids; the flow stays the same.

## Concepts

Five ideas carry the whole package. Learn them here and the rest of
this guide is just the details.

### A permission is one thing someone may do

A permission names a single action: `edit posts`, `delete posts`,
`publish posts`. It says nothing about who may do it. It only names
the action.

### A role is a bundle of permissions

A role groups permissions under one name. The `editor` role holds
`edit posts` and `publish posts`. The `admin` role holds all three.
Instead of handing every permission to every user one by one, you
hand a user a role, and the role carries its permissions along.

### A model is who holds them

Roles and permissions belong to a model, named by its type and id.
Ada is `("user", 42)`: the type is `"user"`, the id is `42`. Any
model can hold roles and permissions, not only users: a team, an
organisation, an API client. The package never needs to know what
your model types are.

The id is a `ModelId`: an integer primary key, or a string primary
key such as a UUID or ULID (see UUID and ULID model ids below).
Every method that takes a model id accepts either, so existing
integer callers do not change.

### A guard keeps names apart

Every role and permission belongs to a guard: `web`, `api`, and so
on. A `web` role named `admin` is not the same as an `api` role
named `admin`. Assignment and checks always scope by guard, so the
same name can mean different things in different parts of your app.
When a call takes no guard, it uses the default guard,
`PERMISSION_DEFAULT_GUARD` (which is `web`).

### How the pieces fit

The flow is always the same. First, create the permissions: the
things people may do. Then create the roles and put permissions in
them: the bundles. Then give roles to users. Then, when a user asks
to do something, check with `can()`: does Ada hold `edit posts`,
directly or through a role? The next section walks through exactly
that, step by step.

## The walkthrough

This is the whole flow, in five steps, with the blog example.

### Step 1: create the roles and permissions

```rust
use laravel::resolve;
use rupirate_permission::Permissions;

let permissions = resolve::<Permissions>().await?;

permissions.create_role("admin", None).await?;
permissions.create_role("editor", None).await?;
permissions.create_permission("edit posts", None).await?;
permissions.create_permission("delete posts", None).await?;
permissions.create_permission("publish posts", None).await?;
```

`create_role` and `create_permission` create the row, or return
the existing one when the name already exists under that guard, so
running this twice is safe. Names are trimmed; an empty name, a
name with a control character, or a name over 255 characters
errors. `None` for the guard means the default guard (`web`).

### Step 2: put permissions in the roles

```rust
permissions.assign_permission_to_role("editor", "edit posts", None).await?;
permissions.assign_permission_to_role("editor", "publish posts", None).await?;
permissions.assign_permission_to_role("admin", "edit posts", None).await?;
permissions.assign_permission_to_role("admin", "delete posts", None).await?;
permissions.assign_permission_to_role("admin", "publish posts", None).await?;
```

Now the `editor` role carries `edit posts` and `publish posts`,
and the `admin` role carries all three. The role and the
permission must share the same guard: a `web` role cannot hold an
`api` permission. Assigning the same permission to the same role
twice is a no-op.

### Step 3: give a role to Ada

```rust
permissions.give_role("user", 42, "editor", None).await?;
```

Ada now holds the `editor` role, and through it the `edit posts`
and `publish posts` permissions. Giving the same role twice is a
no-op.

A permission can also go straight to a user, skipping the role:

```rust
permissions.give_permission("user", 42, "delete posts", None).await?;
```

Ada now holds `delete posts` directly, as well as `edit posts`
and `publish posts` through the role. Direct permissions are for
the exceptions: the one user who needs one extra thing without a
whole new role.

### Step 4: check in a handler

When Ada asks to edit a post, ask the service:

```rust
if permissions.can("user", 42, "edit posts", None).await? {
    // Ada may edit the post.
}
```

`can()` returns `true` when Ada holds the permission directly or
through a role. Here it is `true` through the `editor` role.

### Step 5: take it back

```rust
permissions.revoke_role("user", 42, "editor", None).await?;
```

Ada no longer holds the `editor` role, so `can("user", 42,
"edit posts", None)` is now `false`. The direct `delete posts`
grant is untouched: revoking a role never touches direct
permissions.

To replace the whole set at once, sync:

```rust
permissions.sync_roles("user", 42, &["admin"], None).await?;
```

After this, Ada holds exactly the `admin` role. The sync rules
(one transaction, repeated names deduped) are in Assign, revoke,
and delete, below.

### Look things up

```rust
let roles = permissions.roles().await?; // every role, all guards, ordered by name
let all = permissions.permissions().await?; // every permission, all guards, ordered by name

let role = permissions.find_role("editor", "web").await?; // Option<Role>
let permission = permissions.find_permission("edit posts", "web").await?;

let adas_roles = permissions.roles_of("user", 42, None).await?;
let adas_permissions = permissions.permissions_of("user", 42, None).await?;
```

`roles_of` lists the roles Ada holds for a guard.
`permissions_of` lists her permissions for a guard: direct ones
plus the ones inherited through her roles. `Role` and `Permission`
both carry `id`, `name`, `guard_name`, `created_at`, and
`updated_at`. `Role` also carries `team_id` (`Option<i64>`, `None`
for a global role, see Teams below).

## The checks, one by one

There are seven checks. Each answers one question.

### `can` and `has_permission`: the main check

```rust
permissions.can("user", 42, "edit posts", None).await?;
permissions.has_permission("user", 42, "edit posts", None).await?;
```

Both ask the same question: does Ada hold this permission,
directly or through a role? `can` is an alias of
`has_permission`, matching Spatie's `can`. Use this check in
handlers, nearly always. It is `true` here: Ada holds `edit posts`
through the `admin` role, after Step 5 made her an admin.

### `has_role`: does Ada hold this role?

```rust
permissions.has_role("user", 42, "admin", None).await?;
```

True when Ada holds the named role. After Step 5, Ada is an
admin, so this is `true`. Use it when the question is about the
role itself, not about a single action: showing an admin-only
page, for example.

### `has_direct_permission`: granted personally, not through a role

```rust
permissions.has_direct_permission("user", 42, "delete posts", None).await?;
```

True only when the permission was given to Ada directly. It is
`true` for `delete posts` (Step 3 gave it directly) and `false`
for `edit posts`, which Ada holds only through a role (the
`admin` role, after Step 5).
Use it when the distinction matters: auditing who was given a
permission personally, or a rule that must not come from a role.

### `has_any_role` and `has_any_permission`: at least one

```rust
permissions.has_any_role("user", 42, &["admin", "editor"], None).await?;
permissions.has_any_permission("user", 42, &["edit posts", "delete posts"], None).await?;
```

True when Ada holds at least one of the listed names. Use them
for "any of these is enough": a page any staff member may see.

### `has_all_roles` and `has_all_permissions`: every one

```rust
permissions.has_all_roles("user", 42, &["admin", "editor"], None).await?;
permissions.has_all_permissions("user", 42, &["edit posts", "publish posts"], None).await?;
```

True only when Ada holds every listed name. Use them for "all of
these are required": a page that needs two permissions at once.
The first call above is `false` after Step 5: Ada holds `admin`
but no longer `editor`, and the check needs every listed role.
The second is `true`: the `admin` role carries both permissions.

An empty list is `false` for both. A check with nothing to check
must never pass, or a route guarded by a list built dynamically
would be unguarded when that list comes back empty. This is a
deliberate break from upstream Spatie, which returns `true` for
an empty list.

## Route middleware

Checking `can()` in every handler gets old. Attach the middleware
instead and the route refuses users without the role or permission
before the handler runs. Attach them after the authentication
middleware, so guests never reach them. A guest that does reach
them gets a `403`, not a login redirect: the redirect is
`Authenticate`'s job. The user type must implement
`Authenticatable`.

```rust
use laravel::Application;
use laravel::auth::{Authenticatable, Authenticate};
use rupirate_permission::RequireRole;

Application::configure()
    .with_routing(|routing, _| {
        routing.web(|route| {
            route
                .middleware(Authenticate)
                .middleware(RequireRole::<User>::new(["admin"]))
                .group(|route| {
                    route.get("/admin", index);
                });
        });
    });
```

`RequirePermission` works the same way, for a permission:

```rust
use laravel::Application;
use laravel::auth::Authenticate;
use rupirate_permission::RequirePermission;

Application::configure()
    .with_routing(|routing, _| {
        routing.web(|route| {
            route
                .middleware(Authenticate)
                .middleware(RequirePermission::<User>::new(["edit posts"]))
                .group(|route| {
                    route.post("/posts", store);
                });
        });
    });
```

`new(["admin", "editor"])` passes when the user holds **any** of
the listed roles or permissions. Chain `.all()` to require **every**
one, `.model_type("team")` when the model type is not `"user"`, and
`.guard("api")` when the guard is not the default:

```rust
RequireRole::<User>::new(["admin", "editor"]).all()
RequirePermission::<User>::new(["edit posts"]).guard("api")
```

`RequireRoleOrPermission` passes when the user holds any listed
name as a role **or** as a permission (upstream Spatie's
`role_or_permission` middleware), with the same `.all()` /
`.model_type()` / `.guard()` API:

```rust
use rupirate_permission::RequireRoleOrPermission;

RequireRoleOrPermission::<User>::new(["admin", "edit posts"])
```

A user without the role or permission gets a `403`, and the denial
is logged. A database error fails closed with a `500`, never a
pass. An empty list denies.

## UUID and ULID model ids

Ada's id is `42` in this guide, an integer. Apps with string
primary keys pass the id as a string instead. The crate stores it
in the `model_uuid` column of the pivot tables and never confuses
it with an integer id: the integer model `42` and the string model
`"42"` are different models, with separate roles, permissions,
and cache entries.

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

## Wildcards

Set `PERMISSION_ENABLE_WILDCARD=true` to turn on Spatie-style
wildcard matching on permission checks. A granted permission name
becomes a pattern: parts are separated by dots, subparts by commas,
and `*` means ALL (not ANY).

Give Ada `posts.*` instead of three separate permissions:

```rust
permissions.create_permission("posts.*", None).await?;
permissions.give_permission("user", 42, "posts.*", None).await?;

// All of these are now true:
permissions.can("user", 42, "posts.create", None).await?;
permissions.can("user", 42, "posts.edit", None).await?;
permissions.can("user", 42, "posts.delete", None).await?;
// But these are false: a different resource is not covered, and
// `posts.*` covers things under posts, not the bare name itself.
permissions.can("user", 42, "comments.create", None).await?;
permissions.can("user", 42, "posts", None).await?;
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

## Teams

Say the blog app grows: now it hosts many blogs, and Ada edits
blog 1 but not blog 2. Set `PERMISSION_ENABLE_TEAMS=true` to scope
roles and permissions per team, in the shape of upstream Spatie's
teams feature. Teams are off by default, and with teams off every
query behaves exactly as before. With teams on, every check,
assignment, sync, and revoke is scoped to the active team, and the
cache key gains a team segment, so a cached list for one team is
never served to another.

The active team lives in the per-request context. Set it with the
`SetTeam` middleware, attached **before** the role or permission
middleware, or set it in code:

```rust
use laravel::Application;
use laravel::auth::Authenticate;
use rupirate_permission::{RequireRole, SetTeam};

// From a request header (for example `X-Team-Id: 1`):
Application::configure()
    .with_routing(|routing, _| {
        routing.web(|route| {
            route
                .middleware(SetTeam::from_header("X-Team-Id"))
                .middleware(Authenticate)
                .middleware(RequireRole::<User>::new(["admin"]))
                .group(|route| {
                    route.get("/admin", index);
                });
        });
    });
```

The other sources are `SetTeam::from_session("team_id")` (the key
set on login) and `SetTeam::fixed(1)` (always this team).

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
  `(team_id, name, guard_name)`. In the blog example, blog 1 can
  have its own `editor` role and blog 2 another.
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
unparsable header value is logged and ignored, and a missing session
value is left unset: either way the request keeps whatever team was
already set, which is usually none. `SetTeam` never fails a request
on its own. Attach it before
`RequireRole` / `RequirePermission` / `RequireRoleOrPermission`,
or the check runs before the team is set.

## Assign, revoke, and delete

### Assign does not create missing names

`give_role`, `give_permission`, and `assign_permission_to_role`
**do not** create missing names. A typo like `"admn"` errors
instead of silently creating a new role. Create roles and
permissions explicitly first (Step 1), or set
`PERMISSION_CREATE_ON_ASSIGN=true` to opt back into auto-create.

### Revokes error on missing names too

`revoke_role`, `revoke_permission`, and
`revoke_permission_from_role` error when the named role or
permission does not exist, instead of silently succeeding while
the caller believes the access was removed. The strictness is
about the name, not the assignment: revoking a permission Ada
does not hold still succeeds, as long as the permission itself
exists.

### Sync dedupes and runs in one transaction

`sync_roles` and `sync_permissions` dedupe repeated names before
they run, so `sync_roles("user", 42, &["admin", "admin"], None)`
assigns the role once instead of failing on a duplicate. Both
syncs run inside one transaction: a failure partway through
leaves the old set untouched.

### Deleting a role or permission

To remove a role or permission entirely, delete it:

```rust
permissions.delete_role("editor", None).await?;
permissions.delete_permission("delete posts", None).await?;
```

Deleting a role removes it and, through the database, every
assignment of it. Both calls return whether a row was deleted.

## Cache (read this)

Permissions are cached in the framework's **shared cache store**
(the store `CACHE_STORE` names), keyed
`permission:perms:{type}:{id}:{guard}`, plus a team segment when
teams are enabled (`:team:{id}`, or `:team:global`), so a cached
list for one team is never served to another. A revoke on one
instance is visible to every other instance sharing the store:
every write bumps a shared generation counter, and a cached entry
is only trusted while the generation it was stored under still
matches. A cached entry also expires after
`PERMISSION_CACHE_TTL_SECONDS` (default 3600, one hour), so a stale
entry cannot survive an invalidation that was missed. The
generation counter lives 30 days; if it expires, the counter
resets and every entry becomes a miss (a re-query, never a stale
read).

The store must be shared and durable for this to work: set
`CACHE_STORE=database` (the default store for apps that run the
framework's cache tables migration, which creates the `cache` and
`cache_locks` tables) or `redis`. With the default `memory` store
the cache is per-process, and a revoke on one instance does not
reach the others; the crate logs a warning once per process when
it sees `memory` or `discard`. A cache failure never fails a
check: the database is queried instead, and the entry is simply
not stored. Call `forget_cached_permissions()` (or the
`permission:cache-reset` command) after out-of-band database
changes: it bumps the shared generation, so every stored entry
becomes a miss on its next read on every instance sharing the
store. It never flushes the whole cache store, so other data in
the store is untouched.

## Audit logging

Grants, revokes, syncs, and deletes are logged through the `log`
facade, with the model type and id, the action, and the role or
permission name. A middleware denial is logged too. A `can()` that
returns `false` is deliberately not logged: only the middleware
denial is, so a handler that calls `can()` often does not fill the
log with failed checks. No secrets are ever logged. Enable a logger in your app to see them, for example:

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

`permission:show` prints:

```console
$ cargo run -- permission:show
Roles:
  admin (guard: web)
  editor (guard: web)
Permissions:
  delete posts (guard: web)
  edit posts (guard: web)
```

With teams enabled, each role line also shows its team, for
example `admin (guard: web, team: global)`.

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
