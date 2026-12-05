//! Spatie-style wildcard permissions.
//!
//! When enabled (`PERMISSION_ENABLE_WILDCARD`), a granted permission
//! name is a pattern, not just a literal. Parts are separated by dots,
//! subparts by commas, and `*` means ALL (not ANY):
//!
//! - `posts.*` matches `posts.create`, `posts.edit`, `posts.delete`,
//!   and anything else under `posts`. It is the same as granting
//!   `posts`: a granted permission implies everything below it.
//! - `*.create` matches `posts.create`, `users.create`, and any other
//!   `*.create`.
//! - `posts.create,edit` matches `posts.create` and `posts.edit`.
//! - `posts,users.create,update,view` matches those three actions on
//!   both resources.
//!
//! The matching is Spatie's `WildcardPermission` algorithm, ported
//! from the upstream PHP source: the model's granted permissions are
//! built into a nested index per guard, and a wanted permission is
//! checked by walking its parts down that index. A part that is
//! missing from the index fails the check, unless the index holds a
//! `*` at that level; reaching a granted permission's end (a terminal
//! node) passes, because a granted permission implies everything
//! below it. A granted permission with an empty part (for example
//! `posts..create` or `posts.`) is malformed and the check errors
//! instead of guessing.

use std::collections::HashMap;

/// The wildcard token: `*` means ALL at that part.
pub const WILDCARD_TOKEN: &str = "*";

/// Parts of a permission name are separated by dots.
pub const PART_DELIMITER: char = '.';

/// Subparts inside one part are separated by commas.
pub const SUBPART_DELIMITER: char = ',';

/// One node of the wildcard index: the granted permissions below
/// this point, plus whether a granted permission ends here.
#[derive(Debug, Default)]
pub struct WildcardIndex {
    children: HashMap<String, WildcardIndex>,
    terminal: bool,
}

impl WildcardIndex {
    /// Build the index from the granted permission names. Errors when
    /// a granted permission is malformed (an empty part or subpart),
    /// so a bad stored name fails the check instead of matching
    /// silently.
    pub fn build(granted: &[String]) -> laravel::Result<Self> {
        let mut index = WildcardIndex::default();
        for name in granted {
            index.insert(name)?;
        }
        Ok(index)
    }

    fn insert(&mut self, permission: &str) -> laravel::Result<()> {
        let parts: Vec<&str> = permission.split(PART_DELIMITER).collect();
        self.insert_parts(&parts, permission)
    }

    fn insert_parts(&mut self, parts: &[&str], permission: &str) -> laravel::Result<()> {
        if parts.is_empty() {
            self.terminal = true;
            return Ok(());
        }
        let part = parts[0];
        if part.is_empty() {
            return Err(malformed(permission));
        }
        if !part.contains(SUBPART_DELIMITER) {
            let child = self.children.entry(part.to_owned()).or_default();
            return child.insert_parts(&parts[1..], permission);
        }
        for subpart in part.split(SUBPART_DELIMITER) {
            if subpart.is_empty() {
                return Err(malformed(permission));
            }
            let child = self.children.entry(subpart.to_owned()).or_default();
            child.insert_parts(&parts[1..], permission)?;
        }
        Ok(())
    }

    /// Whether any granted permission in this index implies the wanted
    /// permission. The wanted name is walked as-is (it is not
    /// validated): an empty part in it looks up the terminal marker,
    /// which is the upstream behaviour.
    pub fn implies(&self, wanted: &str) -> bool {
        let parts: Vec<&str> = wanted.split(PART_DELIMITER).collect();
        self.check(&parts)
    }

    fn check(&self, parts: &[&str]) -> bool {
        // A granted permission ends here, so everything below it is
        // implied: `posts` implies `posts.create`.
        if self.terminal {
            return true;
        }
        if parts.is_empty() {
            return false;
        }
        let first = parts[0];
        if let Some(child) = self.children.get(first) {
            if child.check(&parts[1..]) {
                return true;
            }
        }
        if let Some(child) = self.children.get(WILDCARD_TOKEN) {
            return child.check(&parts[1..]);
        }
        false
    }
}

fn malformed(permission: &str) -> laravel::Error {
    laravel::Error::msg(format!(
        "wildcard permission `{permission}` is not properly formatted"
    ))
}

/// Whether any of the granted permission names implies the wanted
/// permission, using Spatie's wildcard rules. A malformed granted
/// name errors instead of matching silently.
pub fn wildcard_implies(granted: &[String], wanted: &str) -> laravel::Result<bool> {
    let index = WildcardIndex::build(granted)?;
    Ok(index.implies(wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn granted(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn prefix_wildcard_matches_everything_below() {
        assert!(wildcard_implies(&granted(&["posts.*"]), "posts.create").unwrap());
        assert!(wildcard_implies(&granted(&["posts.*"]), "posts.edit").unwrap());
        assert!(wildcard_implies(&granted(&["posts.*"]), "posts.delete").unwrap());
        assert!(wildcard_implies(&granted(&["posts.*"]), "posts.create.1").unwrap());
        assert!(!wildcard_implies(&granted(&["posts.*"]), "comments.create").unwrap());
        assert!(!wildcard_implies(&granted(&["posts.*"]), "posts").unwrap());
    }

    #[test]
    fn a_plain_prefix_implies_everything_below_it() {
        assert!(wildcard_implies(&granted(&["posts"]), "posts.create").unwrap());
        assert!(wildcard_implies(&granted(&["posts"]), "posts").unwrap());
        assert!(!wildcard_implies(&granted(&["posts"]), "comments.create").unwrap());
    }

    #[test]
    fn star_matches_any_resource_for_one_action() {
        assert!(wildcard_implies(&granted(&["*.create"]), "posts.create").unwrap());
        assert!(wildcard_implies(&granted(&["*.create"]), "users.create").unwrap());
        assert!(!wildcard_implies(&granted(&["*.create"]), "posts.edit").unwrap());
    }

    #[test]
    fn a_bare_star_matches_everything() {
        assert!(wildcard_implies(&granted(&["*"]), "posts.create").unwrap());
        assert!(wildcard_implies(&granted(&["*"]), "anything.at.all").unwrap());
    }

    #[test]
    fn comma_subparts_match_each_listed_action() {
        assert!(wildcard_implies(&granted(&["posts.create,edit"]), "posts.create").unwrap());
        assert!(wildcard_implies(&granted(&["posts.create,edit"]), "posts.edit").unwrap());
        assert!(!wildcard_implies(&granted(&["posts.create,edit"]), "posts.delete").unwrap());
        assert!(
            wildcard_implies(&granted(&["posts,users.create,update,view"]), "users.view").unwrap()
        );
        assert!(!wildcard_implies(
            &granted(&["posts,users.create,update,view"]),
            "users.delete"
        )
        .unwrap());
        assert!(wildcard_implies(&granted(&["posts.*.1,4,6"]), "posts.edit.4").unwrap());
        assert!(!wildcard_implies(&granted(&["posts.*.1,4,6"]), "posts.edit.2").unwrap());
    }

    #[test]
    fn a_non_wildcard_permission_matches_exactly() {
        assert!(wildcard_implies(&granted(&["edit posts"]), "edit posts").unwrap());
        assert!(!wildcard_implies(&granted(&["edit posts"]), "edit articles").unwrap());
        assert!(!wildcard_implies(&granted(&["edit posts"]), "edit").unwrap());
    }

    #[test]
    fn malformed_granted_names_error() {
        assert!(wildcard_implies(&granted(&["posts..create"]), "posts.create").is_err());
        assert!(wildcard_implies(&granted(&["posts."]), "posts.create").is_err());
        assert!(wildcard_implies(&granted(&[".posts"]), "posts.create").is_err());
        assert!(wildcard_implies(&granted(&["posts.create,,edit"]), "posts.create").is_err());
    }
}
