# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- Socialite-style API (`Socialite::driver` / `redirect` / `user`) over
  the framework's social login (Google, GitHub, Microsoft built in).
- Facebook driver (Graph API `/me`, verified email, avatar).
- Ready-made routes `GET /auth/{provider}` and
  `GET /auth/{provider}/callback` (configurable prefix, disable with
  `SOCIALITE_ROUTES=false`); the default callback answers the profile
  as JSON, without tokens.
