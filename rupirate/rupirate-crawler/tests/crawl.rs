use rupirate_crawler::{extract_links, Crawler, CrawlerError, Observer, Page};
use url::Url;

struct Noop;

impl Observer for Noop {
    fn on_page(&mut self, _page: &Page) {}
}

#[test]
fn public_link_extraction() {
    let base = Url::parse("https://example.com/a/b.html").unwrap();
    let links = extract_links(r#"<a href="/c">c</a><a href="d.html">d</a>"#, &base);
    assert_eq!(
        links,
        vec![
            "https://example.com/c".to_string(),
            "https://example.com/a/d.html".to_string(),
        ]
    );
}

#[test]
fn invalid_start_url_errors() {
    let err = Crawler::new().crawl("::bad url::", &mut Noop).unwrap_err();
    assert!(matches!(err, CrawlerError::InvalidUrl(..)));
}
