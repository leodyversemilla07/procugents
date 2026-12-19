# ProcuGents interfaces

Use the same origin as the dashboard. Send JSON bodies with Content-Type application/json. When API_KEY is set, include X-API-Key or use HTTP Basic with username procugents. GET /api/health is public.

## Analysis

POST /api/analyze evaluates and saves a contract. The contract ID, description and amount are required.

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

- POST /api/crawl accepts an optional agency query string and persists each matching notice.
- GET /api/analyses accepts q, agency, min_risk, max_risk, alerted_only and limit.
- GET /api/analyses/{id} returns the stored analysis by numeric ID.
- GET /api/stats returns analyzed records, flagged analyses, unresolved alerts and compliance rate.
- GET /api/analytics/cohorts accepts min_date, max_date, min_risk and limit.
- GET /api/alerts accepts status, severity, contract_id, limit and offset.
- PATCH /api/alerts/{id} resolves an alert. Include resolution_notes, false_positive and fp_category as needed.
- WebSocket /ws/alerts publishes dashboard:updates envelopes after high-risk writes. Prefer same-origin authentication over a token in the query string.

## Agent interfaces

GET /a2a/card describes the agent. POST /a2a/jsonrpc accepts JSON-RPC 2.0 requests.

```json
{"jsonrpc":"2.0","id":1,"method":"message/send","params":{"message":{"role":"user","parts":[{"data":{"skill":"legal_check","params":{"contract_amount":500000}}}]}}}
```

Use tasks/get, tasks/list and tasks/subscribe to inspect tasks. GET /a2a/tasks/{id} returns one task. GET /a2a/tasks/{id}:subscribe sends the final snapshot as an SSE event. Execution is synchronous. Returned tasks are terminal, so cancellation via tasks/cancel or POST /a2a/tasks/{id}:cancel reports a conflict. Push notifications and message/stream are unsupported.

MCP clients can launch the binary with the mcp:stdio argument, or send JSON-RPC via POST /mcp. Use initialize, tools/list and tools/call. The local stdio process runs with the application's database privileges. The analyze_procurement tool saves only if save_to_db is true. send_alert supports console delivery only.
