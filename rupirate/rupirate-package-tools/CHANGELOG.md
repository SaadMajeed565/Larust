# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- `Package` fluent builder: `has_config_file`, `has_views`, `has_migrations`,
  `has_commands`, `has_routes`, `has_models`; `scaffold(dir)` writes a
  complete crate in the locked rupirate format.
- `PackageTools` service (license/author defaults from `PackageToolsConfig`).
- `package:make` console command with matching flags.
