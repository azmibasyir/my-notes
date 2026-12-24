import { expect, test } from '@playwright/test';
import { OWNER, login } from './helpers';

/** Logs in as a non-owner account created by the owner in this spec. */
async function loginAs(page: import('@playwright/test').Page, username: string, password: string) {
	await page.goto('/login');
	await page.getByLabel('Username').fill(username);
	await page.getByLabel('Password', { exact: true }).fill(password);
	await page.getByRole('button', { name: 'Masuk', exact: true }).click();
	await expect(page).toHaveURL(/\/$/);
	await expect(page.getByRole('heading', { name: 'Semua catatan' })).toBeVisible();
}

async function logout(page: import('@playwright/test').Page) {
	await page
		.getByRole('button', { name: /^Keluar( akun)?$/ })
		.filter({ visible: true })
		.first()
		.click();
	await expect(page).toHaveURL(/\/login$/);
}

test('guest can open BagiBill without login, and other pages still need a session', async ({ page }) => {
	// Anonymous visitor enters guest mode from the login page, picks a feature in
	// the guest hub, then opens BagiBill.
	await page.goto('/login');
	await page.getByRole('link', { name: 'Lanjut sebagai tamu' }).click();
	await expect(page).toHaveURL(/\/tamu$/);
	await expect(page.getByRole('heading', { name: 'Mode tamu' })).toBeVisible();
	await page.getByRole('link', { name: /BagiBill/ }).click();
	await expect(page).toHaveURL(/\/billsplit/);
	await expect(page.getByRole('heading', { name: 'BagiBill' })).toBeVisible();
	await expect(page.getByText('Kamu masuk sebagai tamu')).toBeVisible();
	// Guest cannot scan receipts (needs a session) but can add a bill manually.
	await expect(page.locator('input[type="file"]')).toHaveCount(0);
	await page.getByRole('button', { name: 'Isi manual' }).click();
	await expect(page.getByRole('heading', { name: 'Bill Baru' })).toBeVisible();

	// Any other page still redirects an anonymous visitor to login.
	await page.goto('/notes-does-not-exist');
	await page.goto('/arisan');
	await expect(page).toHaveURL(/\/login\?next=%2Farisan/);
});

test('owner creates an admin and a member; permissions drive menus and routes', async ({ page }) => {
	const stamp = Date.now();
	const adminName = `e2e-admin-${stamp}`;
	const memberName = `e2e-member-${stamp}`;
	const password = 'password-123456';

	await login(page);
	await page.goto('/users');
	await expect(page.getByRole('heading', { name: 'Kelola pengguna' })).toBeVisible();

	// Owner creates an admin and a member through the /users form.
	for (const detail of [
		{ username: adminName, role: 'Admin' },
		{ username: memberName, role: 'Member' }
	]) {
		await page.getByPlaceholder('mis. budi.santoso').fill(detail.username);
		await page.getByPlaceholder('mis. Budi Santoso').fill(detail.username);
		await page.getByPlaceholder('Minimal 12 karakter').fill(password);
		await page.getByRole('combobox', { name: 'Role', exact: true }).selectOption(detail.role.toLowerCase());
		await page.getByRole('button', { name: 'Buat akun' }).click();
		await expect(page.getByText(`Akun @${detail.username} dibuat.`)).toBeVisible();
	}

	// Owner sees the AI link and the user-management link.
	await page.goto('/');
	await expect(page.getByRole('link', { name: /Asisten AI/ })).toBeVisible();
	await logout(page);

	// Admin: sees user management, but not AI.
	await loginAs(page, adminName, password);
	await expect(page.getByRole('link', { name: /Kelola pengguna/ })).toBeVisible();
	await page.goto('/users');
	await expect(page.getByRole('heading', { name: 'Kelola pengguna' })).toBeVisible();
	await page.goto('/ai');
	await expect(page).toHaveURL(/\/$/);
	await logout(page);

	// Member: no user management, no AI; the routes redirect away.
	await loginAs(page, memberName, password);
	await expect(page.getByRole('link', { name: /Kelola pengguna/ })).toHaveCount(0);
	await expect(page.getByRole('link', { name: /Asisten AI/ })).toHaveCount(0);
	await page.goto('/users');
	await expect(page).toHaveURL(/\/$/);
	await page.goto('/ai');
	await expect(page).toHaveURL(/\/$/);
	// Member still has BagiBill.
	await page.goto('/billsplit');
	await expect(page.getByRole('heading', { name: 'BagiBill' })).toBeVisible();
});

test('owner can change a member to guest and the role gates BagiBill', async ({ page }) => {
	const stamp = Date.now();
	const name = `e2e-guest-${stamp}`;
	const password = 'password-123456';

	await login(page);
	await page.goto('/users');
	await page.getByPlaceholder('mis. budi.santoso').fill(name);
	await page.getByPlaceholder('mis. Budi Santoso').fill(name);
	await page.getByPlaceholder('Minimal 12 karakter').fill(password);
	await page.getByRole('button', { name: 'Buat akun' }).click();
	await expect(page.getByText(`Akun @${name} dibuat.`)).toBeVisible();

	// Change the role to guest through the per-user role select.
	await page.getByLabel(`Role ${name}`).selectOption('guest');
	await expect(page.getByText(`Role @${name} diubah menjadi Guest.`)).toBeVisible();
	await logout(page);

	// A guest account can open BagiBill but nothing else.
	await loginAs(page, name, password);
	await page.goto('/billsplit');
	await expect(page.getByRole('heading', { name: 'BagiBill' })).toBeVisible();
	await page.goto('/arisan');
	await expect(page).toHaveURL(/\/$/);
});

test('login password input has a show/hide toggle', async ({ page }) => {
	await page.goto('/login');
	const input = page.getByLabel('Password', { exact: true });
	await input.fill('secret-value');
	await expect(input).toHaveAttribute('type', 'password');

	await page.getByRole('button', { name: 'Tampilkan password' }).click();
	await expect(input).toHaveAttribute('type', 'text');

	await page.getByRole('button', { name: 'Sembunyikan password' }).click();
	await expect(input).toHaveAttribute('type', 'password');
});
