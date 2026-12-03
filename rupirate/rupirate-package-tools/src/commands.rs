use laravel::console::Console;
use laravel::container::Inject;

use crate::package_tools::PackageTools;

/// Scaffold a new Laravel Rust package crate.
#[laravel::console::command("package:make")]
pub async fn make_package(
    /// The crate name of the package, e.g. rupirate-settings.
    name: String,
    /// Directory to scaffold into. Defaults to the current directory.
    #[arg(long)]
    path: Option<String>,
    /// Include a config file section.
    #[arg(long)]
    config: bool,
    /// Include embedded views (MiniJinja).
    #[arg(long)]
    views: bool,
    /// Include migrations.
    #[arg(long)]
    migrations: bool,
    /// Include console commands.
    #[arg(long)]
    commands: bool,
    /// Include HTTP routes.
    #[arg(long)]
    routes: bool,
    /// Include a database model.
    #[arg(long)]
    models: bool,
    console: &mut Console,
    tools: Inject<PackageTools>,
) -> laravel::Result<()> {
    let mut package = tools.package(name);
    if config {
        package = package.has_config_file();
    }
    if views {
        package = package.has_views();
    }
    if migrations {
        package = package.has_migrations();
    }
    if commands {
        package = package.has_commands();
    }
    if routes {
        package = package.has_routes();
    }
    if models {
        package = package.has_models();
    }

    let dir = match path {
        Some(path) => {
            if path.as_os_str().as_encoded_bytes().contains(&0) {
                return Err(laravel::Error::msg(
                    "path must not contain NUL bytes",
                ));
            }
            std::path::PathBuf::from(path).join(package.name())
        }
        None => std::path::PathBuf::from(package.name()),
    };
    let files = package
        .scaffold(&dir)
        .map_err(|e| laravel::Error::msg(e.to_string()))?;

    console.success(format!(
        "Package {} scaffolded in {} ({} files)",
        package.name(),
        dir.display(),
        files.len()
    ));
    for file in files {
        console.line(format!("  {}", file.display()));
    }
    Ok(())
}
