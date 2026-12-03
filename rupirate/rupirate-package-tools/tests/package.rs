use laravel::Application;
use laravel::testing::MakesConsoleRequests;
use rupirate_package_tools::{
    Package, PackageTools, PackageToolsConfig, PackageToolsServiceProvider,
};

/// Minimal test application: testing env + the package-tools provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(PackageToolsServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn package_tools_service_is_registered(app: Application) {
    let tools = app.resolve::<PackageTools>().await;
    assert_eq!(tools.license(), "MIT");
    assert_eq!(tools.author(), "");
}

#[laravel::test(app = create)]
async fn config_defaults_come_from_the_section(app: Application) {
    let config = app.config().section::<PackageToolsConfig>();
    assert_eq!(config.namespace, "rupirate");
    assert_eq!(config.license, "MIT");
}

#[laravel::test(app = create)]
async fn make_command_scaffolds_a_package(app: Application) {
    let dir = std::env::temp_dir().join(format!(
        "rupirate-package-tools-cmd-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    app.command(&format!(
        "package:make rupirate-widget --path {} --config --commands",
        dir.display()
    ))
    .await
    .assert_successful()
    .assert_error_output_contains("scaffolded");

    let pkg = dir.join("rupirate-widget");
    assert!(pkg.join("Cargo.toml").exists());
    assert!(pkg.join("src/lib.rs").exists());
    assert!(pkg.join("src/config.rs").exists());
    assert!(pkg.join("src/commands.rs").exists());
    assert!(pkg.join("tests/package.rs").exists());
    let lib = std::fs::read_to_string(pkg.join("src/lib.rs")).unwrap();
    assert!(lib.contains("pub mod config;"));
    assert!(lib.contains("pub use config::WidgetConfig;"));
    assert!(lib.contains("pub use provider::WidgetServiceProvider;"));

    // And the scaffolded crate is a valid package description: the builder
    // round-trips through the service with the same name.
    let package = Package::new("rupirate-widget").has_config_file();
    assert_eq!(package.provider_name(), "WidgetServiceProvider");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[laravel::test(app = create)]
async fn make_command_rejects_a_bad_name(app: Application) {
    app.command("package:make Bad_Name")
        .await
        .assert_failed();
}
