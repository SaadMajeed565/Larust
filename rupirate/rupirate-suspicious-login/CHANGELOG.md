# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- `SuspiciousLogin` service: `check` / `record_login` /
  `check_and_record` with `Verdict` (Known, NewDevice, NewLocation,
  NewDeviceAndLocation); first login is the baseline.
- Device parsing (browser + OS) and /24 (IPv4) / /64-prefix (IPv6)
  location proxy; `LoginStore` trait with an in-memory implementation.
- `SuspiciousLoginDetected` event on suspicious logins.
- `suspicious-login:list` and `suspicious-login:forget` commands.
