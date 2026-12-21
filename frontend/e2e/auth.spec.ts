import { expect, test } from '@playwright/test';
import { OWNER, login } from './helpers';

test('unauthenticated visitors are redirected to the login page', async ({ page }) => {
	await page.goto('/');
	await expect(page).toHaveURL(/\/login\?next=%2F$/);
	await expect(page.getByRole('heading', { name: 'Masuk ke My Notes' })).toBeVisible();
});

test('a wrong password shows a safe error and keeps the visitor out', async ({ page }) => {
	await page.goto('/login');
	await page.getByLabel('Username').fill(OWNER.username);
	await page.getByLabel('Password', { exact: true }).fill('definitely-not-the-password');
	await page.getByRole('button', { name: 'Masuk', exact: true }).click();

	await expect(page.getByRole('alert')).toContainText('Username atau password salah.');
	await expect(page).toHaveURL(/\/login/);
	await expect(page.getByRole('heading', { name: 'Semua catatan' })).toHaveCount(0);
});

test('login persists across a reload and logout revokes the session', async ({ page }) => {
	await login(page);

	await page.reload();
	await expect(page.getByRole('heading', { name: 'Semua catatan' })).toBeVisible();

	// Desktop shows the sidebar "Keluar" button; narrow viewports show the
	// header icon labelled "Keluar akun". Match whichever one is rendered.
	await page
		.getByRole('button', { name: /^Keluar( akun)?$/ })
		.filter({ visible: true })
		.first()
		.click();
	await expect(page).toHaveURL(/\/login$/);

	// Going back to a protected page must send the visitor to login again.
	await page.goto('/');
	await expect(page).toHaveURL(/\/login\?next=%2F$/);
});
