# ProcuGents

The active Laravel Rust application is in backend/. Run Cargo and npm commands there. See README.md for configuration and test database setup.

- src/main.rs configures Laravel, Inertia, the HTTP server, security, WebSocket and scheduler.
- src/analysis.rs runs the pipeline and writes analyses and alerts atomically. src/rules.rs contains screening rules. src/sources.rs owns optional data providers.
- src/dashboard.rs handles PostgreSQL dashboard queries. src/protocols.rs and src/tools.rs handle A2A and MCP.
- database/migrations and database/schema.sql preserve compatibility with the original PostgreSQL schema. Add forward migrations for future changes.
- resources/js/pages contains the dashboard, analytics, alerts and contract views. The component library and theme come from shadcn/laravel-starter-kits rust-react.
- Verify with cargo fmt --check, cargo test --locked, npm run types:check and npm run build. Run node tests/api.mjs and npm run e2e against a separate running test instance. The API suite writes records.
- docs/historical contains previous design references. Keep credentials, build output and local test data out of Git.
