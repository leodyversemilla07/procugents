import type { Page } from '@playwright/test';
import { expect, test } from '@playwright/test';

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

const MOCK_ALERTS_RESPONSE = {
    items: Array.from({ length: 12 }, (_, i) => ({
        id: i + 1,
        title: `Suspicious pricing in PO-2024-${String(i + 1).padStart(3, '0')}`,
        description: `Contract price exceeds market baseline by >30%`,
        level: 'warning',
        severity: i < 4 ? 'high' : i < 8 ? 'medium' : 'low',
        contract_id: `PO-2024-${String(i + 1).padStart(3, '0')}`,
        status: i < 3 ? 'resolved' : 'pending',
        resolution_notes: i < 3 ? 'Verified with COA' : null,
        created_at: '2026-07-11T12:00:00Z',
        resolved_at: i < 3 ? '2026-07-12T12:00:00Z' : null,
    })),
    total: 12,
    limit: 15,
    offset: 0,
};

async function setupApiMocks(page: Page) {
    await page.route('**/api/alerts*', async (route) => {
        const url = new URL(route.request().url());
        const status = url.searchParams.get('status');
        let items = [...MOCK_ALERTS_RESPONSE.items];
        const severity = url.searchParams.get('severity');
        if (severity) items = items.filter((a) => a.severity === severity);
        if (status) items = items.filter((a) => a.status === status);
        await route.fulfill({ json: { ...MOCK_ALERTS_RESPONSE, items, total: items.length } });
    });
    await page.route('**/api/alerts/**', async (route) => {
        if (route.request().method() === 'PATCH') {
            await route.fulfill({ json: { id: 99, status: 'resolved' } });
        }
    });
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

test.describe('Alerts page', () => {
    test.beforeEach(async ({ page }) => {
        await setupApiMocks(page);
        await page.goto('/alerts');
    });

    test('renders the page header', async ({ page }) => {
        await expect(page.getByText('Alert Management')).toBeVisible();
    });

    test('shows total alert count', async ({ page }) => {
        // Total = 12
        await expect(page.locator('[data-slot="card"]').filter({ hasText: 'Total Alerts' })).toContainText('12');
    });

    test('filters by status tab', async ({ page }) => {
        // All tab shows 12
        // Click Pending
        await page.getByRole('tab', { name: 'Pending' }).click();

        // Should show pending count (9 = 12 - 3 resolved)
        await expect(page.getByText(/9 alerts/)).toBeVisible();
    });

    test('filters by severity badge', async ({ page }) => {
        // Click High severity
        await page.getByRole('button', { name: 'High' }).click();

        // High severity items have IDs 1-4
        await expect(page.getByText('PO-2024-001').first()).toBeVisible();
        await expect(page.getByText('PO-2024-005').first()).not.toBeVisible();
    });

    test('resolve dialog opens and submits', async ({ page }) => {
        const resolveBtn = page.getByRole('button', { name: 'Resolve' }).first();
        await resolveBtn.click();
        // Dialog should appear
        await expect(page.getByText(/Resolve Alert/)).toBeVisible();
        // Fill notes and submit
        await page.locator('input[placeholder*="e.g. Verified"]').fill('Test resolution');
        await page.getByRole('button', { name: 'Mark as Resolved' }).click();
        // Dialog should close
        await expect(page.getByText(/Resolve Alert/)).not.toBeVisible();
    });

    test('resolved alerts offer no second resolution action', async ({ page }) => {
        const row = page.getByRole('row').filter({ hasText: 'PO-2024-001' });
        await expect(row).toContainText('Resolved');
        await expect(row.getByRole('button', { name: 'Resolve' })).toHaveCount(0);
    });
    test('hides pagination when the alerts fit on a single page', async ({ page }) => {
        await expect(page.getByText('12 alerts')).toBeVisible();
        await expect(page.getByLabel('Go to next page')).toHaveCount(0);
    });
});
