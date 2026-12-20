<p align="center">
  <img src="public/logo.svg" alt="ProcuGents logo" width="96">
</p>

# ProcuGents

**Screen Philippine public procurement records and review the findings in one dashboard.**

ProcuGents reads PhilGEPS notices or contract data you submit, checks for procurement red flags, and records evidence for reviewers. Start with six bundled sample notices. You don’t need a PhilGEPS account, Redis, or an AI provider to try it.

[![CI](https://github.com/leodyversemilla07/procugents/actions/workflows/ci.yml/badge.svg)](https://github.com/leodyversemilla07/procugents/actions/workflows/ci.yml)

[Quickstart](#quickstart) · [Live scans](#live-philgeps-scans) · [API and agents](#api-and-agents) · [Configuration](#configuration) · [Development](#development)

> [!IMPORTANT]
> A flag is a lead for human review, not a legal finding. Verify the original records, the procurement method, and the applicable law before acting on it. An unflagged record is not proof of compliance.

## What it does

- **Screen notices and contracts.** Check approved budgets against applicable Small Value Procurement (SVP) thresholds, compare prices against an available baseline, and look for bidder and document red flags.
- **Review evidence.** Inspect source links when available, citations, and risk scores on the contract page. Filter alerts, record resolutions or false positives, and compare groups of analyses in Analytics.
- **Track changes.** Scan on demand or on a schedule. Repeat scans skip unchanged notices; changed records get a new analysis. High-risk analyses can create alerts and notify the dashboard over a WebSocket.
- **Integrate with other tools.** Use the JSON API, A2A over HTTP, or MCP over HTTP or standard I/O. Optional market search and model review supplement the rules.

## Quickstart

**Prerequisites:** Rust 1.99+, a native C toolchain and CMake, Node.js 24 (24.11 or later) with npm, and PostgreSQL 15 (the version used in CI). The commands use a Bourne-compatible shell.

1. Clone the repository and create a local environment file:

   ```sh
   git clone https://github.com/leodyversemilla07/procugents.git
   cd procugents
   cp .env.example .env
   ```

   Create a disposable database (for example, `createdb -h 127.0.0.1 -U postgres redflag_agents`) and set `DATABASE_URL` in `.env` to match your local role and database. The role must be able to create tables there. Leave `PHILGEPS_LIVE=false` and the optional service credentials empty.

2. Build the frontend, generate the application key, and migrate:

   ```sh
   npm ci
   npm run build
   cargo run --locked -- key:generate
   cargo run --locked -- migrate --force
   cargo run --locked
   ```

3. Open [http://localhost:8000](http://localhost:8000) and click **Start Auto-Detection**. The first run analyzes the six sample notices and saves any resulting alerts. Click it again to see the unchanged count. Open an analysis to inspect its findings, or go to **Alerts** to review and resolve a flag.

   To check whether the server is running:

   ```sh
   curl http://localhost:8000/api/health
   # {"status":"ok"}
   ```

## Live PhilGEPS scans

Set `PHILGEPS_LIVE=true` and restart the server. The crawler reads the **first page** of the open-opportunity and recent-award listings and fetches up to 20 bid abstracts per scan. It is not an exhaustive search or archive.

| Feed | Fields used for screening |
| --- | --- |
| Open opportunities | The linked bid abstract supplies the notice reference, procuring entity, procurement method when shown, and Approved Budget for the Contract (ABC). The ABC is not an award amount. |
| Recent awards | The listing supplies the notice, award, and line-item identifiers, plus the title and award amount. It does not supply the agency, method, or ABC. Agency-filtered scans therefore exclude these records. |

The dashboard reports how many rows loaded, which feeds were unavailable, and how many rows were unreadable or beyond the detail-fetch limit. A partial scan can still process the records it loaded. If neither feed yields usable notices, the API returns `502`.

### What the SVP rule can assess

The crawler does not establish which law applies. For a manual review, supply `procurement_type: "svp"` (or `"Small Value Procurement"`), `procurement_law: "ra_12009"` when verified, and a positive `abc_amount` in Philippine pesos. Under the [RA 12009 implementing rules, §34](https://www.gppb.gov.ph/approved-implementing-rules-and-regulations-of-ra-12009/), the screen checks the general **₱2 million ceiling** and whether the approved budget is **above ₱200,000**, the RFQ/RFP posting threshold. It does not check whether posting actually occurred, apply lower local-government ceilings, or assess legacy RA 9184 procurements. Missing or unsupported context yields `not_assessed`; a known non-SVP method such as public bidding yields `not_applicable`. Other checks can still flag the record.

## API and agents

Use the same origin as the dashboard. Send JSON with `Content-Type: application/json`. When `API_KEY` is configured, send it in `X-API-Key` or use HTTP Basic with the username `procugents` and the key as the password. `GET /api/health` is public; `GET /docs` serves this README.

### Analyze a contract

`POST /api/analyze` always runs and saves a new analysis, even for a previously crawled notice. It requires `contract_id`, `contract_description`, and `contract_amount`. For example, on a local demo with no API key:

```sh
curl http://localhost:8000/api/analyze \
  -H 'Content-Type: application/json' \
  -d '{
    "contract_id": "DEMO-101",
    "contract_description": "Office chairs",
    "contract_amount": 500000,
    "agency": "Demo agency",
    "procurement_type": "public_bidding",
    "market_price": 410000
  }'
```

The response includes the saved analysis ID, findings, citations, and risk score. Optional inputs include `source`, `svp_category`, `hope_approval_proof`, and `bidders`. Bidder records can include `name`, `address`, `directors`, `nfcc`, `pcab_license`, and `documents` such as `philgeps_reg`, `business_permit`, and `bid_security`.

### Scan and review

| Endpoint | Purpose |
| --- | --- |
| `POST /api/crawl` | Analyze new or changed notices. Optionally filter by `?agency=…`. |
| `GET /api/analyses` | List analyses. Filters: `q`, `agency`, `min_risk`, `max_risk`, `alerted_only`, `limit`. |
| `GET /api/analyses/{id}` | Read a saved analysis by numeric ID. |
| `GET /api/stats` | Get dashboard counts and the share of analyses not flagged as high-risk. |
| `GET /api/analytics/cohorts` | Compare groups of analyses. Filters: `min_date`, `max_date`, `min_risk`, `limit`. |
| `GET /api/alerts` | List alerts. Filters: `status`, `severity`, `contract_id`, `limit`, `offset`. |
| `PATCH /api/alerts/{id}` | Resolve an alert with optional `resolution_notes`, `false_positive`, and `fp_category`. |
| WebSocket `/ws/alerts` | Receive `dashboard:updates` messages after high-risk writes. Prefer same-origin authentication to passing credentials in a URL. |

A crawl response counts only new analyses in `total_analyzed`, `total_anomalies`, and `results`; `total_unchanged` counts unchanged notices. Live `coverage` reports `open_opportunities` and `recent_awards` **before** the agency filter. Each feed reports `rows_listed`, `notices_loaded`, `rows_unreadable`, and `details_not_requested`. An unavailable or unrecognized feed is `null`; demo scans return `coverage: null`.

### A2A and MCP

- **A2A:** Discover skills at `GET /a2a/card`. Send JSON-RPC to `POST /a2a/jsonrpc`, for example a `message/send` request with `params.message.parts[0].data` set to `{"skill":"legal_check","params":{"procurement_type":"svp","procurement_law":"ra_12009","abc_amount":500000}}`. Tasks complete synchronously. Use `tasks/get`, `tasks/list`, or `tasks/subscribe` to inspect them. Subscriptions expose a final snapshot at `/a2a/tasks/{id}:subscribe`; message streaming, cancellation of completed tasks, and push notifications are not supported.
- **MCP:** Send JSON-RPC to `POST /mcp`, or launch the built `procugents` binary with `mcp:stdio` from the app directory. Use `initialize`, `tools/list`, and `tools/call` to discover and invoke tools. `analyze_procurement` only persists with `save_to_db: true`. Stdio uses the application's database privileges, and `send_alert` supports console delivery only.

## Configuration

Start with [`.env.example`](.env.example). Keep `.env`, database credentials, and service keys out of version control.

| Variable | Purpose |
| --- | --- |
| `DATABASE_URL` | PostgreSQL connection URL. Use separate databases for demos, tests, and real data. |
| `APP_KEY` | Application key generated by `key:generate`. Keep the existing key when deploying an upgrade. |
| `APP_URL`, `SERVER_HOST`, `SERVER_PORT` | Public origin and bind address. The server binds to `127.0.0.1:8000` by default. |
| `API_KEY` | Shared credential; there are no per-user accounts. A blank key permits unauthenticated access. |
| `RATE_LIMIT_REQUESTS`, `RATE_LIMIT_WINDOW_SECONDS` | Request limit per IP address. Defaults to 100 requests per 60 seconds. |
| `PHILGEPS_LIVE`, `PHILGEPS_COOKIE` | Enable live listings and optionally send a PhilGEPS cookie. |
| `CRAWL_INTERVAL_MINUTES` | Set a positive interval to enable automatic scans. Leave blank for manual scans only. |
| `REDIS_URL`, `EXA_API_KEY` | Optional market-price cache and Exa search. A supplied baseline takes priority; without a valid baseline, the price check is unknown. The price flag applies above a 30% markup. |
| `OPENCODE_API_KEY`, `NVIDIA_API_KEY`, `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `LLM_MODEL` | Optional model review tries configured providers in that order. `LLM_MODEL` overrides the model name. |

> [!WARNING]
> Before exposing the app, set `API_KEY`, use HTTPS, set `APP_URL` to the exact public origin, and keep `APP_DEBUG=false`. Enabling Exa sends the contract description to Exa. Enabling model review sends the description, amount, and agency to the configured provider. Confirm those transfers are authorized before screening real records.

### Deploy or upgrade

Build assets with `npm ci` and `npm run build`, then build the server with `cargo build --release --locked`. With the deployment configuration in place, run `./target/release/procugents migrate --force` before starting the binary. Run it from the app directory with `public/build` and `resources/views` available. Use a single server instance for consistent scheduling, WebSocket events, rate limits, and A2A task history; these are process-local. Ensure the rate limiter sees the intended client IP behind a reverse proxy.

Upgrading to crawl deduplication requires the [snapshot migration](database/migrations/2026_12_20_135217_create_crawl_notice_snapshots_table.rs). The first scan after migrating may re-analyze previously saved notices. Existing analyses and alerts are neither removed nor recalculated.

<details>
<summary>Upgrading from the original Python and Next.js version</summary>

1. Stop writes, back up PostgreSQL, and complete the old Alembic migrations through `311a544d848f`. Rehearse the migration with a restored copy before switching traffic.
2. Set `DATABASE_URL` to the intended database and run the Rust migrations. The initial migration preserves existing rows and the Alembic revision table. It expects the original lowercase status enum and JSONB columns; it does not import SQLite.
3. Compare record counts, open an existing analysis, and verify alert resolution history. The new dashboard and API use one origin and port. For rollback, reconcile new writes before restoring the backup and restarting the [previous release](https://github.com/leodyversemilla07/procugents/tree/0cd5577).

</details>

## Development

ProcuGents uses Laravel for Rust 0.4, PostgreSQL, and Inertia with React, TypeScript, Tailwind, and the [shadcn Rust/React starter kit](https://github.com/shadcn/laravel-starter-kits/tree/ff806c1227229620d05c49fb63c3acfd1004e1c9/rust-react). One Rust process serves the dashboard, analysis pipeline, scheduler, and integrations. Redis is optional.

After migrating, use `npm run dev` instead of `cargo run` to start Vite and the Rust server with file watching.

| Path | What to look for |
| --- | --- |
| [`src/app.rs`](src/app.rs), [`src/routes/`](src/routes/) | Application setup, middleware, and route definitions. |
| [`src/sources/philgeps.rs`](src/sources/philgeps.rs), [`src/analysis.rs`](src/analysis.rs) | Notice parsing, analysis, and snapshot deduplication. |
| [`src/rules.rs`](src/rules.rs), [`resources/rules.json`](resources/rules.json) | Screening logic, flag definitions, and citations. |
| [`resources/js/pages/`](resources/js/pages/), [`database/migrations/`](database/migrations/) | Inertia pages and forward-only PostgreSQL migrations. |
| [`tests/`](tests/) | Rust feature tests, captured PhilGEPS fixtures, API smoke test, and browser tests. |

### Verification

Run the Rust tests with `DATABASE_URL` pointing to a **disposable** PostgreSQL database and a role with `CREATEDB`, so Laravel can make isolated test databases. Leave `API_KEY` unset or empty for these tests.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
npm run check
npm run types:check
npm run build
```

The API smoke test writes to a running demo instance. Point `APP_URL` to that instance, export `API_KEY` if it uses one, and leave external service credentials disabled. Playwright mocks most dashboard JSON calls but uses the actual pages and WebSocket.

```sh
node tests/api.mjs
npx playwright install chromium
npm run e2e
```

> [!TIP]
> If the browser suite gets `429` after the smoke test, restart the disposable server between suites or raise `RATE_LIMIT_REQUESTS` for that instance only. Set `CHROMIUM_PATH` if you need to run against an existing Chromium installation.

See [AGENTS.md](AGENTS.md) for project conventions. To locate the framework documentation for the installed Laravel for Rust version, run `node .agents/skills/writing-laravel-rust-apps/scripts/docs-path.mjs`.
