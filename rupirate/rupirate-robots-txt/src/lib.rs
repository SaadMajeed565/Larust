//! Parse and generate `robots.txt` files, and answer the question every
//! crawler asks: *am I allowed to fetch this URL?*
//!
//! Follows the robots exclusion protocol as commonly implemented: rules are
//! grouped by user-agent, the most specific (longest) matching rule wins,
//! `Allow` beats `Disallow` on a tie, and a group with no rules allows
//! everything.
//!
//! ```rust
//! use rupirate_robots_txt::RobotsTxt;
//!
//! let robots = RobotsTxt::parse("User-agent: *\nDisallow: /private/\n");
//! assert!(!robots.is_allowed("*", "/private/file.html"));
//! assert!(robots.is_allowed("*", "/public/file.html"));
//! ```

use thiserror::Error;

/// Errors that can occur while working with robots.txt data.
#[derive(Debug, Error)]
pub enum RobotsTxtError {
    /// A line could not be understood (currently unused — parsing is
    /// lenient — but kept so the API can grow strictness later).
    #[error("could not parse robots.txt line: {0}")]
    Parse(String),
}

/// A single allow/disallow rule.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Rule {
    /// The path pattern (`*` matches any sequence, `$` anchors the end).
    pattern: String,
    /// `true` for Allow, `false` for Disallow.
    allow: bool,
}

/// One `User-agent:` group and its rules.
#[derive(Debug, Clone, Default)]
struct Group {
    agents: Vec<String>,
    rules: Vec<Rule>,
    crawl_delay: Option<f64>,
}

/// A parsed robots.txt document.
#[derive(Debug, Clone, Default)]
pub struct RobotsTxt {
    groups: Vec<Group>,
    sitemaps: Vec<String>,
}

impl RobotsTxt {
    /// Parse robots.txt text. Parsing is lenient: unknown directives and
    /// malformed lines are ignored, comments (`#`) are stripped.
    pub fn parse(text: &str) -> Self {
        let mut robots = RobotsTxt::default();
        let mut current: Option<usize> = None;
        let mut saw_rule_in_group = false;

        for raw_line in text.lines() {
            let line = match raw_line.find('#') {
                Some(idx) => &raw_line[..idx],
                None => raw_line,
            };
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let (key, value) = match line.split_once(':') {
                Some((k, v)) => (k.trim().to_ascii_lowercase(), v.trim().to_string()),
                None => continue,
            };
            match key.as_str() {
                "user-agent" => {
                    // A new group starts when the previous group already
                    // has rules; consecutive User-agent lines before any
                    // rule extend the same group.
                    let start_new = match current {
                        Some(idx) => saw_rule_in_group && !robots.groups[idx].agents.is_empty(),
                        None => true,
                    };
                    if start_new {
                        robots.groups.push(Group {
                            agents: vec![value],
                            ..Default::default()
                        });
                        current = Some(robots.groups.len() - 1);
                        saw_rule_in_group = false;
                    } else if let Some(idx) = current {
                        robots.groups[idx].agents.push(value);
                    }
                }
                "disallow" | "allow" => {
                    let Some(idx) = current else { continue };
                    if value.is_empty() {
                        // An empty Disallow means "allow everything"; it
                        // adds no restriction, so record nothing.
                        saw_rule_in_group = true;
                        continue;
                    }
                    robots.groups[idx].rules.push(Rule {
                        pattern: value,
                        allow: key == "allow",
                    });
                    saw_rule_in_group = true;
                }
                "crawl-delay" => {
                    if let Some(idx) = current {
                        if let Ok(delay) = value.parse::<f64>() {
                            robots.groups[idx].crawl_delay = Some(delay);
                        }
                    }
                }
                "sitemap" => {
                    robots.sitemaps.push(value);
                }
                _ => {}
            }
        }
        robots
    }

    /// Is `user_agent` allowed to fetch `path` (the path + query part of a
    /// URL, e.g. `/search?q=x`)? The most specific matching rule wins;
    /// `Allow` wins ties; no matching rule means allowed.
    pub fn is_allowed(&self, user_agent: &str, path: &str) -> bool {
        let mut best_len: Option<usize> = None;
        let mut best_allow = true;

        for group in self.groups_matching(user_agent) {
            for rule in &group.rules {
                if rule.pattern.is_empty() {
                    continue;
                }
                if pattern_matches(&rule.pattern, path) {
                    let len = rule.pattern.len();
                    match best_len {
                        None => {
                            best_len = Some(len);
                            best_allow = rule.allow;
                        }
                        Some(best) if len > best => {
                            best_len = Some(len);
                            best_allow = rule.allow;
                        }
                        Some(best) if len == best && rule.allow => {
                            best_allow = true;
                        }
                        _ => {}
                    }
                }
            }
        }
        best_allow
    }

    /// The crawl delay (in seconds) for `user_agent`, if one is declared.
    pub fn crawl_delay(&self, user_agent: &str) -> Option<f64> {
        self.groups_matching(user_agent).find_map(|g| g.crawl_delay)
    }

    /// All sitemap URLs declared in the document.
    pub fn sitemaps(&self) -> &[String] {
        &self.sitemaps
    }

    /// Serialize the document back to robots.txt text.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for group in &self.groups {
            for agent in &group.agents {
                out.push_str(&format!("User-agent: {agent}\n"));
            }
            if let Some(delay) = group.crawl_delay {
                out.push_str(&format!("Crawl-delay: {delay}\n"));
            }
            for rule in &group.rules {
                let directive = if rule.allow { "Allow" } else { "Disallow" };
                out.push_str(&format!("{directive}: {}\n", rule.pattern));
            }
            out.push('\n');
        }
        for sitemap in &self.sitemaps {
            out.push_str(&format!("Sitemap: {sitemap}\n"));
        }
        out
    }

    fn groups_matching<'a>(&'a self, user_agent: &str) -> impl Iterator<Item = &'a Group> {
        let ua = user_agent.to_ascii_lowercase();
        // RFC 9309 / Google: the most specific matching user-agent group
        // wins exclusively. Exact agent matches beat `*`; only fall back
        // to the wildcard group when no specific group matches.
        let has_exact = self.groups.iter().any(|g| {
            g.agents
                .iter()
                .any(|a| a != "*" && a.to_ascii_lowercase() == ua)
        });
        self.groups.iter().filter(move |g| {
            if has_exact {
                g.agents
                    .iter()
                    .any(|a| a != "*" && a.to_ascii_lowercase() == ua)
            } else {
                g.agents.iter().any(|a| a == "*")
            }
        })
    }
}

/// Match a robots.txt path pattern against a path. `*` matches any run of
/// characters, a trailing `$` anchors the end.
fn pattern_matches(pattern: &str, path: &str) -> bool {
    let anchored = pattern.ends_with('$');
    let pattern = pattern.strip_suffix('$').unwrap_or(pattern);
    // Split on `*` and require the segments to appear in order.
    let mut rest = path;
    let mut segments = pattern.split('*').peekable();
    let first = segments.next().unwrap_or("");
    if !first.is_empty() {
        if !rest.starts_with(first) {
            return false;
        }
        rest = &rest[first.len()..];
    }
    while let Some(seg) = segments.next() {
        let last = segments.peek().is_none();
        if seg.is_empty() {
            continue;
        }
        match rest.find(seg) {
            Some(idx) => {
                if last && anchored && idx + seg.len() != rest.len() {
                    return false;
                }
                rest = &rest[idx + seg.len()..];
            }
            None => return false,
        }
    }
    true
}

/// Builder for generating a robots.txt document.
#[derive(Debug, Default)]
pub struct RobotsTxtBuilder {
    groups: Vec<Group>,
    sitemaps: Vec<String>,
}

impl RobotsTxtBuilder {
    /// Start a new empty builder.
    pub fn new() -> Self {
        Self::default()
    }

    /// Start a rule group for `agent` (e.g. `"*"` or `"Googlebot"`).
    pub fn group(mut self, agent: impl Into<String>) -> GroupBuilder {
        self.groups.push(Group {
            agents: vec![agent.into()],
            ..Default::default()
        });
        let index = self.groups.len() - 1;
        GroupBuilder {
            builder: self,
            index,
        }
    }

    /// Add a sitemap URL to the document.
    pub fn sitemap(mut self, url: impl Into<String>) -> Self {
        self.sitemaps.push(url.into());
        self
    }

    /// Render the document.
    pub fn build(self) -> String {
        RobotsTxt {
            groups: self.groups,
            sitemaps: self.sitemaps,
        }
        .to_text()
    }
}

/// A group under construction; call `.done()` to return to the document
/// builder (or add another group).
pub struct GroupBuilder {
    builder: RobotsTxtBuilder,
    index: usize,
}

impl GroupBuilder {
    /// Add a `Disallow` rule to this group.
    pub fn disallow(mut self, pattern: impl Into<String>) -> Self {
        self.builder.groups[self.index].rules.push(Rule {
            pattern: pattern.into(),
            allow: false,
        });
        self
    }

    /// Add an `Allow` rule to this group.
    pub fn allow(mut self, pattern: impl Into<String>) -> Self {
        self.builder.groups[self.index].rules.push(Rule {
            pattern: pattern.into(),
            allow: true,
        });
        self
    }

    /// Set the `Crawl-delay` for this group (seconds).
    pub fn crawl_delay(mut self, seconds: f64) -> Self {
        self.builder.groups[self.index].crawl_delay = Some(seconds);
        self
    }

    /// Finish this group and return to the document builder.
    pub fn done(self) -> RobotsTxtBuilder {
        self.builder
    }

    /// Finish this group and render the document.
    pub fn build(self) -> String {
        self.builder.build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const SAMPLE: &str = "\
User-agent: Googlebot
Disallow: /nogooglebot/

User-agent: *
Disallow: /private/
Allow: /private/public/
Crawl-delay: 10

Sitemap: https://example.com/sitemap.xml
";

    #[test]
    fn wildcard_disallow_blocks_private_paths() {
        let robots = RobotsTxt::parse(SAMPLE);
        assert!(!robots.is_allowed("SomeBot", "/private/file.html"));
        assert!(robots.is_allowed("SomeBot", "/public/file.html"));
    }

    #[test]
    fn allow_beats_disallow_when_more_specific() {
        let robots = RobotsTxt::parse(SAMPLE);
        assert!(robots.is_allowed("SomeBot", "/private/public/page.html"));
    }

    #[test]
    fn specific_agent_group_applies_to_that_agent_only() {
        let robots = RobotsTxt::parse(SAMPLE);
        assert!(!robots.is_allowed("Googlebot", "/nogooglebot/page.html"));
        // Googlebot has its own group, so the `*` Disallow:/private/ does
        // not apply (RFC 9309 exclusive most-specific match).
        assert!(robots.is_allowed("Googlebot", "/private/file.html"));
        assert!(robots.is_allowed("OtherBot", "/nogooglebot/page.html"));
        assert!(!robots.is_allowed("OtherBot", "/private/file.html"));
    }

    #[test]
    fn crawl_delay_and_sitemaps_are_read() {
        let robots = RobotsTxt::parse(SAMPLE);
        assert_eq!(robots.crawl_delay("*"), Some(10.0));
        // Googlebot's own group has no Crawl-delay, and `*` does not apply
        // once a specific group matched.
        assert_eq!(robots.crawl_delay("Googlebot"), None);
        assert_eq!(
            robots.sitemaps(),
            ["https://example.com/sitemap.xml".to_string()]
        );
    }

    #[test]
    fn empty_disallow_means_allow_everything() {
        let robots = RobotsTxt::parse("User-agent: *\nDisallow:\n");
        assert!(robots.is_allowed("*", "/anything"));
    }

    #[test]
    fn wildcard_and_end_anchor_patterns_match() {
        let robots = RobotsTxt::parse("User-agent: *\nDisallow: /*.pdf$\nDisallow: /tmp/*\n");
        assert!(!robots.is_allowed("*", "/files/doc.pdf"));
        assert!(robots.is_allowed("*", "/files/doc.pdf?page=1"));
        assert!(!robots.is_allowed("*", "/tmp/anything"));
    }

    #[test]
    fn builder_round_trips_through_parser() {
        let text = RobotsTxtBuilder::new()
            .group("*")
            .disallow("/admin/")
            .allow("/admin/login")
            .done()
            .sitemap("https://example.com/sitemap.xml")
            .build();
        let robots = RobotsTxt::parse(&text);
        assert!(!robots.is_allowed("*", "/admin/dashboard"));
        assert!(robots.is_allowed("*", "/admin/login"));
        assert_eq!(robots.sitemaps().len(), 1);
    }

    proptest! {
        #[test]
        fn fuzz_parse_never_panics_and_round_trips(s in ".*") {
            let robots = RobotsTxt::parse(&s);
            // Querying must never panic on any input.
            let _ = robots.is_allowed("*", "/x");
            let _ = robots.is_allowed("Googlebot", "/admin");
            let _ = robots.crawl_delay("*");
            let _ = robots.sitemaps();
            // Generated text re-parses to the same decisions.
            let text = robots.to_text();
            let reparsed = RobotsTxt::parse(&text);
            prop_assert_eq!(robots.is_allowed("*", "/x"), reparsed.is_allowed("*", "/x"));
            prop_assert_eq!(robots.is_allowed("*", "/admin"), reparsed.is_allowed("*", "/admin"));
        }
    }

}
