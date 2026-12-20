# ProcuGents

ProcuGents screens Philippine public procurement records for potential issues and gives reviewers a dashboard for inspecting evidence and resolving alerts. Findings are screening signals. Verify the applicable law, procurement mode and original records before taking action.

Laravel Rust 0.4 serves the API and React pages with Inertia. The UI uses the [shadcn Rust React starter kit](https://github.com/shadcn/laravel-starter-kits/tree/ff806c1227229620d05c49fb63c3acfd1004e1c9/rust-react). PostgreSQL stores analyses, agencies and alerts. Redis is an optional market price cache. A single Rust process runs the analysis pipeline, scheduled scans, WebSocket updates and agent endpoints.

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
npm ci
npm run build
cargo build --locked
target/debug/procugents migrate --force
target/debug/procugents
```

Open [the dashboard](http://localhost:8000). The initial scan uses six sample notices and saves demo analyses and alerts. Use a separate database for demos.

For development, use `npm run dev` after migration to start Vite and the Rust process. The executable needs `public/build` and `resources/views` relative to its working directory. Use Laravel’s `SERVER_HOST` and `SERVER_PORT` settings to change the default bind address of 127.0.0.1:8000.

## Upgrading from the Python and Next.js version

1. Stop writes and back up PostgreSQL. On the old release, finish Alembic migrations through revision `311a544d848f`. Test the upgrade with a restored copy first.
2. Set `DATABASE_URL` to the existing PostgreSQL database or a restored backup. Check the database name and credentials before running migrations.
3. Run the new Rust migration once. It creates missing objects and retains existing rows and the Alembic revision table. It expects the original lowercase status enum and JSONB columns. It does not import SQLite files.
4. Compare counts, open an existing analysis and check resolution history before switching traffic. Stop the old API and dashboard. The new UI and API share one origin and port.
5. To roll back, stop the new application and restore the pre-upgrade backup with the previous release at `0cd5577`. Reconcile any new writes before restoring.

## Configuration

- Set `API_KEY` before exposing the service. Browser users enter username `procugents` and the key as the Basic auth password. API clients can send `X-API-Key`. Terminate TLS at the public endpoint and set `APP_URL` to its exact origin. There are no per-user accounts. An empty key allows unauthenticated access.
- Set `PHILGEPS_LIVE=true` to use the first pages of the public PhilGEPS opportunity search and recent awards. An optional `PHILGEPS_COOKIE` supplies the Cookie header. A scan can return partial results and returns 502 when neither listing yields usable records. A positive `CRAWL_INTERVAL_MINUTES` enables periodic scans. Run `migrate --force` before deploying scan deduplication. The first scan after migrating can re-analyze previously saved notices; historical analyses and alerts are not modified.
- A supplied market price takes priority over Redis and optional Exa search. No valid baseline yields an unknown result. Price flags use the inherited 30% markup threshold.
- Optional `EXA_API_KEY` sends the description to Exa. Model review tries configured OpenCode, NVIDIA, OpenAI and Anthropic credentials in that order. It sends the description, amount and agency to the configured services. Leave credentials empty for local rules only. Confirm authorization before sending real data.
- Rate limits, live events, the scheduler and recent A2A tasks are process-local. Run one instance for consistent state. At most 500 recent tasks are retained. Configure the rate limit for the actual peer address, particularly behind a proxy.

## Screening and storage

A scan collects procurement notices and evaluates legal thresholds, market prices, bidder information, and available documents. Optional model review adds context. Higher-risk findings can generate alerts for review. The application uses the IIUEEU classifications for irregular, illegal, unnecessary, excessive, extravagant, and unconscionable expenditure as reference labels.

PostgreSQL stores the contract analysis, individual findings, risk score, and alert history. Redis can cache market prices. The rule lookup is in [resources/rules.json](resources/rules.json), the Rust rules are in [src/rules.rs](src/rules.rs), and the database schema is defined by [database/schema.sql](database/schema.sql) and the [forward migrations](database/migrations/).

## API and agent interfaces

Use the same origin as the dashboard. Send JSON bodies with `Content-Type: application/json`. When `API_KEY` is set, include `X-API-Key` or use HTTP Basic with username `procugents`. `GET /api/health` is public. `GET /docs` serves this README.

### Analysis

`POST /api/analyze` evaluates and saves a contract. The contract ID, description and amount are required.

```json
{
  "contract_id": "DEMO-101",
  "contract_description": "Office chairs",
  "contract_amount": 500000,
  "agency": "Demo agency",
  "procurement_type": "public_bidding",
  "market_price": 410000,
  "bidders": []
}
```

Optional fields include source, svp_category and hope_approval_proof. Bidders can include name, address, directors, nfcc, pcab_license and documents with philgeps_reg, business_permit and bid_security. Results include legal, price, bid and document findings, citations, risk score, review draft and alerts.

For the SVP screen, supply `procurement_type: "svp"` (or `"Small Value Procurement"`), `procurement_law: "ra_12009"` if that law applies, and a positive `abc_amount` in PHP. ABC is the approved budget, not the awarded amount. The [approved RA 12009 IRR, §34](https://www.gppb.gov.ph/approved-implementing-rules-and-regulations-of-ra-12009/) sets a general ceiling of PHP 2 million and an RFQ/RFP posting threshold above PHP 200,000. The screen does not apply lower LGU ceilings or assess legacy RA 9184 procurements. Being within the general ceiling does not establish compliance. Missing or unsupported context yields `not_assessed`; public bidding yields `not_applicable`. Neither creates an SVP alert. Other checks can still create alerts.

For live opportunities, the crawler reads the notice reference, procuring entity, mode, and ABC from the linked bid abstract. An open opportunity uses its ABC as the screening amount, not as an award amount. Recent awards provide a notice reference, award and line-item IDs, title, and award amount, but no agency, mode, or ABC. The agency filter excludes records without an agency. The source URL and parsed fields are saved with the analysis. The crawler does not establish which law applies, so it does not make an SVP threshold finding from either feed alone. Existing saved analyses and alerts are not recalculated.

- `POST /api/crawl` accepts an optional agency query string. It saves a new analysis for a new or changed notice and reports unchanged notices in `total_unchanged`. `total_analyzed`, `total_anomalies`, and `results` describe only this scan’s new analyses. An unchanged notice does not generate new alerts. Manual `POST /api/analyze` requests always run, even for a previously crawled notice.
- Live crawl responses include `coverage.open_opportunities` and `coverage.recent_awards` for the first page of each feed, before applying an agency filter. For each recognized listing, `rows_listed` is the sum of `notices_loaded`, `rows_unreadable` (invalid rows or missing/unusable details), and `details_not_requested` (valid links beyond the 20-abstract limit). A feed is `null` if its listing could not be fetched or recognized. Demo responses have `coverage: null`. If neither live feed yields any usable notices, the request returns HTTP 502.
- `GET /api/analyses` accepts q, agency, min_risk, max_risk, alerted_only and limit.
- `GET /api/analyses/{id}` returns the stored analysis by numeric ID.
- `GET /api/stats` returns analyzed records, flagged analyses, unresolved alerts and compliance rate.
- `GET /api/analytics/cohorts` accepts min_date, max_date, min_risk and limit.
- `GET /api/alerts` accepts status, severity, contract_id, limit and offset.
- `PATCH /api/alerts/{id}` resolves an alert. Include resolution_notes, false_positive and fp_category as needed.
- `WebSocket /ws/alerts` publishes dashboard:updates envelopes after high-risk writes. Prefer same-origin authentication over a token in the query string.

### A2A and MCP

GET /a2a/card describes the agent. POST /a2a/jsonrpc accepts JSON-RPC 2.0 requests.

```json
{"jsonrpc":"2.0","id":1,"method":"message/send","params":{"message":{"role":"user","parts":[{"data":{"skill":"legal_check","params":{"procurement_type":"svp","procurement_law":"ra_12009","abc_amount":500000}}}]}}}
```

Use `tasks/get`, `tasks/list` and `tasks/subscribe` to inspect tasks. GET /a2a/tasks/{id} returns one task. GET /a2a/tasks/{id}:subscribe sends the final snapshot as an SSE event. Execution is synchronous. Returned tasks are terminal, so cancellation via tasks/cancel or POST /a2a/tasks/{id}:cancel reports a conflict. Push notifications and message/stream are unsupported.

MCP clients can launch the binary with the `mcp:stdio` argument, or send JSON-RPC via POST /mcp. Use initialize, tools/list and tools/call. The local stdio process runs with the application's database privileges. The analyze_procurement tool saves only if save_to_db is true. send_alert supports console delivery only.

## Laravel Rust starter and documentation

ProcuGents uses Laravel’s standard Rust entry point, with shadcn components for its React/Inertia interface. To inspect a clean starter separately, use the [official Laravel CLI](https://laravel.com/rust/docs/installation) and run `laravel new reference-app --rust` outside this repository.

The starter’s `AGENTS.md` and `.agents/skills/` guide work on the project. To locate the docs for the Laravel Rust version installed by Cargo, run:

```sh
node .agents/skills/writing-laravel-rust-apps/scripts/docs-path.mjs
```


## Verification

From the repository root, run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`, `npm run check`, `npm run types:check` and `npm run build`.

The Rust HTTP feature tests boot the application through `src/testing.rs`. Set `DATABASE_URL` to a disposable PostgreSQL database and use a role with permission to create databases. Laravel creates isolated database copies for the tests. Run with `API_KEY` unset (or empty).

`tests/api.mjs` exercises the HTTP API with PostgreSQL. `tests/e2e/` contains Playwright end-to-end tests for browser flows such as navigation, filters, alert resolution and the live connection. The browser tests mock dashboard data and use the running app’s WebSocket.

With a running test instance, set `APP_URL` and run the commands below. Use a disposable database, demo mode and no external service credentials. The smoke test performs writes.

```sh
node tests/api.mjs
npx playwright install chromium
npm run e2e
```

Set `CHROMIUM_PATH` to use an installed Chromium.
