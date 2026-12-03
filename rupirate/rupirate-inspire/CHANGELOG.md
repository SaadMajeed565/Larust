# Changelog

All notable changes to `rupirate-inspire` will be documented in this file.

## [0.1.0] - 2026-12-02

- Initial release.
- `Quotes` service (five built-in quotes, time-based `random()`), `GET /inspire`
  route rendering the namespaced `inspire::quote` view, and the
  `inspire:list` console command.
- Template for all rupirate packages: thin provider, `Section` config
  (`INSPIRE_HEADER`, default `true`), framework-free service.
