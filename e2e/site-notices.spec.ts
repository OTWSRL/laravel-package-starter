import { expect, test, type Page } from '@playwright/test';
import { PASSWORD } from '../playwright.config';

/** Signs in as somebody with `role`, with nothing left of whoever was there before. */
async function signIn(page: Page, role: string) {
    await page.context().clearCookies();
    await page.goto('/admin/login');
    await page.getByLabel('Email Address').fill(`${role}@example.test`);
    await page.getByLabel('Password', { exact: true }).fill(PASSWORD);
    await page.getByRole('button', { name: 'Log In' }).click();
    await expect(page).not.toHaveURL('/admin/login');
}

/** Everything that a page's scripts or its security policy complained of. */
function complaints(page: Page): string[] {
    const heard: string[] = [];
    page.on('pageerror', (error) => heard.push(String(error)));
    page.on('console', (message) => {
        if (message.type() === 'error') heard.push(message.text());
    });

    return heard;
}

/** The row of the list that `title` stands in. */
const row = (page: Page, title: string) => page.getByRole('row').filter({ hasText: title });

test('a contributor writes a site notice, an editor shows it, and a visitor reads it', async ({ page }) => {
    const heard = complaints(page);
    const title = `Closed <b>today</b> ${test.info().project.name}`;

    await signIn(page, 'contributor');
    await page.getByRole('link', { name: 'Site notices' }).first().click();
    await page.getByRole('link', { name: /^Add/ }).click();
    await expect(page.getByLabel('Show it on the site')).toHaveCount(0);
    await page.getByLabel('Title').fill(title);
    await page.getByLabel('Message').fill('We are back tomorrow.');
    await page.getByRole('button', { name: /^Add/ }).click();
    await expect(row(page, title)).toContainText('Waiting');
    await page.goto('/');
    await expect(page.locator('.site-notice')).not.toContainText([title]);

    await signIn(page, 'editor');
    await page.goto('/admin/site-notices?view=waiting');
    await row(page, title).hover();
    await row(page, title).getByRole('button', { name: 'Show on the site' }).click();
    await expect(page.getByText('1 site notice on the site now.')).toBeVisible();

    // The site shows what was typed as text, and not as a part of its page.
    await page.goto('/');
    await expect(page.locator('.site-notice', { hasText: title })).toContainText('We are back tomorrow.');
    await expect(page.locator('.site-notice b')).toHaveCount(0);

    // Its writer can't change it any more.
    await signIn(page, 'contributor');
    await page.goto('/admin/site-notices');
    await expect(row(page, title)).toContainText('On the site');
    await expect(row(page, title).getByRole('link')).toHaveCount(0);
    expect(heard).toEqual([]);
});

test('the form says what is wrong beside the field and keeps what was typed', async ({ page }) => {
    await signIn(page, 'editor');
    await page.goto('/admin/site-notices/new');
    await page.getByLabel('Title').fill('Closed');
    await page.getByLabel('Message').fill('We are back tomorrow.');
    await page.getByLabel('Show until').fill('2020-01-01T10:00');
    await page.getByRole('button', { name: /^Add/ }).click();
    await expect(page.getByText('This time is over already. Choose a later one.')).toBeVisible();
    await expect(page.getByLabel('Title')).toHaveValue('Closed');
});

test('the settings ask for an address only while somebody is to be told', async ({ page }) => {
    await signIn(page, 'administrator');
    await page.goto('/admin/settings/site-notices');
    const tells = page.getByLabel('Send an email when site notices wait');
    await tells.setChecked(false);
    await expect(page.getByLabel('Send it to')).toBeHidden();
    await tells.check();
    await page.getByLabel('Send it to').fill('desk@example.test');
    await page.getByRole('button', { name: 'Save Changes' }).click();
    // A page that is left while a save is on its way can end it.
    await expect(page.getByText('Settings saved.')).toBeVisible();
    await page.reload();
    await expect(page.getByLabel('Send it to')).toHaveValue('desk@example.test');
});
