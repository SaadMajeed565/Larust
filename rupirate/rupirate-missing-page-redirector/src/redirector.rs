//! Redirect rules: exact matches and one-`*` wildcards.

use std::sync::RwLock;

use serde::{Deserialize, Serialize};

/// One redirect rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedirectRule {
    /// The old path. Exact, or with one `*` wildcard, e.g. `/blog/*`.
    pub from: String,
    /// The new path. A `*` is replaced with the wildcard capture.
    pub to: String,
    /// HTTP status: 301 (permanent) or 302 (temporary). Defaults to 301.
    #[serde(default = "default_status")]
    pub status: u16,
}

fn default_status() -> u16 {
    301
}

impl RedirectRule {
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            status: 301,
        }
    }

    pub fn with_status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }

    /// Match a request path against this rule. Returns the redirect
    /// target with the wildcard capture substituted, or `None`.
    pub fn matches(&self, path: &str) -> Option<String> {
        match self.from.split_once('*') {
            None => (self.from == path).then(|| self.to.clone()),
            Some((prefix, suffix)) => {
                let rest = path.strip_prefix(prefix)?;
                let captured = rest.strip_suffix(suffix)?;
                Some(self.to.replacen('*', captured, 1))
            }
        }
    }
}

/// The redirect target a rule resolves to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redirect {
    pub to: String,
    pub status: u16,
}

/// Holds the redirect rules and resolves request paths against them.
/// Rules are checked in order; the first match wins.
pub struct Redirector {
    rules: RwLock<Vec<RedirectRule>>,
}

impl Redirector {
    pub fn new(rules: Vec<RedirectRule>) -> Self {
        Self {
            rules: RwLock::new(rules),
        }
    }

    /// Parse rules from the config JSON array. Bad JSON yields no rules.
    pub fn from_json(json: &str) -> Self {
        let rules: Vec<RedirectRule> = serde_json::from_str(json).unwrap_or_default();
        Self::new(rules)
    }

    /// Add a rule at runtime (checked after the rules already present).
    pub fn register(&self, rule: RedirectRule) {
        self.rules.write().unwrap_or_else(|e| e.into_inner()).push(rule);
    }

    /// All registered rules, in order.
    pub fn rules(&self) -> Vec<RedirectRule> {
        self.rules.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Resolve a request path to a redirect, or `None` when no rule
    /// matches.
    pub fn resolve(&self, path: &str) -> Option<Redirect> {
        let rules = self.rules.read().unwrap_or_else(|e| e.into_inner());
        rules.iter().find_map(|rule| {
            rule.matches(path).map(|to| Redirect {
                to,
                status: rule.status,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_match() {
        let rule = RedirectRule::new("/old-page", "/new-page");
        assert_eq!(rule.matches("/old-page"), Some("/new-page".to_string()));
        assert_eq!(rule.matches("/other"), None);
    }

    #[test]
    fn wildcard_captures_the_middle() {
        let rule = RedirectRule::new("/blog/*", "/news/*");
        assert_eq!(
            rule.matches("/blog/hello-world"),
            Some("/news/hello-world".to_string())
        );
        assert_eq!(rule.matches("/blog/"), Some("/news/".to_string()));
        assert_eq!(rule.matches("/other/x"), None);
    }

    #[test]
    fn wildcard_with_suffix() {
        let rule = RedirectRule::new("/docs/*.html", "/help/*.md");
        assert_eq!(
            rule.matches("/docs/guide.html"),
            Some("/help/guide.md".to_string())
        );
        assert_eq!(rule.matches("/docs/guide.pdf"), None);
    }

    #[test]
    fn first_match_wins() {
        let redirector = Redirector::new(vec![
            RedirectRule::new("/old", "/first"),
            RedirectRule::new("/old", "/second"),
        ]);
        assert_eq!(
            redirector.resolve("/old"),
            Some(Redirect {
                to: "/first".into(),
                status: 301
            })
        );
        assert_eq!(redirector.resolve("/missing"), None);
    }

    #[test]
    fn from_json_parses_rules() {
        let redirector = Redirector::from_json(r#"[{"from":"/a","to":"/b","status":302}]"#);
        assert_eq!(
            redirector.resolve("/a"),
            Some(Redirect {
                to: "/b".into(),
                status: 302
            })
        );
        let empty = Redirector::from_json("not json");
        assert_eq!(empty.resolve("/a"), None);
    }

    #[test]
    fn poisoned_lock_recovers_instead_of_panicking() {
        // SECURITY (Phase 3): a poisoned RwLock must not wedge the
        // service forever. A panic while holding the write guard
        // poisons the lock; later requests must recover the guard and
        // keep serving instead of panicking on every call.
        let redirector = Redirector::new(vec![RedirectRule::new("/old", "/new")]);
        std::thread::scope(|scope| {
            let handle = scope.spawn(|| {
                // Panic while holding the write guard; the panic is
                // caught here, but the lock stays poisoned.
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let _guard = redirector.rules.write().unwrap_or_else(|e| e.into_inner());
                    panic!("poison the redirector lock");
                }));
            });
            handle.join().unwrap();
        });
        assert!(redirector.rules.is_poisoned());
        assert_eq!(
            redirector.resolve("/old"),
            Some(Redirect { to: "/new".into(), status: 301 })
        );
        assert_eq!(redirector.resolve("/missing"), None);
    }
}
