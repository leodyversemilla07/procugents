# ProcuGents

ProcuGents screens Philippine public procurement records for potential issues and gives reviewers a dashboard for inspecting evidence and resolving alerts. Findings are screening signals. Verify the applicable law, procurement mode and original records before taking action.

The application lives in `backend/`. Laravel Rust 0.4 serves the API and React pages with Inertia. The UI uses the [shadcn Rust React starter kit](https://github.com/shadcn/laravel-starter-kits/tree/ff806c1227229620d05c49fb63c3acfd1004e1c9/rust-react). PostgreSQL stores analyses, agencies and alerts. Redis is an optional market price cache. A single Rust process runs the analysis pipeline, scheduled scans, WebSocket updates and agent endpoints.

## Run locally

Install Rust 1.99 or newer, a C toolchain, CMake, OpenSSL, Node 24.11 or newer, npm and PostgreSQL 15. Start PostgreSQL with your system's service manager. Redis is optional.

From the repository root, create a private configuration file and a database for a fresh installation. Skip the database creation step if you already have one.

```sh
umask 077
test -f .env || sed "s|^APP_KEY=.*|APP_KEY=base64:$(openssl rand -base64 32)|" .env.example > .env
createdb -h 127.0.0.1 -U postgres redflag_agents
```

Set `DATABASE_URL` in `.env` to match your PostgreSQL credentials. The account must be able to create tables in the database. Keep your existing `APP_KEY` when upgrading. Leave `REDIS_URL` empty to skip caching, or set it to the address of a running Redis service, such as `redis://127.0.0.1:6379`.

Export your trusted, shell-compatible configuration, build the application and run pending migrations.

```sh
set -a
. ./.env
set +a
cd backend
npm ci
npm run build
cargo build --locked
target/debug/procugents migrate --force
target/debug/procugents
```

Open [the dashboard](http://localhost:8000). The initial scan uses six sample notices and saves demo analyses and alerts. Use a separate database for demos.

For development, use `npm run dev` after migration to start Vite and the Rust process. The executable needs `public/build` and `resources/views` relative to its working directory. Set `LISTEN_ADDR` to change the default bind address of 127.0.0.1:8000.

## Upgrading from the Python and Next.js version

1. Stop writes and back up PostgreSQL. On the old release, finish Alembic migrations through revision `311a544d848f`. Test the upgrade with a restored copy first.
2. Set `DATABASE_URL` to the existing PostgreSQL database or a restored backup. Check the database name and credentials before running migrations.
3. Run the new Rust migration once. It creates missing objects and retains existing rows and the Alembic revision table. It expects the original lowercase status enum and JSONB columns. It does not import SQLite files.
4. Compare counts, open an existing analysis and check resolution history before switching traffic. Stop the old API and dashboard. The new UI and API share one origin and port.
5. To roll back, stop the new application and restore the pre-upgrade backup with the previous release at `0cd5577`. Reconcile any new writes before restoring.

## Configuration

- Set `API_KEY` before exposing the service. Browser users enter username `procugents` and the key as the Basic auth password. API clients can send `X-API-Key`. Terminate TLS at the public endpoint and set `APP_URL` to its exact origin. There are no per-user accounts. An empty key allows unauthenticated access.
- Set `PHILGEPS_LIVE=true` for the legacy PhilGEPS HTML listings. An optional `PHILGEPS_COOKIE` supplies the Cookie header. A scan returns 502 when live listings cannot be parsed. Check the source and field mapping before using live results. A positive `CRAWL_INTERVAL_MINUTES` enables periodic scans. Each scan records new analyses.
- A supplied market price takes priority over Redis and optional Exa search. No valid baseline yields an unknown result. The inherited screening thresholds include PHP 1 million for SVP and 30% above baseline for price flags. Validate thresholds and citations for the procurement date and category.
- Optional `EXA_API_KEY` sends the description to Exa. Model review tries configured OpenCode, NVIDIA, OpenAI and Anthropic credentials in that order. It sends the description, amount and agency to the configured services. Leave credentials empty for local rules only. Confirm authorization before sending real data.
- Rate limits, live events, the scheduler and recent A2A tasks are process-local. Run one instance for consistent state. At most 500 recent tasks are retained. Configure the rate limit for the actual peer address, particularly behind a proxy.

See [API and agent interfaces](backend/API.md). Older design notes in `docs/historical/` describe the retired application.

## Verification

From `backend/`, run `cargo fmt --check`, `cargo test --locked`, `npm run types:check` and `npm run build`. With a running test instance, set `APP_URL` and run the following commands. Use a disposable database, demo mode and no external service credentials. The smoke test performs writes.

```sh
node tests/api.mjs
npx playwright install chromium
npm run e2e
```

Set `CHROMIUM_PATH` to use an installed Chromium. Browser tests mock dashboard data and connect to the real WebSocket. The API smoke suite uses the real database.
