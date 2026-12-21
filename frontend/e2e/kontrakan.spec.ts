import { expect, test } from '@playwright/test';
import { login } from './helpers';

/**
 * Kontrakan E2E: the SvelteKit proxy verifies the Rust session, then calls the
 * Go kontrakan service (X-User-Id + X-Internal-Auth). Billing crosses services:
 * kontrakan Go → invoice-api Go (create draft + finalize), and the generated
 * invoice shows up on the existing /invoice detail page.
 */
// The kontrakan Go service lives in a separate repository (`../kontrakan`).
// Playwright skips this spec when that checkout is absent (e.g. CI for my-notes).
const kontrakanMissing = process.env.E2E_KONTRAKAN === '0';

test('property → room → tenant → contract → generate billing → invoice exists', async ({ page }) => {
	test.skip(kontrakanMissing, 'kontrakan backend checkout not present');
	const stamp = Date.now();
	const propName = `E2E Kontrakan ${stamp}`;
	const roomName = `Kamar ${stamp}`;
	const tenantName = `Penyewa ${stamp}`;

	await login(page);

	// Sidebar link → dashboard.
	await page.getByRole('link', { name: 'Kontrakan' }).filter({ visible: true }).first().click();
	await expect(page).toHaveURL(/\/kontrakan$/);
	await expect(page.getByRole('heading', { name: 'Kontrakan' })).toBeVisible();

	// Property + room (rooms page holds both forms).
	await page.goto('/kontrakan/rooms');
	await page.getByRole('button', { name: '+ Properti' }).click();
	await page.getByLabel('Nama', { exact: true }).fill(propName);
	await page.getByLabel('Alamat').fill('Jl. E2E');
	await page.getByRole('button', { name: 'Simpan', exact: true }).click();
	await expect(page.getByText(propName).first()).toBeVisible({ timeout: 10_000 });

	await page.getByRole('button', { name: '+ Kamar' }).click();
	const roomForm = page.locator('form').filter({ hasText: 'Kamar Baru' });
	const roomPropSelect = roomForm.getByLabel('Properti');
	await roomPropSelect.selectOption(await roomPropSelect.locator('option', { hasText: propName }).getAttribute('value') ?? '');
	await page.getByLabel('Nama / nomor kamar').fill(roomName);
	await page.getByLabel('Sewa / bulan (Rp)').fill('1000000');
	await page.getByLabel('Deposit (Rp)').fill('500000');
	await page.getByRole('button', { name: 'Simpan', exact: true }).click();
	await expect(page.getByText(roomName).first()).toBeVisible({ timeout: 10_000 });
	await expect(page.getByText('Kosong').first()).toBeVisible();

	// Tenant.
	await page.goto('/kontrakan/tenants');
	await page.getByRole('button', { name: '+ Penyewa' }).click();
	await page.getByLabel('Nama lengkap').fill(tenantName);
	await page.getByLabel('No. WhatsApp').fill('081234567890');
	await page.getByRole('button', { name: 'Simpan', exact: true }).click();
	await expect(page.getByText(tenantName).first()).toBeVisible({ timeout: 10_000 });

	// Contract: pick our room & tenant from the selects.
	await page.goto('/kontrakan/contracts');
	await page.getByRole('button', { name: '+ Kontrak' }).click();
	const roomSelect = page.getByLabel('Kamar');
	const roomOption = roomSelect.locator('option', { hasText: roomName });
	await roomSelect.selectOption(await roomOption.getAttribute('value') ?? '');
	const tenantSelect = page.getByLabel('Penyewa');
	const tenantOption = tenantSelect.locator('option', { hasText: tenantName });
	await tenantSelect.selectOption(await tenantOption.getAttribute('value') ?? '');
	// Period covers today so this month's billing includes it.
	await page.getByLabel('Mulai').fill('2026-01-01');
	await page.getByLabel('Selesai').fill('2026-12-31');
	// Rent auto-filled from the room; billing day 1.
	await page.getByLabel('Tgl jatuh tempo (1–28)').fill('1');
	await page.getByRole('button', { name: 'Simpan', exact: true }).click();
	await expect(page.getByText(tenantName).first()).toBeVisible({ timeout: 10_000 });
	await expect(page.getByText('active').first()).toBeVisible();

	// Room is now occupied and shows the tenant.
	await page.goto('/kontrakan/rooms');
	await expect(page.getByText(`Penyewa: ${tenantName}`).first()).toBeVisible({ timeout: 10_000 });

	// Generate billing for this month → invoice-api receives create + finalize.
	await page.goto('/kontrakan');
	await page.getByRole('button', { name: /Generate Tagihan/ }).click();
	await expect(page.getByRole('status')).toContainText('invoice dibuat', { timeout: 15_000 });
	// The dashboard lists the unpaid invoice for our tenant.
	await expect(page.getByText(tenantName).first()).toBeVisible({ timeout: 10_000 });

	// Follow the link in our tenant's dashboard row (the E2E DB persists across runs).
	const ourRow = page.locator('li').filter({ hasText: tenantName }).filter({ has: page.getByRole('link', { name: 'Rp 1.000.000' }) });
	await ourRow.getByRole('link', { name: 'Rp 1.000.000' }).first().click();
	await expect(page).toHaveURL(/\/invoice\/\d+$/);
	await expect(page.getByText('INV-').first()).toBeVisible({ timeout: 10_000 });
	await expect(page.getByText(`Sewa ${propName} ${roomName} — `).first()).toBeVisible();

	// Reports include the income and allow CSV export.
	await page.goto('/kontrakan/reports');
	await expect(page.getByText('Per properti')).toBeVisible();
	await expect(page.getByRole('link', { name: 'Unduh CSV' })).toHaveCount(0);
	await expect(page.getByRole('button', { name: 'Unduh CSV' })).toBeVisible();
});

test('kontrakan requires login', async ({ page }) => {
	await page.goto('/kontrakan');
	await expect(page).toHaveURL(/\/login\?next=%2Fkontrakan/);
});
