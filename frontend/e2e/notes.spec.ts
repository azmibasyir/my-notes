import { expect, test, type Page } from '@playwright/test';
import { login, newNoteButton } from './helpers';

async function expectSaved(page: Page): Promise<void> {
	await expect(page.getByText('Tersimpan', { exact: true })).toBeVisible();
}

test('a note is created, survives a reload, is edited, and deleted', async ({ page }) => {
	const title = `E2E catatan ${Date.now()}`;
	const editedTitle = `${title} edit`;
	const card = (name: string) => page.getByRole('button', { name: new RegExp(name) });

	await login(page);

	// Create: autosave runs 700 ms after the last edit.
	await newNoteButton(page).click();
	await page.getByLabel('Judul catatan').fill(title);
	await page.getByLabel('Isi catatan').fill('Ditulis oleh Playwright.');
	await expectSaved(page);
	await page.keyboard.press('Escape');
	await expect(page.getByLabel('Judul catatan')).toHaveCount(0);
	await expect(card(title)).toBeVisible();

	// The list and content come back after a full reload.
	await page.reload();
	await expect(card(title)).toBeVisible();

	// Edit and persist again.
	await card(title).click();
	await page.getByLabel('Judul catatan').fill(editedTitle);
	await expectSaved(page);
	await page.keyboard.press('Escape');
	await page.reload();
	await expect(card(editedTitle)).toBeVisible();

	// Delete requires a second click on "Hapus catatan" as confirmation.
	await card(editedTitle).click();
	await page.getByRole('button', { name: 'Hapus catatan' }).click();
	await page.getByRole('button', { name: 'Hapus catatan' }).click();
	await expect(card(editedTitle)).toHaveCount(0);
});

test('search narrows the note list and the empty state explains the miss', async ({ page }) => {
	const title = `E2E cari ${Date.now()}`;
	const card = page.getByRole('button', { name: new RegExp(title) });

	await login(page);
	await newNoteButton(page).click();
	await page.getByLabel('Judul catatan').fill(title);
	await expectSaved(page);
	await page.keyboard.press('Escape');

	const search = page.getByLabel('Cari catatan');
	await search.fill(title);
	await expect(card).toBeVisible();

	await search.fill(`${title} tidak-ada`);
	await expect(page.getByRole('heading', { name: 'Tidak ada hasil' })).toBeVisible();

	await search.fill('');
	await expect(card).toBeVisible();

	// Clean up so repeated runs do not accumulate notes.
	await card.click();
	await page.getByRole('button', { name: 'Hapus catatan' }).click();
	await page.getByRole('button', { name: 'Hapus catatan' }).click();
	await expect(card).toHaveCount(0);
});
