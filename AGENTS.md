# ProcuGents

Run Cargo and npm commands from the repository root. See README.md for configuration and test database setup.

Use the Laravel Rust skills in `.agents/skills/` for framework-specific work. These files come from the shadcn `rust-react` starter kit at commit `ff806c1227229620d05c49fb63c3acfd1004e1c9`.

- src/app.rs configures Laravel and Inertia. src/routes/ defines the web and API routes. src/http/ contains request protection and the live alert WebSocket handler. src/main.rs runs Laravel’s standard entry point. The optional crawl runs as a Laravel tick.
- src/analysis.rs runs the pipeline and writes analyses and alerts atomically. src/rules.rs contains screening rules. src/sources.rs owns optional data providers.
- src/dashboard.rs handles PostgreSQL dashboard queries. src/protocols.rs and src/tools.rs handle A2A and MCP.
- database/migrations and database/schema.sql preserve compatibility with the original PostgreSQL schema. Add forward migrations for future changes.
- resources/js/pages contains the dashboard, analytics, alerts and contract views. The component library and theme come from shadcn/laravel-starter-kits rust-react.
- Verify with cargo fmt --check, cargo test --locked, npm run types:check and npm run build. Run node tests/api.mjs and npm run e2e against a separate running test instance. The API suite writes records.
- docs/historical contains previous design references. Keep credentials, build output and local test data out of Git.
