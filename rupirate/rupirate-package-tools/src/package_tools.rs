use crate::config::PackageToolsConfig;

/// Scaffolding service for Laravel Rust packages.
///
/// Build a [`Package`](crate::Package) with the configured defaults
/// (license, author) applied, then scaffold it into a directory.
pub struct PackageTools {
    license: String,
    author: String,
}

impl PackageTools {
    /// Build from the package config section.
    pub fn new(config: &PackageToolsConfig) -> Self {
        Self {
            license: config.license.clone(),
            author: config.author.clone(),
        }
    }

    /// Start describing a package, with the configured license and author
    /// already applied.
    pub fn package(&self, name: impl Into<String>) -> crate::Package {
        crate::Package::new(name)
            .license(self.license.clone())
            .author(self.author.clone())
    }

    /// The default license for scaffolded packages.
    pub fn license(&self) -> &str {
        &self.license
    }

    /// The default author for scaffolded packages.
    pub fn author(&self) -> &str {
        &self.author
    }
}
