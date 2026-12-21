import { expect, type Page } from '@playwright/test';

/** Seeded owner from playwright.config.ts; the E2E database is separate. */
export const OWNER = {
	username: 'e2e-owner',
	password: 'e2e-owner-password'
};

/** Logs in through the real form so the session cookie goes through the proxy. */
export async function login(page: Page): Promise<void> {
	await page.goto('/login');
	await page.getByLabel('Username').fill(OWNER.username);
	await page.getByLabel('Password', { exact: true }).fill(OWNER.password);
	await page.getByRole('button', { name: 'Masuk', exact: true }).click();
	await expect(page).toHaveURL(/\/$/);
	await expect(page.getByRole('heading', { name: 'Semua catatan' })).toBeVisible();
}

/**
 * The sidebar and the mobile floating button share the "Catatan baru" label;
 * only one is rendered visibly per viewport.
 */
export function newNoteButton(page: Page) {
	return page
		.getByRole('button', { name: 'Catatan baru' })
		.filter({ visible: true })
		.first();
}
