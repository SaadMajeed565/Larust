# rupirate-permission

Database-backed roles and permissions, for Laravel Rust.
A port of `spatie/laravel-permission`.

## Install

```toml
[dependencies]
rupirate-permission = { path = "../rupirate/rupirate-permission" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_permission::PermissionServiceProvider);
})
```

Run migrations (`laravel migrate`) to create the `roles`, `permissions`,
`model_has_roles`, `model_has_permissions`, and `role_has_permissions`
tables (composite primary keys + cascading foreign keys on the pivots).

## Usage

Models are identified by type + id (`"user"`, `42`), so any model can
hold roles and permissions. Every helper takes an optional `guard`
(`None` = `PERMISSION_DEFAULT_GUARD`):

```rust
use laravel::container::Inject;
use rupirate_permission::Permissions;

let permissions = app.resolve::<Permissions>().await;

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

### Guards

A `web` role named `admin` is **not** the same as an `api` role named
`admin`. Assignment and checks always scope by guard.

### Assign is strict by default

`give_role` / `give_permission` / `assign_permission_to_role` **do not**
create missing names (a typo like `"admn"` errors). Create roles and
permissions explicitly first, or set `PERMISSION_CREATE_ON_ASSIGN=true`
to opt back into auto-create.

### Cache (read this)

Permissions are cached **in-process only**, per `(model, guard)`. A
revoke on instance A does **not** clear instance B — revoked users can
keep access on other processes until restart or
`permission:cache-reset`. Call `forget_cached_permissions()` (or the
command) on every instance after out-of-band DB changes. Sticky sessions
or a single instance avoid the cross-process stale window in v0.1.

`has_all_roles(&[])` / `has_all_permissions(&[])` are vacuously `true`.

`model_id` is `i64` only in this version (UUID/ULID morph ids are not
supported yet).

## Commands

- `permission:create-role <name>` — create a role.
- `permission:create-permission <name>` — create a permission.
- `permission:cache-reset` — clear the cached permissions **on this process**.

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `PERMISSION_DEFAULT_GUARD` | `web` | Guard used when callers pass `None` |
| `PERMISSION_CREATE_ON_ASSIGN` | `false` | Auto-create missing roles/permissions on assign |
