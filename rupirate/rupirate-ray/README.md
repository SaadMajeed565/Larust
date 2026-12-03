# rupirate-ray

Send debug output to the Ray desktop app over HTTP.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-ray = { path = "../rupirate/rupirate-ray" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use rupirate_ray::Ray;

let ray = Ray::new();
// Sends "hello" to the Ray app if it is running; otherwise drops it.
ray.send("hello");
ray.label("user").send(42);
```

Sends to the Ray desktop app if it is running; otherwise the payload is dropped.

### Async handlers

In async code, prefer the native async sends — they use an async HTTP
client and never block a worker thread:

```rust,no_run
use rupirate_ray::Ray;

# async fn example() {
let ray = Ray::new();
ray.send_async("hello from an async handler").await;
# }
```

The sync methods (`send`, `send_result`, …) are also safe to call from
an async handler: the blocking HTTP send runs on a dedicated OS thread,
so no Tokio runtime is ever built or dropped on the async task. There is
no need for `spawn_blocking` around Ray sends.

See the crate documentation (`cargo doc --open -p rupirate-ray`) and the
integration tests under `tests/` for more.

## License

MIT
