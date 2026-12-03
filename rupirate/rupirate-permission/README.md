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
tables.

## Usage

Models are identified by type + id (`"user"`, `42`), so any model can
hold roles and permissions:

```rust
use laravel::container::Inject;
use rupirate_permission::Permissions;

let permissions = app.resolve::<Permissions>().await;

permissions.create_role("editor", None).await?;
permissions.create_permission("edit posts", None).await?;
permissions.assign_permission_to_role("editor", "edit posts").await?;

permissions.give_role("user", user.id, "editor").await?;
permissions.give_permission("user", user.id, "delete posts").await?;

if permissions.can("user", user.id, "edit posts").await? {
    // ...
}

permissions.has_role("user", user.id, "editor").await?;
permissions.has_any_role("user", user.id, &["admin", "editor"]).await?;
permissions.has_all_roles("user", user.id, &["admin", "editor"]).await?;
permissions.has_permission("user", user.id, "edit posts").await?;
permissions.has_any_permission("user", user.id, &["edit posts", "delete posts"]).await?;

permissions.revoke_role("user", user.id, "editor").await?;
permissions.sync_roles("user", user.id, &["viewer"]).await?;
permissions.sync_permissions("user", user.id, &[]).await?;
```

Permissions are cached per model in memory and cleared on every write;
if the tables change outside the service, call
`permissions.forget_cached_permissions()` (or run
`permission:cache-reset`).

## Commands

- `permission:create-role <name>` — create a role.
- `permission:create-permission <name>` — create a permission.
- `permission:cache-reset` — clear the cached permissions.

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `PERMISSION_DEFAULT_GUARD` | `web` | Guard name used when creating roles/permissions without one |
