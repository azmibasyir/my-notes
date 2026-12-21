import { expect, test } from '@playwright/test';
import { login } from './helpers';

test('a bill is created, split, saved, shared, and removed', async ({ page }) => {
	const merchant = `E2E Bill ${Date.now()}`;

	await login(page);
	await page.goto('/billsplit');
	await expect(page.getByRole('heading', { name: 'BagiBill' })).toBeVisible();

	// Manual entry (the scan button needs OCR/Tesseract assets from a CDN).
	await page.getByRole('button', { name: 'Isi manual' }).click();
	await page.getByPlaceholder('Ajwad Resto Kebayoran').fill(merchant);

	// service 5%, PB 10%
	await page.locator('input[type="number"]').nth(0).fill('5');
	await page.locator('input[type="number"]').nth(1).fill('10');

	// participants: 2
	await page.getByRole('button', { name: '+ Tambah peserta' }).click();
	await page.getByRole('button', { name: '+ Tambah peserta' }).click();
	await page.getByPlaceholder('Nama peserta').nth(0).fill('Anton');
	await page.getByPlaceholder('Nama peserta').nth(1).fill('Budi');

	// items: 2
	await page.getByRole('button', { name: '+ Tambah item' }).click();
	await page.getByPlaceholder('Nama item').nth(0).fill('KBM Kabsah');
	await page.locator('input[type="number"]').nth(5).fill('145000');
	await page.getByRole('button', { name: '+ Tambah item' }).click();
	await page.getByPlaceholder('Nama item').nth(1).fill('Mango Jus');
	await page.locator('input[type="number"]').nth(7).fill('35000');

	// Prices are exclusive here (menu price before service/tax): untick the inclusive flag.
	await page.getByLabel(/Harga item sudah termasuk/).uncheck();
	// assign → result screen
	await page.getByRole('button', { name: 'Bagi item ke peserta →' }).click();
	await page.getByRole('button', { name: 'Simpan & Lihat Hasil →' }).click();
	await expect(page.getByRole('heading', { name: merchant })).toBeVisible();
	// 180.000 + 9.000 service + 18.000 PB = 207.000
	await expect(page.getByText('Rp 207.000').first()).toBeVisible();

	// share link for guests
	await page.getByRole('button', { name: 'Buat link' }).click();
	await expect(page.getByText('/bagi/')).toBeVisible();

	// back to list, bill persists, delete
	await page.getByRole('button', { name: 'Selesai' }).click();
	await expect(page.getByText(merchant)).toBeVisible();
	page.once('dialog', (dialog) => dialog.accept());
	await page.getByRole('button', { name: 'Hapus' }).first().click();
	await expect(page.getByText(merchant)).toHaveCount(0);
});

test('items are assigned per participant and shares are computed', async ({ page }) => {
	const merchant = `E2E Assign ${Date.now()}`;

	await login(page);
	await page.goto('/billsplit');
	await page.getByRole('button', { name: 'Isi manual' }).click();
	await page.getByPlaceholder('Ajwad Resto Kebayoran').fill(merchant);

	await page.getByRole('button', { name: '+ Tambah peserta' }).click();
	await page.getByRole('button', { name: '+ Tambah peserta' }).click();
	await page.getByPlaceholder('Nama peserta').nth(0).fill('Anton');
	await page.getByPlaceholder('Nama peserta').nth(1).fill('Budi');

	// Two items: 100.000 (Anton only) and 60.000 (split Anton+Budi).
	await page.getByRole('button', { name: '+ Tambah item' }).click();
	await page.getByPlaceholder('Nama item').nth(0).fill('Sate');
	await page.locator('input[type="number"]').nth(5).fill('100000');
	await page.getByRole('button', { name: '+ Tambah item' }).click();
	await page.getByPlaceholder('Nama item').nth(1).fill('Es Teh');
	await page.locator('input[type="number"]').nth(7).fill('60000');

	// Go to the assign screen.
	await page.getByRole('button', { name: 'Bagi item ke peserta →' }).click();
	await expect(page.getByRole('heading', { name: 'Bagi item' })).toBeVisible();

	// Sate → Anton; Es Teh → Anton + Budi.
	await page.getByRole('button', { name: /Tugaskan Anton dari Sate/ }).click();
	await page.getByRole('button', { name: /Tugaskan Anton dari Es Teh/ }).click();
	await page.getByRole('button', { name: /Tugaskan Budi dari Es Teh/ }).click();

	// Sate card shows "per orang" only when shared; Es Teh shows 30.000 per orang.
	await expect(page.getByText('Rp 30.000 per orang')).toBeVisible();
	// Header chips show each person's subtotal: Anton 100.000 + 30.000 = 130.000, Budi 30.000.
	await expect(page.getByText('· Rp 130.000')).toBeVisible();
	await expect(page.getByText('· Rp 30.000')).toBeVisible();

	// Save → result: Anton 130.000, Budi 30.000, total 160.000.
	await page.getByRole('button', { name: 'Simpan & Lihat Hasil →' }).click();
	await expect(page.getByRole('heading', { name: merchant })).toBeVisible();
	await expect(page.getByText('Rp 160.000').first()).toBeVisible();
	await expect(page.getByText('Rp 130.000').first()).toBeVisible();
	await expect(page.getByText('Rp 30.000').first()).toBeVisible();
	await expect(page.getByText('belum ditugaskan')).toHaveCount(0);

	// Re-open assign from result and clear only Sate → Budi becomes 160.000? No:
	// clearing Sate leaves Es Teh split (30.000 each) and Sate unassigned.
	await page.getByRole('button', { name: 'Bagi item', exact: true }).click();
	await expect(page.getByRole('heading', { name: 'Bagi item' })).toBeVisible();
	await page.getByRole('button', { name: /Lepas Anton dari Sate/ }).click();
	await expect(page.getByText('1 item belum ditugaskan', { exact: false }).first()).toBeVisible();
});

test('OCR prompt settings: save versions, activate, reset', async ({ page }) => {
	await login(page);
	await page.goto('/billsplit');

	await page.getByRole('button', { name: /Atur prompt OCR/ }).click();
	await expect(page.getByText('Aktif: prompt bawaan (belum ada versi)').or(page.getByText(/Aktif: versi \d+/))).toBeVisible();

	// Fill a unique prompt and save it as a new version.
	const prompt = `Prompt E2E ${Date.now()}: kembalikan JSON saja.`;
	await page.getByLabel('Isi prompt OCR').fill(prompt);
	await page.getByLabel('Catatan versi prompt').fill('catatan-versi-e2e');
	await page.getByRole('button', { name: 'Simpan sebagai versi baru & aktifkan' }).click();
	await expect(page.getByRole('status').or(page.getByText(/Versi \d+ tersimpan & aktif\./))).toBeVisible();
	await expect(page.getByText('Riwayat versi')).toBeVisible();

	// The new version is in the history and active.
	const item = page.locator('li').filter({ hasText: prompt.slice(0, 20) }).first();
	await expect(item.getByText('aktif')).toBeVisible();
	await expect(item.getByText('catatan-versi-e2e')).toBeVisible();

	// Newest version is active → an older active version cannot be deleted (no Hapus button on active).
	await expect(item.getByRole('button', { name: 'Hapus' })).toHaveCount(0);

	// Reset to default.
	page.once('dialog', (d) => d.accept());
	await page.getByRole('button', { name: 'Reset ke bawaan' }).click();
	await expect(page.getByText('Kembali ke prompt bawaan.')).toBeVisible();
	await expect(page.getByText('Aktif: prompt bawaan (belum ada versi)')).toBeVisible();
});

test('tax-included prices are not taxed again', async ({ page }) => {
	const merchant = `E2E TaxIncl ${Date.now()}`;

	await login(page);
	await page.goto('/billsplit');
	await page.getByRole('button', { name: 'Isi manual' }).click();
	await page.getByPlaceholder('Ajwad Resto Kebayoran').fill(merchant);

	// service 5%, PB 10%
	await page.locator('input[type="number"]').nth(0).fill('5');
	await page.locator('input[type="number"]').nth(1).fill('10');

	await page.getByRole('button', { name: '+ Tambah peserta' }).click();
	await page.getByPlaceholder('Nama peserta').nth(0).fill('Anton');

	// One item with the final (tax-included) price of 115.000.
	await page.getByRole('button', { name: '+ Tambah item' }).click();
	await page.getByPlaceholder('Nama item').nth(0).fill('Nasi');
	await page.locator('input[type="number"]').nth(5).fill('115000');

	// Checkbox is checked by default → prices already include service & tax.
	await expect(page.getByLabel(/Harga item sudah termasuk/)).toBeChecked();
	await page.getByRole('button', { name: 'Bagi item ke peserta →' }).click();
	await page.getByRole('button', { name: /Tugaskan Anton dari Nasi/ }).click();
	await page.getByRole('button', { name: 'Simpan & Lihat Hasil →' }).click();

	await expect(page.getByRole('heading', { name: merchant })).toBeVisible();
	// Prices already include service/tax → total stays 115.000 (NOT 132.250).
	await expect(page.getByText('Rp 115.000').first()).toBeVisible();
	await expect(page.getByText('Rp 132.250')).toHaveCount(0);

	// Untick the inclusive flag → service/pajak added on top.
	await page.getByRole('button', { name: '← Ubah' }).click();
	await page.getByLabel(/Harga item sudah termasuk/).uncheck();
	await page.getByRole('button', { name: 'Bagi item ke peserta →' }).click();
	await page.getByRole('button', { name: 'Simpan & Lihat Hasil →' }).click();
	await expect(page.getByText('Rp 132.250').first()).toBeVisible();
});

test('total follows the items, not the printed receipt total', async ({ page }) => {
	const merchant = `E2E Total ${Date.now()}`;

	await login(page);
	await page.goto('/billsplit');
	await page.getByRole('button', { name: 'Isi manual' }).click();
	await page.getByPlaceholder('Ajwad Resto Kebayoran').fill(merchant);

	// Total struk tertulis 1.000.000, tetapi hanya 800.000 item yang dimasukkan
	// (satu item 200.000 belum masuk). Harga inklusif (default).
	await page.locator('input[type="number"]').nth(3).fill('1000000');

	await page.getByRole('button', { name: '+ Tambah peserta' }).click();
	await page.getByPlaceholder('Nama peserta').nth(0).fill('Anton');

	await page.getByRole('button', { name: '+ Tambah item' }).click();
	await page.getByPlaceholder('Nama item').nth(0).fill('Nasi');
	await page.locator('input[type="number"]').nth(5).fill('800000');

	// Live preview already shows 800.000 and a "kurang" warning vs struk.
	await expect(page.getByText('Total (perkiraan)')).toBeVisible();
	await expect(page.getByText('Rp 800.000').first()).toBeVisible();
	await expect(page.getByText('Kurang', { exact: false }).first()).toBeVisible();

	await page.getByRole('button', { name: 'Bagi item ke peserta →' }).click();
	await page.getByRole('button', { name: /Tugaskan Anton dari Nasi/ }).click();
	await page.getByRole('button', { name: 'Simpan & Lihat Hasil →' }).click();

	await expect(page.getByRole('heading', { name: merchant })).toBeVisible();
	// Total = jumlah item (800.000), bukan total struk (1.000.000).
	await expect(page.getByText('TOTAL item + service + PB')).toBeVisible();
	await expect(page.getByText('Total struk tertulis Rp 1.000.000', { exact: false })).toBeVisible();
	await expect(page.getByText('Rp 800.000').first()).toBeVisible();

	// Add the missing 200.000 item → total goes back to 1.000.000 and no gap warning.
	await page.getByRole('button', { name: '← Ubah' }).click();
	await page.getByRole('button', { name: '+ Tambah item' }).click();
	await page.getByPlaceholder('Nama item').nth(1).fill('Minuman');
	await page.locator('input[type="number"]').nth(7).fill('200000');
	await expect(page.getByText('Rp 1.000.000').first()).toBeVisible();
	await expect(page.getByText('Kurang', { exact: false })).toHaveCount(0);
});

test('a saved bill can be reopened for editing and items/participants added or removed', async ({ page }) => {
	const merchant = `E2E Edit ${Date.now()}`;

	await login(page);
	await page.goto('/billsplit');
	await page.getByRole('button', { name: 'Isi manual' }).click();
	await page.getByPlaceholder('Ajwad Resto Kebayoran').fill(merchant);
	await page.getByRole('button', { name: '+ Tambah peserta' }).click();
	await page.getByPlaceholder('Nama peserta').nth(0).fill('Anton');
	await page.getByRole('button', { name: '+ Tambah item' }).click();
	await page.getByPlaceholder('Nama item').nth(0).fill('Nasi');
	await page.locator('input[type="number"]').nth(5).fill('100000');
	await page.getByRole('button', { name: 'Bagi item ke peserta →' }).click();
	await page.getByRole('button', { name: /Tugaskan Anton dari Nasi/ }).click();
	await page.getByRole('button', { name: 'Simpan & Lihat Hasil →' }).click();
	await page.getByRole('button', { name: 'Selesai' }).click();

	// Reopen the saved bill from the list — the editor must open (regression:
	// structuredClone on a $state proxy threw and left the list on screen).
	await page.getByRole('button', { name: new RegExp(merchant) }).click();
	await expect(page.getByRole('heading', { name: 'Edit Bill' })).toBeVisible();

	// Add one item and one participant, then remove an item and a participant.
	await page.getByRole('button', { name: '+ Tambah item' }).click();
	await page.getByRole('button', { name: '+ Tambah peserta' }).click();
	await expect(page.getByPlaceholder('Nama item')).toHaveCount(2);
	await expect(page.getByPlaceholder('Nama peserta')).toHaveCount(2);
	await page.getByPlaceholder('Nama item').nth(1).fill('Teh');
	await page.locator('input[type="number"]').nth(7).fill('20000');
	await page.getByPlaceholder('Nama peserta').nth(1).fill('Budi');
	await page.getByRole('button', { name: 'Hapus item' }).nth(1).click();
	await page.getByRole('button', { name: 'Hapus peserta' }).nth(1).click();
	await expect(page.getByPlaceholder('Nama item')).toHaveCount(1);
	await expect(page.getByPlaceholder('Nama peserta')).toHaveCount(1);

	// Save the edit: total reflects the remaining item (100.000).
	await page.getByRole('button', { name: 'Simpan', exact: true }).click();
	await expect(page.getByRole('heading', { name: merchant })).toBeVisible();
	await expect(page.getByText('Rp 100.000').first()).toBeVisible();
});

test('adding an item or participant scrolls to it, focuses the name, and flashes', async ({ page }) => {
	const merchant = `E2E AddRow ${Date.now()}`;

	await login(page);
	await page.goto('/billsplit');
	await page.getByRole('button', { name: 'Isi manual' }).click();
	await page.getByPlaceholder('Ajwad Resto Kebayoran').fill(merchant);

	// Add a participant → the new row is focused and flashed.
	await page.getByRole('button', { name: '+ Tambah peserta' }).click();
	await expect(page.getByPlaceholder('Nama peserta')).toBeFocused();
	await expect(page.locator('.billsplit-flash')).toHaveCount(1);
	await page.getByPlaceholder('Nama peserta').nth(0).fill('Anton');

	// Fill several items so the list is longer than the viewport.
	for (let i = 0; i < 6; i++) {
		await page.getByRole('button', { name: '+ Tambah item' }).click();
		await page.getByPlaceholder('Nama item').nth(i).fill(`Item ${i}`);
		await page.locator('input[type="number"]').nth(5 + i * 2).fill('10000');
	}

	// Add another item from the top: the page scrolls to it, focuses the name
	// input, and flashes the row (previously the row appeared off-screen).
	await page.evaluate(() => scrollTo(0, 0));
	await page.getByRole('button', { name: '+ Tambah item' }).click();
	await expect(page.getByPlaceholder('Nama item').nth(6)).toBeFocused();
	await expect(page.locator('.billsplit-flash')).toHaveCount(1);
	await expect.poll(async () =>
		await page.getByPlaceholder('Nama item').nth(6).evaluate((el) => {
			const r = el.getBoundingClientRect();
			return r.top >= 0 && r.bottom <= window.innerHeight;
		})
	).toBe(true);

	// The flash class cleans itself up so it can be re-triggered.
	await expect(page.locator('.billsplit-flash')).toHaveCount(0, { timeout: 3000 });
});

test('BagiBill has a back button to the notes app on every screen', async ({ page }) => {
	await login(page);
	await page.goto('/billsplit');

	// Back button is part of the page header on the list screen.
	const back = page.getByRole('link', { name: 'Kembali ke catatan' });
	await expect(back).toBeVisible();

	// It stays available on the editor screen too.
	await page.getByRole('button', { name: 'Isi manual' }).click();
	await expect(page.getByRole('heading', { name: 'Bill Baru' })).toBeVisible();
	await expect(back).toBeVisible();

	// Clicking it returns to the notes app.
	await back.click();
	await expect(page).toHaveURL(/\/$/);
	await expect(page.getByRole('heading', { name: 'Semua catatan' })).toBeVisible();
});
