import { expect, test } from '@playwright/test';
import { login } from './helpers';

test('logout is visible on every account page', async ({ page }) => {
	await login(page);
	const pages = ['/', '/arisan', '/vault', '/chat', '/invoice', '/kontrakan', '/users'];
	for (const path of pages) {
		await page.goto(path);
		const logout = page.getByRole('button', { name: 'Keluar akun' });
		// On narrow viewports the sidebar is hidden, so also accept the icon-only button
		// in the page header (same accessible name).
		await expect(logout.first()).toBeVisible({ timeout: 5000 });
	}
});
