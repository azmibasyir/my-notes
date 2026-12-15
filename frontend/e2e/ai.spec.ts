import { expect, test } from '@playwright/test';
import { login } from './helpers';

// The fake provider in playwright.config.ts streams "Halo dari fake provider."
// through the real API and the dedicated /api/ai streaming proxy.
const REPLY = 'Halo dari fake provider.';

test('AI assistant streams a reply, survives a reload, and deletes the chat', async ({ page }) => {
	const question = `E2E tanya ${Date.now()}`;
	const thread = page.getByRole('log');

	await login(page);
	await page.getByRole('link', { name: 'Asisten AI' }).filter({ visible: true }).first().click();
	await expect(page).toHaveURL(/\/ai$/);
	await expect(page.getByRole('heading', { name: 'Halo, saya Asisten' })).toBeVisible();

	// Sending in a fresh thread creates the conversation from the first message.
	await page.getByLabel('Tulis pesan untuk asisten').fill(question);
	await page.getByRole('button', { name: 'Kirim pesan' }).click();

	await expect(thread.getByText(question, { exact: true })).toBeVisible();
	await expect(thread.getByText(REPLY, { exact: true })).toBeVisible({ timeout: 15_000 });
	await expect(thread.getByText('16 token', { exact: true })).toBeVisible();

	const item = page.getByRole('button', { name: new RegExp(question) });
	await expect(item).toBeVisible();

	// The conversation id is in the URL, so a reload restores the thread.
	await page.reload();
	await expect(thread.getByText(REPLY, { exact: true })).toBeVisible();
	await expect(thread.getByText(question, { exact: true })).toBeVisible();

	// Clean up so repeated runs do not accumulate conversations.
	await page.getByRole('button', { name: 'Hapus percakapan' }).click();
	await page.getByRole('button', { name: 'Hapus', exact: true }).click();
	await expect(item).toHaveCount(0);
});

test('an agent preset starts a tagged conversation and can be archived', async ({ page }) => {
	const stamp = Date.now();
	const agentName = `E2E agen ${stamp}`;
	const question = `E2E agen tanya ${stamp}`;

	await login(page);
	await page.goto('/ai/agents');
	await expect(page.getByRole('heading', { name: 'Agen', exact: true })).toBeVisible();

	await page.getByRole('button', { name: 'Agen baru' }).click();
	const dialog = page.getByRole('dialog');
	await dialog.getByLabel('Nama', { exact: true }).fill(agentName);
	await dialog.getByLabel('Deskripsi singkat (opsional)').fill('Agen untuk pengujian E2E.');
	await dialog.getByLabel('Instruksi').fill('Selalu jawab dengan satu kalimat singkat.');
	await dialog.getByRole('button', { name: 'Simpan' }).click();

	await expect(page.getByRole('status')).toContainText(agentName);
	const card = page.getByRole('listitem').filter({ hasText: agentName });
	await expect(card.getByRole('heading', { name: agentName })).toBeVisible();

	await card.getByRole('button', { name: 'Mulai chat' }).click();
	await expect(page).toHaveURL(/\?conversation=/);
	await expect(page.getByText(`Agen · ${agentName}`)).toBeVisible();

	await page.getByLabel('Tulis pesan untuk asisten').fill(question);
	await page.getByRole('button', { name: 'Kirim pesan' }).click();
	await expect(page.getByRole('log').getByText(REPLY, { exact: true })).toBeVisible({
		timeout: 15_000
	});
	await expect(page.getByRole('button', { name: new RegExp(question) }).getByText(agentName)).toBeVisible();

	// Clean up the conversation, then archive the preset.
	await page.getByRole('button', { name: 'Hapus percakapan' }).click();
	await page.getByRole('dialog').getByRole('button', { name: 'Hapus', exact: true }).click();
	await expect(page.getByRole('button', { name: new RegExp(question) })).toHaveCount(0);

	await page.goto('/ai/agents');
	const cleanupCard = page.getByRole('listitem').filter({ hasText: agentName });
	await cleanupCard.getByRole('button', { name: 'Arsipkan' }).click();
	await page.getByRole('dialog').getByRole('button', { name: 'Arsipkan' }).click();
	await expect(page.getByRole('status')).toContainText(agentName);
	await expect(page.getByRole('listitem').filter({ hasText: agentName })).toHaveCount(0);
});

test('the owner sees aggregate AI usage on the users page', async ({ page }) => {
	const question = `E2E usage ${Date.now()}`;

	await login(page);
	await page.goto('/ai');
	await page.getByLabel('Tulis pesan untuk asisten').fill(question);
	await page.getByRole('button', { name: 'Kirim pesan' }).click();
	await expect(page.getByRole('log').getByText(REPLY, { exact: true })).toBeVisible({
		timeout: 15_000
	});

	await page.getByRole('button', { name: 'Hapus percakapan' }).click();
	await page.getByRole('dialog').getByRole('button', { name: 'Hapus', exact: true }).click();
	await expect(page.getByRole('button', { name: new RegExp(question) })).toHaveCount(0);

	await page.goto('/users');
	await expect(page.getByRole('heading', { name: 'Pemakaian asisten AI' })).toBeVisible();
	await expect(page.getByRole('table').getByText('fake', { exact: true })).toBeVisible();
});

test('a due reminder shows a banner, can be acknowledged, and is removed', async ({ page }) => {
	const title = `E2E pengingat ${Date.now()}`;

	await login(page);
	await page.goto('/ai/reminders');

	await page.getByRole('button', { name: 'Pengingat baru' }).click();
	const dialog = page.getByRole('dialog');
	await dialog.getByLabel('Judul').fill(title);
	await dialog.getByLabel('Waktu').fill('2020-01-01T09:00');
	await dialog.getByRole('button', { name: 'Simpan' }).click();

	await expect(page.getByRole('status')).toContainText(title);
	const item = page.getByRole('listitem').filter({ hasText: title });
	await expect(item.getByRole('button', { name: 'Tandai dibaca' })).toBeVisible();

	await page.goto('/ai');
	await expect(page.getByText('Pengingat jatuh tempo')).toBeVisible();
	await expect(page.getByText(title, { exact: true })).toBeVisible();

	await page.goto('/ai/reminders');
	const dueItem = page.getByRole('listitem').filter({ hasText: title });
	await dueItem.getByRole('button', { name: 'Tandai dibaca' }).click();
	await expect(
		page.getByRole('listitem').filter({ hasText: title }).getByText('Dibaca', { exact: true })
	).toBeVisible();

	await page.goto('/ai');
	await expect(page.getByText(title, { exact: true })).toHaveCount(0);

	await page.goto('/ai/reminders');
	const finishedItem = page.getByRole('listitem').filter({ hasText: title });
	await finishedItem.getByRole('button', { name: 'Hapus' }).click();
	await page.getByRole('dialog').getByRole('button', { name: 'Hapus', exact: true }).click();
	await expect(page.getByRole('listitem').filter({ hasText: title })).toHaveCount(0);
});
