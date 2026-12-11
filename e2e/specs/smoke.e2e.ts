import path from 'node:path';
import { browser, $, expect } from '@wdio/globals';

const byId = (id: string) => $(`[data-testid="${id}"]`);

/**
 * WebKitWebDriver returns "" from getText() for `text-overflow: ellipsis`
 * elements, so compare textContent and wait for it instead.
 */
async function waitForText(id: string, expected: string, not = false) {
  await browser.waitUntil(
    async () => {
      const el = byId(id);
      if (!(await el.isExisting())) return false;
      const text = (await el.getProperty('textContent')) as string;
      return not ? text !== expected : text === expected;
    },
    { timeoutMsg: `${id} text ${not ? 'still' : 'never became'} "${expected}"` },
  );
}

async function runInPalette(commandId: string, params: Record<string, string> = {}) {
  await byId('palette-open').click();
  await byId('palette-input').setValue(commandId);
  await byId(`palette-item-${commandId}`).click();
  const form = byId('palette-form');
  if (await form.isExisting()) {
    for (const [name, value] of Object.entries(params)) await byId(`param-${name}`).setValue(value);
    await byId('palette-run').click();
  }
  // The palette can be removed while the driver looks it up, which WebKit
  // reports as a stale element; that also means it is closing, so ask again.
  await browser.waitUntil(() => byId('palette').isExisting().then((e) => !e, () => false), {
    timeoutMsg: 'command palette did not close',
  });
}

describe('IDraft desktop', () => {
  const file = path.join(process.env.IDRAFT_E2E_DIR ?? '/tmp', 'board.idraft');

  it('shows where to download IDraft on first run', async () => {
    await byId('first-run').waitForDisplayed();
    await expect($('a[href="https://iga-pro.ru/idraft"]')).toBeDisplayed();
    await expect($('a[href="https://github.com/iga-pro/IDraft"]')).toBeDisplayed();
    await byId('first-run-ack').click();
    await byId('first-run').waitForExist({ reverse: true });
  });

  it('then asks for a donation, closable after 2 seconds', async () => {
    await byId('donate-dialog').waitForDisplayed();
    await expect(byId('donate-close')).toBeDisabled();
    await byId('donate-close').waitForEnabled({ timeout: 5000 });
    await byId('donate-close').click();
    await byId('donate-dialog').waitForExist({ reverse: true });
  });

  it('creates and renames a project, with undo and redo', async () => {
    await byId('new-project').click();
    await waitForText('project-name', 'Untitled board');
    await byId('project-name').click();
    // Type like a person: the old name is selected when editing starts.
    // (WebDriver's clearValue blurs the field, which ends editing.)
    await byId('project-name-input').waitForDisplayed();
    await browser.keys([...'Тест']);
    await browser.keys('Enter');
    await waitForText('project-name', 'Тест');
    await expect(byId('status-dirty')).toBeDisplayed();

    await byId('undo').click();
    await waitForText('project-name', 'Untitled board');
    await byId('redo').click();
    await waitForText('project-name', 'Тест');
  });

  it('switches theme and language', async () => {
    await byId('settings-open').click();
    await byId('theme-dark').click();
    expect(await browser.execute(() => document.documentElement.dataset.theme)).toBe('dark');
    await byId('language-zh-CN').click();
    await expect($('[data-testid="settings-dialog"] [role="dialog"], [data-testid="settings-dialog"]')).toHaveText(
      expect.stringContaining('设置'),
    );
    await browser.keys('Escape');
    await byId('settings-dialog').waitForExist({ reverse: true });
    await expect(byId('palette-open')).toHaveText(expect.stringContaining('搜索命令'));
  });

  it('saves, replaces and reopens the project through the command palette', async () => {
    await runInPalette('project_save', { path: file });
    await expect(byId('status-dirty')).not.toBeExisting();

    await runInPalette('project_new');
    await waitForText('project-name', 'Тест', true);

    await runInPalette('project_open', { path: file });
    await waitForText('project-name', 'Тест');
  });
});
