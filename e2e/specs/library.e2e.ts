import { browser, $, $$, expect } from '@wdio/globals';

const byId = (id: string) => $(`[data-testid="${id}"]`);

async function textOf(id: string): Promise<string | null> {
  const el = byId(id);
  return (await el.isExisting()) ? ((await el.getProperty('textContent')) as string) : null;
}

describe('Component libraries', () => {
  it('installs official libraries and finds a resistor', async () => {
    await byId('rail-library').waitForExist();
    await byId('rail-library').click();

    // A fresh profile has no libraries: the empty state offers the download.
    await byId('empty-libraries').waitForExist();
    await byId('install-official').click();

    // The download and indexing run in the background, then search appears.
    await byId('library-search').waitForExist({ timeout: 60_000 });
    await byId('library-search').setValue('резистор 10к 0603');

    await browser.waitUntil(async () => (await $$('[data-testid="result-title"]')).length > 0, {
      timeoutMsg: 'no search results',
    });
    const first = await $$('[data-testid="result-title"]')[0].getProperty('textContent');
    expect(first).toBe('R / R_0603_1608Metric');

    // The card: value, both drawings and the pins table.
    await browser.waitUntil(async () => (await textOf('card-value')) === '10k', {
      timeoutMsg: 'card never showed 10k',
    });
    await byId('preview-symbol').waitForExist();
    await byId('preview-footprint').waitForExist();
    expect((await $$('[data-testid="preview-symbol"] [data-role]')).length).toBeGreaterThan(0);
    expect((await $$('[data-testid="preview-footprint"] [data-role="copper"]')).length).toBeGreaterThan(0);
    expect((await $$('[data-testid="pin-row"]')).length).toBe(2);
  });
});
