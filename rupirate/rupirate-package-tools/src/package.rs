use std::fs;
use std::path::{Path, PathBuf};

/// Errors the scaffolder can return.
#[derive(Debug, thiserror::Error)]
pub enum PackageToolsError {
    #[error("invalid package name {0:?}: use lowercase letters, digits and hyphens, starting with a letter")]
    InvalidName(String),
    #[error("invalid scaffold destination: {0}")]
    InvalidDestination(String),
    #[error("invalid package metadata: {0}")]
    InvalidMetadata(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

fn path_contains_nul(path: &Path) -> bool {
    path.as_os_str().as_encoded_bytes().contains(&0)
}

fn validate_metadata_field(value: &str, field: &str) -> Result<(), PackageToolsError> {
    if value.contains('\0') {
        return Err(PackageToolsError::InvalidMetadata(format!(
            "{field} must not contain NUL bytes"
        )));
    }
    Ok(())
}

/// Escape a string for a TOML basic (`"..."`) value.
fn escape_toml_basic_string(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            c if c.is_control() => {}
            _c => escaped.push(ch),
        }
    }
    escaped
}

/// One-line summary safe to embed after `//!` in generated Rust sources.
fn sanitize_rust_doc_summary(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn validate_scaffold_rel_path(rel: &str) -> Result<(), PackageToolsError> {
    if rel.is_empty() || rel.contains('\0') || rel.starts_with('/') {
        return Err(PackageToolsError::InvalidDestination(format!(
            "invalid relative path {rel:?}"
        )));
    }
    if rel.split('/').any(|part| part.is_empty() || part == "..") {
        return Err(PackageToolsError::InvalidDestination(format!(
            "invalid relative path {rel:?}"
        )));
    }
    Ok(())
}

/// A Laravel Rust package, described fluently and scaffolded into a
/// complete, working crate.
///
/// This is the Rust version of Spatie's `Package` class from
/// `spatie/laravel-package-tools`: one builder, one call, a package.
///
/// ```ignore
/// Package::new("rupirate-settings")
///     .description("Typed settings for Laravel Rust.")
///     .has_config_file()
///     .has_commands()
///     .scaffold("rupirate-settings")?;
/// ```
#[derive(Clone, Debug)]
pub struct Package {
    name: String,
    description: String,
    license: String,
    author: String,
    config_file: bool,
    views: bool,
    migrations: bool,
    commands: bool,
    routes: bool,
    models: bool,
}

impl Package {
    /// Start describing a package by crate name, e.g. `rupirate-settings`.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: String::new(),
            license: "MIT".to_string(),
            author: String::new(),
            config_file: false,
            views: false,
            migrations: false,
            commands: false,
            routes: false,
            models: false,
        }
    }

    /// Short description, written into the scaffolded `Cargo.toml`.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// License for the scaffolded crate (default `MIT`).
    pub fn license(mut self, license: impl Into<String>) -> Self {
        self.license = license.into();
        self
    }

    /// Author line for the scaffolded crate (empty = none).
    pub fn author(mut self, author: impl Into<String>) -> Self {
        self.author = author.into();
        self
    }

    /// The package ships a config section (`src/config.rs`).
    pub fn has_config_file(mut self) -> Self {
        self.config_file = true;
        self
    }

    /// The package ships embedded views (`resources/views/`, MiniJinja).
    pub fn has_views(mut self) -> Self {
        self.views = true;
        self
    }

    /// The package ships migrations (`database/migrations/` + `build.rs`).
    pub fn has_migrations(mut self) -> Self {
        self.migrations = true;
        self
    }

    /// The package ships console commands (`src/commands.rs`).
    pub fn has_commands(mut self) -> Self {
        self.commands = true;
        self
    }

    /// The package ships HTTP routes (`src/http.rs`).
    pub fn has_routes(mut self) -> Self {
        self.routes = true;
        self
    }

    /// The package ships a database model (`src/models.rs`).
    pub fn has_models(mut self) -> Self {
        self.models = true;
        self
    }

    /// The crate name, e.g. `rupirate-settings`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The Rust library name, e.g. `rupirate_settings`.
    pub fn lib_name(&self) -> String {
        self.name.replace('-', "_")
    }

    /// The name without the `rupirate-` (or other) vendor prefix,
    /// e.g. `settings` for `rupirate-settings`.
    pub fn base_name(&self) -> &str {
        self.name
            .split_once('-')
            .map(|(_, rest)| rest)
            .unwrap_or(&self.name)
    }

    /// PascalCase of the base name, e.g. `SiteSearch`.
    pub fn pascal_name(&self) -> String {
        self.base_name()
            .split('-')
            .filter(|part| !part.is_empty())
            .map(|part| {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                    None => String::new(),
                }
            })
            .collect()
    }

    /// The service provider type name, e.g. `SettingsServiceProvider`.
    pub fn provider_name(&self) -> String {
        format!("{}ServiceProvider", self.pascal_name())
    }

    /// The config section type name, e.g. `SettingsConfig`.
    pub fn config_name(&self) -> String {
        format!("{}Config", self.pascal_name())
    }

    /// Validate the crate name.
    pub fn validate(&self) -> Result<(), PackageToolsError> {
        let valid = !self.name.is_empty()
            && self
                .name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase())
            && self
                .name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if valid {
            Ok(())
        } else {
            Err(PackageToolsError::InvalidName(self.name.clone()))
        }
    }

    /// Scaffold the package into `dir` (created if needed). Returns the
    /// files written, relative to `dir`.
    pub fn scaffold(&self, dir: impl AsRef<Path>) -> Result<Vec<PathBuf>, PackageToolsError> {
        self.validate()?;
        validate_metadata_field(&self.description, "description")?;
        validate_metadata_field(&self.author, "author")?;
        validate_metadata_field(&self.license, "license")?;

        let dir = dir.as_ref();
        if path_contains_nul(dir) {
            return Err(PackageToolsError::InvalidDestination(
                "destination path must not contain NUL bytes".into(),
            ));
        }
        fs::create_dir_all(dir)?;
        let base = dir.canonicalize().map_err(PackageToolsError::Io)?;

        let mut written = Vec::new();
        let mut write = |rel: &str, contents: &str| -> Result<(), PackageToolsError> {
            validate_scaffold_rel_path(rel)?;
            let path = base.join(rel);
            if !path.starts_with(&base) {
                return Err(PackageToolsError::InvalidDestination(format!(
                    "path {} escapes scaffold root",
                    path.display()
                )));
            }
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, contents)?;
            written.push(PathBuf::from(rel));
            Ok(())
        };

        write("Cargo.toml", &self.cargo_toml())?;
        write("src/lib.rs", &self.lib_rs())?;
        write("src/provider.rs", &self.provider_rs())?;
        if self.config_file {
            write("src/config.rs", &self.config_rs())?;
        }
        if self.commands {
            write("src/commands.rs", &self.commands_rs())?;
        }
        if self.routes {
            write("src/http.rs", &self.http_rs())?;
        }
        if self.models {
            write("src/models.rs", &self.models_rs())?;
        }
        if self.views {
            write("resources/views/index.html", "<h1>{{ title }}</h1>\n")?;
        }
        if self.migrations {
            write("build.rs", &self.build_rs())?;
            write(
                &format!(
                    "database/migrations/2026_01_01_000000_create_{}_table.rs",
                    self.base_name()
                ),
                &self.migration_rs(),
            )?;
        }
        write("tests/package.rs", &self.tests_rs())?;
        write("README.md", &self.readme_md())?;
        write("CHANGELOG.md", &self.changelog_md())?;
        Ok(written)
    }

    fn features(&self) -> Vec<&'static str> {
        let mut features = Vec::new();
        if self.views {
            features.push("minijinja");
        }
        if self.models || self.migrations {
            features.push("database");
        }
        features
    }

    fn cargo_toml(&self) -> String {
        let features = self.features();
        let laravel_dep = if features.is_empty() {
            "laravel-rust = { version = \"0.1\", default-features = false }".to_string()
        } else {
            format!(
                "laravel-rust = {{ version = \"0.1\", default-features = false, features = [{}] }}",
                features
                    .iter()
                    .map(|f| format!("\"{f}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let author = if self.author.is_empty() {
            String::new()
        } else {
            format!(
                "\nauthors = [\"{}\"]",
                escape_toml_basic_string(&self.author)
            )
        };
        let description = if self.description.is_empty() {
            format!("A Laravel Rust package: {}.", self.name)
        } else {
            self.description.clone()
        };
        format!(
            "[package]\nname = \"{name}\"\nversion.workspace = true\nedition.workspace = true\nlicense.workspace = true\ndescription = \"{description}\"{author}\n\n[lib]\nname = \"{lib}\"\npath = \"src/lib.rs\"\n\n[dependencies]\n{laravel_dep}\n\n[dev-dependencies]\n{laravel_dep}\n",
            name = self.name,
            description = escape_toml_basic_string(&description),
            author = author,
            lib = self.lib_name(),
            laravel_dep = laravel_dep,
        )
    }

    fn lib_rs(&self) -> String {
        let mut modules = String::new();
        if self.config_file {
            modules.push_str("pub mod config;\n");
        }
        if self.commands {
            modules.push_str("pub mod commands;\n");
        }
        if self.routes {
            modules.push_str("pub mod http;\n");
        }
        if self.models {
            modules.push_str("pub mod models;\n");
        }
        let exports = if self.config_file {
            format!(
                "\npub use config::{config};\npub use provider::{provider};\n",
                config = self.config_name(),
                provider = self.provider_name(),
            )
        } else {
            format!("\npub use provider::{};\n", self.provider_name())
        };
        format!(
            "//! {name} — {desc}\n\n{modules}pub mod provider;\n{exports}",
            name = self.name,
            desc = if self.description.is_empty() {
                "a Laravel Rust package".to_string()
            } else {
                sanitize_rust_doc_summary(&self.description)
            },
            modules = modules,
            exports = exports,
        )
    }

    fn provider_rs(&self) -> String {
        let config_hook = if self.config_file {
            "    fn config(&self, config: &mut Config, env: &Env) {\n        config.discover(env!(\"CARGO_CRATE_NAME\"), env);\n    }\n\n".to_string()
        } else {
            String::new()
        };
        let routes = if self.routes {
            format!(
                "\n        app.routing().web(|route| {{\n            route.get(\"/{base}\", crate::http::index);\n        }});\n",
                base = self.base_name()
            )
        } else {
            String::new()
        };
        let views = if self.views {
            format!(
                "\n        app.views()\n            .namespace(\"{base}\", laravel::embed!(\"resources/views\"));\n",
                base = self.base_name()
            )
        } else {
            String::new()
        };
        let migrations = if self.migrations {
            "\n        app.migrations().add(laravel::db::migrations!(\"database/migrations\"));\n"
                .to_string()
        } else {
            String::new()
        };
        let commands = if self.commands {
            "\n        // Discovers the `#[command]` functions in this crate.\n        app.discover(env!(\"CARGO_CRATE_NAME\"));\n"
                .to_string()
        } else {
            String::new()
        };
        let config_import = if self.config_file {
            "use laravel::config::{Config, Env};\n".to_string()
        } else {
            String::new()
        };
        format!(
            "{config_import}use laravel::container::Registrar;\nuse laravel::foundation::ServiceProvider;\n\n/// Entry point for the {name} package.\npub struct {provider};\n\nimpl ServiceProvider for {provider} {{\n{config_hook}    fn register(&self, app: &mut Registrar) {{{routes}{views}{migrations}{commands}    }}\n}}\n",
            config_import = config_import,
            name = self.name,
            provider = self.provider_name(),
            config_hook = config_hook,
            routes = routes,
            views = views,
            migrations = migrations,
            commands = commands,
        )
    }

    fn config_rs(&self) -> String {
        format!(
            "use laravel::config::Section;\n\n/// Configuration for the {name} package.\n#[derive(Clone, Section)]\npub struct {config} {{\n    /// Enable the {name} package.\n    #[env(\"{env}_ENABLED\", default = true)]\n    pub enabled: bool,\n}}\n",
            name = self.name,
            config = self.config_name(),
            env = self.base_name().to_ascii_uppercase().replace('-', "_"),
        )
    }

    fn commands_rs(&self) -> String {
        format!(
            "use laravel::console::Console;\n\n/// Show info about the {name} package.\n#[laravel::console::command(\"{base}:info\")]\npub async fn info(console: &mut Console) -> laravel::Result<()> {{\n    console.line(\"{name} package\");\n    Ok(())\n}}\n",
            name = self.name,
            base = self.base_name(),
        )
    }

    fn http_rs(&self) -> String {
        format!(
            "/// Show the {name} index page.\npub async fn index() -> &'static str {{\n    \"{name}\"\n}}\n",
            name = self.name,
        )
    }

    fn models_rs(&self) -> String {
        let model = self.pascal_name().trim_end_matches('s').to_string();
        format!(
            "use laravel::model::model;\nuse laravel::time::Timestamp;\n\n/// A {model} record.\n#[model]\npub struct {model} {{\n    pub id: i64,\n    pub created_at: Timestamp,\n    pub updated_at: Timestamp,\n}}\n",
            model = model,
        )
    }

    fn build_rs(&self) -> String {
        "fn main() {\n    println!(\"cargo::rerun-if-changed=database/migrations\");\n}\n"
            .to_string()
    }

    fn migration_rs(&self) -> String {
        format!(
            "use laravel::db::AnyTransaction;\n\npub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {{\n    tx.schema()\n        .create(\"{table}\", |table| {{\n            table.id();\n            table.timestamps();\n        }})\n        .await\n}}\n",
            table = self.base_name(),
        )
    }

    fn tests_rs(&self) -> String {
        let route_test = if self.routes {
            format!(
                "\n#[laravel::test(app = create)]\nasync fn index_route_responds(app: Application) {{\n    app.get(\"/{base}\").await.assert_ok().assert_see(\"{name}\");\n}}\n",
                base = self.base_name(),
                name = self.name,
            )
        } else {
            String::new()
        };
        format!(
            "use laravel::Application;\nuse {lib}::{provider};\n\n/// Minimal test application: testing env + the {name} provider.\nfn create() -> Application {{\n    Application::configure()\n        .for_testing(env!(\"CARGO_MANIFEST_DIR\"))\n        .with_providers(|providers| {{\n            providers.add({provider});\n        }})\n        .create()\n}}\n\n#[laravel::test(app = create)]\nasync fn provider_registers(_app: Application) {{\n    // The provider booted without error.\n}}\n{route_test}",
            lib = self.lib_name(),
            provider = self.provider_name(),
            name = self.name,
            route_test = route_test,
        )
    }

    fn readme_md(&self) -> String {
        format!(
            "# {name}\n\n{desc}\n\n## Install\n\n```toml\n[dependencies]\n{name} = \"0.1\"\n```\n\nRegister the provider in `src/app.rs`:\n\n```rust\nApplication::configure().with_providers(|providers| {{\n    providers.add({lib}::{provider});\n}})\n```\n",
            name = self.name,
            desc = if self.description.is_empty() {
                "A Laravel Rust package.".to_string()
            } else {
                self.description.clone()
            },
            lib = self.lib_name(),
            provider = self.provider_name(),
        )
    }

    fn changelog_md(&self) -> String {
        "# Changelog\n\n## 0.1.0\n\n- Initial release.\n".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_derive_from_the_crate_name() {
        let package = Package::new("rupirate-site-search");
        assert_eq!(package.lib_name(), "rupirate_site_search");
        assert_eq!(package.base_name(), "site-search");
        assert_eq!(package.pascal_name(), "SiteSearch");
        assert_eq!(package.provider_name(), "SiteSearchServiceProvider");
        assert_eq!(package.config_name(), "SiteSearchConfig");
    }

    #[test]
    fn invalid_names_are_rejected() {
        assert!(Package::new("").validate().is_err());
        assert!(Package::new("Rupirate-Settings").validate().is_err());
        assert!(Package::new("rupirate settings").validate().is_err());
        assert!(Package::new("1package").validate().is_err());
        assert!(Package::new("rupirate-settings").validate().is_ok());
    }

    #[test]
    fn scaffold_writes_the_basics() {
        let dir = std::env::temp_dir().join(format!(
            "rupirate-package-tools-test-{}-basics",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let files = Package::new("rupirate-example")
            .description("An example package.")
            .scaffold(&dir)
            .unwrap();
        assert!(files.iter().any(|f| f == Path::new("Cargo.toml")));
        assert!(files.iter().any(|f| f == Path::new("src/lib.rs")));
        assert!(files.iter().any(|f| f == Path::new("src/provider.rs")));
        assert!(files.iter().any(|f| f == Path::new("tests/package.rs")));
        assert!(files.iter().any(|f| f == Path::new("README.md")));
        assert!(!files.iter().any(|f| f == Path::new("src/config.rs")));
        let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
        assert!(cargo.contains("name = \"rupirate-example\""));
        assert!(cargo.contains("default-features = false"));
        assert!(!cargo.contains("minijinja"));
        let provider = std::fs::read_to_string(dir.join("src/provider.rs")).unwrap();
        assert!(provider.contains("pub struct ExampleServiceProvider"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scaffold_rejects_path_traversal_package_names() {
        assert!(Package::new("../evil").validate().is_err());
        assert!(Package::new("..").validate().is_err());
        assert!(Package::new("rupirate-../evil").validate().is_err());
    }

    #[test]
    fn scaffold_rejects_nul_bytes_in_destination() {
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "rupirate-package-tools-test-{}-nul",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let package = Package::new("rupirate-safe");
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let bad = std::path::Path::new(&dir).join(std::ffi::OsStr::from_bytes(b"ok\0bad"));
            assert!(matches!(
                package.scaffold(&bad),
                Err(PackageToolsError::InvalidDestination(_))
            ));
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn scaffold_metadata_cannot_inject_rust_attributes() {
        let dir = std::env::temp_dir().join(format!(
            "rupirate-package-tools-test-{}-inject",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        Package::new("rupirate-inject")
            .description("one line\n#![allow(unsafe_code)]")
            .scaffold(&dir)
            .unwrap();
        let lib = std::fs::read_to_string(dir.join("src/lib.rs")).unwrap();
        assert!(
            !lib.lines().any(|line| line.trim_start().starts_with("#!")),
            "generated lib.rs must not contain inner attributes"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scaffold_toml_metadata_is_escaped() {
        let dir = std::env::temp_dir().join(format!(
            "rupirate-package-tools-test-{}-toml",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        Package::new("rupirate-toml")
            .description("Say \"hi\"\nnew line")
            .author("Author \"Name\"\\trail")
            .scaffold(&dir)
            .unwrap();
        let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
        assert!(cargo.contains("description = \"Say \\\"hi\\\"\\nnew line\""));
        assert!(cargo.contains("authors = [\"Author \\\"Name\\\"\\\\trail\"]"));
        assert_eq!(cargo.matches('\n').count(), cargo.lines().count());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scaffold_includes_opted_in_parts_only() {
        let dir = std::env::temp_dir().join(format!(
            "rupirate-package-tools-test-{}-full",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let files = Package::new("rupirate-full")
            .has_config_file()
            .has_views()
            .has_migrations()
            .has_commands()
            .has_routes()
            .has_models()
            .scaffold(&dir)
            .unwrap();
        for rel in [
            "src/config.rs",
            "src/commands.rs",
            "src/http.rs",
            "src/models.rs",
            "resources/views/index.html",
            "build.rs",
            "database/migrations/2026_01_01_000000_create_full_table.rs",
        ] {
            assert!(files.iter().any(|f| f == Path::new(rel)), "{rel} missing");
            assert!(dir.join(rel).exists(), "{rel} not on disk");
        }
        let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
        assert!(cargo.contains("\"minijinja\""));
        assert!(cargo.contains("\"database\""));
        let lib = std::fs::read_to_string(dir.join("src/lib.rs")).unwrap();
        assert!(lib.contains("pub mod config;"));
        assert!(lib.contains("pub use config::FullConfig;"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
