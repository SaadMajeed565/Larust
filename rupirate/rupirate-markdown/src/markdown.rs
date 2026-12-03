//! Markdown → HTML rendering, built on `pulldown-cmark`.

use pulldown_cmark::{html, Event, Options, Parser, Tag};

/// Whether a link/image destination uses a scheme that can execute
/// script when clicked or loaded: `javascript:`, `data:` (links), or
/// `vbscript:`. Browsers ignore ASCII whitespace/control characters
/// inside the scheme, so those are stripped before the check, and the
/// match is case-insensitive.
fn is_dangerous_destination(dest: &str, allow_data_image: bool) -> bool {
    let cleaned: String = dest
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && !c.is_control())
        .collect();
    let lower = cleaned.to_ascii_lowercase();
    if lower.starts_with("javascript:") || lower.starts_with("vbscript:") {
        return true;
    }
    if lower.starts_with("data:") {
        if allow_data_image && lower.starts_with("data:image/") {
            return false;
        }
        return true;
    }
    false
}

/// Sanitize a pulldown-cmark event stream: drop raw HTML blocks and
/// inline HTML (pulldown-cmark has no flag to disable them, and they
/// pass `<script>`, event handlers, and `<iframe>` straight through),
/// and unwrap links/images whose destination is a dangerous scheme,
/// keeping their inner text.
fn sanitize_events<'a>(parser: Parser<'a>) -> Vec<Event<'a>> {
    let mut out: Vec<Event<'a>> = Vec::new();
    // Depth of dangerous link/image tags currently being unwrapped.
    let mut suppressed: u32 = 0;
    for event in parser {
        match event {
            Event::Html(_) | Event::InlineHtml(_) => {
                // Raw HTML is never emitted.
            }
            Event::Start(Tag::Link { dest_url, .. })
                if is_dangerous_destination(&dest_url, false) =>
            {
                suppressed += 1;
            }
            Event::Start(Tag::Image { dest_url, .. })
                if is_dangerous_destination(&dest_url, true) =>
            {
                suppressed += 1;
            }
            Event::End(tag) => {
                if suppressed > 0
                    && matches!(
                        tag,
                        pulldown_cmark::TagEnd::Link | pulldown_cmark::TagEnd::Image
                    )
                {
                    suppressed -= 1;
                } else {
                    out.push(Event::End(tag));
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// Renders Markdown to HTML.
///
/// ```rust
/// use rupirate_markdown::Markdown;
///
/// let html = Markdown::new().to_html("# Hello\n\nSome *text*.");
/// assert!(html.contains("<h1>Hello</h1>"));
/// ```
#[derive(Debug, Clone)]
pub struct Markdown {
    options: Options,
}

impl Default for Markdown {
    fn default() -> Self {
        Self::new()
    }
}

impl Markdown {
    /// A renderer with GitHub-flavored defaults (tables, strikethrough,
    /// task lists).
    pub fn new() -> Self {
        let mut options = Options::empty();
        options.insert(Options::ENABLE_TABLES);
        options.insert(Options::ENABLE_STRIKETHROUGH);
        options.insert(Options::ENABLE_TASKLISTS);
        Self { options }
    }

    /// A renderer built from the package config.
    pub fn from_config(config: &crate::config::MarkdownConfig) -> Self {
        let mut options = Options::empty();
        if config.tables {
            options.insert(Options::ENABLE_TABLES);
        }
        if config.strikethrough {
            options.insert(Options::ENABLE_STRIKETHROUGH);
        }
        if config.tasklists {
            options.insert(Options::ENABLE_TASKLISTS);
        }
        if config.footnotes {
            options.insert(Options::ENABLE_FOOTNOTES);
        }
        if config.smart_punctuation {
            options.insert(Options::ENABLE_SMART_PUNCTUATION);
        }
        Self { options }
    }

    /// Render Markdown to an HTML string.
    ///
    /// Raw HTML in the input is stripped (never emitted), and links or
    /// images pointing at `javascript:`, `data:` (links), or `vbscript:`
    /// destinations are unwrapped to plain text, so user-supplied
    /// Markdown cannot inject script into the page.
    pub fn to_html(&self, markdown: &str) -> String {
        let parser = Parser::new_ext(markdown, self.options);
        let events = sanitize_events(parser);
        let mut output = String::new();
        html::push_html(&mut output, events.into_iter());
        output
    }
}

/// Render Markdown to HTML with the default options.
pub fn to_html(markdown: &str) -> String {
    Markdown::new().to_html(markdown)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn renders_headings_paragraphs_and_emphasis() {
        let html = Markdown::new().to_html("# Hello\n\nSome *emphasised* and **bold** text.");
        assert!(html.contains("<h1>Hello</h1>"));
        assert!(html.contains("<em>emphasised</em>"));
        assert!(html.contains("<strong>bold</strong>"));
    }

    #[test]
    fn renders_links_and_code() {
        let html = Markdown::new().to_html("See [Laravel](https://laravel.com) and `code`.");
        assert!(html.contains("<a href=\"https://laravel.com\">Laravel</a>"));
        assert!(html.contains("<code>code</code>"));
    }

    #[test]
    fn renders_tables_and_task_lists() {
        let html =
            Markdown::new().to_html("| A | B |\n|---|---|\n| 1 | 2 |\n\n- [x] done\n- [ ] todo\n");
        assert!(html.contains("<table>"));
        assert!(html.contains("checkbox"));
    }

    #[test]
    fn strikethrough_and_footnotes_follow_config() {
        let config = crate::config::MarkdownConfig {
            tables: true,
            strikethrough: false,
            tasklists: true,
            footnotes: true,
            smart_punctuation: false,
        };
        let html =
            Markdown::from_config(&config).to_html("~~gone~~ and a note[^1].\n\n[^1]: The note.\n");
        assert!(!html.contains("<del>gone</del>"));
        assert!(html.contains("footnote"));
    }

    #[test]
    fn empty_input_renders_empty() {
        assert_eq!(Markdown::new().to_html(""), "");
    }

    #[test]
    fn raw_html_is_stripped_not_executed() {
        // SECURITY (Phase 3): raw HTML in user markdown must not reach the
        // page — <script>, event handlers, and <iframe> are stored XSS.
        let html = Markdown::new().to_html(
            "<script>alert(1)</script>\n\n<img src=x onerror=alert(1)>\n\n<iframe src=\"https://evil.example\"></iframe>\n\nhello <b>bold</b>",
        );
        assert!(!html.contains("<script"), "script tag leaked: {html}");
        assert!(!html.contains("onerror"), "event handler leaked: {html}");
        assert!(!html.contains("<iframe"), "iframe leaked: {html}");
        assert!(!html.contains("<img"), "raw img tag leaked: {html}");
        assert!(!html.contains("<b>"), "raw b tag leaked: {html}");
        assert!(html.contains("hello"), "plain text must survive: {html}");
        assert!(
            html.contains("bold"),
            "text inside raw tags must survive: {html}"
        );
    }

    #[test]
    fn dangerous_link_schemes_are_neutralized() {
        // SECURITY (Phase 3): javascript:/data:/vbscript: link targets
        // must not survive as clickable hrefs; the link text stays.
        for dest in [
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "java\tscript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox(1)",
        ] {
            let html = Markdown::new().to_html(&format!("[click]({dest})"));
            assert!(
                !html.contains("javascript:"),
                "href leaked for {dest}: {html}"
            );
            assert!(
                !html.contains("data:text/html"),
                "href leaked for {dest}: {html}"
            );
            assert!(
                !html.contains("vbscript:"),
                "href leaked for {dest}: {html}"
            );
            assert!(!html.contains("<a "), "anchor survived for {dest}: {html}");
            assert!(
                html.contains("click"),
                "link text must survive for {dest}: {html}"
            );
        }
        // Ordinary links are unaffected.
        let html = Markdown::new().to_html("[ok](https://example.com/page)");
        assert!(
            html.contains("<a href=\"https://example.com/page\">ok</a>"),
            "{html}"
        );
    }

    proptest! {
        #[test]
        fn fuzz_output_never_contains_active_content(s in ".*") {
            // SECURITY (Phase 3): no input may produce executable markup.
            let html = Markdown::new().to_html(&s).to_ascii_lowercase();
            prop_assert!(!html.contains("<script"));
            prop_assert!(!html.contains("javascript:"));
            prop_assert!(!html.contains("onerror="));
            prop_assert!(!html.contains("<iframe"));
            prop_assert!(!html.contains("vbscript:"));
        }
    }

}
