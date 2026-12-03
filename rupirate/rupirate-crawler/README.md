# rupirate-crawler

A small web crawler: fetch pages, follow links, observe responses.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-crawler = { path = "../rupirate/rupirate-crawler" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use rupirate_crawler::{Crawler, CrawlReport, Observer, Page};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

struct Collector(Vec<String>);

impl Observer for Collector {
    fn on_page(&mut self, page: &Page) {
        self.0.push(page.url.clone());
    }
}

// A one-page site on localhost. The crawler blocks non-public hosts by
// default (SSRF protection), so a local test server opts in explicitly.
let listener = TcpListener::bind("127.0.0.1:0").unwrap();
let port = listener.local_addr().unwrap().port();
thread::spawn(move || {
    if let Ok((mut stream, _)) = listener.accept() {
        let mut buf = [0u8; 1024];
        let _ = stream.read(&mut buf);
        let body = "<p>hello</p>";
        let _ = stream.write_all(
            format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}", body.len(), body)
                .as_bytes(),
        );
    }
});

let mut seen = Collector(vec![]);
let report: CrawlReport = Crawler::new()
    .allow_private_hosts(true)
    .max_pages(1)
    .crawl(&format!("http://127.0.0.1:{port}/"), &mut seen)
    .unwrap();
assert_eq!(report.pages_crawled, 1);
assert_eq!(seen.0.len(), 1);
```

See the crate documentation (`cargo doc --open -p rupirate-crawler`) and the
integration tests under `tests/` for more.

## License

MIT
