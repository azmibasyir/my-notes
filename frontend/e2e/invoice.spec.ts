import { expect, test } from '@playwright/test';
import { login } from './helpers';

// Invoice service lives in a separate repository (`../invoice`). Playwright
// skips this spec when that checkout is absent (e.g. CI for my-notes).
const invoiceMissing = process.env.E2E_INVOICE === '0';

/**
 * Invoice E2E: the SvelteKit proxy verifies the Rust session, then calls the Go
 * invoice service with X-User-Id + X-Internal-Auth. Covers create draft →
 * finalize → partial payment → full payment → Paid, plus the draft-only guard.
 */
test('create invoice, finalize, pay partially then fully, and reach Paid', async ({ page }) => {
	test.skip(invoiceMissing, 'invoice backend checkout not present');
	const stamp = Date.now();
	const customer = `E2E Customer ${stamp}`;

	await login(page);
	await page.getByRole('link', { name: 'Invoice' }).filter({ visible: true }).first().click();
	await expect(page).toHaveURL(/\/invoice$/);
	await expect(page.getByRole('heading', { name: 'Sales Invoice' })).toBeVisible();

	await page.getByRole('link', { name: '+ Buat Invoice' }).click();
	await expect(page).toHaveURL(/\/invoice\/new$/);

	await page.getByLabel('Nama', { exact: true }).fill(customer);
	await page.getByLabel('Nama item').first().fill('Sewa kamar A');
	await page.getByLabel('Qty').first().fill('1');
	await page.getByLabel('Harga').first().fill('1000000');
	// No tax for this customer.
	await page.getByLabel('Jenis Pajak (PPN)').selectOption('NONE');

	await expect(page.getByText('Rp 1.000.000', { exact: true }).first()).toBeVisible();
	await page.getByRole('button', { name: 'Simpan Draft' }).click();

	// Lands on the detail page of the new draft.
	await expect(page).toHaveURL(/\/invoice\/\d+$/);
	await expect(page.getByText('Draft', { exact: true }).first()).toBeVisible();
	// Nomor invoice langsung terisi dari saran (bisa diubah/dihapus di form).
	await expect(page.getByText('INV-').first()).toBeVisible();

	// Draft can be edited and finalized.
	await expect(page.getByRole('link', { name: 'Edit' })).toBeVisible();
	await page.getByRole('button', { name: 'Finalisasi' }).click();
	await expect(page.getByText('INV-').first()).toBeVisible({ timeout: 10_000 });
	await expect(page.getByText('Unpaid', { exact: true }).first()).toBeVisible();
	// Unpaid tanpa pembayaran masih bisa diedit; setelah ada pembayaran, Edit hilang.
	await expect(page.getByRole('link', { name: 'Edit' })).toBeVisible();

	// Partial payment of 400000 → PartiallyPaid.
	await page.getByRole('button', { name: 'Catat Pembayaran' }).click();
	await page.getByLabel('Jumlah (Rp)').fill('400000');
	await page.getByRole('button', { name: 'Simpan Pembayaran' }).click();
	await expect(page.getByText('Partially Paid', { exact: true }).first()).toBeVisible({ timeout: 10_000 });
	await expect(page.getByRole('link', { name: 'Edit' })).toHaveCount(0);
	await expect(page.getByText('Sisa tagihan')).toBeVisible();
	await expect(page.getByText('Rp 600.000', { exact: true }).first()).toBeVisible();

	// Remaining 600000 → Paid.
	await page.getByRole('button', { name: 'Catat Pembayaran' }).click();
	await page.getByLabel('Jumlah (Rp)').fill('600000');
	await page.getByRole('button', { name: 'Simpan Pembayaran' }).click();
	await expect(page.getByText('Paid', { exact: true }).first()).toBeVisible({ timeout: 10_000 });
	await expect(page.getByRole('button', { name: 'Catat Pembayaran' })).toHaveCount(0);

	// List shows the invoice with the final status and searchable by customer.
	await page.goto('/invoice');
	await page.getByLabel('Cari invoice').fill(customer);
	await expect(page.getByRole('link', { name: /Buka invoice/ }).filter({ hasText: customer })).toBeVisible({ timeout: 10_000 });
});

test('finalized unpaid invoice can be edited; partially paid cannot', async ({ page }) => {
	test.skip(invoiceMissing, 'invoice backend checkout not present');
	const stamp = Date.now();
	const customer = `E2E Guard ${stamp}`;

	await login(page);
	await page.goto('/invoice/new');
	await page.getByLabel('Nama', { exact: true }).fill(customer);
	await page.getByLabel('Nama item').first().fill('Item');
	await page.getByLabel('Harga').first().fill('50000');
	await page.getByRole('button', { name: 'Simpan Draft' }).click();
	await expect(page).toHaveURL(/\/invoice\/\d+$/);

	// Finalize from the detail page.
	await page.getByRole('button', { name: 'Finalisasi' }).click();
	await expect(page.getByText('INV-').first()).toBeVisible({ timeout: 10_000 });

	// Unpaid tanpa pembayaran: Edit masih tersedia dan halaman edit bisa dibuka.
	await expect(page.getByRole('link', { name: 'Edit' })).toBeVisible();
	const url = page.url();
	await page.goto(`${url}/edit`);
	await expect(page.getByLabel('No. Invoice')).toHaveAttribute('readonly');
	await expect(page.getByRole('button', { name: 'Finalisasi' })).toHaveCount(0);
	await page.getByLabel('Nama', { exact: true }).fill(`${customer} Edited`);
	await page.getByRole('button', { name: 'Simpan', exact: true }).click();
	await expect(page).toHaveURL(/\/invoice\/\d+$/);
	await expect(page.getByText(`${customer} Edited`).first()).toBeVisible();

	// Setelah pembayaran sebagian, Edit hilang dan buka URL edit ditolak.
	await page.getByRole('button', { name: 'Catat Pembayaran' }).click();
	await page.getByLabel('Jumlah (Rp)').fill('1000');
	await page.getByRole('button', { name: 'Simpan Pembayaran' }).click();
	await expect(page.getByText('Partially Paid', { exact: true }).first()).toBeVisible({ timeout: 10_000 });
	await expect(page.getByRole('link', { name: 'Edit' })).toHaveCount(0);
	await page.goto(`${url}/edit`);
	await expect(page.getByText(/tidak bisa diubah/)).toBeVisible();
});

test('cancel a finalized invoice without payments', async ({ page }) => {
	test.skip(invoiceMissing, 'invoice backend checkout not present');
	const stamp = Date.now();
	const customer = `E2E Cancel ${stamp}`;

	await login(page);
	await page.goto('/invoice/new');
	await page.getByLabel('Nama', { exact: true }).fill(customer);
	await page.getByLabel('Nama item').first().fill('Item');
	await page.getByLabel('Harga').first().fill('20000');
	await page.getByRole('button', { name: 'Simpan Draft' }).click();
	await expect(page).toHaveURL(/\/invoice\/\d+$/);

	await page.getByRole('button', { name: 'Finalisasi' }).click();
	await expect(page.getByText('INV-').first()).toBeVisible({ timeout: 10_000 });

	await page.getByRole('button', { name: 'Batalkan' }).click();
	await page.getByLabel('Alasan (opsional)').fill('Salah input');
	await page.getByRole('button', { name: 'Ya, batalkan' }).click();
	await expect(page.getByText('Cancelled', { exact: true }).first()).toBeVisible({ timeout: 10_000 });
	await expect(page.getByText('Alasan: Salah input')).toBeVisible();
	await expect(page.getByRole('button', { name: 'Catat Pembayaran' })).toHaveCount(0);
});

test('draft can be deleted (soft) from the detail page', async ({ page }) => {
	test.skip(invoiceMissing, 'invoice backend checkout not present');
	const stamp = Date.now();
	const customer = `E2E Delete ${stamp}`;

	await login(page);
	await page.goto('/invoice/new');
	await page.getByLabel('Nama', { exact: true }).fill(customer);
	await page.getByLabel('Nama item').first().fill('Item');
	await page.getByLabel('Harga').first().fill('10000');
	await page.getByRole('button', { name: 'Simpan Draft' }).click();
	await expect(page).toHaveURL(/\/invoice\/\d+$/);

	// Delete the draft from the detail page's Hapus button + confirmation dialog.
	await page.getByRole('button', { name: 'Hapus', exact: true }).click();
	await page.getByRole('button', { name: 'Hapus', exact: true }).last().click();
	await expect(page).toHaveURL(/\/invoice$/);

	// Gone from the API: searching by customer finds nothing.
	await page.getByLabel('Cari invoice').fill(customer);
	await expect(page.getByText('Belum ada invoice untuk filter ini.')).toBeVisible({ timeout: 10_000 });
});

test('finalized invoice can be soft-deleted; paid invoice cannot', async ({ page }) => {
	test.skip(invoiceMissing, 'invoice backend checkout not present');
	const customer = `E2E PaidDelete ${Date.now()}`;

	await login(page);
	await page.goto('/invoice/new');
	await page.getByLabel('Nama', { exact: true }).fill(customer);
	await page.getByLabel('Nama item').first().fill('Item');
	await page.getByLabel('Harga').first().fill('10000');
	await page.getByLabel('Jenis Pajak (PPN)').selectOption('NONE');
	await page.getByRole('button', { name: 'Simpan Draft' }).click();
	await expect(page).toHaveURL(/\/invoice\/\d+$/);

	await page.getByRole('button', { name: 'Finalisasi' }).click();
	await expect(page.getByText('INV-').first()).toBeVisible({ timeout: 10_000 });
	// Unpaid (finalized) masih boleh dihapus (soft delete).
	await expect(page.getByRole('button', { name: 'Hapus', exact: true })).toBeVisible();

	// Bayar lunas → Paid → tombol Hapus hilang.
	await page.getByRole('button', { name: 'Catat Pembayaran' }).click();
	await page.getByLabel('Jumlah (Rp)').fill('10000');
	await page.getByRole('button', { name: 'Simpan Pembayaran' }).click();
	await expect(page.getByText('Paid', { exact: true }).first()).toBeVisible({ timeout: 10_000 });
	await expect(page.getByRole('button', { name: 'Hapus', exact: true })).toHaveCount(0);

	// Di daftar, menu titik tiga invoice Paid tidak punya "Hapus invoice".
	await page.goto('/invoice');
	await page.getByLabel('Cari invoice').fill(customer);
	await page.waitForTimeout(800);
	await page.locator('tbody tr', { hasText: customer }).getByRole('button', { name: /Aksi invoice/ }).click();
	await expect(page.getByRole('menuitem', { name: 'Duplicate invoice' })).toBeVisible();
	// Menu berisi 5 aksi yang sama; Hapus & Edit dinonaktifkan untuk invoice Paid.
	await expect(page.getByRole('menuitem', { name: 'Hapus invoice' })).toBeDisabled();
	await expect(page.getByRole('menuitem', { name: 'Edit invoice' })).toBeDisabled();
});

test('global search does not leak into the number filter; row menu works after search', async ({ page }) => {
	test.skip(invoiceMissing, 'invoice backend checkout not present');
	const stamp = Date.now();
	const customer = `E2E Search ${stamp}`;

	await login(page);
	await page.goto('/invoice/new');
	await page.getByLabel('Nama', { exact: true }).fill(customer);
	await page.getByLabel('Nama item').first().fill('Item');
	await page.getByLabel('Harga').first().fill('10000');
	await page.getByRole('button', { name: 'Simpan Draft' }).click();
	await expect(page).toHaveURL(/\/invoice\/\d+$/);

	await page.goto('/invoice');
	await page.getByLabel('Cari invoice').fill(customer);
	await page.waitForTimeout(700);
	// Pencarian global (q) tidak boleh mengisi filter nomor invoice.
	await expect(page.locator('input[aria-label="Filter nomor invoice"]')).toHaveValue('');

	// Menu titik tiga tetap berfungsi setelah search.
	await page.locator('tbody tr', { hasText: customer }).getByRole('button', { name: /Aksi invoice/ }).click();
	await expect(page.getByRole('menuitem', { name: 'Edit invoice' })).toBeEnabled();
	await page.getByRole('menuitem', { name: 'Edit invoice' }).click();
	await expect(page).toHaveURL(/\/invoice\/\d+\/edit$/);

	// Filter nomor berdiri sendiri (tidak mengisi global search).
	await page.goto('/invoice');
	await page.locator('input[aria-label="Filter nomor invoice"]').fill('0000');
	await page.waitForTimeout(700);
	await expect(page.getByLabel('Cari invoice')).toHaveValue('');
});

test('column headers sort like Paper sales invoice (asc → desc → clear)', async ({ page }) => {
	test.skip(invoiceMissing, 'invoice backend checkout not present');
	const stamp = Date.now();
	const customer = `E2E Sort ${stamp}`;

	await login(page);
	// Create two invoices with different due dates and the same customer prefix.
	await page.goto('/invoice/new');
	await page.getByLabel('Nama', { exact: true }).fill(`${customer} B`);
	await page.getByLabel('Nama item').first().fill('Item B');
	await page.getByLabel('Harga').first().fill('20000');
	await page.getByLabel('Jatuh Tempo').fill('2027-03-10');
	await page.getByRole('button', { name: 'Simpan Draft' }).click();
	await expect(page).toHaveURL(/\/invoice\/\d+$/);

	await page.goto('/invoice/new');
	await page.getByLabel('Nama', { exact: true }).fill(`${customer} A`);
	await page.getByLabel('Nama item').first().fill('Item A');
	await page.getByLabel('Harga').first().fill('10000');
	await page.getByLabel('Jatuh Tempo').fill('2027-02-10');
	await page.getByRole('button', { name: 'Simpan Draft' }).click();
	await expect(page).toHaveURL(/\/invoice\/\d+$/);

	// Filter to just our two rows.
	await page.goto('/invoice');
	await page.getByLabel('Cari invoice').fill(customer);
	await expect(page.getByRole('link', { name: /Buka invoice/ })).toHaveCount(2, { timeout: 10_000 });

	const rows = page.locator('tbody tr');
	// kolom 0 = checkbox, 1 = No, 2 = Customer
	const firstCustomer = () => rows.first().locator('td').nth(2).innerText();

	// Click "Customer" header → ascending (A before B).
	const customerHeader = page.locator('thead th').filter({ hasText: 'Customer' }).locator('button');
	await customerHeader.click();
	await expect.poll(firstCustomer).toBe(`${customer} A`);
	await expect(page.locator('thead th[aria-sort="ascending"]')).toHaveCount(1);

	// Second click → descending (B before A).
	await customerHeader.click();
	await expect.poll(firstCustomer).toBe(`${customer} B`);
	await expect(page.locator('thead th[aria-sort="descending"]')).toHaveCount(1);

	// Third click → cleared (no aria-sort).
	await customerHeader.click();
	await expect(page.locator('thead th[aria-sort="ascending"]')).toHaveCount(0);
	await expect(page.locator('thead th[aria-sort="descending"]')).toHaveCount(0);
});

test('filter row lines up under each header column', async ({ page }) => {
	test.skip(invoiceMissing, 'invoice backend checkout not present');
	await login(page);
	await page.goto('/invoice');
	await page.waitForTimeout(800);
	const headers = await page.locator('thead tr').nth(0).locator('th').allInnerTexts();
	const filters = await page.locator('thead tr').nth(1).locator('th').evaluateAll((ths) =>
		ths.map((th) => {
			const el = th.querySelector('input, select, button');
			const label = el?.getAttribute('aria-label');
			return label || th.innerText.trim() || '';
		})
	);
	// kolom 0 = checkbox (kosong), 1 = No (cari nomor), 2 = Customer, 3-4 = tanggal, 5 = status, 6 = total tepat
	expect(filters.length).toBe(headers.length);
	expect(filters[0]).toBe('');
	expect(filters[1]).toBe('Filter nomor invoice');
	expect(headers[1]).toMatch(/No/i);
	expect(filters[2]).toBe('Filter customer');
	expect(headers[2]).toMatch(/Customer/i);
	expect(filters[3]).toBe('Rentang tanggal invoice');
	expect(headers[3]).toMatch(/Tanggal/i);
	expect(filters[4]).toBe('Rentang jatuh tempo');
	expect(headers[4]).toMatch(/Jatuh Tempo/i);
});
