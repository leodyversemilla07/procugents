// Run only against a test database. This creates and resolves real records.
import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
const base = process.env.APP_URL ?? 'http://127.0.0.1:8000';
async function api(path, body, method = body ? 'POST' : 'GET', status = 200) {
    const res = await fetch(base + path, {
        method,
        headers: {
            Accept: 'application/json',
            'Content-Type': 'application/json',
            'X-API-Key': process.env.API_KEY ?? '',
        },
        body: JSON.stringify(body),
    });
    const text = await res.text();
    assert.equal(res.status, status, path + ' ' + text.slice(0, 500));
    return text ? JSON.parse(text) : null;
}
const health = await fetch(base + '/api/health');
assert.equal(health.status, 200);
assert.deepEqual(await health.json(), { status: 'ok' });

if (process.env.API_KEY) {
    const denied = await fetch(base + '/api/stats', { headers: { Accept: 'application/json' } });
    assert.equal(denied.status, 401);
    assert.match(denied.headers.get('www-authenticate') ?? '', /^Basic /);
    assert.deepEqual(await denied.json(), { detail: 'Missing or invalid API key' });
}

const id = randomUUID();
const input = {
    contract_id: id,
    contract_description: 'Printer paper',
    agency: id,
    contract_amount: 1500000,
    market_price: 1000000,
    procurement_type: 'svp',
    procurement_law: 'ra_12009',
    abc_amount: 2500000,
};
const analysis = await api('/api/analyze', input);
assert.equal(analysis.final_risk_score, 5);
assert.equal(analysis.legal_findings.status, 'above_general_ceiling');
assert.equal(analysis.price_findings.flag, 'potential_inflation');
assert.equal((await api('/api/analyses/' + analysis.id)).alert_triggered, true);
assert.equal((await api('/api/analyses?q=' + id + '&min_risk=4&alerted_only=true')).length, 1);
assert.equal((await api('/api/analyses?max_risk=3&agency=' + id)).length, 0);
const alerts = await api('/api/alerts?status=pending&contract_id=' + id);
assert.ok(alerts.total > 0);
const resolved = await api(
    '/api/alerts/' + alerts.items[0].id,
    { resolution_notes: 'Test', false_positive: true, fp_category: 'other' },
    'PATCH',
);
assert.equal(resolved.false_positive, true);
assert.equal(resolved.status, 'resolved');
assert.ok((await api('/api/stats')).total_analyzed > 0);
assert.ok((await api('/api/analytics/cohorts?min_date=2000-01-01&min_risk=4')).total_agencies > 0);
const rpc = (method, params, path = '/a2a/jsonrpc') => api(path, { jsonrpc: '2.0', id: 1, method, params });
const { result: task } = await rpc('message/send', {
    message: { parts: [{ data: { skill: 'legal_check', params: input } }] },
});
assert.equal(task.status.message.parts[0].data.result.compliant, false);
assert.equal((await api('/a2a/tasks/' + task.id)).id, task.id);
assert.equal((await rpc('tasks/get', { id: task.id })).result.status.state, 'completed');
assert.ok((await rpc('tools/list', {}, '/mcp')).result.tools.length > 0);
assert.equal((await api('/a2a/card')).supported_interfaces[0].protocol_version, '1.0');
const scans = await Promise.all([api('/api/crawl', {}), api('/api/crawl', {})]);
const matched = scans[0].total_analyzed + scans[0].total_unchanged;
assert.ok(matched > 0);
assert.equal(scans[1].total_analyzed + scans[1].total_unchanged, matched);
assert.ok(scans[0].total_analyzed + scans[1].total_analyzed <= matched);
const repeat = await api('/api/crawl', {});
assert.equal(repeat.total_analyzed, 0);
assert.equal(repeat.total_unchanged, matched);
const mcp = (name, args = {}) =>
    rpc('tools/call', { name, arguments: args }, '/mcp').then((r) => JSON.parse(r.result.content[0].text));
assert.equal((await mcp('quick_legal_check', input)).compliant, false);
assert.equal((await mcp('get_thresholds')).svp_max, 2000000);
assert.equal((await mcp('analyze_procurement', input)).alert_triggered, true);
assert.equal((await api('/api/analyses?q=' + id)).length, 1);
const created = await mcp('create_alert', { title: 'Test', related_contract_id: id });
assert.equal((await mcp('resolve_alert', { alert_id: created.id })).resolved, true);
assert.equal((await rpc('tasks/cancel', { id: task.id })).error.code, -32002);
assert.equal((await rpc('tasks/get', { id: 'missing' })).error.code, -32001);
assert.equal((await rpc('tasks/list', { page_size: 1 })).result.tasks.length, 1);
const stream = await fetch(base + '/a2a/tasks/' + task.id + ':subscribe', {
    headers: { 'X-API-Key': process.env.API_KEY ?? '' },
});
assert.match(await stream.text(), /event: status-update/);
const wsURL = new URL('/ws/alerts', base.replace(/^http/, 'ws'));
if (process.env.API_KEY) wsURL.searchParams.set('token', process.env.API_KEY);
const socket = new WebSocket(wsURL);
await new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = reject;
});
try {
    const event = new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error('No live alert')), 5000);
        socket.onmessage = (e) => {
            clearTimeout(timer);
            resolve(JSON.parse(e.data).event);
        };
    });
    await api('/api/analyze', { ...input, contract_id: 'WS-' + id });
    assert.equal((await event).contract_id, 'WS-' + id);
} finally {
    socket.close();
}
console.log('API smoke tests passed');
