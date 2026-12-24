import { expect, test } from '@playwright/test';

test('guest enters through the login page, picks a feature in the hub, and opens Kocok Arisan', async ({
	page
}) => {
	await page.goto('/login');
	// The login page keeps a single guest action — no feature picker there.
	await expect(page.getByRole('link', { name: 'Lanjut sebagai tamu' })).toHaveCount(1);
	await expect(page.getByRole('link', { name: /Kocok Arisan/ })).toHaveCount(0);
	await page.getByRole('link', { name: 'Lanjut sebagai tamu' }).click();

	await expect(page).toHaveURL(/\/tamu$/);
	await expect(page.getByRole('heading', { name: 'Mode tamu' })).toBeVisible();
	await expect(page.getByRole('link', { name: /BagiBill/ })).toBeVisible();
	await expect(page.getByRole('link', { name: /Kocok Arisan/ })).toBeVisible();
	await expect(page.getByText('Kamu masuk sebagai tamu')).toBeVisible();

	await page.getByRole('link', { name: /Kocok Arisan/ }).click();
	await expect(page).toHaveURL(/\/kocok-arisan$/);
	await expect(page.getByRole('heading', { name: 'Kocok Arisan' })).toBeVisible();
	await expect(page.getByText('nama peserta tidak disimpan')).toBeVisible();
});

test('kocok arisan validates names and draws a winner without storing anything', async ({ page }) => {
	await page.goto('/kocok-arisan');

	const names = page.getByLabel('Nama peserta');
	const draw = page.getByRole('button', { name: /Kocok sekarang/ });

	// 1 name: the draw is blocked and the reason is shown.
	await names.fill('Budi');
	await expect(draw).toBeDisabled();
	await expect(page.getByText('Butuh minimal 2 peserta untuk mengocok.')).toBeVisible();

	// Duplicates are ignored case-insensitively.
	await names.fill('Budi\nbudi\nSari');
	await expect(page.getByText('1 nama duplikat diabaikan')).toBeVisible();
	await expect(draw).toBeEnabled();

	// Too many names: blocked with a message.
	await names.fill(
		Array.from({ length: 51 }, (_, index) => `Nama ${index + 1}`).join('\n')
	);
	await expect(draw).toBeDisabled();
	await expect(page.getByText('Maksimal 50 peserta. Kurangi namanya dulu.')).toBeVisible();

	// A valid group draws one of its names; the result is shown in the page.
	await names.fill('Budi, Sari\nDewi');
	await expect(draw).toBeEnabled();
	await draw.click();

	// The DuckRace overlay plays; close it with "Selesai" and check the result card.
	const finish = page.getByRole('button', { name: 'Selesai' });
	await expect(finish).toBeVisible({ timeout: 15_000 });
	await finish.click();

	const winner = page.locator('p.text-2xl');
	await expect(winner).toBeVisible();
	const picked = (await winner.innerText()).trim();
	expect(['Budi', 'Sari', 'Dewi']).toContain(picked);
});

test('guest can use the hub without being redirected to login', async ({ page }) => {
	// The hub and the kocok tool are open to anonymous visitors; /arisan is not.
	await page.goto('/tamu');
	await expect(page).toHaveURL(/\/tamu$/);
	await page.goto('/kocok-arisan');
	await expect(page).toHaveURL(/\/kocok-arisan$/);
	await page.goto('/arisan');
	await expect(page).toHaveURL(/\/login\?next=%2Farisan/);
});

test('language switch flips shared chrome between Indonesian and English', async ({ page }) => {
	await page.goto('/login');
	// Indonesian by default (primary language), regardless of browser locale.
	await expect(page.getByRole('heading', { name: 'Masuk ke My Notes' })).toBeVisible();
	await page.getByRole('button', { name: 'EN', exact: true }).click();
	await expect(page.getByRole('heading', { name: 'Sign in to My Notes' })).toBeVisible();
	await expect(page.getByRole('link', { name: 'Continue as guest' })).toBeVisible();
	// Persisted across a reload.
	await page.reload();
	await expect(page.getByRole('heading', { name: 'Sign in to My Notes' })).toBeVisible();
	await page.getByRole('button', { name: 'ID', exact: true }).click();
	await expect(page.getByRole('heading', { name: 'Masuk ke My Notes' })).toBeVisible();
});
