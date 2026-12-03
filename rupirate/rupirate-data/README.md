# rupirate-data

Typed data objects (DTOs) for Laravel Rust, in the shape of
spatie/laravel-data: a struct, serde, validation rules, and transformers.

## Install

```toml
[dependencies]
rupirate-data = { path = "../rupirate/rupirate-data" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_data::DataServiceProvider);
})
```

The provider registers a `DataService` singleton. The `Data` trait
itself needs no setup — implement it on any serde struct.

## Usage

```rust
use rupirate_data::{Data, Rule, Rules};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct UserData {
    name: String,
    email: String,
    age: Option<u8>,
}

impl Data for UserData {
    fn rules() -> Rules {
        Rules::new()
            .field("name", [Rule::Required, Rule::MinLength(2)])
            .field("email", [Rule::Required, Rule::Email])
            .field("age", [Rule::Nullable, Rule::Min(0.0), Rule::Max(150.0)])
    }
}

// Decode, validate, serialize — the trait gives you all of it.
let user = UserData::from_json(r#"{"name": "Simon", "email": "s@x.co"}"#)?;
user.validate()?;                       // Ok(())
let json = user.to_json()?;             // {"name":"Simon","email":"s@x.co","age":null}
let value = user.to_value();            // serde_json::Value
```

An empty `impl Data for ... {}` is enough when an object needs no
validation — the defaults do the JSON work.

## Validation

Rules read like Laravel's, and so do the messages:

| Rule | Meaning |
|---|---|
| `Required` | Present and not empty |
| `Nullable` | Null skips the field's other rules |
| `String` / `Integer` / `Number` / `Boolean` / `Array` / `Object` | Type |
| `MinLength(n)` / `MaxLength(n)` | String length or array size |
| `Min(n)` / `Max(n)` | Numeric bounds |
| `Email` / `Url` | Format |
| `In([...])` | One of these values |
| `StartsWith` / `EndsWith` / `Regex` | String shape |
| `Rule::custom("name", \|value\| ...)` | Your own check |

Field names take dot paths (`address.city`). Failures come back as
`ValidationErrors` — a field → messages map with `first(field)`,
`messages()` (`"email: The email field must be a valid email address."`),
and `Display`.

```rust
let errors = user.validate().unwrap_err();
assert_eq!(errors.first("email"), Some("The email field must be a valid email address."));
```

## Collections

```rust
let users = DataCollection::from_vec(vec![user1, user2]);
users.validate_all()?;                  // errors prefixed items.0.name, items.1.email...
users.to_json()?;                       // [{"name": ...}, ...]
users.map(|user| user.name.clone());
let adults = users.filter(|user| user.age.is_some_and(|age| age >= 18));
```

## Transformers

Reshape output for an API response — keep only some fields, drop
others, rename keys:

```rust
let public = Transform::new()
    .only(["name", "email"])
    .rename("email", "contact_email")
    .apply_to(&user);
// {"name": "Simon", "contact_email": "s@x.co"}
```

## DataService

The app-facing service, for when decoding should be strict:

```rust
// DATA_VALIDATE_ON_DECODE=true
let user: UserData = service.decode_json(json)?; // Err(DataError::Validation(_)) when invalid
service.validate(&value, &UserData::rules())?;
service.transform(value, &Transform::new().except(["role"]));
```

## Configuration

| Env var | Default | What it does |
|---|---|---|
| `DATA_VALIDATE_ON_DECODE` | `false` | `DataService::decode` / `decode_json` validate and reject invalid objects |

## Notes

- Serde does the casting — the package sells the conventions:
  one trait for every DTO, Laravel's rule language and messages,
  collections with indexed errors, and output transformers.
- Doctests need a real temp dir: `/tmp` here is a 512M tmpfs and the
  doctest link overflows it — run them with
  `TMPDIR=$PWD/target/tmpdir cargo test -p rupirate-data --doc`.
