use laravel::config::Section;

/// Configuration for the package-tools package.
#[derive(Clone, Section)]
pub struct PackageToolsConfig {
    /// Default crate-name prefix for new packages (e.g. `rupirate`).
    #[env("PACKAGE_TOOLS_NAMESPACE", default = "rupirate")]
    pub namespace: String,
    /// License written into scaffolded `Cargo.toml` files.
    #[env("PACKAGE_TOOLS_LICENSE", default = "MIT")]
    pub license: String,
    /// Author line written into scaffolded `Cargo.toml` files (empty = none).
    #[env("PACKAGE_TOOLS_AUTHOR", default = "")]
    pub author: String,
}
